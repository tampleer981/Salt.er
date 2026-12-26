//! Connects the window, the tray icon, the worker threads and the flyout.

use crate::backdrop::{Acrylic, Composition};
use crate::images::Images;
use crate::render::{Pixels, Renderer};
use crate::services;
use crate::system;
use crate::text::Fonts;
use crate::tray::{Choice, Tray};
use crate::updates::Updates;
use crate::window::{Event, WM_TRAY, Window, ctrl_down, next_event, shift_down, wake};
use salter_core::download;
use salter_core::http::Transport;
use salter_core::layout::{PixelRect, place_flyout};
use salter_core::model::{Outcome, Shell, Task};
use salter_core::paths::Paths;
use salter_core::settings::SettingsStore;
use salter_core::time::{Cancel, SystemClock};
use salter_core::wallhaven::{Client, ErrorKind};
use salter_ui::{Appearance, Button, Flyout, HEIGHT, Key, MARGIN, Modifiers, Point, Request, WIDTH};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromRect,
};
use windows::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetCursorPos, GetSystemMetrics, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE,
    PeekMessageW, QS_ALLINPUT, SM_CXDOUBLECLK, SM_CYDOUBLECLK, TranslateMessage, WM_QUIT,
};
use windows::core::Result;

/// Clicking the tray icon while the flyout is open first takes its activation, and so hides it; a click this soon
/// afterwards is that same one and must not open it again.
const REOPEN_GUARD: Duration = Duration::from_millis(300);
/// How long the flyout stays hidden before its images and graphics memory are released.
const RELEASE_AFTER: Duration = Duration::from_secs(20);

/// Something a worker thread finished.
enum Done {
    Task(Outcome),
    Image(String, Pixels),
    Folder(Option<PathBuf>),
}

/// The running app.
pub struct App {
    window: Window,
    composition: Option<Composition>,
    renderer: Renderer,
    fonts: Fonts,
    images: Images,
    flyout: Flyout,
    tray: Tray,
    updates: Updates,
    client: Arc<Client>,
    transport: Arc<dyn Transport>,
    results: Receiver<Done>,
    done: Sender<Done>,
    scale: f32,
    /// Whether a frame is needed, and when the next one is due otherwise.
    dirty: bool,
    wake: Option<Instant>,
    /// Whether the flyout is shown, or about to be; a hidden one draws nothing.
    shown: bool,
    hidden_at: Option<Instant>,
    auto_hidden_at: Option<Instant>,
    released: bool,
    picking: bool,
    /// Time, place and count of the last clicks.
    clicks: (i32, i32, i32, u32),
    /// The first half of a character outside the basic plane.
    surrogate: Option<u16>,
    failures: u32,
}

impl App {
    /// Creates the hidden flyout and the tray icon.
    pub fn new(paths: Paths, transport: Arc<dyn Transport>) -> Result<Self> {
        let composition = Composition::new()
            .inspect_err(|error| log::warn!("The compositor is not available; the flyout has no acrylic: {error}"))
            .ok();
        let window = Window::new(composition.is_some())?;
        let renderer = Renderer::new(window.handle, composition.as_ref(), (1, 1))?;

        let portable = paths.portable();
        let secrets = || -> Box<dyn salter_core::model::SecretStore> {
            match paths.key_file() {
                Some(file) => Box::new(services::KeyFile(file)),
                None => Box::new(services::CredentialStore),
            }
        };
        let store = SettingsStore::open(paths.clone());
        let key = secrets();
        let client = Client::new(transport.clone(), Arc::new(SystemClock), Arc::new(move || key.get()));
        let shell = Shell::new(store, secrets(), Box::new(services::RunKey), Box::new(services::Displays));

        let (done, results) = channel();
        let handle = window.handle.0 as isize;
        let sender = done.clone();
        let images = Images::start(transport.clone(), move |url, pixels| {
            let _ = sender.send(Done::Image(url, pixels));
            wake(handle);
        });
        let look = system::appearance(shell.preferences.theme(), false);
        let mut app = Self {
            tray: Tray::new(window.handle, WM_TRAY),
            window,
            composition,
            renderer,
            fonts: Fonts::new()?,
            images,
            flyout: Flyout::new(shell, look),
            updates: Updates::start(transport.clone(), portable),
            client: Arc::new(client),
            transport,
            results,
            done,
            scale: 1.0,
            dirty: false,
            wake: None,
            shown: false,
            hidden_at: Some(Instant::now()),
            auto_hidden_at: None,
            released: false,
            picking: false,
            clicks: (0, 0, 0, 0),
            surrogate: None,
            failures: 0,
        };
        app.apply_appearance();
        Ok(app)
    }

