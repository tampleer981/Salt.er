//! The app under test: its process, its window and the controls it exposes to UI Automation.

use super::desktop::{self, Rect, pause};
use crate::Result;
use std::fs;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{FILETIME, HANDLE, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::Threading::GetProcessTimes;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN, VK_UP};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetForegroundWindow, GetWindowRect, IsWindowVisible, PostMessageW, WM_APP, WM_CLOSE, WM_CONTEXTMENU,
};
use windows::core::{BSTR, Interface, w};

const TIMEOUT: Duration = Duration::from_secs(25);

/// The app installed as a portable copy in a folder of its own.
pub struct App {
    folder: PathBuf,
    process: Option<Child>,
    automation: IUIAutomation,
}

impl App {
    /// Copies the executable into an empty folder and writes its settings.
    pub fn install(exe: &Path, folder: &Path, theme: &str) -> Result<Self> {
        fs::create_dir_all(folder.join("data"))?;
        fs::copy(exe, folder.join("Salter.App.exe"))?;
        fs::write(folder.join("portable.txt"), "")?;
        let settings = format!(r#"{{ "theme": "{theme}", "purity": "Sfw", "excludedTags": ["people"] }}"#);
        fs::write(folder.join("data/settings.json"), settings)?;
        let automation = unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?
        };
        println!("== {theme} theme, portable copy in {}", folder.display());
        Ok(Self { folder: folder.to_owned(), process: None, automation })
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = Command::new(self.folder.join("Salter.App.exe"));
        command.args(args);
        command
    }

    /// Starts the app as Windows does at sign-in: with its icon only.
    pub fn start_in_background(&mut self) -> Result {
        self.process = Some(self.command(&["--background"]).spawn()?);
        self.wait("the app to start", |app| Ok(app.log().contains("Salt.er started (background: true")))?;
        pause(1500);
        self.report_memory("started in the background");
        self.expect_idle("waiting in the tray")?;
        if self.is_visible() { Err("a background start opened the flyout".into()) } else { Ok(()) }
    }

    /// Starts the app with its acrylic even if this machine has no graphics card.
    pub fn start_with_acrylic(&mut self) -> Result {
        self.process = Some(self.command(&[]).env("SALTER_FORCE_ACRYLIC", "1").spawn()?);
        self.wait("the flyout to open", |app| Ok(app.is_visible()))?;
        if self.log().contains("acrylic backdrop is not available") {
            return Err("Windows refused the acrylic backdrop".into());
        }
        Ok(())
    }

    /// Starts the executable again while the app runs; that process must end by itself.
    pub fn launch_again(&mut self, args: &[&str]) -> Result {
        let mut second = self.command(args).spawn()?;
        for _ in 0..100 {
            if second.try_wait()?.is_some() {
                return Ok(());
            }
            pause(100);
        }
        let _ = second.kill();
        Err("a second launch kept running".into())
    }

    /// Chooses Exit in the menu of the tray icon and waits for the app to end.
    pub fn exit_from_tray(&mut self) -> Result {
        const WM_TRAY: u32 = WM_APP + 2;
        let window = self.handle().ok_or("the app has no window")?;
        // The icon may be hidden in the overflow, so its message is sent directly; the menu is real.
        unsafe { PostMessageW(Some(window), WM_TRAY, WPARAM(0), LPARAM(WM_CONTEXTMENU as isize))? };
        pause(1200);
        desktop::press(&[VK_UP]);
        desktop::press(&[VK_RETURN]);
        let mut process = self.process.take().ok_or("the app does not run")?;
        for _ in 0..100 {
            if let Some(status) = process.try_wait()? {
                return if status.success() { Ok(()) } else { Err(format!("Exit ended the app with {status}").into()) };
            }
            pause(100);
        }
        let _ = process.kill();
        Err("Exit in the tray menu did not end the app".into())
    }

    /// Ends the app.
    pub fn exit(&mut self) -> Result {
        if let Some(mut process) = self.process.take() {
            desktop::step("ending the app");
            process.kill()?;
            process.wait()?;
        }
        Ok(())
    }

    fn handle(&self) -> Option<HWND> {
        unsafe { FindWindowW(w!("Salt.er.Flyout"), None) }.ok()
    }

    pub fn is_visible(&self) -> bool {
        self.handle().is_some_and(|h| unsafe { IsWindowVisible(h) }.as_bool())
    }

