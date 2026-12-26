//! Drives the flyout the way the window does: input in, frames and requests out.

use crate::frame::{Kind, Node};
use crate::paint::tests::Monospace;
use crate::theme::{Accent, Mode, Theme};
use crate::{Appearance, Button, Flyout, HEIGHT, ImageSource, Key, Modifiers, Point, Request, Scene, WIDTH};
use accesskit::{Action, ActionData, ActionRequest, TreeId};
use salter_core::layout::Monitor;
use salter_core::model::{FeedState, Outcome, Page, Platform, SecretStore, Shell, SignInRegistration, Task};
use salter_core::paths::Paths;
use salter_core::settings::{SettingsStore, Theme as Preference};
use salter_core::wallhaven::{Error, ErrorKind, Ratio, SearchPage, SearchQuery, Sorting, Wallpaper, WallpaperDetails};
use std::io;
use std::sync::Mutex;

struct Fake;
impl Platform for Fake {
    fn monitors(&self) -> Vec<Monitor> {
        let monitor = |i: usize| Monitor {
            id: i.to_string(),
            name: format!("Display {i}"),
            width: 1920,
            height: 1080,
            primary: i == 1,
        };
        vec![monitor(1), monitor(2)]
    }
    fn primary_resolution(&self) -> Option<(i32, i32)> {
        Some((1920, 1080))
    }
}

#[derive(Default)]
struct Secret(Mutex<Option<String>>);
impl SecretStore for Secret {
    fn get(&self) -> Option<String> {
        self.0.lock().unwrap().clone()
    }
    fn set(&self, key: Option<&str>) -> io::Result<()> {
        *self.0.lock().unwrap() = key.map(str::to_owned);
        Ok(())
    }
}

struct SignIn;
impl SignInRegistration for SignIn {
    fn is_enabled(&self) -> bool {
        false
    }
    fn set_enabled(&self, _: bool) -> io::Result<()> {
        Ok(())
    }
}

struct Loaded;
impl ImageSource for Loaded {
    fn is_loaded(&self, _: &str) -> bool {
        true
    }
}

struct Driver {
    flyout: Flyout,
    scene: Scene,
    _dir: tempfile::TempDir,
}

fn wallpaper(i: usize) -> Wallpaper {
    Wallpaper {
        id: format!("w{i}"),
        page_url: format!("https://wallhaven.cc/w/w{i}"),
        image_url: format!("https://w.wallhaven.cc/w{i}.jpg"),
        thumbnail_url: format!("https://th.wallhaven.cc/w{i}.jpg"),
        width: 1000 + i as u32,
        height: 1080,
        file_size: 1 << 20,
        file_type: "image/jpeg".into(),
    }
}

impl Driver {
    /// A flyout that has just been opened and whose first page of 24 wallpapers has loaded.
    fn ready() -> Self {
        let mut d = Self::opened();
        d.answer(Ok(d.page(0..24)));
        d
    }

