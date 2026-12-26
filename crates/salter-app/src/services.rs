//! Small system services: the API key, starting at sign-in, wallpapers, the folder picker, clipboard and browser.

use crate::text::wide;
use salter_core::layout::{Monitor, PixelRect, describe_monitors};
use salter_core::model::{Platform, SecretStore, SignInRegistration};
use salter_core::startup;
use std::io;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{
    ERROR_NOT_FOUND, ERROR_SUCCESS, GlobalFree, HANDLE, HGLOBAL, HLOCAL, HWND, LocalFree,
};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint};
use windows::Win32::Security::Credentials::{
    CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW,
};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree,
    CoUninitialize,
};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::Win32::UI::Shell::{
    DWPOS_FILL, DesktopWallpaper, FOLDERID_Pictures, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog,
    IDesktopWallpaper, IFileOpenDialog, IShellItem, KNOWN_FOLDER_FLAG, SHCreateItemFromParsingName,
    SHGetKnownFolderPath, SIGDN_FILESYSPATH, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{GUID, HSTRING, PCWSTR, PWSTR, w};

const KEY_TARGET: PCWSTR = w!("Salt.er/wallhaven-api-key");

/// Keeps the API key in Windows Credential Manager, for an installed copy.
pub struct CredentialStore;

impl SecretStore for CredentialStore {
    fn get(&self) -> Option<String> {
        let mut found: *mut CREDENTIALW = std::ptr::null_mut();
        if let Err(error) = unsafe { CredReadW(KEY_TARGET, CRED_TYPE_GENERIC, None, &mut found) } {
            if error.code() != ERROR_NOT_FOUND.to_hresult() {
                log::warn!("Reading the API key failed: {error}");
            }
            return None;
        }
        unsafe {
            let credential = &*found;
            let bytes = match credential.CredentialBlob.is_null() {
                true => &[],
                false => std::slice::from_raw_parts(credential.CredentialBlob, credential.CredentialBlobSize as usize),
            };
            let units: Vec<u16> = bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
            CredFree(found.cast());
            String::from_utf16(&units).ok()
        }
    }

    fn set(&self, key: Option<&str>) -> io::Result<()> {
        let result = match key {
            None => match unsafe { CredDeleteW(KEY_TARGET, CRED_TYPE_GENERIC, None) } {
                Err(error) if error.code() == ERROR_NOT_FOUND.to_hresult() => Ok(()),
                result => result,
            },
            Some(key) => {
                let mut blob: Vec<u8> = key.encode_utf16().flat_map(u16::to_le_bytes).collect();
                let mut user = wide("Salt.er");
                let credential = CREDENTIALW {
                    Type: CRED_TYPE_GENERIC,
                    TargetName: PWSTR(KEY_TARGET.0.cast_mut()),
                    CredentialBlobSize: blob.len() as u32,
                    CredentialBlob: blob.as_mut_ptr(),
                    Persist: CRED_PERSIST_LOCAL_MACHINE,
                    UserName: PWSTR(user.as_mut_ptr()),
                    ..Default::default()
                };
                unsafe { CredWriteW(&credential, 0) }
            }
        };
        result.map_err(|error| {
            log::warn!("Storing the API key failed: {error}");
            error.into()
        })
    }
}

/// Keeps the API key in an encrypted file inside a portable copy. Windows encrypts it for the current user, so a
/// copy taken to another account or computer asks for the key again instead of giving it away.
pub struct KeyFile(pub PathBuf);

impl SecretStore for KeyFile {
    fn get(&self) -> Option<String> {
        let sealed = std::fs::read(&self.0).ok()?;
        match protect(&sealed, false) {
            Ok(key) => String::from_utf8(key).ok(),
            Err(error) => {
                log::warn!("The stored API key belongs to another Windows account: {error}");
                None
            }
        }
    }

    fn set(&self, key: Option<&str>) -> io::Result<()> {
        let Some(key) = key else {
            return match std::fs::remove_file(&self.0) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            };
        };
        if let Some(folder) = self.0.parent() {
            std::fs::create_dir_all(folder)?;
        }
        std::fs::write(&self.0, protect(key.as_bytes(), true)?)
    }
}

