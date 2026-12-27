//! Tests the running app the way a person uses it, on a real desktop: finds the controls through UI Automation,
//! clicks and types with real input, and captures the screenshots of the documentation on the way.
//!
//! Windows animation effects are turned on first; hosted build machines have them off, which would hide crashes in
//! animated controls. After every step the app must still run and its log must hold no fatal entry.

mod app;
mod desktop;

use crate::Result;
pub use app::starts_at_sign_in;
use app::{App, Element};
use desktop::Rect;
pub use desktop::pause;
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// The space captured around the flyout, for its shadow.
const AROUND: i32 = 14;

const CAPTIONS: [(&str, &str); 7] = [
    ("hero", "Salt.er opens as a Windows 11 flyout above the tray."),
    ("feed", "The feed with the Set button shown on the wallpaper under the pointer."),
    ("genre", "Genre pills, sort tabs and the Nature genre selected."),
    ("search-filters", "Searching with the filters panel open, 4K+ chosen and the people tag excluded."),
    ("detail", "Wallpaper details: preview, tags and the Set as wallpaper button."),
    ("applied", "The confirmation toast after setting a wallpaper."),
    ("settings", "Settings: API key, content, download folder, start with Windows and theme."),
];

struct Session {
    app: App,
    out: PathBuf,
    theme: &'static str,
    captured: Vec<Value>,
}

/// Runs the test. Fails if the app crashes or any control does not do its job.
pub fn run(exe: &str, out: &str) -> Result {
    let out = PathBuf::from(out);
    fs::create_dir_all(&out)?;
    desktop::start_watchdog();
    desktop::prepare()?;
    let folder = std::env::temp_dir().join("salter-ui-test");
    let _ = fs::remove_dir_all(&folder);
    let before = app::profile_files();

    desktop::watch_front();
    let mut captured = Vec::new();
    for theme in ["Dark", "Light"] {
        for attempt in 1.. {
            desktop::restore_wallpaper();
            let place = folder.join(format!("{theme}-{attempt}"));
            let app = App::install(Path::new(exe), &place, theme)?;
            let mut session = Session { app, out: out.clone(), theme, captured: Vec::new() };
            desktop::start_watching();
            let result = session.all();
            if let Err(error) = result {
                session.app.diagnose(&out);
                // A fresh machine opens windows of its own, and the flyout closes for them as it does for a person.
                // Only that is worth another try: a flyout that closes by itself is a failure.
                match desktop::intruder() {
                    Some(window) if attempt < 4 => {
                        println!("{error}\nInterrupted by {window}; starting over.");
                        continue;
                    }
                    _ => return Err(format!("{theme} theme: {error}").into()),
                }
            }
            captured.append(&mut session.captured);
            session.app.exit()?;
            session.app.check_portable(&before)?;
            break;
        }
    }
    let manifest = json!({ "wallpapers": "wallhaven.cc", "screenshots": captured });
    fs::write(out.join("manifest.json"), serde_json::to_string_pretty(&manifest)? + "\n")?;
    println!("Everything worked; {} screenshots in {}", captured.len(), out.display());
    Ok(())
}

impl Session {
    fn all(&mut self) -> Result {
        self.app.start_in_background()?;
        self.app.launch_again(&[])?;
        self.app.wait("the flyout to open", |app| Ok(app.is_visible()))?;
        self.app.wait_for_images()?;
        self.app.report_memory("open");
        self.app.expect_idle("open")?;
        self.screens()?;
        self.feed_controls()?;
        self.keyboard()?;
        self.details()?;
        self.settings()?;
        self.window()
    }

    /// Finds, clicks and then expects something to appear.
    fn click(&mut self, name: &str, then: &str) -> Result<Element> {
        self.app.find(name)?.click()?;
        self.app.check(&format!("after clicking {name}"))?;
        self.app.find(then).map_err(|e| format!("clicking {name}: {e}").into())
    }

    fn select(&mut self, name: &str) -> Result {
        self.app.find(name)?.click()?;
        self.app.wait(&format!("{name} to be selected"), |app| Ok(app.find(name)?.is_selected()))?;
        self.app.check(&format!("after selecting {name}"))
    }

    fn capture(&mut self, name: &str) -> Result {
        let window = self.app.window_rect()?;
        let area = Rect::new(window.x - AROUND, window.y - AROUND, window.w + 2 * AROUND, window.h + 2 * AROUND);
        self.save(&format!("{name}-{}", self.theme.to_lowercase()), name, area)
    }

