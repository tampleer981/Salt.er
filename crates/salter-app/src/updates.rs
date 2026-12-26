//! Keeps an installed copy up to date from the GitHub releases, without any user action: it looks for a newer
//! stable release after startup and every six hours, downloads it, and applies it at the next start or when the app
//! exits from the tray menu. Failures are logged and never shown. A portable copy never checks.

use crate::http::fetch;
use salter_core::http::{HttpError, Request, Transport};
use salter_core::model::{SecretStore, SignInRegistration};
use salter_core::startup::BACKGROUND;
use salter_core::time::Cancel;
use serde::Deserialize;
use std::fs::File;
use std::io::BufWriter;
use std::path::Path;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use velopack::bundle::Manifest;
use velopack::sources::{NoneSource, UpdateSource};
use velopack::{Error, UpdateCheck, UpdateManager, VelopackApp, VelopackAsset, VelopackAssetFeed};

const RELEASES: &str = "https://api.github.com/repos/tampleer981/salt.er/releases?per_page=10";
const INTERVAL: Duration = Duration::from_secs(6 * 60 * 60);
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// Runs what the installer asked for (install, update and uninstall steps), and ends the process if it did.
pub fn run_installer_hooks() {
    VelopackApp::build()
        // Not here: a second launch would apply it and so end the running copy. See `apply_pending`.
        .set_auto_apply_on_startup(false)
        // Uninstalling deletes the app's folder; a sign-in entry would point to nothing and a key outlive the app.
        .on_before_uninstall_fast_callback(|_| {
            if crate::services::RunKey.is_enabled() {
                let _ = crate::services::RunKey.set_enabled(false);
            }
            let _ = crate::services::CredentialStore.set(None);
        })
        .run();
}

/// Applies an update that an earlier session downloaded: starts the updater, which waits for this process to exit
/// and then starts the new version in the same mode. Returns whether to exit. Call it only while no other copy runs.
pub fn apply_pending(background: bool) -> bool {
    let Ok(manager) = UpdateManager::new(NoneSource {}, None, None) else { return false };
    let Some(pending) = manager.get_update_pending_restart() else { return false };
    let args: &[&str] = if background { &[BACKGROUND] } else { &[] };
    match manager.wait_exit_then_apply_updates(&pending, true, true, args) {
        Ok(()) => {
            log::info!("Applying update {} and restarting.", pending.Version);
            true
        }
        Err(error) => {
            log::warn!("Applying an update failed: {error}");
            false
        }
    }
}

/// The periodic update check of a running copy.
pub struct Updates {
    manager: Option<UpdateManager>,
    ready: Arc<Mutex<Option<Box<VelopackAsset>>>>,
    cancel: Cancel,
}

impl Updates {
    /// Starts checking in the background, if this copy was installed.
    pub fn start(transport: Arc<dyn Transport>, portable: bool) -> Self {
        let cancel = Cancel::new();
        let ready = Arc::new(Mutex::new(None));
        let source = Releases { transport, cancel: cancel.clone() };
        let manager = if portable { None } else { UpdateManager::new(source, None, None).ok() };
        match manager.clone() {
            None => log::info!("Update checks are off: this copy was not installed by Setup."),
            Some(manager) => {
                let (ready, cancel) = (ready.clone(), cancel.clone());
                let _ = std::thread::Builder::new().name("updates".into()).spawn(move || {
                    // Once an update is downloaded it waits for the next start or exit.
                    while !check(&manager, &ready) && cancel.wait(INTERVAL) {}
                });
            }
        }
        Self { manager, ready, cancel }
    }

    /// Applies a downloaded update after the app has exited.
    pub fn apply_on_exit(&self) {
        self.cancel.cancel();
        let ready = self.ready.lock().ok().and_then(|mut ready| ready.take());
        if let (Some(manager), Some(asset)) = (&self.manager, ready) {
            // Started now rather than after the download: the updater waits only a minute for the app to exit.
            match manager.wait_exit_then_apply_updates(&*asset, true, false, [""; 0]) {
                Ok(()) => log::info!("Applying update {} after exit.", asset.Version),
                Err(error) => log::warn!("Applying an update failed: {error}"),
            }
        }
    }
}

/// Looks for an update and downloads it. Returns whether one is ready.
fn check(manager: &UpdateManager, ready: &Mutex<Option<Box<VelopackAsset>>>) -> bool {
    let result = manager.check_for_updates().and_then(|check| match check {
        UpdateCheck::UpdateAvailable(update) => {
            manager.download_updates(&update, None)?;
            Ok(Some(update.TargetFullRelease))
        }
        _ => Ok(None),
    });
    match result {
        Ok(Some(asset)) => {
            log::info!("Downloaded update {}; it is applied at the next start or when Salt.er exits.", asset.Version);
            if let Ok(mut ready) = ready.lock() {
                *ready = Some(Box::new(asset));
            }
            true
        }
        Ok(None) => {
            log::info!("Salt.er is up to date.");
            false
        }
        Err(error) => {
            log::warn!("Checking for updates failed: {error}");
            false
        }
    }
}

/// The GitHub releases, read through the app's own HTTP client so they follow the system's proxy settings.
struct Releases {
    transport: Arc<dyn Transport>,
    cancel: Cancel,
}

#[derive(Deserialize)]
struct Release {
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

fn network(error: HttpError) -> Error {
    match error {
        HttpError::Sink(error) => Error::Io(error),
        other => Error::Other(format!("{other:?}")),
    }
}

impl Releases {
    /// The download URL of a file, from the newest stable release that has it.
    fn find(&self, name: &str) -> Result<String, Error> {
        let accept = vec![("Accept", "application/vnd.github+json".to_owned())];
        let json = fetch(&*self.transport, RELEASES, accept, &self.cancel).map_err(network)?;
        let releases: Vec<Release> = serde_json::from_slice(&json)?;
        let stable = releases.into_iter().filter(|r| !r.draft && !r.prerelease);
        let asset = stable.flat_map(|r| r.assets).find(|a| a.name.eq_ignore_ascii_case(name));
        asset.map(|a| a.browser_download_url).ok_or_else(|| Error::Other(format!("no release has {name}")))
    }
}

impl UpdateSource for Releases {
    fn get_release_feed(&self, channel: &str, _: &Manifest, _: &str) -> Result<VelopackAssetFeed, Error> {
        let url = self.find(&format!("releases.{channel}.json"))?;
        let json = fetch(&*self.transport, &url, vec![], &self.cancel).map_err(network)?;
        Ok(serde_json::from_slice(json.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&json))?)
    }

    fn download_release_entry(&self, asset: &VelopackAsset, file: &Path, _: Option<Sender<i16>>) -> Result<(), Error> {
        let request = Request { url: self.find(&asset.FileName)?, headers: vec![], timeout: DOWNLOAD_TIMEOUT };
        let mut sink = BufWriter::new(File::create(file)?);
        let response = self.transport.get(&request, &mut sink, &self.cancel).map_err(network)?;
        std::io::Write::flush(&mut sink)?;
        // Velopack checks the size and checksum of the file against the feed.
        if response.is_success() { Ok(()) } else { Err(Error::Other(format!("HTTP {}", response.status))) }
    }
}