/// Encrypts or decrypts data for the current Windows user.
fn protect(data: &[u8], encrypt: bool) -> io::Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: data.len() as u32, pbData: data.as_ptr().cast_mut() };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        if encrypt {
            CryptProtectData(&input, w!("Salt.er"), None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output)?;
        } else {
            CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output)?;
        }
        let result = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(output.pbData.cast())));
        Ok(result)
    }
}

const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const RUN_VALUE: PCWSTR = w!("Salt.er");

/// Starts the app at sign-in through the user's Run key.
pub struct RunKey;

impl SignInRegistration for RunKey {
    fn is_enabled(&self) -> bool {
        let command = read_registry(RUN_KEY, RUN_VALUE);
        // An entry of another copy of the app does not count.
        let registered = command.as_deref().and_then(startup::executable_path);
        registered.is_some_and(|path| path.eq_ignore_ascii_case(&executable().to_string_lossy()))
    }

    fn set_enabled(&self, enabled: bool) -> io::Result<()> {
        let result = if enabled {
            let command = startup::sign_in_command(&executable().to_string_lossy())
                .ok_or_else(|| io::Error::other("the executable path is unknown"))?;
            let command = wide(&command);
            let size = size_of_val(&command[..]) as u32;
            unsafe {
                RegSetKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE, REG_SZ.0, Some(command.as_ptr().cast()), size)
            }
        } else if read_registry(RUN_KEY, RUN_VALUE).is_none() {
            ERROR_SUCCESS
        } else {
            unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE) }
        };
        result.ok().map_err(|error| {
            log::warn!("Changing the sign-in entry failed: {error}");
            error.into()
        })
    }
}

fn read_registry(key: PCWSTR, value: PCWSTR) -> Option<String> {
    let mut buffer = vec![0u16; 1024];
    let mut size = size_of_val(&buffer[..]) as u32;
    let data = Some(buffer.as_mut_ptr().cast());
    let result = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, value, RRF_RT_REG_SZ, None, data, Some(&mut size)) };
    result.is_ok().then(|| {
        let text = &buffer[..size as usize / 2];
        String::from_utf16_lossy(text.split(|c| *c == 0).next().unwrap_or_default())
    })
}

/// The path of this executable.
pub fn executable() -> PathBuf {
    std::env::current_exe().unwrap_or_default()
}

/// The path of a known folder such as Pictures.
pub fn known_folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0.cast()));
        text.map(PathBuf::from)
    }
}

/// Runs `action` with the desktop wallpaper object on a thread of its own: it needs a single-threaded apartment.
fn with_desktop<T: Send + 'static>(
    action: impl FnOnce(&IDesktopWallpaper) -> windows::core::Result<T> + Send + 'static,
) -> windows::core::Result<T> {
    let thread =
        std::thread::Builder::new().name("desktop wallpaper".into()).stack_size(256 * 1024).spawn(move || unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let result = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL).and_then(|desktop| action(&desktop));
            CoUninitialize();
            result
        });
    let failed = || windows::core::Error::from(windows::Win32::Foundation::E_FAIL);
    thread.map_err(|_| failed())?.join().map_err(|_| failed())?
}

/// Sets a wallpaper on one monitor, or on all of them.
pub fn set_wallpaper(file: &Path, monitor: Option<&str>) -> windows::core::Result<()> {
    let file = HSTRING::from(file);
    let monitor = monitor.map(HSTRING::from);
    with_desktop(move |desktop| unsafe {
        desktop.SetPosition(DWPOS_FILL)?;
        match &monitor {
            Some(id) => desktop.SetWallpaper(id, &file),
            None => desktop.SetWallpaper(PCWSTR::null(), &file),
        }
    })
}

/// The displays, as the shell reports them.
pub struct Displays;

