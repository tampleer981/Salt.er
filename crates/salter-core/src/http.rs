//! The HTTP transport the core needs, implemented by the host application.

use crate::time::Cancel;
use std::io;
use std::time::Duration;

/// A GET request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    /// The absolute https URL.
    pub url: String,
    /// Extra headers.
    pub headers: Vec<(&'static str, String)>,
    /// The longest the request may take, including reading the body.
    pub timeout: Duration,
}

/// A response whose body has been handed to the sink.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Response {
    /// The HTTP status code.
    pub status: u16,
    /// The `Retry-After` header, if any.
    pub retry_after: Option<String>,
}

impl Response {
    /// Whether the status is 2xx.
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// Why a request produced no usable response.
#[derive(Debug)]
pub enum HttpError {
    /// The server could not be reached or the connection broke.
    Network(String),
    /// The request took longer than its timeout.
    Timeout,
    /// The caller cancelled the request.
    Cancelled,
    /// Writing the body to the sink failed.
    Sink(io::Error),
}

/// Sends HTTP requests.
pub trait Transport: Send + Sync {
    /// Sends a request, streaming the body of a 2xx response into `sink`. Bodies of other responses are dropped.
    fn get(&self, request: &Request, sink: &mut dyn io::Write, cancel: &Cancel) -> Result<Response, HttpError>;
}

/// The `User-Agent` sent with every request.
pub fn user_agent() -> String {
    format!("Salt.er/{}", version())
}

/// The version of this build: the one passed at build time, or the package's own.
pub fn version() -> &'static str {
    option_env!("SALTER_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
}
