//! The wallhaven API: queries, responses and the client.

mod client;
mod json;
mod limits;
mod models;
mod query;

pub use client::{API_BASE, ApiKeySource, Client};
pub use limits::RateLimiter;
pub use models::{SearchPage, Wallpaper, WallpaperDetails};
pub use query::{Categories, Purity, Ratio, SearchQuery, Sorting};

use std::fmt;

/// Why a wallhaven operation failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// The request could not reach wallhaven.
    Network,
    /// wallhaven rate-limited the request.
    RateLimited,
    /// The API key was rejected.
    Unauthorized,
    /// The resource does not exist.
    NotFound,
    /// wallhaven reported a server error.
    Server,
    /// The response could not be used.
    InvalidResponse,
    /// The caller cancelled the request; never shown to the user.
    Cancelled,
}

/// A failed wallhaven operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    /// The failure category.
    pub kind: ErrorKind,
    /// What happened, for the log.
    pub message: String,
}

impl Error {
    /// Creates an error.
    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self { kind, message: message.into() }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({:?})", self.message, self.kind)
    }
}

impl std::error::Error for Error {}