    pub fn window_rect(&self) -> Result<Rect> {
        let mut r = RECT::default();
        unsafe { GetWindowRect(self.handle().ok_or("the app has no window")?, &mut r)? };
        Ok(Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top))
    }

    fn log(&self) -> String {
        let Ok(entries) = fs::read_dir(self.folder.join("data/logs")) else { return String::new() };
        entries.flatten().filter_map(|e| fs::read_to_string(e.path()).ok()).collect()
    }

    /// Fails if the app has crashed or logged that something went badly wrong.
    pub fn check(&mut self, when: &str) -> Result {
        if let Some(process) = &mut self.process
            && let Some(status) = process.try_wait()?
        {
            return Err(format!("the app ended {when}: {status}").into());
        }
        match self.log().lines().find(|l| l.contains("[FTL]") || l.contains("[ERR]") || l.contains("Drawing failed")) {
            Some(line) => Err(format!("the app logged a failure {when}: {line}").into()),
            None => Ok(()),
        }
    }

    /// Waits until `condition` holds.
    pub fn wait(&mut self, what: &str, condition: impl Fn(&Self) -> Result<bool>) -> Result {
        desktop::step(&format!("waiting for {what}"));
        let start = Instant::now();
        let mut last = None;
        while start.elapsed() < TIMEOUT {
            match condition(self) {
                Ok(true) => return Ok(()),
                Ok(false) => {}
                Err(error) => last = Some(error.to_string()),
            }
            self.check(&format!("while waiting for {what}"))?;
            pause(100);
        }
        Err(format!("timed out waiting for {what}{}", last.map(|e| format!(" ({e})")).unwrap_or_default()).into())
    }

    fn elements(&self) -> Result<Vec<Element>> {
        let handle = self.handle().ok_or("the app has no window")?;
        unsafe {
            let root = self.automation.ElementFromHandle(handle)?;
            let all = root.FindAll(TreeScope_Descendants, &self.automation.CreateTrueCondition()?)?;
            (0..all.Length()?).map(|i| Ok(Element(all.GetElement(i)?))).collect()
        }
    }

    fn try_find(&self, name: &str) -> Result<Option<Element>> {
        // Controls before texts of the same name.
        let mut found: Vec<Element> = self.elements()?.into_iter().filter(|e| e.name() == name).collect();
        found.sort_by_key(|e| !e.is_control());
        Ok(found.into_iter().next())
    }

    pub fn exists(&self, name: &str) -> bool {
        matches!(self.try_find(name), Ok(Some(_)))
    }

    /// Finds a control by name, waiting for it if needed.
    pub fn find(&self, name: &str) -> Result<Element> {
        desktop::step(&format!("looking for {name}"));
        let start = Instant::now();
        loop {
            match self.try_find(name) {
                Ok(Some(element)) => return Ok(element),
                _ if start.elapsed() < Duration::from_secs(8) => pause(100),
                Ok(None) => {
                    let names: Vec<String> = self.elements()?.iter().map(Element::name).collect();
                    return Err(format!("'{name}' is not shown; there are {names:?}").into());
                }
                Err(error) => return Err(error),
            }
        }
    }

    pub fn has_text(&self, matches: impl Fn(&str) -> bool) -> bool {
        self.elements().is_ok_and(|all| all.iter().any(|e| matches(&e.name())))
    }

    /// The wallpapers in view, top to bottom.
    pub fn thumbnails(&self) -> Result<Vec<Element>> {
        let is_resolution = |name: &str| {
            let mut parts = name.split(" × ").map(|p| p.parse::<u32>().is_ok());
            parts.next() == Some(true) && parts.next() == Some(true) && parts.next().is_none()
        };
        Ok(self.elements()?.into_iter().filter(|e| e.is_control() && is_resolution(&e.name())).collect())
    }

    pub fn first_tag(&self) -> Result<Element> {
        let tag = self.elements()?.into_iter().find(|e| e.is_control() && e.name().starts_with('#'));
        tag.ok_or_else(|| "the wallpaper has no tags".into())
    }

    /// Waits until wallpapers are shown and their images have stopped changing.
    pub fn wait_for_images(&mut self) -> Result {
        self.wait("wallpapers", |app| Ok(!app.thumbnails()?.is_empty()))?;
        let window = self.window_rect()?;
        let area = Rect::new(window.x + 20, window.y + 200, window.w - 40, window.h - 260);
        let mut last = Vec::new();
        for _ in 0..60 {
            let pixels = desktop::pixels(area)?;
            if pixels == last {
                return Ok(());
            }
            last = pixels;
            pause(700);
        }
        Err("the wallpapers never stopped changing".into())
    }

    /// Waits for the folder picker and cancels it.
    pub fn cancel_dialog(&mut self) -> Result {
        let dialog = || {
            let front = unsafe { GetForegroundWindow() };
            let found = unsafe { FindWindowW(w!("#32770"), None) }.ok();
            found == Some(front) && unsafe { IsWindowVisible(front) }.as_bool()
        };
        self.wait("the folder picker", |_| Ok(dialog()))?;
        // It fills itself before it listens to the keyboard.
        pause(2500);
        if !self.is_visible() {
            return Err("the folder picker hid the flyout".into());
        }
        self.wait("the folder picker to close", |_| {
            if dialog() {
                desktop::press(&[VK_ESCAPE]);
                pause(500);
            }
            Ok(!dialog())
        })
    }

    /// Takes the focus and the pointer off every control, so none is highlighted in a screenshot.
    pub fn rest_pointer(&mut self) -> Result {
        let window = self.window_rect()?;
        desktop::click(window.x + window.w / 2, window.y + 6);
        self.rest_pointer_quickly();
        Ok(())
    }

    pub fn rest_pointer_quickly(&self) {
        desktop::move_to(10, 10);
        pause(450);
    }

    /// Checks whether a file exists in the data folder.
    pub fn expect_file(&mut self, name: &str, exists: bool) -> Result {
        let file = self.folder.join("data").join(name);
        self.wait(&format!("{name} to exist: {exists}"), |_| Ok(file.exists() == exists))
    }

    /// The processor time used so far.
    fn processor_time(&self) -> Duration {
        let Some(process) = &self.process else { return Duration::ZERO };
        let (mut created, mut ended) = (FILETIME::default(), FILETIME::default());
        let (mut kernel, mut user) = (FILETIME::default(), FILETIME::default());
        let handle = HANDLE(process.as_raw_handle());
        let _ = unsafe { GetProcessTimes(handle, &mut created, &mut ended, &mut kernel, &mut user) };
        let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
        Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
    }

    /// Fails if the app keeps the processor busy although nothing happens.
    pub fn expect_idle(&self, state: &str) -> Result {
        let before = self.processor_time();
        pause(3000);
        let used = self.processor_time().saturating_sub(before);
        println!("  processor time, {state}: {} ms in 3 s", used.as_millis());
        // A blinking caret is all there is to draw.
        if used > Duration::from_millis(300) {
            Err(format!("the app is busy while {state}: {used:?}").into())
        } else {
            Ok(())
        }
    }

    pub fn report_memory(&self, state: &str) {
        let Some(process) = &self.process else { return };
        let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
        let size = size_of_val(&counters) as u32;
        let pointer = (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>();
        if unsafe { GetProcessMemoryInfo(HANDLE(process.as_raw_handle()), pointer, size) }.is_ok() {
            let mb = |bytes: usize| bytes as f64 / 1048576.0;
            let (set, private) = (mb(counters.WorkingSetSize), mb(counters.PrivateUsage));
            println!("  memory, {state}: {set:.0} MB working set, {private:.0} MB private");
        }
    }

    /// A portable copy keeps everything in its folder: the profile must be as it was.
    pub fn check_portable(&self, before: &[PathBuf]) -> Result {
        for name in ["settings.json", "logs", "wallpapers"] {
            if !self.folder.join("data").join(name).exists() {
                return Err(format!("the portable copy has no data/{name}").into());
            }
        }
        match profile_files().iter().find(|f| !before.contains(f)) {
            Some(file) => Err(format!("the portable copy wrote {}", file.display()).into()),
            None => Ok(()),
        }
    }

    /// Prints the log and saves the whole screen.
    pub fn diagnose(&mut self, out: &Path) {
        desktop::step("writing the report");
        println!("---- app log\n{}----", self.log());
        desktop::report_input(self.handle());
        let folder = out.join("diagnostics");
        let (w, h) = desktop::screen();
        let _ = fs::create_dir_all(&folder);
        let _ = desktop::capture(Rect::new(0, 0, w, h), &folder.join("failure.png"));
        if let Ok(elements) = self.elements() {
            println!("controls: {:?}", elements.iter().map(Element::name).collect::<Vec<_>>());
        }
        if let Some(handle) = self.handle() {
            let _ = unsafe { PostMessageW(Some(handle), WM_CLOSE, Default::default(), Default::default()) };
        }
        let _ = self.exit();
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.exit();
    }
}