    fn opened() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let paths = Paths::resolve(&dir.path().join("bin"), dir.path(), &dir.path().join("pictures"));
        let shell =
            Shell::new(SettingsStore::open(paths), Box::new(Secret::default()), Box::new(SignIn), Box::new(Fake));
        let appearance = Appearance {
            theme: Theme::new(Mode::Dark, Accent::default()),
            acrylic: false,
            outline: false,
            animations: false,
            wheel: 100.0,
            caret_blink: None,
        };
        let mut flyout = Flyout::new(shell, appearance);
        flyout.shown();
        let scene = flyout.scene(WIDTH, HEIGHT, &Monospace, &Loaded);
        Self { flyout, scene, _dir: dir }
    }

    fn page(&self, range: std::ops::Range<usize>) -> SearchPage {
        let page = range.start as u32 / 24 + 1;
        SearchPage { items: range.map(wallpaper).collect(), current_page: page, last_page: 9, seed: None }
    }

    fn frame(&mut self) {
        for _ in 0..2 {
            self.scene = self.flyout.scene(WIDTH, HEIGHT, &Monospace, &Loaded);
        }
    }

    fn searches(&mut self) -> Vec<(u64, SearchQuery)> {
        let tasks = self.flyout.shell.take_tasks().into_iter();
        tasks
            .filter_map(
                |t| if let Task::Search { generation, query, .. } = t { Some((generation, query)) } else { None },
            )
            .collect()
    }

    /// Answers the last search.
    fn answer(&mut self, result: Result<SearchPage, Error>) -> SearchQuery {
        let (generation, query) = self.searches().pop().expect("a search");
        self.flyout.finish(Outcome::Search { generation, result });
        self.frame();
        query
    }

    fn node(&self, name: &str) -> Node {
        let found =
            self.flyout.nodes().iter().find(|n| n.name == name && n.kind != Kind::Text && n.kind != Kind::Heading);
        found.unwrap_or_else(|| panic!("no '{name}' in {:?}", self.names())).clone()
    }

    fn names(&self) -> Vec<&str> {
        self.flyout.nodes().iter().map(|n| n.name.as_str()).collect()
    }

    fn shows(&self, name: &str) -> bool {
        self.names().contains(&name)
    }

    fn press(&mut self, at: Point, button: Button) {
        self.flyout.pointer_pressed(at, button, 1, false, &Monospace);
        self.frame();
        self.flyout.pointer_released(at, button, &Monospace);
        self.frame();
    }

    fn click(&mut self, name: &str) {
        let node = self.node(name);
        assert!(!node.visible.is_empty(), "'{name}' is scrolled out of view");
        self.press(node.visible.center(), Button::Left);
    }

    fn key(&mut self, key: Key) -> bool {
        self.keys(key, Modifiers::default())
    }

    fn keys(&mut self, key: Key, modifiers: Modifiers) -> bool {
        let used = self.flyout.key(key, modifiers);
        self.frame();
        used
    }

    fn typed(&mut self, text: &str) {
        self.flyout.typed(text);
        self.frame();
    }

    fn focused(&self) -> String {
        let focus = self.flyout.focus();
        self.flyout.nodes().iter().find(|n| Some(n.id) == focus).map(|n| n.name.clone()).unwrap_or_default()
    }

    /// Opens the first wallpaper with the given tags.
    fn open_details(&mut self, tags: &[&str]) {
        self.click("1000 × 1080");
        let generation = self.flyout.shell.detail.generation();
        let details = WallpaperDetails { tags: tags.iter().map(|t| (*t).to_owned()).collect(), uploader: None };
        self.flyout.finish(Outcome::Details { generation, result: Ok(details) });
        self.frame();
    }
}

const CTRL: Modifiers = Modifiers { ctrl: true, shift: false };
const SHIFT: Modifiers = Modifiers { ctrl: false, shift: true };

#[test]
fn every_state_of_the_feed_is_drawn() {
    let mut d = Driver::opened();
    assert!(d.shows("Loading") && d.flyout.shell.feed.state() == FeedState::Loading);
    d.answer(Err(Error::new(ErrorKind::Network, "")));
    d.click("Retry");
    d.answer(Ok(SearchPage::default()));
    assert!(d.shows("Nothing found") && d.shows("Reset filters"));
    d.click("Refresh");
    d.answer(Ok(d.page(0..24)));
    assert!(d.shows("1000 × 1080") && !d.shows("Nothing found"));
    assert!(d.shows("Refresh") && d.shows("Search wallpapers"));
}

#[test]
fn clicks_select_genres_and_orders() {
    let mut d = Driver::ready();
    d.click("Nature");
    assert_eq!(d.answer(Ok(d.page(0..24))).text.as_deref(), Some("nature"));
    assert_eq!(d.node("Nature").kind, Kind::Radio(true));
    d.click("Hot");
    assert_eq!(d.answer(Ok(d.page(0..24))).sorting, Sorting::Hot);
    assert_eq!(d.node("Hot").kind, Kind::Tab(true));
    d.click("Hot");
    assert!(d.searches().is_empty());
}

