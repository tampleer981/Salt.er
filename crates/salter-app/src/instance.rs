//! Makes sure only one copy runs. A second launch opens the flyout of the first one and ends.

use crate::window::{CLASS, WM_OPEN};
use std::time::Duration;
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, LPARAM, WPARAM};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, FindWindowW, GetWindowThreadProcessId, PostMessageW,
};
use windows::core::w;

/// Held while this is the running copy.
pub struct Instance(HANDLE);

impl Drop for Instance {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Becomes the running copy. Returns `None` if there is one already; unless this launch is a `background` one, that
/// copy has been asked to open its flyout.
pub fn acquire(background: bool) -> Option<Instance> {
    unsafe {
        let mutex = CreateMutexW(None, false, w!(r"Local\Salt.er")).ok()?;
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return Some(Instance(mutex));
        }
        let _ = CloseHandle(mutex);
        // A copy that is just starting has no window yet.
        for _ in 0..if background { 0 } else { 50 } {
            if let Ok(window) = FindWindowW(CLASS, None) {
                let mut process = 0;
                GetWindowThreadProcessId(window, Some(&mut process));
                // This launch comes from the user, so it may put a window in front; the running copy may not.
                let _ = AllowSetForegroundWindow(process);
                let _ = PostMessageW(Some(window), WM_OPEN, WPARAM(0), LPARAM(0));
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        None
    }
}
