//! The desktop the test runs on: its settings, input and screenshots.

use crate::Result;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_DWORD, RegSetKeyValueW};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, w};

/// A rectangle on the screen, in physical pixels.
#[derive(Debug, Clone, Copy)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
}

pub fn pause(millis: u64) {
    alive();
    std::thread::sleep(Duration::from_millis(millis));
    alive();
}

/// When the test last did something, and what it is doing.
static PROGRESS: Mutex<Option<(Instant, String)>> = Mutex::new(None);

/// Longer than any single call of the test may take, downloads included.
const STUCK: Duration = Duration::from_secs(120);

fn alive() {
    if let Ok(mut progress) = PROGRESS.lock()
        && let Some((at, _)) = progress.as_mut()
    {
        *at = Instant::now();
    }
}

/// Notes what the test does next, for the report of [`start_watchdog`].
pub fn step(what: &str) {
    if let Ok(mut progress) = PROGRESS.lock() {
        *progress = Some((Instant::now(), what.to_owned()));
    }
}

/// Ends the test with a report when a call never returns, instead of waiting for the machine's time limit, which
/// leaves no log.
pub fn start_watchdog() {
    step("starting");
    std::thread::spawn(|| {
        loop {
            std::thread::sleep(Duration::from_secs(5));
            let stuck = PROGRESS.lock().ok().and_then(|p| p.clone()).filter(|(at, _)| at.elapsed() > STUCK);
            if let Some((_, what)) = stuck {
                println!("error: stuck for {} s while {what}", STUCK.as_secs());
                report_input(unsafe { FindWindowW(w!("Salt.er.Flyout"), None) }.ok());
                std::process::exit(3);
            }
        }
    });
}

pub fn screen() -> (i32, i32) {
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

fn wallpaper_file() -> PathBuf {
    std::env::temp_dir().join("salter-desktop.jpg")
}

/// Makes the desktop look like a typical one: Full HD, a wallpaper, transparency and animations.
pub fn prepare() -> Result {
    step("preparing the desktop");
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mode = DEVMODEW {
            dmSize: size_of::<DEVMODEW>() as u16,
            dmFields: DM_PELSWIDTH | DM_PELSHEIGHT,
            dmPelsWidth: 1920,
            dmPelsHeight: 1080,
            ..Default::default()
        };
        let changed = ChangeDisplaySettingsW(Some(&mode), CDS_TYPE(0));
        println!("Display: {:?} (0 means changed to 1920x1080), now {:?}", changed.0, screen());

        let personalize = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        for (name, value) in [(w!("EnableTransparency"), 1u32), (w!("SystemUsesLightTheme"), 0)] {
            let data = Some((&raw const value).cast());
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, personalize, name, REG_DWORD.0, data, 4);
        }
        let theme = w!("ImmersiveColorSet");
        let (wparam, lparam) = (WPARAM(0), LPARAM(theme.as_ptr() as isize));
        // The taskbar only follows the second announcement on a machine that has just started.
        for _ in 0..2 {
            SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, wparam, lparam, SMTO_ABORTIFHUNG, 1000, None);
            pause(1000);
        }

        for action in [SPI_SETCLIENTAREAANIMATION, SPI_SETUIEFFECTS] {
            SystemParametersInfoW(action, 0, Some(std::ptr::dangling_mut()), SPIF_UPDATEINIFILE | SPIF_SENDCHANGE)?;
        }
        let mut on = BOOL(0);
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), Default::default())?;
        if !on.as_bool() {
            return Err("animation effects could not be turned on".into());
        }
    }
    // A fresh Windows 11 asks for its privacy settings on top of everything.
    for name in ["WWAHost.exe", "UserOOBEBroker.exe", "CloudExperienceHostBroker.exe"] {
        let _ = Command::new("taskkill").args(["/F", "/IM", name]).output();
    }
    let minimize = "(New-Object -ComObject Shell.Application).MinimizeAll()";
    let _ = Command::new("powershell").args(["-NoProfile", "-Command", minimize]).status();
    close_dialogs();
    if let Err(error) = fetch_wallpaper() {
        println!("Keeping the current wallpaper: {error}");
    }
    pause(1500);
    Ok(())
}