#[test]
fn filters_open_and_apply() {
    let mut d = Driver::ready();
    assert!(!d.shows("Ratio"));
    d.click("Filters");
    assert_eq!(d.node("Filters").kind, Kind::Toggle(true));
    d.click("21:9");
    assert_eq!(d.answer(Ok(d.page(0..24))).ratio, Ratio::Ultrawide);
    d.click("4K+");
    assert_eq!(d.answer(Ok(d.page(0..24))).at_least, Some((3840, 2160)));
    d.click("Blue");
    assert_eq!(d.answer(Ok(d.page(0..24))).color, Some("0066cc"));
    d.click("Blue");
    assert_eq!(d.answer(Ok(d.page(0..24))).color, None);
}

#[test]
fn tags_are_excluded_and_removed() {
    let mut d = Driver::ready();
    d.click("Filters");
    d.click("Tag to exclude");
    d.typed("two words");
    d.key(Key::Enter);
    assert!(d.searches().is_empty() && d.node("Tag to exclude").value.as_deref() == Some("two words"));
    d.keys(Key::Letter('A'), CTRL);
    d.typed("Cars");
    d.key(Key::Enter);
    assert_eq!(d.answer(Ok(d.page(0..24))).text.as_deref(), Some("-cars"));
    assert_eq!(d.node("Tag to exclude").value.as_deref(), Some(""));
    d.click("Remove cars");
    assert_eq!(d.answer(Ok(d.page(0..24))).text, None);
    assert!(!d.shows("Remove cars"));
}

#[test]
fn searching_with_the_keyboard() {
    let mut d = Driver::ready();
    assert_eq!(d.focused(), "Search wallpapers");
    d.typed("red ");
    d.typed("fox");
    assert!(d.searches().is_empty(), "only Enter searches");
    d.key(Key::Enter);
    assert_eq!(d.answer(Ok(d.page(0..24))).text.as_deref(), Some("red fox"));
    d.click("Space");
    assert_eq!(d.answer(Ok(d.page(0..24))).text.as_deref(), Some("space"));
    assert_eq!(d.node("Search wallpapers").value.as_deref(), Some(""));
    d.click("Settings");
    d.keys(Key::Letter('K'), CTRL);
    assert_eq!((d.flyout.shell.page(), d.focused().as_str()), (Page::Feed, "Search wallpapers"));
}

#[test]
fn escape_goes_back_then_hides() {
    let mut d = Driver::ready();
    d.click("Settings");
    assert_eq!((d.flyout.shell.page(), d.focused().as_str()), (Page::Settings, "Back"));
    d.key(Key::Escape);
    assert_eq!(d.flyout.shell.page(), Page::Feed);
    assert!(d.flyout.take_requests().is_empty());
    d.key(Key::Escape);
    assert_eq!(d.flyout.take_requests(), [Request::Hide]);
}

#[test]
fn hovering_a_wallpaper_offers_to_set_it() {
    let mut d = Driver::ready();
    assert!(!d.shows("Set as wallpaper"));
    let card = d.node("1001 × 1080").visible.center();
    d.flyout.pointer_moved(card, &Monospace);
    d.frame();
    d.click("Set as wallpaper");
    let Some(Task::Apply { wallpaper, monitor: None, .. }) = d.flyout.shell.take_tasks().pop() else { panic!() };
    assert_eq!((wallpaper.id.as_str(), d.flyout.shell.page()), ("w1", Page::Feed));
    d.flyout.finish(Outcome::Applied { success: true });
    d.frame();
    assert_eq!(d.node("Applied to all displays").kind, Kind::Status);
    assert!(d.scene.wake.is_some(), "the toast hides by itself");
    d.flyout.pointer_left();
    d.frame();
    assert!(!d.shows("Set as wallpaper"));
}

#[test]
fn details_apply_to_a_display() {
    let mut d = Driver::ready();
    d.open_details(&["fog"]);
    assert!(d.shows("1000 × 1080 · 1.0 MB") && d.shows("by unknown · via wallhaven.cc"));
    d.click("Open on wallhaven");
    assert_eq!(d.flyout.take_requests(), [Request::OpenUrl("https://wallhaven.cc/w/w0".into())]);
    d.click("Display 2");
    d.flyout.shell.take_tasks();
    d.click("Set as wallpaper");
    let Some(Task::Apply { monitor: Some(monitor), .. }) = d.flyout.shell.take_tasks().pop() else { panic!() };
    assert_eq!(monitor.id, "2");
    assert!(!d.node("Set as wallpaper").enabled);
    d.flyout.finish(Outcome::Applied { success: true });
    d.frame();
    assert_eq!(d.flyout.shell.page(), Page::Feed);
}

