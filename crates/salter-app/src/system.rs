//! What the Windows settings say about colours, transparency and animations.

use salter_core::settings::Theme as Preference;
use salter_ui::{Accent, Appearance, Color, Mode, SystemColors, Theme};
use std::ffi::c_void;
use std::time::Duration;
use windows::UI::ViewManagement::{UIColorType, UISettings};
use windows::Win32::Foundation::{COLORREF, HMODULE};
use windows::Win32::Graphics::Gdi::{
    COLOR_GRAYTEXT, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_HOTLIGHT, COLOR_WINDOW, COLOR_WINDOWTEXT, GetSysColor,
    SYS_COLOR_INDEX,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::SystemInformation::OSVERSIONINFOW;
use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCaretBlinkTime, GetSystemMetrics, SM_REMOTESESSION, SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST,
    SPI_GETWHEELSCROLLLINES, SYSTEM_PARAMETERS_INFO_ACTION, SystemParametersInfoW,
};
use windows::core::{BOOL, PCSTR, PCWSTR, s, w};

/// The first build of Windows 11, which rounds and outlines windows by itself.
pub const WINDOWS_11: u32 = 22000;

/// The build number of Windows.
pub fn build() -> u32 {
    type RtlGetVersion = unsafe extern "system" fn(*mut OSVERSIONINFOW) -> i32;
    let mut info = OSVERSIONINFOW { dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32, ..Default::default() };
    if let Some(function) = function(w!("ntdll.dll"), s!("RtlGetVersion")) {
        let get: RtlGetVersion = unsafe { std::mem::transmute(function) };
        unsafe { get(&mut info) };
    }
    info.dwBuildNumber
}

/// Finds a function that not every version of Windows has.
pub fn function(library: PCWSTR, name: PCSTR) -> Option<unsafe extern "system" fn() -> isize> {
    unsafe { GetProcAddress(LoadLibraryW(library).ok()?, name) }
}

/// Lets the tray menu follow the dark theme. Windows has no documented way to ask for it, so this is best effort.
pub fn allow_dark_menus() {
    type SetPreferredAppMode = unsafe extern "system" fn(i32) -> i32;
    if build() >= 18362
        && let Some(function) = function(w!("uxtheme.dll"), PCSTR(std::ptr::without_provenance(135)))
    {
        let set: SetPreferredAppMode = unsafe { std::mem::transmute(function) };
        unsafe { set(1) }; // Allow dark
    }
}

fn parameter<T: Copy>(action: SYSTEM_PARAMETERS_INFO_ACTION, size: u32, mut value: T) -> T {
    let pointer: *mut c_void = (&raw mut value).cast();
    let _ = unsafe { SystemParametersInfoW(action, size, Some(pointer), Default::default()) };
    value
}

fn personalize(value: PCWSTR, default: u32) -> u32 {
    let (mut data, mut size) = (default, 4);
    let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let target = Some((&raw mut data).cast());
    let result =
        unsafe { RegGetValueW(HKEY_CURRENT_USER, key, value, RRF_RT_REG_DWORD, None, target, Some(&mut size)) };
    if result.is_ok() { data } else { default }
}

fn system_color(index: SYS_COLOR_INDEX) -> Color {
    let value = unsafe { GetSysColor(index) };
    let part = |shift: u32| (value >> shift & 0xFF) as f32 / 255.0;
    Color { r: part(0), g: part(8), b: part(16), a: 1.0 }
}

fn high_contrast() -> Option<SystemColors> {
    let size = size_of::<HIGHCONTRASTW>() as u32;
    let state = parameter(SPI_GETHIGHCONTRAST, size, HIGHCONTRASTW { cbSize: size, ..Default::default() });
    state.dwFlags.contains(HCF_HIGHCONTRASTON).then(|| SystemColors {
        window: system_color(COLOR_WINDOW),
        text: system_color(COLOR_WINDOWTEXT),
        highlight: system_color(COLOR_HIGHLIGHT),
        highlight_text: system_color(COLOR_HIGHLIGHTTEXT),
        disabled: system_color(COLOR_GRAYTEXT),
        link: system_color(COLOR_HOTLIGHT),
    })
}

fn accent() -> windows::core::Result<Accent> {
    let settings = UISettings::new()?;
    let color = |kind| {
        settings.GetColorValue(kind).map(|c| Color {
            r: f32::from(c.R) / 255.0,
            g: f32::from(c.G) / 255.0,
            b: f32::from(c.B) / 255.0,
            a: 1.0,
        })
    };
    Ok(Accent {
        light2: color(UIColorType::AccentLight2)?,
        light3: color(UIColorType::AccentLight3)?,
        dark1: color(UIColorType::AccentDark1)?,
        dark2: color(UIColorType::AccentDark2)?,
    })
}

/// How much larger than usual the user wants texts, from 1 to 2.25.
pub fn text_scale() -> f32 {
    UISettings::new().and_then(|settings| settings.TextScaleFactor()).map_or(1.0, |f| (f as f32).clamp(1.0, 2.25))
}

/// Whether transparency is welcome: turned on in the settings, and no battery saver or remote session.
fn transparency() -> bool {
    // Lets the screenshot run check the acrylic on machines without a graphics card.
    if std::env::var_os("SALTER_FORCE_ACRYLIC").is_some() {
        return true;
    }
    let mut power = SYSTEM_POWER_STATUS::default();
    let saver = unsafe { GetSystemPowerStatus(&mut power) }.is_ok() && power.SystemStatusFlag == 1;
    let remote = unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0;
    personalize(w!("EnableTransparency"), 1) != 0 && !saver && !remote
}

/// Whether acrylic is computed even without a graphics card; see [`transparency`].
pub fn force_acrylic() -> bool {
    std::env::var_os("SALTER_FORCE_ACRYLIC").is_some()
}

/// Reads the settings. `acrylic` tells whether the window could show it.
pub fn appearance(preference: Preference, acrylic: bool) -> Appearance {
    let contrast = high_contrast();
    let dark = match preference {
        Preference::System => personalize(w!("AppsUseLightTheme"), 1) == 0,
        Preference::Light => false,
        Preference::Dark => true,
    };
    let mode = match contrast {
        Some(colors) => Mode::HighContrast(colors),
        None if dark => Mode::Dark,
        None => Mode::Light,
    };
    let lines = parameter(SPI_GETWHEELSCROLLLINES, 0, 3u32);
    let blink = unsafe { GetCaretBlinkTime() };
    Appearance {
        theme: Theme::new(mode, accent().unwrap_or_default()),
        acrylic: acrylic && contrast.is_none() && transparency(),
        outline: build() < WINDOWS_11,
        animations: parameter(SPI_GETCLIENTAREAANIMATION, 0, BOOL(1)).as_bool(),
        // "One screen at a time" is stored as the largest number.
        wheel: if lines > 100 { 400.0 } else { lines.max(1) as f32 * 36.0 },
        caret_blink: (blink > 0 && blink != u32::MAX).then(|| Duration::from_millis(blink.into())),
    }
}

/// Converts an opaque colour for the window manager.
pub fn color_ref(c: Color) -> COLORREF {
    let part = |v: f32| (v * 255.0).round() as u32;
    COLORREF(part(c.r) | part(c.g) << 8 | part(c.b) << 16)
}

/// This executable's module, which holds its icons.
pub fn module() -> HMODULE {
    unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(None) }.unwrap_or_default()
}
