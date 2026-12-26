//! Temporary: compares ways to get a blurred backdrop on this machine.
use crate::Result;
use crate::ui::{Rect, capture, pause, prepare, restore_wallpaper};
use std::ffi::c_void;
use windows::UI::Composition::{CompositionCapabilities, Compositor};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::LibraryLoader::*;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;
use windows_numerics::Vector2;

unsafe extern "system" fn procedure(w: HWND, m: u32, a: WPARAM, b: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(w, m, a, b) }
}
fn set<T>(w: HWND, a: DWMWINDOWATTRIBUTE, v: T) {
    let r = unsafe { DwmSetWindowAttribute(w, a, (&raw const v).cast(), size_of::<T>() as u32) };
    println!("  attribute {} -> {r:?}", a.0);
}
#[repr(C)]
struct Accent {
    state: i32,
    flags: i32,
    color: u32,
    animation: i32,
}
#[repr(C)]
struct Data {
    attribute: i32,
    data: *mut c_void,
    size: usize,
}
fn accent(w: HWND, state: i32) {
    type F = unsafe extern "system" fn(HWND, *mut Data) -> BOOL;
    let f: F = unsafe {
        std::mem::transmute(
            GetProcAddress(GetModuleHandleW(w!("user32.dll")).unwrap(), s!("SetWindowCompositionAttribute")).unwrap(),
        )
    };
    let mut a = Accent { state, flags: 2, color: 0x33161210, animation: 0 };
    let mut d = Data { attribute: 19, data: (&raw mut a).cast(), size: size_of::<Accent>() };
    println!("  accent {state} -> {:?}", unsafe { f(w, &mut d) });
}
pub fn run(out: &str) -> Result {
    std::fs::create_dir_all(out)?;
    prepare()?;
    restore_wallpaper();
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1()?;
        let mut i = 0;
        while let Ok(a) = factory.EnumAdapters1(i) {
            let d = a.GetDesc1()?;
            println!(
                "adapter {i}: {} vendor {:x} device {:x} flags {}",
                String::from_utf16_lossy(&d.Description).trim_end_matches('\0'),
                d.VendorId,
                d.DeviceId,
                d.Flags
            );
            i += 1;
        }
        println!("remote session {}", GetSystemMetrics(SM_REMOTESESSION));
        let options =
            DispatcherQueueOptions { dwSize: 12, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
        let _queue = CreateDispatcherQueueController(options)?;
        let compositor = Compositor::new()?;
        match CompositionCapabilities::GetForCurrentView() {
            Ok(c) => println!("effects supported {:?} fast {:?}", c.AreEffectsSupported(), c.AreEffectsFast()),
            Err(e) => println!("capabilities: {e}"),
        }
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            lpszClassName: w!("probe"),
            hInstance: GetModuleHandleW(None)?.into(),
            ..Default::default()
        };
        RegisterClassW(&class);
        let mut keep = Vec::new();
        for (n, name) in [
            "1 host backdrop",
            "2 host + accent 5",
            "3 accent 4",
            "4 system transient",
            "5 accent 3",
            "6 host, overlapped",
        ]
        .iter()
        .enumerate()
        {
            println!("{name}");
            let composed = matches!(n, 0 | 1 | 5);
            let ex = WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | if composed { WS_EX_NOREDIRECTIONBITMAP } else { WINDOW_EX_STYLE(0) };
            let style = if n == 5 || n == 3 { WS_OVERLAPPEDWINDOW } else { WS_POPUP };
            let (x, y) = (60 + (n as i32 % 3) * 420, 60 + (n as i32 / 3) * 420);
            let w = CreateWindowExW(
                ex,
                w!("probe"),
                &HSTRING::from(*name),
                style,
                x,
                y,
                380,
                380,
                None,
                None,
                Some(class.hInstance),
                None,
            )?;
            set(w, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND);
            if composed {
                set(w, DWMWA_USE_HOSTBACKDROPBRUSH, BOOL(1));
                if n == 1 {
                    accent(w, 5);
                }
                let interop: ICompositorDesktopInterop = compositor.cast()?;
                let target = interop.CreateDesktopWindowTarget(w, false)?;
                let v = compositor.CreateSpriteVisual()?;
                v.SetRelativeSizeAdjustment(Vector2::one())?;
                v.SetBrush(&compositor.CreateHostBackdropBrush()?)?;
                target.SetRoot(&v)?;
                keep.push((target, v));
            }
            match n {
                2 => accent(w, 4),
                4 => accent(w, 3),
                3 => {
                    let m = windows::Win32::UI::Controls::MARGINS {
                        cxLeftWidth: -1,
                        cxRightWidth: -1,
                        cyTopHeight: -1,
                        cyBottomHeight: -1,
                    };
                    let _ = DwmExtendFrameIntoClientArea(w, &m);
                    set(w, DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_TRANSIENTWINDOW);
                }
                _ => {}
            }
            let _ = ShowWindow(w, SW_SHOW);
        }
        for _ in 0..40 {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
            pause(100);
        }
        capture(
            Rect::new(0, 0, 1360, 900),
            &std::path::Path::new(out).join(format!("backdrops-{}.png", std::env::consts::ARCH)),
        )?;
    }
    Ok(())
}
