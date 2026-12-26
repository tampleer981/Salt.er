//! The flyout's window. Its procedure only turns messages into [`Event`]s; the app handles them afterwards, when no
//! system call is waiting for an answer, so handling one can never interrupt another.

use crate::system::{WINDOWS_11, build, color_ref, module};
use accesskit::{ActionHandler, ActionRequest, ActivationHandler, TreeUpdate};
use accesskit_windows::Adapter;
use salter_ui::Theme;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMNCRP_ENABLED, DWMWA_BORDER_COLOR, DWMWA_NCRENDERING_POLICY, DWMWA_TRANSITIONS_FORCEDISABLED,
    DWMWA_USE_HOSTBACKDROPBRUSH, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{HBRUSH, ScreenToClient, ValidateRect};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::Ime::{
    CFS_POINT, COMPOSITIONFORM, ImmGetContext, ImmReleaseContext, ImmSetCompositionWindow,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_CONTROL, VK_F10, VK_MENU,
    VK_SHIFT,
};
use windows::Win32::UI::Input::Pointer::GetPointerType;
use windows::Win32::UI::Shell::{NIN_SELECT, NINF_KEY};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, Result, w};

/// The window class; a second launch finds the running copy by it.
pub const CLASS: PCWSTR = w!("Salt.er.Flyout");
/// A second launch asks to open the flyout.
pub const WM_OPEN: u32 = WM_APP + 1;
/// Something happened on the tray icon.
pub const WM_TRAY: u32 = WM_APP + 2;
/// A worker thread has a result.
pub const WM_WAKE: u32 = WM_APP + 3;

/// Something the app has to react to. Positions are physical pixels in the window.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Another launch wants the flyout.
    Open,
    /// The tray icon was clicked.
    TrayToggle,
    /// The tray icon was right-clicked.
    TrayMenu,
    /// The taskbar was restarted and has lost the icon.
    TaskbarCreated,
    /// The window lost the activation.
    Deactivated,
    /// The window was asked to close, for example with Alt+F4.
    Close,
    /// Colours, theme, animations or another setting changed.
    SettingsChanged,
    /// Displays or their scale changed.
    DisplaysChanged,
    /// The contents must be drawn again.
    Paint,
    PointerMoved(i32, i32),
    PointerLeft,
    LeftDown(i32, i32, i32),
    LeftUp(i32, i32),
    RightUp(i32, i32),
    CaptureLost,
    /// Position and notches; positive notches scroll down or right.
    Wheel(i32, i32, f32, bool),
    TouchDown(i32, i32),
    TouchMoved(i32, i32),
    TouchUp(i32, i32),
    KeyDown(u32),
    Char(u16),
    /// A screen reader asked for the contents.
    AccessWanted,
}

