//! HTTP over WinHTTP: the system's TLS, certificates and proxy settings, and nothing cached on disk.

use salter_core::http::{HttpError, Request, Response, Transport, user_agent};
use salter_core::time::Cancel;
use std::ffi::c_void;
use std::io::Write;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::GetLastError;
use windows::Win32::Networking::WinHttp::*;
use windows::core::{HSTRING, PCWSTR, w};

/// A WinHTTP handle that closes itself.
struct Handle(*mut c_void);

// WinHTTP handles may be used from any thread.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

impl Handle {
    fn check(handle: *mut c_void) -> Result<Self, HttpError> {
        if handle.is_null() { Err(last_error()) } else { Ok(Self(handle)) }
    }
}

fn last_error() -> HttpError {
    failure(unsafe { GetLastError() }.0)
}

fn failure(code: u32) -> HttpError {
    if code == ERROR_WINHTTP_TIMEOUT { HttpError::Timeout } else { HttpError::Network(format!("WinHTTP error {code}")) }
}

/// The app's connection to the web.
pub struct WinHttp {
    session: Handle,
}

impl WinHttp {
    /// Opens a session that follows the user's proxy settings, including automatic ones.
    pub fn new() -> Result<Self, HttpError> {
        let agent = HSTRING::from(user_agent());
        let session = Handle::check(unsafe {
            WinHttpOpen(&agent, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0)
        })?;
        for (option, value) in [
            (WINHTTP_OPTION_DECOMPRESSION, WINHTTP_DECOMPRESSION_FLAG_GZIP | WINHTTP_DECOMPRESSION_FLAG_DEFLATE),
            (WINHTTP_OPTION_ENABLE_HTTP_PROTOCOL, WINHTTP_PROTOCOL_FLAG_HTTP2),
        ] {
            // Both only make requests faster; older systems may lack them.
            let _ = unsafe { WinHttpSetOption(Some(session.0), option, Some(&value.to_ne_bytes())) };
        }
        Ok(Self { session })
    }

    fn open(&self, request: &Request) -> Result<(Handle, Handle), HttpError> {
        let rest = request.url.strip_prefix("https://").ok_or_else(|| HttpError::Network("not an https URL".into()))?;
        let split = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (host, path) = rest.split_at(split);
        let path = path.split('#').next().unwrap_or_default();
        let (host, path) = (HSTRING::from(host), HSTRING::from(if path.is_empty() { "/" } else { path }));
        unsafe {
            let connection = Handle::check(WinHttpConnect(self.session.0, &host, INTERNET_DEFAULT_HTTPS_PORT, 0))?;
            let handle = Handle::check(WinHttpOpenRequest(
                connection.0,
                w!("GET"),
                &path,
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                WINHTTP_FLAG_SECURE | WINHTTP_FLAG_ESCAPE_DISABLE,
            ))?;
            Ok((connection, handle))
        }
    }
}

/// Limits every further wait on a request to the time left. Fails once there is none.
fn limit(handle: &Handle, deadline: Instant) -> Result<(), HttpError> {
    let left = deadline.saturating_duration_since(Instant::now());
    let millis = i32::try_from(left.as_millis()).unwrap_or(i32::MAX);
    if millis == 0 {
        return Err(HttpError::Timeout);
    }
    unsafe { WinHttpSetTimeouts(handle.0, millis, millis, millis, millis) }.map_err(|_| last_error())
}

fn header(handle: &Handle, name: u32) -> Option<String> {
    let mut buffer = [0u16; 128];
    let mut size = size_of_val(&buffer) as u32;
    let result = unsafe {
        WinHttpQueryHeaders(
            handle.0,
            name,
            PCWSTR::null(),
            Some(buffer.as_mut_ptr().cast()),
            &mut size,
            std::ptr::null_mut(),
        )
    };
    result.is_ok().then(|| String::from_utf16_lossy(&buffer[..size as usize / 2]))
}

impl Transport for WinHttp {
    fn get(&self, request: &Request, sink: &mut dyn Write, cancel: &Cancel) -> Result<Response, HttpError> {
        let deadline = Instant::now() + request.timeout;
        let stop = || if cancel.is_cancelled() { Err(HttpError::Cancelled) } else { Ok(()) };
        stop()?;
        let (_connection, handle) = self.open(request)?;
        limit(&handle, deadline)?;
        let headers: String = request.headers.iter().map(|(name, value)| format!("{name}: {value}\r\n")).collect();
        let headers: Vec<u16> = headers.encode_utf16().collect();
        unsafe {
            let headers = (!headers.is_empty()).then_some(&headers[..]);
            WinHttpSendRequest(handle.0, headers, None, 0, 0, 0).map_err(|_| last_error())?;
            stop()?;
            limit(&handle, deadline)?;
            WinHttpReceiveResponse(handle.0, std::ptr::null_mut()).map_err(|_| last_error())?;
        }
        let status = header(&handle, WINHTTP_QUERY_STATUS_CODE).and_then(|s| s.parse().ok()).unwrap_or(0);
        let response = Response { status, retry_after: header(&handle, WINHTTP_QUERY_RETRY_AFTER) };
        if !response.is_success() {
            return Ok(response);
        }
        let mut buffer = vec![0u8; 32 * 1024];
        loop {
            stop()?;
            limit(&handle, deadline)?;
            let mut read = 0;
            unsafe { WinHttpReadData(handle.0, buffer.as_mut_ptr().cast(), buffer.len() as u32, &mut read) }
                .map_err(|_| last_error())?;
            if read == 0 {
                return Ok(response);
            }
            sink.write_all(&buffer[..read as usize]).map_err(HttpError::Sink)?;
        }
    }
}

/// How long small requests such as thumbnails may take.
pub const SMALL_TIMEOUT: Duration = Duration::from_secs(30);

/// Fetches a small file into memory.
pub fn fetch(
    transport: &dyn Transport,
    url: &str,
    headers: Vec<(&'static str, String)>,
    cancel: &Cancel,
) -> Result<Vec<u8>, HttpError> {
    let request = Request { url: url.to_owned(), headers, timeout: SMALL_TIMEOUT };
    let mut body = Vec::new();
    let response = transport.get(&request, &mut body, cancel)?;
    if response.is_success() { Ok(body) } else { Err(HttpError::Network(format!("HTTP {}", response.status))) }
}
