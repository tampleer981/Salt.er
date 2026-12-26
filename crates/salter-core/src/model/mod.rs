//! The state behind every screen, without any drawing or threads. Methods change the state and queue [`Task`]s; the
//! host runs those on worker threads and reports back through [`Shell::finish`].

mod detail;
mod feed;
mod settings;
mod shell;
mod toast;

pub use detail::Detail;
pub use feed::{Feed, FeedState, MAX_SHUFFLE_PAGES};
pub use settings::{Preferences, SecretStore, SignInRegistration};
pub use shell::{Page, Platform, Shell};
pub use toast::{Toast, ToastKind};

use crate::layout::Monitor;
use crate::time::Cancel;
use crate::wallhaven::{Error, SearchPage, SearchQuery, Wallpaper, WallpaperDetails};
use std::path::PathBuf;

/// Work the host runs away from the UI thread.
pub enum Task {
    /// Fetch one page of results.
    Search {
        /// Identifies the query; a newer one makes the result stale.
        generation: u64,
        /// The query.
        query: SearchQuery,
        /// Fires when the result is no longer wanted.
        cancel: Cancel,
    },
    /// Fetch a wallpaper's tags and uploader.
    Details {
        /// Identifies the opened wallpaper.
        generation: u64,
        /// The wallpaper id.
        id: String,
        /// Fires when the result is no longer wanted.
        cancel: Cancel,
    },
    /// Download a wallpaper and set it. Never cancelled: half-applying would be worse than applying late.
    Apply {
        /// The wallpaper.
        wallpaper: Wallpaper,
        /// The download folder.
        folder: PathBuf,
        /// The monitor to set it on, or `None` for all.
        monitor: Option<Monitor>,
    },
}

/// The result of a [`Task`].
pub enum Outcome {
    /// The result of [`Task::Search`].
    Search {
        /// The task's generation.
        generation: u64,
        /// The page, or why it failed.
        result: Result<SearchPage, Error>,
    },
    /// The result of [`Task::Details`].
    Details {
        /// The task's generation.
        generation: u64,
        /// The details, or why they are missing.
        result: Result<WallpaperDetails, Error>,
    },
    /// The result of [`Task::Apply`]; the host logs the reason of a failure.
    Applied {
        /// Whether the wallpaper was set.
        success: bool,
    },
}
