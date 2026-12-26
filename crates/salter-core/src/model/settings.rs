use crate::settings::{SettingsStore, Theme};
use crate::wallhaven::Purity;
use std::io;
use std::path::PathBuf;

/// Keeps the wallhaven API key out of the settings file.
pub trait SecretStore: Send + Sync {
    /// Returns the stored key.
    fn get(&self) -> Option<String>;
    /// Stores a key, or removes it.
    fn set(&self, key: Option<&str>) -> io::Result<()>;
}

/// Starts the app when the user signs in.
pub trait SignInRegistration {
    /// Whether this copy of the app is registered.
    fn is_enabled(&self) -> bool;
    /// Registers or unregisters it.
    fn set_enabled(&self, enabled: bool) -> io::Result<()>;
}

/// The settings screen. Every change is saved at once; when saving fails the old value stays and the method returns
/// `Err`. Sketchy and NSFW content need an API key: without one only SFW wallpapers are requested.
pub struct Preferences {
    store: SettingsStore,
    secrets: Box<dyn SecretStore>,
    sign_in: Box<dyn SignInRegistration>,
    launch_at_startup: bool,
    key: Option<String>,
}

/// A setting could not be saved.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct SaveFailed;

impl From<io::Error> for SaveFailed {
    fn from(_: io::Error) -> Self {
        Self
    }
}

fn clean(key: Option<String>) -> Option<String> {
    key.map(|k| k.trim().to_owned()).filter(|k| !k.is_empty())
}

impl Preferences {
    pub(super) fn new(
        mut store: SettingsStore,
        secrets: Box<dyn SecretStore>,
        sign_in: Box<dyn SignInRegistration>,
    ) -> Self {
        let key = clean(secrets.get());
        if key.is_none() && store.get().purity != Purity::SFW {
            // Best effort: the feed requests SFW only without a key either way.
            let _ = store.update(|s| s.purity = Purity::SFW);
        }
        Self { launch_at_startup: sign_in.is_enabled(), store, secrets, sign_in, key }
    }

    /// The stored API key.
    pub fn key(&self) -> Option<&str> {
        self.key.as_deref()
    }

    /// The purity levels to request: SFW only without a key, whatever is stored.
    pub fn purity(&self) -> Purity {
        if self.key.is_some() { self.store.get().purity } else { Purity::SFW }
    }

    /// The download folder.
    pub fn download_folder(&self) -> &PathBuf {
        &self.store.get().download_folder
    }

    /// The preferred theme.
    pub fn theme(&self) -> Theme {
        self.store.get().theme
    }

    /// The excluded tags as stored.
    pub fn excluded_tags(&self) -> &[String] {
        &self.store.get().excluded_tags
    }

    /// Whether the app starts at sign-in.
    pub fn launch_at_startup(&self) -> bool {
        self.launch_at_startup
    }

    /// Stores the trimmed key, or removes it when blank, which also limits browsing to SFW. `Ok` holds whether
    /// only the purity reset could not be saved: the key is gone then, so the feed must reload all the same.
    pub(super) fn set_key(&mut self, key: &str) -> Result<Result<(), SaveFailed>, SaveFailed> {
        let key = clean(Some(key.to_owned()));
        self.secrets.set(key.as_deref())?;
        self.key = key;
        Ok(match self.key {
            Some(_) => Ok(()),
            None => self.store.update(|s| s.purity = Purity::SFW).map_err(SaveFailed::from),
        })
    }

    /// Changes the purity levels. Returns whether anything changed.
    pub(super) fn set_purity(&mut self, purity: Purity) -> Result<bool, SaveFailed> {
        if self.key.is_none() || purity == self.purity() {
            return Ok(false);
        }
        self.store.update(|s| s.purity = purity)?;
        Ok(true)
    }

    pub(super) fn set_download_folder(&mut self, folder: PathBuf) -> Result<(), SaveFailed> {
        Ok(self.store.update(|s| s.download_folder = folder)?)
    }

    pub(super) fn set_theme(&mut self, theme: Theme) -> Result<(), SaveFailed> {
        if theme == self.theme() {
            return Ok(());
        }
        Ok(self.store.update(|s| s.theme = theme)?)
    }

    pub(super) fn set_excluded_tags(&mut self, tags: &[String]) -> Result<(), SaveFailed> {
        Ok(self.store.update(|s| s.excluded_tags = tags.to_vec())?)
    }

    pub(super) fn set_launch_at_startup(&mut self, enabled: bool) -> Result<(), SaveFailed> {
        self.sign_in.set_enabled(enabled)?;
        if self.store.update(|s| s.launch_at_startup = enabled).is_err() {
            // Keep the registration and the stored setting in agreement.
            let _ = self.sign_in.set_enabled(self.launch_at_startup);
            return Err(SaveFailed);
        }
        self.launch_at_startup = enabled;
        Ok(())
    }
}