    fn save(&mut self, file: &str, name: &str, area: Rect) -> Result {
        let file = format!("{file}.png");
        desktop::capture(area, &self.out.join(&file))?;
        println!("  captured {file}");
        let caption = CAPTIONS.iter().find(|c| c.0 == name).map_or("", |c| c.1);
        self.captured.push(json!({ "file": file, "caption": caption, "theme": self.theme }));
        Ok(())
    }

    /// The states shown in the documentation.
    fn screens(&mut self) -> Result {
        self.select("Nature")?;
        self.app.wait_for_images()?;
        self.app.rest_pointer()?;
        self.capture("genre")?;
        if self.theme == "Dark" {
            let window = self.app.window_rect()?;
            let (w, h) = desktop::screen();
            let area = Rect::new(window.x - 1080, window.y - AROUND, w - window.x + 1080, h - window.y + AROUND);
            self.save("hero", "hero", area)?;
        }

        let card = self.app.thumbnails()?.into_iter().next().ok_or("no wallpaper is shown")?;
        card.hover()?;
        self.app.find("Set as wallpaper").map_err(|_| "hovering a wallpaper did not show its Set button")?;
        pause(400);
        self.capture("feed")?;

        card.click()?;
        self.app.find("Back")?;
        self.app.wait("the tags of the wallpaper", |app| Ok(app.has_text(|t| t.starts_with('#'))))?;
        self.app.rest_pointer()?;
        self.capture("detail")?;

        self.app.find("Set as wallpaper")?.click()?;
        self.app.wait("the wallpaper to be set", |app| Ok(app.has_text(|t| t == "Applied to all displays")))?;
        pause(350);
        self.app.rest_pointer_quickly();
        self.capture("applied")?;
        self.app.check("after setting a wallpaper")?;

        self.app.find("Search wallpapers")?.click()?;
        desktop::type_text("mountains");
        desktop::press(&[VK_RETURN]);
        self.app.wait("the search", |app| Ok(app.find("All")?.is_selected()))?;
        self.click("Filters", "Tag to exclude")?;
        self.select("4K+")?;
        self.app.wait_for_images()?;
        self.app.rest_pointer()?;
        self.capture("search-filters")?;

        self.click("Settings", "wallhaven API key")?;
        self.app.rest_pointer()?;
        self.capture("settings")?;
        self.click("Back", "Search wallpapers")?;
        Ok(())
    }

    /// Every control of the feed.
    fn feed_controls(&mut self) -> Result {
        for name in ["21:9", "9:16", "16:9", "Native"] {
            self.select(name)?;
        }
        for name in ["Blue", "Teal"] {
            self.select(name)?;
        }
        // Choosing the selected colour again clears it.
        self.app.find("Teal")?.click()?;
        self.app.wait("the colour to be cleared", |app| Ok(!app.find("Teal")?.is_selected()))?;

        self.app.find("Tag to exclude")?.click()?;
        desktop::type_text("cars");
        desktop::press(&[VK_RETURN]);
        self.click("Remove cars", "Remove people")?;
        self.app.wait("the exclusion to go", |app| Ok(!app.exists("Remove cars")))?;
        self.app.find("Filters")?.click()?;
        self.app.wait("the filters to close", |app| Ok(!app.exists("Tag to exclude")))?;

        for name in ["Anime", "Space", "All", "Latest", "Hot", "Random", "Toplist"] {
            self.select(name)?;
        }
        self.app.wait_for_images()?;
        let first = self.app.thumbnails()?.first().map(Element::name);
        self.app.find("Refresh")?.click()?;
        self.app.wait_for_images()?;
        println!("  refreshed: {:?} -> {:?}", first, self.app.thumbnails()?.first().map(Element::name));

        // Far enough down to load further pages.
        self.app.thumbnails()?.first().ok_or("no wallpaper to scroll")?.hover()?;
        for _ in 0..12 {
            desktop::wheel(-6);
            pause(120);
            self.app.check("while scrolling")?;
        }
        self.app.wait_for_images()?;
        // The genres scroll sideways.
        self.app.find("All")?.hover()?;
        desktop::wheel(-10);
        pause(600);
        self.select("Minimal")?;
        self.app.find("Minimal")?.hover()?;
        desktop::wheel(10);
        self.app.wait_for_images()?;
        Ok(())
    }