#[test]
fn a_tag_is_excluded_from_its_menu() {
    let mut d = Driver::ready();
    d.open_details(&["fog", "digital art"]);
    let tag = d.node("#digital art").visible.center();
    d.press(tag, Button::Right);
    assert!(!d.node("Only one-word tags can be excluded").enabled);
    d.key(Key::Escape);
    assert_eq!(d.flyout.shell.page(), Page::Detail, "Escape closes the menu first");
    let tag = d.node("#fog").visible.center();
    d.press(tag, Button::Right);
    d.click("Exclude #fog");
    assert_eq!(d.flyout.shell.page(), Page::Feed);
    assert!(d.shows("Excluded #fog"));
    assert_eq!(d.answer(Ok(d.page(0..24))).text.as_deref(), Some("-fog"));
}

#[test]
fn a_click_outside_closes_a_menu_only() {
    let mut d = Driver::ready();
    d.open_details(&["fog"]);
    let tag = d.node("#fog").visible.center();
    d.press(tag, Button::Right);
    d.press(Point { x: 24.0, y: 24.0 }, Button::Left);
    assert_eq!(d.flyout.shell.page(), Page::Detail);
    assert!(d.shows("Back") && !d.shows("Exclude #fog"));
}

#[test]
fn scrolling_loads_more_and_keeps_its_place() {
    let mut d = Driver::ready();
    let middle = Point { x: 180.0, y: 400.0 };
    assert!(d.searches().is_empty());
    d.flyout.wheel(middle, 5.0, false);
    d.frame();
    assert!(d.shows("1003 × 1080") && !d.shows("1000 × 1080"));
    assert!(d.scene.images.len() > 3 && d.scene.images[0].ends_with("w2.jpg"), "{:?}", d.scene.images);
    d.flyout.wheel(middle, 40.0, false);
    d.frame();
    let more = d.page(24..48);
    assert_eq!(d.answer(Ok(more)).page, 2);
    d.key(Key::Escape);
    d.click("Settings");
    d.click("Back");
    assert!(!d.shows("1000 × 1080"), "the feed keeps its place");
    d.click("Latest");
    d.answer(Ok(d.page(0..24)));
    assert!(d.shows("1000 × 1080"), "a new query starts at the top");
}

#[test]
fn a_failed_page_can_be_retried() {
    let mut d = Driver::ready();
    d.flyout.wheel(Point { x: 180.0, y: 400.0 }, 100.0, false);
    d.frame();
    d.answer(Err(Error::new(ErrorKind::Network, "")));
    d.flyout.wheel(Point { x: 180.0, y: 400.0 }, 10.0, false);
    d.frame();
    assert!(d.searches().is_empty());
    d.click("Retry");
    assert_eq!(d.answer(Ok(d.page(24..48))).page, 2);
}

#[test]
fn the_wheel_moves_the_genres_sideways() {
    let mut d = Driver::ready();
    assert!(d.node("Minimal").visible.is_empty());
    let genres = d.node("All").visible.center();
    d.flyout.wheel(genres, 20.0, false);
    d.frame();
    assert!(d.node("All").visible.is_empty());
    d.click("Minimal");
    assert_eq!(d.answer(Ok(d.page(0..24))).text.as_deref(), Some("minimal"));
}

#[test]
fn tab_visits_each_list_once() {
    let mut d = Driver::ready();
    let mut stops = Vec::new();
    for _ in 0..7 {
        d.key(Key::Tab);
        stops.push(d.focused());
    }
    assert_eq!(stops, ["All", "Toplist", "1000 × 1080", "Refresh", "Filters", "Settings", "Search wallpapers"]);
    d.keys(Key::Tab, SHIFT);
    assert_eq!(d.focused(), "Settings");
}

