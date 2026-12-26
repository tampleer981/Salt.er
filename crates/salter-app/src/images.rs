//! Loads thumbnails on worker threads: fetches them, scales them to the size they are drawn at and hands the pixels
//! to the window. Compressed files stay in memory for a while, so scrolling back does not fetch them again; nothing
//! is written to disk.

use crate::http::fetch;
use crate::render::Pixels;
use salter_core::http::Transport;
use salter_core::time::Cancel;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::core::Result;

const WORKERS: usize = 4;
/// How many bytes of compressed thumbnails are kept.
const KEPT_BYTES: usize = 6 * 1024 * 1024;
/// How long to wait before trying a failed thumbnail again.
const RETRY: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Queue {
    /// The images the window needs, most urgent first.
    wanted: Vec<String>,
    /// Images being loaded, or loaded already.
    taken: HashSet<String>,
    failed: HashMap<String, Instant>,
    files: VecDeque<(String, Arc<Vec<u8>>)>,
    bytes: usize,
    size: (u32, u32),
    closed: bool,
}

impl Queue {
    fn next(&self) -> Option<&String> {
        let waiting = |url: &&String| self.failed.get(*url).is_none_or(|at| at.elapsed() >= RETRY);
        self.wanted.iter().find(|url| !self.taken.contains(*url) && waiting(url))
    }

    fn keep(&mut self, url: String, file: Arc<Vec<u8>>) {
        self.bytes += file.len();
        self.files.push_back((url, file));
        while self.bytes > KEPT_BYTES
            && let Some((_, old)) = self.files.pop_front()
        {
            self.bytes -= old.len();
        }
    }
}

struct Shared {
    queue: Mutex<Queue>,
    changed: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The thumbnail loader.
pub struct Images(Arc<Shared>);

impl Images {
    /// Starts the workers. `done` receives every loaded image, on a worker thread.
    pub fn start(transport: Arc<dyn Transport>, done: impl Fn(String, Pixels) + Clone + Send + 'static) -> Self {
        let shared = Arc::new(Shared { queue: Mutex::default(), changed: Condvar::new() });
        for _ in 0..WORKERS {
            let (shared, transport, done) = (shared.clone(), transport.clone(), done.clone());
            let worker = move || work(&shared, &*transport, done);
            let _ = std::thread::Builder::new().name("thumbnails".into()).stack_size(512 * 1024).spawn(worker);
        }
        Self(shared)
    }

    /// Replaces the list of images to load; `size` is what they are drawn at, in physical pixels. Images that are
    /// no longer listed are loaded again when they come back, so the caller releases them.
    pub fn want(&self, urls: Vec<String>, size: (u32, u32)) {
        let mut queue = self.0.lock();
        if queue.size != size {
            queue.taken.clear();
        } else if queue.wanted == urls {
            return;
        }
        let listed: HashSet<&String> = urls.iter().collect();
        queue.taken.retain(|url| listed.contains(url));
        (queue.wanted, queue.size) = (urls, size);
        drop(queue);
        self.0.changed.notify_all();
    }

    /// Forgets what has been loaded, for example because the graphics device was lost.
    pub fn reload(&self) {
        let mut queue = self.0.lock();
        queue.taken.clear();
        queue.wanted.clear();
    }
}

impl Drop for Images {
    fn drop(&mut self) {
        self.0.lock().closed = true;
        self.0.changed.notify_all();
    }
}

fn work(shared: &Shared, transport: &dyn Transport, done: impl Fn(String, Pixels)) {
    let factory: Result<IWICImagingFactory> = unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
    };
    let Ok(factory) = factory else { return log::warn!("Images cannot be decoded: WIC is not available.") };
    loop {
        let (url, file, size) = {
            let mut queue = shared.lock();
            let url = loop {
                if queue.closed {
                    return;
                }
                if let Some(url) = queue.next() {
                    break url.clone();
                }
                // Wakes up by itself to retry failed images.
                let retry = if queue.failed.is_empty() { Duration::from_secs(3600) } else { RETRY };
                queue = shared.changed.wait_timeout(queue, retry).map_or_else(|e| e.into_inner().0, |r| r.0);
            };
            queue.taken.insert(url.clone());
            let file = queue.files.iter().find(|f| f.0 == url).map(|f| f.1.clone());
            (url, file, queue.size)
        };
        let fetched = file.is_none();
        let file = match file {
            Some(file) => Ok(file),
            None => fetch(transport, &url, vec![], &Cancel::new()).map(Arc::new).map_err(|e| format!("{e:?}")),
        };
        let mut queue = shared.lock();
        if fetched && let Ok(file) = &file {
            queue.keep(url.clone(), file.clone());
        }
        // Scrolled away meanwhile, or the size changed: whoever wants it next takes it from memory.
        if !queue.taken.contains(&url) || queue.size != size {
            continue;
        }
        drop(queue);
        match file.and_then(|f| decode(&factory, &f, size).map_err(|e| e.to_string())) {
            Ok(pixels) => {
                shared.lock().failed.remove(&url);
                done(url, pixels);
            }
            Err(error) => {
                log::warn!("Loading the thumbnail {url} failed: {error}");
                let mut queue = shared.lock();
                queue.taken.remove(&url);
                queue.failed.insert(url, Instant::now());
            }
        }
    }
}

/// Decodes an image scaled to cover `size`, with the excess cut off evenly.
fn decode(factory: &IWICImagingFactory, file: &[u8], size: (u32, u32)) -> Result<Pixels> {
    unsafe {
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(file)?;
        let decoder = factory.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let zoom = (f64::from(size.0) / f64::from(w.max(1))).max(f64::from(size.1) / f64::from(h.max(1)));
        let fit = |v: u32, least: u32| ((f64::from(v) * zoom).round() as u32).max(least);
        let (scaled_w, scaled_h) = (fit(w, size.0), fit(h, size.1));
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(&frame, scaled_w, scaled_h, WICBitmapInterpolationModeFant)?;
        let converter = factory.CreateFormatConverter()?;
        let (format, dither) = (&GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone);
        converter.Initialize(&scaler, format, dither, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let crop = WICRect {
            X: (scaled_w - size.0) as i32 / 2,
            Y: (scaled_h - size.1) as i32 / 2,
            Width: size.0 as i32,
            Height: size.1 as i32,
        };
        let mut data = vec![0; size.0 as usize * size.1 as usize * 4];
        converter.CopyPixels(&crop, size.0 * 4, &mut data)?;
        Ok(Pixels { width: size.0, height: size.1, data })
    }
}
