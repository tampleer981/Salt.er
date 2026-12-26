//! Development tasks: `cargo xtask pack` builds the release files, `cargo xtask screenshots` tests the running app
//! and captures the screenshots of the documentation.

mod pack;
#[cfg(windows)]
mod probe;
#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod upgrade;

use std::process::ExitCode;

const USAGE: &str = "\
Usage:
  cargo xtask pack --version <x.y.z> --arch <x64|arm64>
      Builds the installer, the update packages and the portable ZIP into artifacts/releases/<arch>.
  cargo xtask screenshots --app <Salter.App.exe> [--out <folder>]
      Uses every control of the app with real input, fails if it crashes, and saves screenshots.
      It changes the wallpaper, resolution and animation settings of the desktop it runs on.
  cargo xtask upgrade --setup <Setup.exe> [--package <full.nupkg>]
      Installs a release, updates it to the package, and uninstalls it again. For disposable machines only.";

/// The result of a task; errors are messages for the console.
type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let option = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let result = match args.first().map(String::as_str) {
        Some("pack") => match (option("--version"), option("--arch")) {
            (Some(version), Some(arch)) => pack::run(&version, &arch),
            _ => Err(USAGE.into()),
        },
        #[cfg(windows)]
        Some("screenshots") => match option("--app") {
            Some(app) => ui::run(&app, &option("--out").unwrap_or_else(|| "docs/assets/screenshots".into())),
            None => Err(USAGE.into()),
        },
        #[cfg(windows)]
        Some("probe") => probe::run("probe"),
        #[cfg(windows)]
        Some("upgrade") => match option("--setup") {
            Some(setup) => upgrade::run(&setup, option("--package").as_deref()),
            None => Err(USAGE.into()),
        },
        #[cfg(not(windows))]
        Some("screenshots" | "upgrade") => Err("The app runs on Windows only.".into()),
        _ => Err(USAGE.into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}
