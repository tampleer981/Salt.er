//! The icon in the notification area.

use crate::system::module;
use salter_core::strings as s;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::Controls::{LIM_SMALL, LoadIconMetric};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_SETVERSION, NOTIFYICON_VERSION_4,
    NOTIFYICONDATAW, NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos, GetSystemMetrics, HICON, MF_SEPARATOR,
    MF_STRING, PostMessageW, SM_MENUDROPALIGNMENT, SetForegroundWindow, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_NONOTIFY,
    TPM_RETURNCMD, TPM_RIGHTALIGN, TPM_RIGHTBUTTON, TrackPopupMenuEx, WM_NULL,
};
use windows::core::{HSTRING, PCWSTR};

const ID: u32 = 1;
/// The icon's resource id; see build.rs.
const ICON: PCWSTR = PCWSTR(std::ptr::without_provenance(2));

/// A choice in the tray menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    /// Show the flyout.
    Open,
    /// Show the settings.
    Settings,
    /// End the app.
    Exit,
}

/// The tray icon. It is removed when dropped.
pub struct Tray {
    window: HWND,
    message: u32,
    icon: HICON,
}

impl Tray {
    /// Adds the icon; `window` receives its events as `message`.
    pub fn new(window: HWND, message: u32) -> Self {
        let icon = unsafe { LoadIconMetric(Some(module().into()), ICON, LIM_SMALL) }.unwrap_or_default();
        let tray = Self { window, message, icon };
        tray.show();
        tray
    }

    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.window,
            uID: ID,
            ..Default::default()
        }
    }

    /// Adds the icon, also after the taskbar was restarted.
    pub fn show(&self) {
        let mut data = self.data();
        data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        data.uCallbackMessage = self.message;
        data.hIcon = self.icon;
        for (to, from) in data.szTip.iter_mut().zip(s::APP_NAME.encode_utf16()) {
            *to = from;
        }
        data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        unsafe {
            if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
                // Already there, or the taskbar is not ready; it announces itself when it is.
                log::info!("The tray icon was not added now.");
            }
            let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
        }
    }

    /// Where the icon is on the screen, if the shell can tell.
    pub fn bounds(&self) -> Option<RECT> {
        let identifier = NOTIFYICONIDENTIFIER {
            cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
            hWnd: self.window,
            uID: ID,
            ..Default::default()
        };
        unsafe { Shell_NotifyIconGetRect(&identifier) }.ok()
    }

    /// Shows the menu at the pointer and waits for a choice.
    pub fn menu(&self) -> Option<Choice> {
        let choices = [Choice::Open, Choice::Settings, Choice::Exit];
        unsafe {
            let menu = CreatePopupMenu().ok()?;
            let labels = [Some(s::TRAY_OPEN), Some(s::TRAY_SETTINGS), None, Some(s::TRAY_EXIT)];
            let mut id = 0;
            for label in labels {
                let _ = match label {
                    None => AppendMenuW(menu, MF_SEPARATOR, 0, None),
                    Some(label) => {
                        id += 1;
                        AppendMenuW(menu, MF_STRING, id, &HSTRING::from(label))
                    }
                };
            }
            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            // Without the foreground the menu would stay open when the user clicks elsewhere.
            let _ = SetForegroundWindow(self.window);
            let side = if GetSystemMetrics(SM_MENUDROPALIGNMENT) != 0 { TPM_RIGHTALIGN } else { TPM_LEFTALIGN };
            let flags = side | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY;
            let chosen = TrackPopupMenuEx(menu, flags.0, at.x, at.y, self.window, None);
            let _ = PostMessageW(Some(self.window), WM_NULL, Default::default(), Default::default());
            let _ = DestroyMenu(menu);
            choices.get((chosen.0 as usize).checked_sub(1)?).copied()
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data());
            let _ = DestroyIcon(self.icon);
        }
    }
}