impl Platform for Displays {
    fn monitors(&self) -> Vec<Monitor> {
        let monitors = with_desktop(|desktop| unsafe {
            let mut found = Vec::new();
            for i in 0..desktop.GetMonitorDevicePathCount()?.min(64) {
                // Inactive monitors fail or have no area; the core skips the latter.
                let Ok(path) = desktop.GetMonitorDevicePathAt(i) else { continue };
                let id = path.to_string();
                let rect = desktop.GetMonitorRECT(path);
                CoTaskMemFree(Some(path.0.cast()));
                if let (Ok(id), Ok(r)) = (id, rect) {
                    found.push((id, PixelRect::new(r.left, r.top, r.right - r.left, r.bottom - r.top)));
                }
            }
            Ok(found)
        });
        match monitors {
            Ok(monitors) => describe_monitors(monitors),
            Err(error) => {
                log::warn!("Listing the monitors failed: {error}");
                Vec::new()
            }
        }
    }

    fn primary_resolution(&self) -> Option<(i32, i32)> {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let r = unsafe {
            let monitor = MonitorFromPoint(Default::default(), MONITOR_DEFAULTTOPRIMARY);
            GetMonitorInfoW(monitor, &mut info).as_bool().then_some(info.rcMonitor)?
        };
        Some((r.right - r.left, r.bottom - r.top))
    }
}

/// Shows the folder picker over `owner` and waits for it. Call it on a thread of its own.
pub fn pick_folder(owner: HWND, start: &Path) -> Option<PathBuf> {
    let pick = || -> windows::core::Result<Option<PathBuf>> {
        unsafe {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            dialog.SetOptions(dialog.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
            let start =
                [Some(start.to_owned()), known_folder(&FOLDERID_Pictures)].into_iter().flatten().find(|p| p.is_dir());
            if let Some(folder) = start
                && let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(&*folder), None)
            {
                let _ = dialog.SetFolder(&item);
            }
            if dialog.Show(Some(owner)).is_err() {
                return Ok(None); // Cancelled.
            }
            let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let folder = path.to_string().ok().map(PathBuf::from);
            CoTaskMemFree(Some(path.0.cast()));
            Ok(folder)
        }
    };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let result = pick().unwrap_or_else(|error| {
            log::warn!("The folder picker could not be shown: {error}");
            None
        });
        CoUninitialize();
        result
    }
}

/// Opens a page in the default browser.
pub fn open_url(url: &str) {
    if url.starts_with("https://") {
        unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL) };
    }
}

/// Puts a text on the clipboard.
pub fn copy_text(owner: HWND, text: &str) {
    let text = wide(text);
    unsafe {
        if OpenClipboard(Some(owner)).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(memory) = GlobalAlloc(GMEM_MOVEABLE, size_of_val(&text[..])) {
            let target: *mut u16 = GlobalLock(memory).cast();
            if !target.is_null() {
                target.copy_from_nonoverlapping(text.as_ptr(), text.len());
                let _ = GlobalUnlock(memory);
            }
            // The clipboard owns the memory once this succeeds.
            if target.is_null() || SetClipboardData(CF_UNICODETEXT.0.into(), Some(HANDLE(memory.0))).is_err() {
                let _ = GlobalFree(Some(memory));
            }
        }
        let _ = CloseClipboard();
    }
}

/// Reads text from the clipboard.
pub fn paste_text(owner: HWND) -> Option<String> {
    unsafe {
        OpenClipboard(Some(owner)).ok()?;
        let text = GetClipboardData(CF_UNICODETEXT.0.into()).ok().and_then(|data| {
            let memory = HGLOBAL(data.0);
            let source: *const u16 = GlobalLock(memory).cast();
            if source.is_null() {
                return None;
            }
            // Never past the end, even if the terminator is missing.
            let units = std::slice::from_raw_parts(source, (GlobalSize(memory) / 2).min(4096));
            let text = String::from_utf16_lossy(units.split(|c| *c == 0).next().unwrap_or_default());
            let _ = GlobalUnlock(memory);
            Some(text)
        });
        let _ = CloseClipboard();
        text
    }
}