/// Everything the app could leave in the user's profile.
pub fn profile_files() -> Vec<PathBuf> {
    let folder = |variable: &str, name: &str| std::env::var_os(variable).map(|f| PathBuf::from(f).join(name));
    let places = [
        folder("LOCALAPPDATA", "Salt.er"),
        folder("APPDATA", "Salt.er"),
        folder("LOCALAPPDATA", "velopack"),
        folder("USERPROFILE", r"Pictures\Salt.er"),
    ];
    let mut files = Vec::new();
    let mut open: Vec<PathBuf> = places.into_iter().flatten().filter(|p| p.exists()).collect();
    while let Some(path) = open.pop() {
        if let Ok(entries) = fs::read_dir(&path) {
            open.extend(entries.flatten().map(|e| e.path()));
        }
        files.push(path);
    }
    files
}

/// Whether the user's Run key holds the app.
pub fn starts_at_sign_in() -> bool {
    let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
    unsafe { RegGetValueW(HKEY_CURRENT_USER, key, w!("Salt.er"), RRF_RT_REG_SZ, None, None, None) }.is_ok()
}

/// A control of the app.
pub struct Element(IUIAutomationElement);

impl Element {
    pub fn name(&self) -> String {
        unsafe { self.0.CurrentName() }.unwrap_or_else(|_| BSTR::new()).to_string()
    }