/// Closes message boxes of the system that would cover the desktop.
fn close_dialogs() {
    for _ in 0..10 {
        let Ok(dialog) = (unsafe { FindWindowW(w!("#32770"), None) }) else { return };
        let _ = unsafe { PostMessageW(Some(dialog), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        pause(300);
    }
}

fn fetch_wallpaper() -> Result {
    let search = "https://wallhaven.cc/api/v1/search?q=landscape&categories=100&purity=100&sorting=toplist&topRange=1M&atleast=1920x1080&ratios=16x9";
    let answer = Command::new("curl.exe").args(["-fsSL", "--max-time", "30", search]).output()?;
    let json: serde_json::Value = serde_json::from_slice(&answer.stdout)?;
    let url = json["data"][0]["path"].as_str().ok_or("the search found nothing")?;
    let status =
        Command::new("curl.exe").args(["-fsSL", "--max-time", "90", "-o"]).arg(wallpaper_file()).arg(url).status()?;
    if status.success() { Ok(()) } else { Err(status.to_string().into()) }
}

/// Puts the wallpaper of the test back after the app has changed it.
pub fn restore_wallpaper() {
    step("restoring the wallpaper");
    close_dialogs();
    let file = wallpaper_file();
    if file.exists() {
        let mut path: Vec<u16> = HSTRING::from(file.as_path()).iter().copied().chain([0]).collect();
        let flags = SPIF_UPDATEINIFILE | SPIF_SENDCHANGE;
        let _ = unsafe { SystemParametersInfoW(SPI_SETDESKWALLPAPER, 0, Some(path.as_mut_ptr().cast()), flags) };
        pause(1500);
    }
}

/// Describes a window by its title, class and process.
fn describe(window: HWND) -> String {
    let (mut title, mut class, mut process) = ([0u16; 128], [0u16; 128], 0);
    unsafe {
        let title_length = GetWindowTextW(window, &mut title) as usize;
        let class_length = GetClassNameW(window, &mut class) as usize;
        GetWindowThreadProcessId(window, Some(&mut process));
        let text = |units: &[u16]| String::from_utf16_lossy(units);
        format!("'{}' ({}, process {process})", text(&title[..title_length]), text(&class[..class_length]))
    }
}

/// The windows that came to the front since the last [`start_watching`], and whether each one is a stranger.
static FRONT: Mutex<Vec<(String, bool)>> = Mutex::new(Vec::new());

unsafe extern "system" fn front_changed(_: HWINEVENTHOOK, _: u32, window: HWND, _: i32, _: i32, _: u32, _: u32) {
    let about = describe(window);
    // The app itself, and the desktop, which takes over when the flyout hides.
    let expected =
        ["(Salt.er.Flyout", "(#32768", "(Progman", "(WorkerW", "(Shell_TrayWnd", "(TopLevelWindowForOverflow"];
    let own = own_process(window) || expected.iter().any(|class| about.contains(class));
    if let Ok(mut front) = FRONT.lock() {
        front.push((about, !own));
    }
}

/// Whether a window belongs to the app under test, such as its folder picker.
fn own_process(window: HWND) -> bool {
    let (mut own, mut other) = (0, 0);
    unsafe {
        if let Ok(flyout) = FindWindowW(w!("Salt.er.Flyout"), None) {
            GetWindowThreadProcessId(flyout, Some(&mut own));
        }
        GetWindowThreadProcessId(window, Some(&mut other));
    }
    own != 0 && own == other
}

/// Starts to note every window that comes to the front.
pub fn watch_front() {
    std::thread::spawn(|| unsafe {
        let (event, flags) = (EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT);
        SetWinEventHook(event, event, None, Some(front_changed), 0, 0, flags);
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).as_bool() {
            DispatchMessageW(&message);
        }
    });
}

/// Forgets the windows noted so far.
pub fn start_watching() {
    FRONT.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// The first window of another program that came to the front. The flyout closes then, as it should.
pub fn intruder() -> Option<String> {
    FRONT.lock().ok()?.iter().find(|(_, stranger)| *stranger).map(|(about, _)| about.clone())
}

/// Tells a stuck app from a desktop that does not accept input: where the pointer is, what is under it, which
/// window has the focus, and whether `window` still answers.
pub fn report_input(window: Option<HWND>) {
    let mut at = Default::default();
    unsafe {
        let pointer = GetCursorPos(&mut at);
        println!("pointer: {pointer:?} at ({}, {}) over {}", at.x, at.y, describe(WindowFromPoint(at)));
        println!("foreground: {}", describe(GetForegroundWindow()));
        println!("windows that came to the front: {:#?}", FRONT.lock().map(|f| f.clone()).unwrap_or_default());
        // On the secure desktop, for example while the screen is locked, this is refused.
        println!("moving the pointer: {:?}", SetCursorPos(at.x, at.y));
        if let Some(window) = window {
            let answer = SendMessageTimeoutW(window, WM_NULL, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 3000, None);
            println!("the app {}", if answer.0 == 0 { "DOES NOT ANSWER" } else { "answers" });
        }
    }
}

fn send(inputs: &[INPUT]) {
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        println!("  Windows refused the input: {}", std::io::Error::last_os_error());
    }
}

fn mouse(flags: MOUSE_EVENT_FLAGS, data: i32) {
    let mi = MOUSEINPUT { dwFlags: flags, mouseData: data as u32, ..Default::default() };
    send(&[INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }]);
}