thread_local! {
    static EVENTS: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
    static ACCESS: RefCell<Option<Adapter>> = const { RefCell::new(None) };
    static CURSOR: Cell<HCURSOR> = const { Cell::new(HCURSOR(std::ptr::null_mut())) };
    static TRACKING: Cell<bool> = const { Cell::new(false) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

fn push(event: Event) {
    EVENTS.with_borrow_mut(|events| {
        // Only the last position matters.
        if matches!(event, Event::PointerMoved(..)) && matches!(events.back(), Some(Event::PointerMoved(..))) {
            events.pop_back();
        }
        events.push_back(event);
    });
}

/// Takes the oldest event.
pub fn next_event() -> Option<Event> {
    EVENTS.with_borrow_mut(VecDeque::pop_front)
}

/// The requests of screen readers, which arrive on other threads.
pub type AccessQueue = Arc<Mutex<Vec<ActionRequest>>>;

struct AccessRequests(AccessQueue, isize);

impl ActionHandler for AccessRequests {
    fn do_action(&mut self, request: ActionRequest) {
        if let Ok(mut queue) = self.0.lock() {
            queue.push(request);
        }
        wake(self.1);
    }
}

/// The contents are described with the next frame.
struct Later;
impl ActivationHandler for Later {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        push(Event::AccessWanted);
        None
    }
}

/// Wakes the message loop of the window with this handle, from any thread.
pub fn wake(window: isize) {
    let _ = unsafe { PostMessageW(Some(HWND(window as *mut _)), WM_WAKE, WPARAM(0), LPARAM(0)) };
}

/// The flyout's window.
pub struct Window {
    /// Its handle.
    pub handle: HWND,
    /// What screen readers asked for.
    pub access: AccessQueue,
}

impl Window {
    /// Creates the hidden window. With `composed` it has no surface of its own.
    pub fn new(composed: bool) -> Result<Self> {
        unsafe {
            let arrow = LoadCursorW(None, IDC_ARROW)?;
            CURSOR.set(arrow);
            TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
            let modern = build() >= WINDOWS_11;
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                // Windows 11 draws a shadow with the rounded corners; older versions need to be asked for one.
                style: if modern { WNDCLASS_STYLES(0) } else { CS_DROPSHADOW },
                lpfnWndProc: Some(procedure),
                hInstance: module().into(),
                hIcon: LoadIconW(Some(module().into()), PCWSTR(std::ptr::without_provenance(1))).unwrap_or_default(),
                hCursor: arrow,
                hbrBackground: HBRUSH::default(),
                lpszClassName: CLASS,
                ..Default::default()
            };
            RegisterClassExW(&class);
            let mut style = WS_EX_TOOLWINDOW | WS_EX_TOPMOST;
            if composed {
                style |= WS_EX_NOREDIRECTIONBITMAP;
            }
            let title = HSTRING::from(salter_core::strings::APP_NAME);
            let instance = Some(module().into());
            let handle = CreateWindowExW(style, CLASS, &title, WS_POPUP, 0, 0, 1, 1, None, None, instance, None)?;

            // Corners, outline and shadow all come from the window manager, which cuts the backdrop, the contents and
            // the outline along one curve. Nothing in the window draws a second outline, so nothing can show
            // between the two. Windows 10 knows none of this and keeps the window square.
            attribute(handle, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
            attribute(handle, DWMWA_NCRENDERING_POLICY, DWMNCRP_ENABLED);
            // The flyout brings its own entrance.
            attribute(handle, DWMWA_TRANSITIONS_FORCEDISABLED, BOOL(1));
            let access = AccessQueue::default();
            ACCESS.set(Some(Adapter::new(handle, false, AccessRequests(access.clone(), handle.0 as isize))));
            Ok(Self { handle, access })
        }
    }

    /// Matches the outline to the theme, and lets the compositor blur what is behind the window.
    pub fn set_theme(&self, theme: &Theme, acrylic: bool) {
        attribute(self.handle, DWMWA_USE_IMMERSIVE_DARK_MODE, BOOL(theme.dark.into()));
        attribute(self.handle, DWMWA_BORDER_COLOR, color_ref(theme.rim));
        attribute(self.handle, DWMWA_USE_HOSTBACKDROPBRUSH, BOOL(acrylic.into()));
    }

    /// Moves the window without showing or activating it.
    pub fn place(&self, x: i32, y: i32, width: i32, height: i32) {
        let _ = unsafe { SetWindowPos(self.handle, Some(HWND_TOPMOST), x, y, width, height, SWP_NOACTIVATE) };
    }

    /// Shows the window and brings it to the front.
    pub fn show(&self) {
        unsafe {
            let _ = ShowWindow(self.handle, SW_SHOW);
            // Allowed because the tray click or the second launch passed the right on. Without the activation the
            // window would never notice losing it, which is what hides it.
            let _ = SetForegroundWindow(self.handle);
        }
    }

    /// Hides the window.
    pub fn hide(&self) {
        let _ = unsafe { ShowWindow(self.handle, SW_HIDE) };
    }

    /// Whether the window is shown.
    pub fn is_visible(&self) -> bool {
        unsafe { IsWindowVisible(self.handle) }.as_bool()
    }

    /// Whether the user is working in this window.
    pub fn is_foreground(&self) -> bool {
        unsafe { GetForegroundWindow() == self.handle }
    }

    /// Describes the contents to screen readers, if one is listening.
    pub fn describe(&self, tree: impl FnOnce() -> TreeUpdate) {
        let events = ACCESS.with_borrow_mut(|access| access.as_mut().and_then(|a| a.update_if_active(tree)));
        // Raised without the adapter borrowed: listeners may call back at once.
        if let Some(events) = events {
            events.raise();
        }
    }

    /// Shows the text cursor or the arrow.
    pub fn set_cursor(&self, text: bool) {
        unsafe {
            let cursor = LoadCursorW(None, if text { IDC_IBEAM } else { IDC_ARROW }).unwrap_or_default();
            if CURSOR.replace(cursor) != cursor {
                SetCursor(Some(cursor));
            }
        }
    }

    /// Places the window of an input method at the caret.
    pub fn place_input_method(&self, x: i32, y: i32) {
        unsafe {
            let context = ImmGetContext(self.handle);
            if !context.is_invalid() {
                let form = COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: POINT { x, y }, ..Default::default() };
                let _ = ImmSetCompositionWindow(context, &form);
                let _ = ImmReleaseContext(self.handle, context);
            }
        }
    }

    /// Destroys the window.
    pub fn close(&self) {
        ACCESS.set(None);
        let _ = unsafe { DestroyWindow(self.handle) };
    }
}

fn attribute<T>(window: HWND, name: DWMWINDOWATTRIBUTE, value: T) {
    // Older versions of Windows refuse what they do not know, which is fine.
    let _ = unsafe { DwmSetWindowAttribute(window, name, (&raw const value).cast(), size_of::<T>() as u32) };
}

/// Whether a modifier key is held down.
pub fn is_down(key: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(key.0.into()) < 0 }
}