    fn is_control(&self) -> bool {
        unsafe { self.0.CurrentIsKeyboardFocusable() }.is_ok_and(|b| b.as_bool())
    }

    pub fn is_enabled(&self) -> bool {
        unsafe { self.0.CurrentIsEnabled() }.is_ok_and(|b| b.as_bool())
    }

    pub fn has_focus(&self) -> bool {
        unsafe { self.0.CurrentHasKeyboardFocus() }.is_ok_and(|b| b.as_bool())
    }

    pub fn is_selected(&self) -> bool {
        let pattern = unsafe { self.0.GetCurrentPattern(UIA_SelectionItemPatternId) };
        let pattern = pattern.and_then(|p| p.cast::<IUIAutomationSelectionItemPattern>());
        pattern.and_then(|p| unsafe { p.CurrentIsSelected() }).is_ok_and(|b| b.as_bool())
    }

    pub fn is_on(&self) -> bool {
        let pattern = unsafe { self.0.GetCurrentPattern(UIA_TogglePatternId) };
        let pattern = pattern.and_then(|p| p.cast::<IUIAutomationTogglePattern>());
        pattern.and_then(|p| unsafe { p.CurrentToggleState() }).is_ok_and(|s| s == ToggleState_On)
    }

    /// Uses the control the way a screen reader does.
    pub fn invoke(&self) -> Result {
        unsafe {
            if let Ok(pattern) = self.0.GetCurrentPattern(UIA_SelectionItemPatternId) {
                pattern.cast::<IUIAutomationSelectionItemPattern>()?.Select()?;
            } else {
                self.0.GetCurrentPattern(UIA_InvokePatternId)?.cast::<IUIAutomationInvokePattern>()?.Invoke()?;
            }
        }
        Ok(())
    }

    /// The middle of the control, scrolled into view first if needed.
    fn center(&self) -> Result<(i32, i32)> {
        unsafe {
            if self.0.CurrentIsOffscreen().is_ok_and(|b| b.as_bool())
                && let Ok(pattern) = self.0.GetCurrentPattern(UIA_ScrollItemPatternId)
            {
                pattern.cast::<IUIAutomationScrollItemPattern>()?.ScrollIntoView()?;
                pause(700);
            }
            let r = self.0.CurrentBoundingRectangle()?;
            if r.right <= r.left || r.bottom <= r.top {
                return Err(format!("'{}' is not on the screen", self.name()).into());
            }
            Ok(((r.left + r.right) / 2, (r.top + r.bottom) / 2))
        }
    }

    pub fn hover(&self) -> Result {
        let (x, y) = self.center()?;
        desktop::move_to(x, y);
        pause(250);
        Ok(())
    }

    pub fn click(&self) -> Result {
        let (x, y) = self.center()?;
        desktop::click(x, y);
        pause(150);
        Ok(())
    }

    pub fn right_click(&self) -> Result {
        let (x, y) = self.center()?;
        desktop::right_click(x, y);
        pause(150);
        Ok(())
    }
}
