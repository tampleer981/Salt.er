use super::Task;
use crate::layout::Monitor;
use crate::strings;
use crate::time::Cancel;
use crate::wallhaven::{Error, Wallpaper, WallpaperDetails};
use std::path::Path;

/// The detail screen of one wallpaper, and applying wallpapers from here or straight from the feed. Only one is
/// applied at a time.
#[derive(Default)]
pub struct Detail {
    wallpaper: Option<Wallpaper>,
    details: WallpaperDetails,
    monitors: Vec<Monitor>,
    target: Option<usize>,
    cancel: Option<Cancel>,
    /// Changes with every open and close, so late results can tell whether their wallpaper is still shown.
    generation: u64,
    applying: Option<Applying>,
}

struct Applying {
    display: Option<String>,
    /// The generation to close after success; `None` when applied from the feed.
    close: Option<u64>,
}

impl Detail {
    /// The wallpaper shown, or the last one.
    pub fn wallpaper(&self) -> Option<&Wallpaper> {
        self.wallpaper.as_ref()
    }

    /// The tags; empty until the details arrive, or when they could not be fetched.
    pub fn tags(&self) -> &[String] {
        &self.details.tags
    }

    /// The credit line, for example `by name · via wallhaven.cc`.
    pub fn attribution(&self) -> String {
        strings::attribution(self.details.uploader.as_deref())
    }

    /// The monitors to choose from; empty unless there is more than one.
    pub fn monitors(&self) -> &[Monitor] {
        &self.monitors
    }

    /// The chosen monitor, or `None` for all displays.
    pub fn target(&self) -> Option<usize> {
        self.target
    }

    /// Whether a wallpaper is being downloaded or applied.
    pub fn is_applying(&self) -> bool {
        self.applying.is_some()
    }

    /// Identifies the opened wallpaper.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub(super) fn open(&mut self, wallpaper: Wallpaper, monitors: Vec<Monitor>) -> Task {
        self.close();
        let cancel = Cancel::new();
        let id = wallpaper.id.clone();
        self.wallpaper = Some(wallpaper);
        self.details = WallpaperDetails::default();
        self.monitors = if monitors.len() > 1 { monitors } else { Vec::new() };
        self.target = None;
        self.cancel = Some(cancel.clone());
        Task::Details { generation: self.generation, id, cancel }
    }

    /// Takes the fetched details. Without them the wallpaper can still be applied.
    pub(super) fn finish(&mut self, generation: u64, result: Result<WallpaperDetails, Error>) {
        if let (true, Ok(details)) = (generation == self.generation, result) {
            self.details = details;
        }
    }

    pub(super) fn close(&mut self) {
        self.generation += 1;
        if let Some(cancel) = self.cancel.take() {
            cancel.cancel();
        }
    }

    pub(super) fn select_target(&mut self, target: Option<usize>) {
        if target.is_none_or(|i| i < self.monitors.len()) {
            self.target = target;
        }
    }

    /// Applies the shown wallpaper to the chosen display.
    pub(super) fn apply(&mut self, folder: &Path) -> Option<Task> {
        let monitor = self.target.and_then(|i| self.monitors.get(i)).cloned();
        self.start(self.wallpaper.clone()?, monitor, Some(self.generation), folder)
    }

    /// Applies a wallpaper to all displays without showing its details.
    pub(super) fn quick_apply(&mut self, wallpaper: Wallpaper, folder: &Path) -> Option<Task> {
        self.start(wallpaper, None, None, folder)
    }

    fn start(
        &mut self,
        wallpaper: Wallpaper,
        monitor: Option<Monitor>,
        close: Option<u64>,
        folder: &Path,
    ) -> Option<Task> {
        if self.applying.is_some() {
            return None;
        }
        self.applying = Some(Applying { display: monitor.as_ref().map(|m| m.name.clone()), close });
        Some(Task::Apply { wallpaper, folder: folder.to_owned(), monitor })
    }

    /// Takes the result of applying. Returns the display it was set on (`None` for all) and whether the screen
    /// should close: not when it was closed or another wallpaper was opened meanwhile.
    pub(super) fn applied(&mut self) -> (Option<String>, bool) {
        let applying = self.applying.take();
        let close = applying.as_ref().is_some_and(|a| a.close == Some(self.generation));
        (applying.and_then(|a| a.display), close)
    }
}
