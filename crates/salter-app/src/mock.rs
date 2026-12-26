//! Stands in for wallhaven with generated wallpapers, for working on the UI without a connection.

use salter_core::http::{HttpError, Request, Response, Transport};
use salter_core::time::Cancel;
use std::io::Write;
use std::time::Duration;

/// Answers every request from thin air.
pub struct Mock;

impl Transport for Mock {
    fn get(&self, request: &Request, sink: &mut dyn Write, cancel: &Cancel) -> Result<Response, HttpError> {
        if !cancel.wait(Duration::from_millis(250)) {
            return Err(HttpError::Cancelled);
        }
        let url = &request.url;
        let body = if let Some((_, query)) = url.split_once("/search?") {
            let page = query.rsplit("page=").next().and_then(|p| p.parse().ok()).unwrap_or(1);
            search(page).into_bytes()
        } else if url.contains("/api/v1/w/") {
            br#"{"data":{"tags":[{"name":"landscape"},{"name":"digital art"},{"name":"mountains"},{"name":"fog"},
                {"name":"sunset"},{"name":"forest"},{"name":"minimalism"}],"uploader":{"username":"mock"}}}"#
                .to_vec()
        } else {
            let seed = url.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b.into()));
            bitmap(seed, if url.contains("full") { (1920, 1080) } else { (300, 200) })
        };
        sink.write_all(&body).map_err(HttpError::Sink)?;
        Ok(Response { status: 200, retry_after: None })
    }
}

fn search(page: u32) -> String {
    let item = |i: u32| {
        let id = format!("m{page}x{i}");
        format!(
            r#"{{"id":"{id}","url":"https://wallhaven.cc/w/{id}","path":"https://w.wallhaven.cc/full/{id}.bmp",
            "dimension_x":{},"dimension_y":2160,"file_size":{},"file_type":"image/bmp",
            "thumbs":{{"large":"https://th.wallhaven.cc/lg/{id}.bmp"}}}}"#,
            3840 + i,
            4_000_000 + i * 50_000
        )
    };
    let items: Vec<String> = (0..24).map(item).collect();
    format!(r#"{{"data":[{}],"meta":{{"current_page":{page},"last_page":5,"seed":null}}}}"#, items.join(","))
}

/// A gradient with a sun, as an uncompressed bitmap.
fn bitmap(seed: u32, (width, height): (u32, u32)) -> Vec<u8> {
    let part = |shift: u32| (seed >> shift & 0xFF) as f32;
    let (top, bottom) = ([part(0), part(8), part(16)], [part(12), part(20), part(4)]);
    let row = (width * 3).next_multiple_of(4);
    let size = row * height;
    let mut out = Vec::with_capacity(54 + size as usize);
    out.extend(b"BM");
    for value in [54 + size, 0, 54, 40, width, height, 1 | 24 << 16, 0, size, 2835, 2835, 0, 0] {
        out.extend(value.to_le_bytes());
    }
    let sun = (width as f32 * (0.2 + part(3) / 425.0), height as f32 * 0.62, height as f32 * 0.16);
    for y in 0..height {
        let t = y as f32 / height as f32;
        for x in 0..width {
            let lit = (x as f32 - sun.0).hypot(y as f32 - sun.1) < sun.2;
            out.extend((0..3).map(|c| if lit { 250 } else { (bottom[c] * (1.0 - t) + top[c] * t) as u8 }));
        }
        out.extend(std::iter::repeat_n(0, (row - width * 3) as usize));
    }
    out
}