/// Whether Ctrl is held down as such, and not as part of AltGr.
pub fn ctrl_down() -> bool {
    is_down(VK_CONTROL) && !is_down(VK_MENU)
}

/// Whether Shift is held down.
pub fn shift_down() -> bool {
    is_down(VK_SHIFT)
}

fn low(value: isize) -> i32 {
    i32::from(value as i16)
}

fn high(value: isize) -> i32 {
    i32::from((value >> 16) as i16)
}

fn to_client(window: HWND, lparam: LPARAM) -> (i32, i32) {
    let mut p = POINT { x: low(lparam.0), y: high(lparam.0) };
    let _ = unsafe { ScreenToClient(window, &mut p) };
    (p.x, p.y)
}

fn is_touch(wparam: WPARAM) -> bool {
    let mut kind = POINTER_INPUT_TYPE::default();
    unsafe { GetPointerType(wparam.0 as u32 & 0xFFFF, &mut kind) }.is_ok() && kind == PT_TOUCH
}

fn focused(is_focused: bool) {
    let events = ACCESS.with_borrow_mut(|access| access.as_mut().and_then(|a| a.update_window_focus_state(is_focused)));
    if let Some(events) = events {
        events.raise();
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let (x, y) = (low(lparam.0), high(lparam.0));
    match message {
        WM_OPEN => push(Event::Open),
        WM_TRAY => match lparam.0 as u32 & 0xFFFF {
            NIN_SELECT => push(Event::TrayToggle),
            event if event == NIN_SELECT | NINF_KEY => push(Event::TrayToggle),
            WM_CONTEXTMENU => push(Event::TrayMenu),
            _ => {}
        },
        WM_WAKE => {}
        WM_GETOBJECT => {
            let result =
                ACCESS.with_borrow_mut(|a| a.as_mut().and_then(|a| a.handle_wm_getobject(wparam, lparam, &mut Later)));
            // Converted without the adapter borrowed: the conversion may send this message again.
            if let Some(result) = result {
                return result.into();
            }
            return unsafe { DefWindowProcW(window, message, wparam, lparam) };
        }
        WM_ACTIVATE if low(wparam.0 as isize) == WA_INACTIVE as i32 => push(Event::Deactivated),
        WM_SETFOCUS => focused(true),
        WM_KILLFOCUS => focused(false),
        WM_CLOSE => push(Event::Close),
        // Nothing but this window's own drawing is ever shown.
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let _ = unsafe { ValidateRect(Some(window), None) };
            push(Event::Paint);
        }
        WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED | WM_POWERBROADCAST => {
            push(Event::SettingsChanged);
            return unsafe { DefWindowProcW(window, message, wparam, lparam) };
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => push(Event::DisplaysChanged),
        WM_SETCURSOR if low(lparam.0) == HTCLIENT as i32 => {
            unsafe { SetCursor(Some(CURSOR.get())) };
            return LRESULT(1);
        }
        WM_MOUSEMOVE => {
            if !TRACKING.replace(true) {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: window,
                    dwHoverTime: 0,
                };
                let _ = unsafe { TrackMouseEvent(&mut track) };
            }
            push(Event::PointerMoved(x, y));
        }
        WM_MOUSELEAVE => {
            TRACKING.set(false);
            push(Event::PointerLeft);
        }
        WM_LBUTTONDOWN => {
            unsafe { SetCapture(window) };
            push(Event::LeftDown(x, y, unsafe { GetMessageTime() }));
        }
        WM_LBUTTONUP => {
            push(Event::LeftUp(x, y));
            let _ = unsafe { ReleaseCapture() };
        }
        WM_RBUTTONUP => push(Event::RightUp(x, y)),
        WM_CAPTURECHANGED => push(Event::CaptureLost),
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let (x, y) = to_client(window, lparam);
            let notches = high(wparam.0 as isize) as f32 / WHEEL_DELTA as f32;
            let horizontal = message == WM_MOUSEHWHEEL;
            push(Event::Wheel(x, y, if horizontal { notches } else { -notches }, horizontal));
        }
        // Handled here, touches are not turned into mouse messages.
        WM_POINTERDOWN | WM_POINTERUPDATE | WM_POINTERUP if is_touch(wparam) => {
            let (x, y) = to_client(window, lparam);
            push(match message {
                WM_POINTERDOWN => Event::TouchDown(x, y),
                WM_POINTERUP => Event::TouchUp(x, y),
                _ => Event::TouchMoved(x, y),
            });
        }
        WM_KEYDOWN => push(Event::KeyDown(wparam.0 as u32)),
        WM_SYSKEYDOWN if wparam.0 as u16 == VK_F10.0 && shift_down() => push(Event::KeyDown(VK_F10.0.into())),
        WM_CHAR => push(Event::Char(wparam.0 as u16)),
        _ if message == TASKBAR_CREATED.get() && message != 0 => push(Event::TaskbarCreated),
        _ => return unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
    LRESULT(0)
}