    fn keyboard(&mut self) -> Result {
        desktop::press(&[VK_CONTROL, VK_K]);
        self.app.wait("Ctrl+K to focus the search", |app| Ok(app.find("Search wallpapers")?.has_focus()))?;
        for _ in 0..8 {
            desktop::press(&[VK_TAB]);
            pause(60);
        }
        for key in [VK_DOWN, VK_DOWN, VK_UP, VK_NEXT, VK_PRIOR] {
            desktop::press(&[key]);
            pause(150);
        }
        self.app.check("after moving with the keyboard")?;
        // The controls also work for screen readers.
        self.app.find("Nature")?.invoke()?;
        self.app.wait("UI Automation to select Nature", |app| Ok(app.find("Nature")?.is_selected()))?;
        self.app.wait_for_images()
    }

    fn details(&mut self) -> Result {
        let card = self.app.thumbnails()?.into_iter().next().ok_or("no wallpaper is shown")?;
        card.click()?;
        self.app.wait("the tags of the wallpaper", |app| Ok(app.has_text(|t| t.starts_with('#'))))?;
        if self.app.exists("All displays") {
            self.select("All displays")?;
        }
        let tag = self.app.first_tag()?;
        tag.right_click()?;
        self.app.wait("the menu of a tag", |app| {
            Ok(app.has_text(|t| t.starts_with("Exclude #") || t.starts_with("Only one-word")))
        })?;
        desktop::press(&[VK_ESCAPE]);
        self.app.wait("the menu to close", |app| Ok(app.exists("Back")))?;
        desktop::press(&[VK_ESCAPE]);
        self.app.find("Search wallpapers")?;
        self.app.check("after the details")
    }

    fn settings(&mut self) -> Result {
        self.click("Settings", "wallhaven API key")?;
        self.app.find("wallhaven API key")?.click()?;
        desktop::type_text("not-a-real-key");
        self.click("Save", "Remove")?;
        self.app.wait("the key to unlock Sketchy", |app| Ok(app.find("Sketchy")?.is_enabled()))?;
        self.app.expect_file("api-key.bin", true)?;
        self.app.find("Remove")?.click()?;
        self.app.wait("the key to be removed", |app| Ok(!app.find("Sketchy")?.is_enabled()))?;
        self.app.expect_file("api-key.bin", false)?;

        self.app.find("Change")?.click()?;
        self.app.cancel_dialog()?;
        self.app.find("Change").map_err(|_| "the flyout did not survive the folder picker")?;

        self.app.find("Sketchy")?.hover()?;
        desktop::wheel(-20);
        pause(600);
        for on in [true, false] {
            self.app.find("Start with Windows")?.click()?;
            self.app.wait("the switch", |app| Ok(app.find("Start with Windows")?.is_on() == on))?;
            if starts_at_sign_in() != on {
                return Err(format!("the sign-in entry does not match the switch ({on})").into());
            }
        }
        let (other, own) = if self.theme == "Dark" { ("Light", "Dark") } else { ("Dark", "Light") };
        for theme in [other, "System", own] {
            self.select(theme)?;
            pause(300);
        }
        desktop::press(&[VK_ESCAPE]);
        self.app.find("Search wallpapers")?;
        self.app.check("after the settings")
    }

    /// Hiding, a second launch and the memory of a hidden flyout.
    fn window(&mut self) -> Result {
        self.app.report_memory("after use");
        desktop::press(&[VK_ESCAPE]);
        self.app.wait("Escape to hide the flyout", |app| Ok(!app.is_visible()))?;
        self.app.launch_again(&["--background"])?;
        pause(1000);
        if self.app.is_visible() {
            return Err("a background launch opened the flyout".into());
        }
        self.app.launch_again(&[])?;
        self.app.wait("a second launch to open the flyout", |app| Ok(app.is_visible()))?;
        self.app.wait_for_images()?;
        desktop::press(&[VK_MENU, VK_F4]);
        self.app.wait("Alt+F4 to hide the flyout", |app| Ok(!app.is_visible()))?;
        pause(24_000);
        self.app.check("while hidden")?;
        self.app.report_memory("hidden");
        self.app.expect_idle("hidden")?;
        self.app.exit_from_tray()?;

        // Hosted machines have no graphics card, so the acrylic is off there. Windows cannot show it on them either,
        // but it must at least accept it.
        self.app.start_with_acrylic()?;
        self.app.wait_for_images()
    }
}
