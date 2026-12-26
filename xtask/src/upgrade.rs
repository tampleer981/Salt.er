//! Checks that a release installs, updates itself to a newer package, and uninstalls without leaving anything behind.

use crate::Result;
use crate::ui::{pause, starts_at_sign_in};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const EXE: &str = "Salter.App.exe";

/// Installs `setup`, updates the installed copy to `package` if there is one, and uninstalls it.
pub fn run(setup: &str, package: Option<&str>) -> Result {
    let root = PathBuf::from(std::env::var("LOCALAPPDATA")?).join("Salt.er");
    if root.join("current").exists() {
        return Err("Salt.er is installed already; this test would remove it".into());
    }
    println!("Installing {setup}");
    let status = Command::new(setup).arg("--silent").status()?;
    if !status.success() {
        return Err(format!("the installer failed: {status}").into());
    }
    let exe = root.join("current").join(EXE);
    wait("the app to be installed", || exe.exists())?;
    stop();
    fs::write(
        root.join("settings.json"),
        r#"{ "theme": "Light", "launchAtStartup": true, "excludedTags": ["people"] }"#,
    )?;

    if let Some(package) = package {
        println!("Updating with {package}");
        let package = Path::new(package);
        let packages = root.join("packages");
        fs::create_dir_all(&packages)?;
        // As if the app had downloaded it during its last run.
        fs::copy(package, packages.join(package.file_name().ok_or("no package name")?))?;
        let before = fs::metadata(&exe)?.len();
        Command::new(&exe).arg("--background").spawn()?;
        wait("the update to be applied", || fs::metadata(&exe).is_ok_and(|m| m.len() != before))?;
    } else {
        Command::new(&exe).arg("--background").spawn()?;
    }
    wait("the new version to start in the background", || {
        log(&root).contains("Salt.er started (background: true, portable: false)")
    })?;
    // Its first request goes to GitHub.
    wait("the update check", || ["up to date", "Downloaded update"].iter().any(|text| log(&root).contains(text)))?;
    let settings = fs::read_to_string(root.join("settings.json"))?;
    if !settings.contains("people") {
        return Err(format!("the settings were lost: {settings}").into());
    }
    println!("---- log\n{}----", log(&root));

    println!("Uninstalling");
    let status = Command::new(root.join("Update.exe")).args(["--silent", "uninstall"]).status()?;
    if !status.success() {
        return Err(format!("the uninstaller failed: {status}").into());
    }
    wait("the app to be removed", || !exe.exists())?;
    if starts_at_sign_in() {
        return Err("the sign-in entry was left behind".into());
    }
    println!("Installed, started and removed.");
    Ok(())
}

fn wait(what: &str, condition: impl Fn() -> bool) -> Result {
    for _ in 0..600 {
        if condition() {
            return Ok(());
        }
        pause(100);
    }
    let root = PathBuf::from(std::env::var("LOCALAPPDATA")?).join("Salt.er");
    println!("---- log\n{}----", log(&root));
    Err(format!("timed out waiting for {what}").into())
}

fn stop() {
    let _ = Command::new("taskkill").args(["/F", "/IM", EXE]).output();
    pause(500);
}

fn log(root: &Path) -> String {
    let Ok(entries) = fs::read_dir(root.join("logs")) else { return String::new() };
    let mut text = String::new();
    for entry in entries.flatten() {
        text.push_str(&String::from_utf8_lossy(&fs::read(entry.path()).unwrap_or_default()));
    }
    text
}