#[test]
fn arrows_move_through_choices_and_cards() {
    let mut d = Driver::ready();
    d.key(Key::Tab);
    d.key(Key::Right);
    assert_eq!(d.answer(Ok(d.page(0..24))).text.as_deref(), Some("nature"));
    assert_eq!(d.focused(), "Nature");
    d.key(Key::Tab);
    d.key(Key::Right);
    assert_eq!(d.answer(Ok(d.page(0..24))).sorting, Sorting::Latest);
    d.key(Key::Tab);
    for _ in 0..5 {
        d.key(Key::Down);
    }
    assert_eq!(d.focused(), "1005 × 1080");
    assert!(!d.node("1005 × 1080").visible.is_empty(), "scrolled into view");
    d.key(Key::Right);
    assert_eq!(d.focused(), "Set as wallpaper");
    d.key(Key::Left);
    d.key(Key::Enter);
    assert_eq!(d.flyout.shell.page(), Page::Detail);
}

#[test]
fn settings_change_through_their_controls() {
    let mut d = Driver::ready();
    d.click("Settings");
    assert!(!d.node("Sketchy").enabled);
    d.click("wallhaven API key");
    d.typed("secret");
    assert_eq!(d.node("wallhaven API key").value, None, "never exposed");
    d.click("Save");
    d.answer(Ok(d.page(0..24)));
    d.click("NSFW");
    assert!(d.answer(Ok(d.page(0..24))).purity.nsfw);
    d.click("Get your API key");
    assert!(matches!(&d.flyout.take_requests()[..], [Request::OpenUrl(url)] if url.contains("wallhaven.cc")));
    d.click("Remove");
    assert!(!d.answer(Ok(d.page(0..24))).purity.nsfw);
    assert!(!d.node("NSFW").enabled);
    d.click("Change");
    assert_eq!(d.flyout.take_requests(), [Request::PickFolder]);
    d.flyout.wheel(Point { x: 180.0, y: 400.0 }, 20.0, false);
    d.frame();
    d.click("Start with Windows");
    assert_eq!(d.node("Start with Windows").kind, Kind::Switch(true));
    d.click("Light");
    assert_eq!(d.flyout.shell.preferences.theme(), Preference::Light);
    d.click("GitHub");
    d.click("License");
    assert_eq!(d.flyout.take_requests().len(), 2);
}

#[test]
fn text_boxes_cut_copy_and_paste() {
    let mut d = Driver::ready();
    d.typed("fox");
    d.keys(Key::Letter('A'), CTRL);
    d.keys(Key::Letter('X'), CTRL);
    assert_eq!(d.flyout.take_requests(), [Request::Copy("fox".into())]);
    d.keys(Key::Letter('V'), CTRL);
    assert_eq!(d.flyout.take_requests(), [Request::Paste]);
    d.flyout.paste("red\npanda\n");
    d.frame();
    assert_eq!(d.node("Search wallpapers").value.as_deref(), Some("red panda"));
    d.keys(Key::Letter('Z'), CTRL);
    assert_eq!(d.node("Search wallpapers").value.as_deref(), Some(""));
    let at = d.node("Search wallpapers").rect.center();
    d.press(at, Button::Right);
    assert!(!d.node("Copy").enabled && d.node("Undo").enabled);
    d.click("Undo");
    assert_eq!(d.node("Search wallpapers").value.as_deref(), Some("fox"));
}

#[test]
fn the_pointer_selects_text() {
    let mut d = Driver::ready();
    d.typed("abcdef");
    let edit = d.node("Search wallpapers").rect;
    // Text starts 36 px into the box; characters are 7 px wide.
    let at = |i: f32| Point { x: edit.x + 36.0 + 7.0 * i, y: edit.center().y };
    d.flyout.pointer_pressed(at(1.0), Button::Left, 1, false, &Monospace);
    d.flyout.pointer_moved(at(4.0), &Monospace);
    d.flyout.pointer_released(at(4.0), Button::Left, &Monospace);
    d.keys(Key::Letter('C'), CTRL);
    assert_eq!(d.flyout.take_requests(), [Request::Copy("bcd".into())]);
    d.flyout.pointer_pressed(at(2.0), Button::Left, 2, false, &Monospace);
    d.keys(Key::Letter('C'), CTRL);
    assert_eq!(d.flyout.take_requests(), [Request::Copy("abcdef".into())]);
}