/// Moves the pointer in a few steps, as a hand would.
pub fn move_to(x: i32, y: i32) {
    let mut from = Default::default();
    unsafe {
        let _ = GetCursorPos(&mut from);
        for i in 1..=6 {
            let _ = SetCursorPos(from.x + (x - from.x) * i / 6, from.y + (y - from.y) * i / 6);
            // A move of zero makes sure the window under the pointer hears about it.
            mouse(MOUSEEVENTF_MOVE, 0);
            pause(12);
        }
    }
}

pub fn click(x: i32, y: i32) {
    move_to(x, y);
    mouse(MOUSEEVENTF_LEFTDOWN, 0);
    pause(40);
    mouse(MOUSEEVENTF_LEFTUP, 0);
}

pub fn right_click(x: i32, y: i32) {
    move_to(x, y);
    mouse(MOUSEEVENTF_RIGHTDOWN, 0);
    pause(40);
    mouse(MOUSEEVENTF_RIGHTUP, 0);
}

/// Turns the wheel; negative notches scroll down.
pub fn wheel(notches: i32) {
    for _ in 0..notches.abs() {
        mouse(MOUSEEVENTF_WHEEL, 120 * notches.signum());
        pause(15);
    }
}

fn key(code: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) {
    let ki = KEYBDINPUT { wVk: code, wScan: scan, dwFlags: flags, ..Default::default() };
    send(&[INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }]);
}

/// Presses keys together and releases them.
pub fn press(keys: &[VIRTUAL_KEY]) {
    for code in keys {
        key(*code, 0, KEYBD_EVENT_FLAGS(0));
        pause(15);
    }
    for code in keys.iter().rev() {
        key(*code, 0, KEYEVENTF_KEYUP);
    }
    pause(60);
}

pub fn type_text(text: &str) {
    for unit in text.encode_utf16() {
        key(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE);
        key(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP);
        pause(15);
    }
    pause(100);
}

/// Reads part of the screen as RGB.
pub fn pixels(area: Rect) -> Result<Vec<u8>> {
    let mut data = vec![0u8; (area.w * area.h * 4) as usize];
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, area.w, area.h);
        let old = SelectObject(memory, bitmap.into());
        let copied = BitBlt(memory, 0, 0, area.w, area.h, Some(screen), area.x, area.y, SRCCOPY | CAPTUREBLT);
        SelectObject(memory, old);
        let mut info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: area.w,
                biHeight: -area.h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let pointer = Some(data.as_mut_ptr().cast());
        let lines = GetDIBits(memory, bitmap, 0, area.h as u32, pointer, &mut info, DIB_RGB_COLORS);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        copied?;
        if lines == 0 {
            return Err("the screen could not be read".into());
        }
    }
    Ok(data.as_chunks::<4>().0.iter().flat_map(|p| [p[2], p[1], p[0]]).collect())
}

/// Saves part of the screen as a PNG file.
pub fn capture(area: Rect, file: &Path) -> Result {
    let (width, height) = screen();
    let (x, y) = (area.x.max(0), area.y.max(0));
    let area = Rect::new(x, y, (area.x + area.w).min(width) - x, (area.y + area.h).min(height) - y);
    let data = pixels(area)?;
    let mut encoder = png::Encoder::new(std::fs::File::create(file)?, area.w as u32, area.h as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    encoder.write_header()?.write_image_data(&data)?;
    Ok(())
}
