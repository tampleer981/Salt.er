//! Salt.er: wallpapers from wallhaven.cc in the Windows notification area.
#![windows_subsystem = "windows"]
// The stand-in replaces the real connection.
#![cfg_attr(feature = "mock", allow(dead_code))]
#![cfg_attr(not(windows), allow(unused))]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod backdrop;
#[cfg(windows)]
mod http;
#[cfg(windows)]
mod images;
#[cfg(windows)]
mod instance;
#[cfg(windows)]
mod logger;
#[cfg(all(windows, feature = "mock"))]
mod mock;
#[cfg(windows)]
mod render;
#[cfg(windows)]
mod services;
#[cfg(windows)]
mod system;
#[cfg(windows)]
mod text;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod updates;
#[cfg(windows)]
mod window;

#[cfg(not(windows))]
fn main() {
    eprintln!("Salt.er runs on Windows only.");
    std::process::exit(1);
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    use salter_core::paths::{self, Paths};
    use salter_core::startup::is_background;
    use std::process::ExitCode;
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows::Win32::UI::Shell::{FOLDERID_LocalAppData, FOLDERID_Pictures};

    let folder = services::executable().parent().map(std::path::Path::to_owned).unwrap_or_default();
    let portable = paths::is_portable(&folder);
    if !portable {
        // First of all: this ends the process when the installer started it.
        updates::run_installer_hooks();
    }
    let background = is_background(std::env::args().skip(1));
    let Some(_instance) = instance::acquire(background) else { return ExitCode::SUCCESS };

    let known = |id| services::known_folder(id).unwrap_or_else(|| folder.clone());
    let paths = Paths::resolve(&folder, &known(&FOLDERID_LocalAppData), &known(&FOLDERID_Pictures));
    logger::start(paths.logs());
    // This is the only running copy now, so an update downloaded earlier can replace it.
    if !portable && updates::apply_pending(background) {
        return ExitCode::SUCCESS;
    }

    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    system::allow_dark_menus();
    let app = transport().and_then(|transport| app::App::new(paths, transport).map_err(|e| e.to_string()));
    let mut app = match app {
        Ok(app) => app,
        Err(error) => {
            // Ends the process, so a broken start never leaves an invisible copy that blocks the next one.
            log::error!(target: "salter_app::fatal", "Salt.er failed to start: {error}");
            return ExitCode::FAILURE;
        }
    };
    log::info!("Salt.er started (background: {background}, portable: {portable}).");
    if !background {
        app.show();
    }
    app.run();
    app.exit();
    ExitCode::SUCCESS
}

/// The connection to the web, or its stand-in.
#[cfg(windows)]
fn transport() -> Result<std::sync::Arc<dyn salter_core::http::Transport>, String> {
    #[cfg(feature = "mock")]
    return Ok(std::sync::Arc::new(mock::Mock));
    #[cfg(not(feature = "mock"))]
    http::WinHttp::new().map(|t| std::sync::Arc::new(t) as _).map_err(|e| format!("{e:?}"))
}