#[test]
fn a_finger_scrolls_and_taps() {
    let mut d = Driver::ready();
    let at = |y: f32| Point { x: 180.0, y };
    d.flyout.touch_pressed(at(500.0), &Monospace);
    d.flyout.touch_moved(at(300.0), &Monospace);
    d.flyout.touch_released(at(300.0), &Monospace);
    d.frame();
    assert_eq!(d.flyout.shell.page(), Page::Feed, "a drag is not a tap");
    let card = d.node("1001 × 1080");
    assert!(card.rect.y < 250.0);
    d.flyout.touch_pressed(card.visible.center(), &Monospace);
    d.flyout.touch_released(card.visible.center(), &Monospace);
    assert_eq!(d.flyout.shell.page(), Page::Detail);
}

#[test]
fn screen_readers_see_and_use_the_same_controls() {
    let mut d = Driver::ready();
    let tree = d.flyout.access_tree(2.0);
    let ids: Vec<_> = tree.nodes.iter().map(|n| n.0).collect();
    for (_, node) in &tree.nodes {
        assert!(node.children().iter().all(|c| ids.contains(c)));
    }
    assert!(ids.contains(&tree.focus));
    let find = |label: &str| tree.nodes.iter().find(|n| n.1.label() == Some(label)).unwrap();
    let (nature, node) = find("Nature");
    let bounds = node.bounds().unwrap();
    assert_eq!(bounds.x0, f64::from(d.node("Nature").rect.x) * 2.0);
    d.flyout.shell.toast.show("Hello", salter_core::model::ToastKind::Success, std::time::Instant::now());
    d.frame();
    let toast = d.flyout.access_tree(1.0).nodes.into_iter().find(|n| n.1.label() == Some("Hello"));
    assert!(toast.unwrap().1.live().is_some(), "toasts are announced");
    assert!(find("Search wallpapers").1.supports_action(Action::SetValue));
    let search = find("Search wallpapers").0;
    let request = |action, target_node, data| ActionRequest { action, target_tree: TreeId::ROOT, target_node, data };
    d.flyout.access_action(&request(Action::Click, *nature, None));
    assert_eq!(d.searches().pop().unwrap().1.text.as_deref(), Some("nature"));
    d.flyout.access_action(&request(Action::SetValue, search, Some(ActionData::Value("fox".into()))));
    d.frame();
    assert_eq!(d.node("Search wallpapers").value.as_deref(), Some("fox"));
}

#[test]
fn nothing_is_drawn_outside_the_window_and_clips_balance() {
    use crate::{Command, Rect};
    let mut d = Driver::ready();
    d.click("Filters");
    let check = |d: &Driver| {
        let window = Rect::new(0.0, 0.0, WIDTH, HEIGHT);
        let mut depth = 0;
        for command in &d.scene.commands {
            match command {
                Command::PushClip(_) => depth += 1,
                Command::PopClip => depth -= 1,
                Command::Fill { rect, .. } | Command::Stroke { rect, .. } | Command::Image { rect, .. } => {
                    assert!(!rect.clip(window).is_empty(), "{command:?}");
                    // Everything but the background stays clear of the rounded corners.
                    assert!(depth > 0 || *rect == window || rect.x >= 0.0 && rect.right() <= WIDTH, "{command:?}");
                }
                _ => {}
            }
            assert!(depth >= 0);
        }
        assert_eq!(depth, 0);
    };
    check(&d);
    d.open_details(&["a"; 40]);
    check(&d);
    d.click("Back");
    d.click("Settings");
    check(&d);
}

#[test]
fn an_idle_flyout_needs_no_frames() {
    let mut d = Driver::ready();
    d.press(Point { x: 180.0, y: 6.0 }, Button::Left);
    assert!(!d.scene.animating && d.scene.wake.is_none());
}