    /// Runs until the user exits.
    pub fn run(&mut self) {
        let mut message = MSG::default();
        loop {
            while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                if message.message == WM_QUIT {
                    return;
                }
                unsafe {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
                while let Some(event) = next_event() {
                    if !self.handle(event) {
                        return;
                    }
                }
            }
            // Calls made while handling events may have queued more.
            while let Some(event) = next_event() {
                if !self.handle(event) {
                    return;
                }
            }
            self.collect();
            let timeout = self.frame();
            if timeout != Some(Duration::ZERO) {
                let millis = timeout.map_or(u32::MAX, |t| t.as_millis().clamp(1, u32::MAX as u128 - 1) as u32);
                unsafe { MsgWaitForMultipleObjectsEx(None, millis, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
            }
        }
    }

    /// Handles an event. Returns `false` when the app should end.
    fn handle(&mut self, event: Event) -> bool {
        let scale = self.scale;
        let point = |x: i32, y: i32| Point { x: x as f32 / scale, y: y as f32 / scale };
        self.dirty = true;
        match event {
            Event::Open => self.show(),
            Event::TrayToggle => {
                if self.window.is_visible() {
                    self.hide();
                } else if self.auto_hidden_at.is_none_or(|at| at.elapsed() > REOPEN_GUARD) {
                    self.show();
                }
            }
            Event::TrayMenu => match self.tray.menu() {
                Some(Choice::Open) => self.show(),
                Some(Choice::Settings) => {
                    self.flyout.show_settings();
                    self.show();
                }
                Some(Choice::Exit) => return false,
                None => {}
            },
            Event::TaskbarCreated => self.tray.show(),
            Event::Deactivated => {
                // The folder picker takes the activation, too.
                if self.window.is_visible() && !self.picking {
                    self.auto_hidden_at = Some(Instant::now());
                    self.hide();
                }
            }
            Event::Close => self.hide(),
            Event::SettingsChanged => self.apply_appearance(),
            Event::DisplaysChanged => {
                if self.window.is_visible() {
                    self.place();
                }
            }
            Event::Paint | Event::AccessWanted => {}
            Event::PointerMoved(x, y) => self.flyout.pointer_moved(point(x, y), &self.fonts),
            Event::PointerLeft => self.flyout.pointer_left(),
            Event::LeftDown(x, y, time) => {
                let clicks = self.count_click(x, y, time);
                self.flyout.pointer_pressed(point(x, y), Button::Left, clicks, shift_down(), &self.fonts);
            }
            Event::LeftUp(x, y) => self.flyout.pointer_released(point(x, y), Button::Left, &self.fonts),
            Event::RightUp(x, y) => self.flyout.pointer_released(point(x, y), Button::Right, &self.fonts),
            Event::CaptureLost => self.flyout.pointer_cancelled(),
            Event::Wheel(x, y, notches, horizontal) => self.flyout.wheel(point(x, y), notches, horizontal),
            Event::TouchDown(x, y) => self.flyout.touch_pressed(point(x, y), &self.fonts),
            Event::TouchMoved(x, y) => self.flyout.touch_moved(point(x, y), &self.fonts),
            Event::TouchUp(x, y) => self.flyout.touch_released(point(x, y), &self.fonts),
            Event::KeyDown(code) => {
                if let Some(key) = key(code) {
                    self.flyout.key(key, Modifiers { ctrl: ctrl_down(), shift: shift_down() });
                }
            }
            Event::Char(unit) => self.typed(unit),
        }
        self.settle();
        true
    }

    /// Carries out what the flyout asked for, starts its tasks and follows a change of the theme.
    fn settle(&mut self) {
        for request in self.flyout.take_requests() {
            match request {
                Request::Hide => self.hide(),
                Request::OpenUrl(url) => services::open_url(&url),
                Request::PickFolder => self.pick_folder(),
                Request::Copy(text) => services::copy_text(self.window.handle, &text),
                Request::Paste => {
                    if let Some(text) = services::paste_text(self.window.handle) {
                        self.flyout.paste(&text);
                    }
                }
            }
        }
        for task in self.flyout.shell.take_tasks() {
            self.start(task);
        }
    }

    fn typed(&mut self, unit: u16) {
        let units = match self.surrogate.take() {
            Some(first) => vec![first, unit],
            None if (0xD800..0xDC00).contains(&unit) => {
                self.surrogate = Some(unit);
                return;
            }
            None => vec![unit],
        };
        let text: String = char::decode_utf16(units).filter_map(|c| c.ok()).filter(|c| !c.is_control()).collect();
        if !text.is_empty() {
            self.flyout.typed(&text);
        }
    }

    fn count_click(&mut self, x: i32, y: i32, time: i32) -> u32 {
        let (last, at_x, at_y, count) = self.clicks;
        let near = unsafe {
            (x - at_x).abs() <= GetSystemMetrics(SM_CXDOUBLECLK) / 2
                && (y - at_y).abs() <= GetSystemMetrics(SM_CYDOUBLECLK) / 2
        };
        let quick = time.wrapping_sub(last) as u32 <= unsafe { GetDoubleClickTime() };
        let count = if near && quick { count + 1 } else { 1 };
        self.clicks = (time, x, y, count);
        count
    }

    // The window.

    /// Shows the flyout next to the tray.
    pub fn show(&mut self) {
        self.shown = true;
        self.hidden_at = None;
        self.released = false;
        self.failures = 0;
        self.apply_appearance();
        self.place();
        if !self.window.is_visible() {
            self.flyout.shown();
            self.settle();
            // Drawn before it is shown, so the last contents never flash up.
            self.dirty = true;
            self.frame();
        }
        self.window.show();
        self.dirty = true;
    }

    fn hide(&mut self) {
        if self.window.is_visible() {
            self.shown = false;
            self.window.hide();
            self.flyout.hidden();
            self.hidden_at = Some(Instant::now());
        }
    }

    /// Computes the window's place on the monitor with the tray icon.
    fn place(&mut self) {
        let monitor = match self.tray.bounds() {
            Some(icon) => unsafe { MonitorFromRect(&icon, MONITOR_DEFAULTTONEAREST) },
            None => {
                let mut pointer = POINT::default();
                let _ = unsafe { GetCursorPos(&mut pointer) };
                unsafe { MonitorFromPoint(pointer, MONITOR_DEFAULTTONEAREST) }
            }
        };
        let Some((bounds, work, scale)) = describe(monitor) else { return };
        // The accessibility setting for larger text enlarges the whole flyout, as far as the screen allows.
        let scale = (scale * system::text_scale()).min((work.width as f32 / (WIDTH + 2.0 * MARGIN)).max(scale));
        let pixels = |v: f32| (v * scale).round() as i32;
        let r = place_flyout(bounds, work, pixels(WIDTH), pixels(HEIGHT), pixels(MARGIN));
        self.window.place(r.x, r.y, r.width, r.height);
        if self.scale != scale {
            self.scale = scale;
            self.fonts.set_scale(scale);
            self.renderer.retain_images(|_| false);
            self.images.reload();
        }
        if let Err(error) = self.renderer.resize((r.width as u32, r.height as u32), scale) {
            self.recover(&error);
        }
        self.dirty = true;
    }

    /// Reads the system's settings again.
    fn apply_appearance(&mut self) {
        let fast = !self.renderer.is_software() && self.composition.as_ref().is_some_and(Composition::is_fast);
        let capable = self.renderer.has_composition() && (fast || system::force_acrylic());
        let mut look = system::appearance(self.flyout.shell.preferences.theme(), capable);
        self.show_backdrop(&mut look);
        self.window.set_theme(&look.theme, look.acrylic);
        self.flyout.set_appearance(look);
        self.dirty = true;
    }

    fn show_backdrop(&mut self, look: &mut Appearance) {
        let acrylic = look.acrylic.then(|| Acrylic::glass(look.theme.dark));
        if let Err(error) = self.renderer.set_backdrop(acrylic) {
            log::warn!("The acrylic backdrop is not available: {error}");
            look.acrylic = false;
        }
    }

    // Frames.

    /// Draws a frame if one is due. Returns how long nothing needs to happen; `None` means until the next message.
    fn frame(&mut self) -> Option<Duration> {
        let now = Instant::now();
        if !self.shown {
            self.dirty = false;
            return self.release(now);
        }
        if let Some(due) = self.wake.filter(|_| !self.dirty)
            && due > now
        {
            return Some(due - now);
        }
        if !self.dirty && self.wake.is_none() {
            return None;
        }
        self.dirty = false;
        self.wake = None;

        let theme = self.flyout.shell.preferences.theme();
        let (width, height) = self.renderer_size();
        let scene = self.flyout.scene(width, height, &self.fonts, &self.renderer);
        // Nearing the end of the list loads more.
        self.settle();
        if theme != self.flyout.shell.preferences.theme() {
            self.apply_appearance();
        }
        self.renderer.retain_images(|url| scene.images.iter().any(|wanted| wanted == url));
        self.images.want(scene.images, self.image_size());
        if let Some(caret) = scene.caret {
            let scaled = |v: f32| (v * self.scale) as i32;
            self.window.place_input_method(scaled(caret.x), scaled(caret.y));
        }
        self.window.set_cursor(self.flyout.wants_text_cursor());
        let result = self.renderer.draw(&scene.commands, &self.fonts);
        self.fonts.end_frame();
        match result {
            Ok(()) => self.failures = 0,
            Err(error) => self.recover(&error),
        }
        let (flyout, scale) = (&self.flyout, f64::from(self.scale));
        self.window.describe(|| flyout.access_tree(scale));

        if scene.animating || self.dirty {
            self.dirty = true;
            return Some(Duration::ZERO);
        }
        self.wake = scene.wake;
        Some(scene.wake?.saturating_duration_since(Instant::now()))
    }

    fn renderer_size(&self) -> (f32, f32) {
        let (width, height) = self.renderer.size();
        (width as f32 / self.scale, height as f32 / self.scale)
    }

    /// The size thumbnails are drawn at.
    fn image_size(&self) -> (u32, u32) {
        let (width, height) = salter_ui::THUMBNAIL;
        ((width * self.scale).round() as u32, (height * self.scale).round() as u32)
    }

    /// Frees memory once the flyout has been hidden for a while.
    fn release(&mut self, now: Instant) -> Option<Duration> {
        if self.released {
            return None;
        }
        let due = self.hidden_at? + RELEASE_AFTER;
        if due > now {
            return Some(due - now);
        }
        self.released = true;
        self.renderer.retain_images(|_| false);
        self.images.reload();
        self.fonts.clear();
        self.renderer.trim();
        // Nothing of the flyout is needed until it is opened again.
        let _ = unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
        None
    }

    /// Creates the graphics device again after it was lost, for example by a driver update.
    fn recover(&mut self, error: &windows::core::Error) {
        self.failures += 1;
        log::warn!("Drawing failed ({} in a row): {error}", self.failures);
        if self.failures > 3 {
            return;
        }
        let (width, height) = self.renderer.size();
        // A window can have only one composition target; the old one goes first.
        self.renderer.detach();
        match Renderer::new(self.window.handle, self.composition.as_ref(), (width, height)) {
            Ok(renderer) => {
                self.renderer = renderer;
                let _ = self.renderer.resize((width, height), self.scale);
                self.images.reload();
                self.apply_appearance();
            }
            Err(error) => log::error!("The graphics device could not be created again: {error}"),
        }
    }

    // Work on other threads.

    /// Takes the results of the worker threads and the requests of screen readers.
    fn collect(&mut self) {
        while let Ok(done) = self.results.try_recv() {
            self.dirty = true;
            match done {
                Done::Task(outcome) => self.flyout.finish(outcome),
                Done::Image(url, pixels) => {
                    if let Err(error) = self.renderer.add_image(url, &pixels) {
                        self.recover(&error);
                    }
                }
                Done::Folder(folder) => {
                    self.picking = false;
                    if let Some(folder) = folder {
                        self.flyout.shell.set_download_folder(folder);
                    }
                    // The flyout ignored losing the activation meanwhile; catch up if the user has moved on.
                    if !self.window.is_foreground() {
                        self.hide();
                    }
                }
            }
        }
        let requests = self.window.access.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default();
        for request in requests {
            self.dirty = true;
            self.flyout.access_action(&request);
        }
        if self.dirty {
            self.settle();
        }
    }

    fn spawn(&self, name: &str, work: impl FnOnce() -> Done + Send + 'static) {
        let (done, window) = (self.done.clone(), self.window.handle.0 as isize);
        let result = std::thread::Builder::new().name(name.to_owned()).stack_size(512 * 1024).spawn(move || {
            let _ = done.send(work());
            wake(window);
        });
        if let Err(error) = result {
            log::error!("A worker thread could not be started: {error}");
        }
    }

    fn start(&self, task: Task) {
        let (client, transport) = (self.client.clone(), self.transport.clone());
        self.spawn("task", move || {
            Done::Task(match task {
                Task::Search { generation, query, cancel } => {
                    let result = client.search(&query, &cancel);
                    log_failure("Searching", result.as_ref().err());
                    Outcome::Search { generation, result }
                }
                Task::Details { generation, id, cancel } => {
                    let result = client.details(&id, &cancel);
                    log_failure("Reading the details", result.as_ref().err());
                    Outcome::Details { generation, result }
                }
                Task::Apply { wallpaper, folder, monitor } => {
                    let result = download::download(&*transport, &wallpaper, &folder, &Cancel::new())
                        .map_err(|error| error.to_string())
                        .and_then(|file| {
                            let monitor = monitor.as_ref().map(|m| m.id.as_str());
                            services::set_wallpaper(&file, monitor).map_err(|error| error.to_string())
                        });
                    match &result {
                        Ok(()) => log::info!("Applied wallpaper {}.", wallpaper.id),
                        Err(error) => log::warn!("Applying wallpaper {} failed: {error}", wallpaper.id),
                    }
                    Outcome::Applied { success: result.is_ok() }
                }
            })
        });
    }

    fn pick_folder(&mut self) {
        if !std::mem::replace(&mut self.picking, true) {
            let owner = self.window.handle.0 as isize;
            let start = self.flyout.shell.preferences.download_folder().clone();
            self.spawn("folder picker", move || Done::Folder(services::pick_folder(HWND(owner as *mut _), &start)));
        }
    }

    /// Ends the app: removes the icon and the window, then hands a downloaded update to the updater.
    pub fn exit(self) {
        log::info!("Salt.er is exiting.");
        drop(self.tray);
        self.window.close();
        self.updates.apply_on_exit();
    }
}

fn log_failure(what: &str, error: Option<&salter_core::wallhaven::Error>) {
    if let Some(error) = error.filter(|e| e.kind != ErrorKind::Cancelled) {
        log::warn!("{what} failed: {error}");
    }
}

/// The bounds, work area and scale of a monitor.
fn describe(monitor: HMONITOR) -> Option<(PixelRect, PixelRect, f32)> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let (mut dpi, mut other) = (0, 0);
    unsafe {
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut other);
    }
    let rect = |r: RECT| PixelRect::new(r.left, r.top, r.right - r.left, r.bottom - r.top);
    Some((rect(info.rcMonitor), rect(info.rcWork), if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 }))
}

fn key(code: u32) -> Option<Key> {
    Some(match VIRTUAL_KEY(code as u16) {
        VK_ESCAPE => Key::Escape,
        VK_TAB => Key::Tab,
        VK_RETURN => Key::Enter,
        VK_SPACE => Key::Space,
        VK_LEFT => Key::Left,
        VK_RIGHT => Key::Right,
        VK_UP => Key::Up,
        VK_DOWN => Key::Down,
        VK_HOME => Key::Home,
        VK_END => Key::End,
        VK_PRIOR => Key::PageUp,
        VK_NEXT => Key::PageDown,
        VK_BACK => Key::Backspace,
        VK_DELETE => Key::Delete,
        VK_APPS | VK_F10 => Key::ContextMenu,
        _ if (0x41..=0x5A).contains(&code) => Key::Letter(char::from(code as u8)),
        _ => return None,
    })
}
