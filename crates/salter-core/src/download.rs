//! Downloading full-resolution images.

use crate::http::{HttpError, Request, Transport};
use crate::random::unique_token;
use crate::time::Cancel;
use crate::wallhaven::{Error, ErrorKind, Wallpaper};
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The longest a single download may take.
pub const DEADLINE: Duration = Duration::from_secs(120);

/// Why a wallpaper could not be downloaded.
#[derive(Debug)]
pub enum DownloadError {
    /// wallhaven or the connection failed.
    Wallhaven(Error),
    /// The file could not be written.
    Io(io::Error),
}

impl std::fmt::Display for DownloadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Wallhaven(e) => e.fmt(f),
            Self::Io(e) => write!(f, "The image could not be saved: {e}"),
        }
    }
}

impl From<io::Error> for DownloadError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

/// Downloads a wallpaper to `wallhaven-<id>.<ext>` in `folder` and returns the path. A file that exists already is
/// used as it is. The image is written to a uniquely named `.part` file and moved into place once complete.
pub fn download(
    transport: &dyn Transport,
    wallpaper: &Wallpaper,
    folder: &Path,
    cancel: &Cancel,
) -> Result<PathBuf, DownloadError> {
    fs::create_dir_all(folder)?;
    // The id holds ASCII letters and digits only; the parser rejects anything else.
    let name = format!("wallhaven-{}.{}", wallpaper.id, wallpaper.extension());
    let target = folder.join(&name);
    if target.is_file() {
        return Ok(target);
    }
    let temp = folder.join(format!("{name}.{}.part", unique_token()));
    let result = fetch(transport, &wallpaper.image_url, &temp, cancel).and_then(|()| {
        // Another download of the same wallpaper may have finished first; its complete file wins.
        if target.is_file() { Ok(()) } else { fs::rename(&temp, &target).map_err(DownloadError::Io) }
    });
    let _ = fs::remove_file(&temp);
    result.map(|()| target)
}

fn fetch(transport: &dyn Transport, url: &str, file: &Path, cancel: &Cancel) -> Result<(), DownloadError> {
    let fail = |kind, message: String| DownloadError::Wallhaven(Error::new(kind, message));
    let mut writer = BufWriter::with_capacity(64 * 1024, File::create_new(file)?);
    let request = Request { url: url.to_owned(), headers: vec![], timeout: DEADLINE };
    let response = transport.get(&request, &mut writer, cancel).map_err(|e| match e {
        HttpError::Cancelled => fail(ErrorKind::Cancelled, "The download was cancelled.".into()),
        HttpError::Timeout => fail(ErrorKind::Network, "The image download timed out.".into()),
        HttpError::Network(m) => fail(ErrorKind::Network, format!("The image could not be downloaded: {m}")),
        HttpError::Sink(e) => DownloadError::Io(e),
    })?;
    match response.status {
        200..300 => writer.flush().map_err(DownloadError::Io),
        404 => Err(fail(ErrorKind::NotFound, "The image was not found on wallhaven.".into())),
        status => Err(fail(ErrorKind::Server, format!("wallhaven returned HTTP {status} for the image."))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::Response;

    /// Writes `body`, optionally runs a hook, then returns `result`.
    struct Server<F: Fn(&Request) + Send + Sync>(&'static [u8], F, fn() -> Result<u16, HttpError>);

    impl<F: Fn(&Request) + Send + Sync> Transport for Server<F> {
        fn get(&self, request: &Request, sink: &mut dyn Write, _: &Cancel) -> Result<Response, HttpError> {
            sink.write_all(self.0).unwrap();
            self.1(request);
            (self.2)().map(|status| Response { status, retry_after: None })
        }
    }

    fn wallpaper() -> Wallpaper {
        Wallpaper {
            id: "abc123".into(),
            page_url: "https://wallhaven.cc/w/abc123".into(),
            image_url: "https://w.wallhaven.cc/full/ab/wallhaven-abc123.png".into(),
            thumbnail_url: "https://th.wallhaven.cc/lg/ab/abc123.jpg".into(),
            width: 1,
            height: 1,
            file_size: 1,
            file_type: "image/png".into(),
        }
    }

    fn names(folder: &Path) -> Vec<String> {
        fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect()
    }

    #[test]
    fn downloads_into_a_new_folder() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("a").join("b");
        let check = |r: &Request| {
            assert_eq!(r.url, wallpaper().image_url);
            assert!(r.headers.is_empty() && r.timeout == DEADLINE);
        };
        let path = download(&Server(b"image", check, || Ok(200)), &wallpaper(), &folder, &Cancel::new()).unwrap();
        assert_eq!(path, folder.join("wallhaven-abc123.png"));
        assert_eq!(fs::read(&path).unwrap(), b"image");
        assert_eq!(names(&folder), ["wallhaven-abc123.png"]);
    }

    #[test]
    fn an_existing_file_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("wallhaven-abc123.png"), "old").unwrap();
        let server = Server(b"new", |_| panic!("no request expected"), || Ok(200));
        let path = download(&server, &wallpaper(), dir.path(), &Cancel::new()).unwrap();
        assert_eq!(fs::read(path).unwrap(), b"old");
    }

    #[test]
    fn a_file_finished_meanwhile_wins() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("wallhaven-abc123.png");
        let other = target.clone();
        let server = Server(b"mine", move |_| fs::write(&other, "theirs").unwrap(), || Ok(200));
        download(&server, &wallpaper(), dir.path(), &Cancel::new()).unwrap();
        assert_eq!(fs::read(target).unwrap(), b"theirs");
        assert_eq!(names(dir.path()).len(), 1);
    }

    #[test]
    fn failures_leave_no_partial_file() {
        let cases: [(fn() -> Result<u16, HttpError>, ErrorKind); 5] = [
            (|| Ok(404), ErrorKind::NotFound),
            (|| Ok(503), ErrorKind::Server),
            (|| Err(HttpError::Network("reset".into())), ErrorKind::Network),
            (|| Err(HttpError::Timeout), ErrorKind::Network),
            (|| Err(HttpError::Cancelled), ErrorKind::Cancelled),
        ];
        for (answer, kind) in cases {
            let dir = tempfile::tempdir().unwrap();
            let result = download(&Server(b"half", |_| (), answer), &wallpaper(), dir.path(), &Cancel::new());
            assert!(matches!(result, Err(DownloadError::Wallhaven(e)) if e.kind == kind));
            assert!(names(dir.path()).is_empty());
        }
    }

    #[test]
    fn an_unusable_folder_is_an_io_error() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("file");
        fs::write(&file, "").unwrap();
        let result = download(&Server(b"", |_| (), || Ok(200)), &wallpaper(), &file, &Cancel::new());
        assert!(matches!(result, Err(DownloadError::Io(_))));
    }
}
