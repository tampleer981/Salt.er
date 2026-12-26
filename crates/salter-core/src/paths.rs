//! Where the app keeps its files.

use std::path::{Path, PathBuf};

/// The file that marks a portable copy; it sits next to the executable in the portable ZIP.
pub const PORTABLE_MARKER: &str = "portable.txt";

/// The folders of this copy of the app.
///
/// An installed copy keeps its data in `%LOCALAPPDATA%\Salt.er` and downloads to `Pictures\Salt.er`. A portable copy
/// writes only inside its own folder: settings, logs, the API key and downloads all go to `data` next to the
/// executable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    /// The folder of the executable, for a portable copy.
    portable_root: Option<PathBuf>,
    data: PathBuf,
    downloads: PathBuf,
}

impl Paths {
    /// Picks the folders for the executable in `exe_dir`.
    pub fn resolve(exe_dir: &Path, local_app_data: &Path, pictures: &Path) -> Self {
        if is_portable(exe_dir) {
            let data = exe_dir.join("data");
            Self { portable_root: Some(exe_dir.to_owned()), downloads: data.join("wallpapers"), data }
        } else {
            Self { portable_root: None, data: local_app_data.join("Salt.er"), downloads: pictures.join("Salt.er") }
        }
    }

    /// Whether this is a portable copy.
    pub fn portable(&self) -> bool {
        self.portable_root.is_some()
    }

    /// The settings file.
    pub fn settings_file(&self) -> PathBuf {
        self.data.join("settings.json")
    }

    /// The folder of the log files.
    pub fn logs(&self) -> PathBuf {
        self.data.join("logs")
    }

    /// The encrypted API key of a portable copy; an installed copy uses Windows Credential Manager.
    pub fn key_file(&self) -> Option<PathBuf> {
        self.portable().then(|| self.data.join("api-key.bin"))
    }

    /// Where wallpapers are downloaded unless the user picks another folder.
    pub fn default_downloads(&self) -> &Path {
        &self.downloads
    }

    /// The form a folder is stored in: relative to a portable copy when inside it, so the copy can be moved.
    pub fn to_stored(&self, folder: &Path) -> PathBuf {
        let relative = self.portable_root.as_deref().and_then(|root| folder.strip_prefix(root).ok());
        relative.filter(|p| !p.as_os_str().is_empty()).unwrap_or(folder).to_owned()
    }

    /// Reverses [`Paths::to_stored`].
    pub fn from_stored(&self, folder: &Path) -> PathBuf {
        match &self.portable_root {
            Some(root) => root.join(folder),
            None => folder.to_owned(),
        }
    }
}

/// Whether the executable in `exe_dir` belongs to a portable copy. `sq.version` marks an installed copy, whose
/// folder is replaced by every update and so must never hold data.
pub fn is_portable(exe_dir: &Path) -> bool {
    exe_dir.join(PORTABLE_MARKER).is_file() && !exe_dir.join("sq.version").exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(dir: &Path) -> Paths {
        Paths::resolve(dir, Path::new("/local"), Path::new("/pictures"))
    }

    #[test]
    fn an_installed_copy_uses_the_profile() {
        let dir = tempfile::tempdir().unwrap();
        let paths = resolve(dir.path());
        assert!(!paths.portable());
        assert_eq!(paths.settings_file(), Path::new("/local/Salt.er/settings.json"));
        assert_eq!(paths.logs(), Path::new("/local/Salt.er/logs"));
        assert_eq!(paths.default_downloads(), Path::new("/pictures/Salt.er"));
        assert_eq!(paths.key_file(), None);
        assert_eq!(paths.to_stored(dir.path()), dir.path());
        assert_eq!(paths.from_stored(dir.path()), dir.path());
    }

    #[test]
    fn a_portable_copy_stays_in_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(PORTABLE_MARKER), "").unwrap();
        let paths = resolve(dir.path());
        assert!(paths.portable());
        let all =
            [paths.settings_file(), paths.logs(), paths.key_file().unwrap(), paths.default_downloads().to_owned()];
        for path in all {
            assert!(path.starts_with(dir.path().join("data")), "{}", path.display());
        }
    }

    #[test]
    fn folders_inside_a_portable_copy_are_stored_relative() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(PORTABLE_MARKER), "").unwrap();
        let paths = resolve(dir.path());
        let stored = paths.to_stored(paths.default_downloads());
        assert_eq!(stored, Path::new("data").join("wallpapers"));
        assert_eq!(paths.from_stored(&stored), paths.default_downloads());
        let outside = std::env::temp_dir().join("elsewhere");
        assert_eq!(paths.from_stored(&paths.to_stored(&outside)), outside);
        assert_eq!(paths.to_stored(dir.path()), dir.path());
    }

    #[test]
    fn an_installed_copy_ignores_the_marker() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(PORTABLE_MARKER), "").unwrap();
        std::fs::write(dir.path().join("sq.version"), "").unwrap();
        assert!(!resolve(dir.path()).portable());
    }
}
