use super::detail::Detail;
use super::feed::{Conditions, Feed, FeedState};
use super::settings::{Preferences, SaveFailed, SecretStore, SignInRegistration};
use super::toast::{Toast, ToastKind};
use super::{Outcome, Task};
use crate::feed::{Filters, Resolution, exclusions};
use crate::layout::Monitor;
use crate::settings::{SettingsStore, Theme};
use crate::strings;
use crate::wallhaven::{Purity, Ratio, Sorting};
use std::path::PathBuf;
use std::time::Instant;

/// The screen being shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// The wallpaper feed.
    Feed,
    /// One wallpaper's details.
    Detail,
    /// The settings.
    Settings,
}

/// What the shell asks the platform while handling input.
pub trait Platform {
    /// The attached monitors.
    fn monitors(&self) -> Vec<Monitor>;
    /// The primary monitor's resolution in physical pixels.
    fn primary_resolution(&self) -> Option<(i32, i32)>;
}

/// The whole flyout: navigation between the screens and what connects them.
pub struct Shell {
    /// The feed.
    pub feed: Feed,
    /// The detail screen.
    pub detail: Detail,
    /// The settings screen.
    pub preferences: Preferences,
    /// The toast shown over every screen.
    pub toast: Toast,
    page: Page,
    platform: Box<dyn Platform>,
    tasks: Vec<Task>,
}

impl Shell {
    /// Creates the shell showing an idle feed.
    pub fn new(
        store: SettingsStore,
        secrets: Box<dyn SecretStore>,
        sign_in: Box<dyn SignInRegistration>,
        platform: Box<dyn Platform>,
    ) -> Self {
        let preferences = Preferences::new(store, secrets, sign_in);
        Self {
            feed: Feed::new(preferences.excluded_tags()),
            detail: Detail::default(),
            preferences,
            toast: Toast::default(),
            page: Page::Feed,
            platform,
            tasks: Vec::new(),
        }
    }

    /// The screen being shown.
    pub fn page(&self) -> Page {
        self.page
    }

    /// Takes the work queued since the last call.
    pub fn take_tasks(&mut self) -> Vec<Task> {
        std::mem::take(&mut self.tasks)
    }

    /// Handles the result of a task.
    pub fn finish(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Search { generation, result } => self.feed.finish(generation, result),
            Outcome::Details { generation, result } => self.detail.finish(generation, result),
            Outcome::Applied { success } => self.applied(success),
        }
    }

    /// Loads the feed the first time the flyout is shown.
    pub fn opened(&mut self) {
        if self.feed.state() == FeedState::Idle {
            self.load();
        }
    }

    /// Handles Escape. Returns `false` when the feed is shown already and the window should hide.
    pub fn escape(&mut self) -> bool {
        let handled = self.page != Page::Feed;
        self.back();
        handled
    }

    /// Returns to the feed.
    pub fn back(&mut self) {
        if self.page == Page::Detail {
            self.detail.close();
        }
        self.page = Page::Feed;
    }

    /// Shows the settings.
    pub fn show_settings(&mut self) {
        self.page = Page::Settings;
    }

    /// Shows a wallpaper's details.
    pub fn open_wallpaper(&mut self, index: usize) {
        if let Some(wallpaper) = self.feed.items().get(index).cloned() {
            self.page = Page::Detail;
            let monitors = self.platform.monitors();
            self.tasks.push(self.detail.open(wallpaper, monitors));
        }
    }

    /// Sets a wallpaper of the feed on all displays.
    pub fn quick_apply(&mut self, index: usize) {
        if let Some(wallpaper) = self.feed.items().get(index).cloned() {
            self.tasks.extend(self.detail.quick_apply(wallpaper, self.preferences.download_folder()));
        }
    }

    /// Chooses the display for [`Shell::apply`]; `None` stands for all.
    pub fn select_target(&mut self, target: Option<usize>) {
        self.detail.select_target(target);
    }

    /// Sets the shown wallpaper on the chosen display.
    pub fn apply(&mut self) {
        self.tasks.extend(self.detail.apply(self.preferences.download_folder()));
    }

    fn applied(&mut self, success: bool) {
        let (display, close) = self.detail.applied();
        if !success {
            self.toast(strings::TOAST_FAILED, ToastKind::Error);
            return;
        }
        let message = display.map_or(strings::TOAST_APPLIED_ALL.to_owned(), |d| strings::applied_to(&d));
        self.toast(message, ToastKind::Success);
        // A late result must not leave a screen the user has opened since.
        if close && self.page == Page::Detail {
            self.back();
        }
    }

    fn toast(&mut self, message: impl Into<String>, kind: ToastKind) {
        self.toast.show(message, kind, Instant::now());
    }

    fn conditions(&self) -> Conditions {
        Conditions { purity: self.preferences.purity(), primary: self.platform.primary_resolution() }
    }

    /// Starts the feed over in its usual order.
    pub fn load(&mut self) {
        let task = self.feed.load(self.conditions());
        self.tasks.push(task);
    }

    /// Shows the feed in a new random order.
    pub fn refresh(&mut self) {
        let task = self.feed.refresh(self.conditions());
        self.tasks.push(task);
    }

    /// Searches for a text.
    pub fn submit_search(&mut self, text: &str) {
        let task = self.feed.submit_search(text, self.conditions());
        self.tasks.push(task);
    }

    /// Selects a genre. `typed` tells whether the search box holds text, which the caller clears.
    pub fn select_genre(&mut self, genre: usize, typed: bool) {
        let task = self.feed.select_genre(genre, typed, self.conditions());
        self.tasks.extend(task);
    }

    /// Selects an ordering.
    pub fn select_sorting(&mut self, sorting: Sorting) {
        let task = self.feed.select_sorting(sorting, self.conditions());
        self.tasks.extend(task);
    }

    /// Selects a ratio.
    pub fn select_ratio(&mut self, ratio: Ratio) {
        let task = self.feed.select_ratio(ratio, self.conditions());
        self.tasks.extend(task);
    }

    /// Selects a minimum resolution.
    pub fn select_resolution(&mut self, resolution: Resolution) {
        let task = self.feed.select_resolution(resolution, self.conditions());
        self.tasks.extend(task);
    }

    /// Selects a colour, or clears it when it is selected already.
    pub fn toggle_color(&mut self, color: usize) {
        let task = self.feed.toggle_color(color, self.conditions());
        self.tasks.extend(task);
    }

    /// Restores the default filters; excluded tags stay.
    pub fn reset_filters(&mut self) {
        let task = self.feed.set_filters(Filters::default(), self.conditions());
        self.tasks.extend(task);
    }

    /// Loads the next page when the list nears its end.
    pub fn load_more(&mut self) {
        self.tasks.extend(self.feed.load_more());
    }

    /// Loads a failed page again.
    pub fn retry_more(&mut self) {
        self.tasks.extend(self.feed.retry_more());
    }

    /// Excludes a tag, saves the exclusions and reloads. Returns whether the tag is excluded now, so the box it was
    /// typed in can be cleared.
    pub fn exclude_tag(&mut self, tag: &str) -> bool {
        if self.feed.exclude(tag) {
            self.exclusions_changed();
        }
        exclusions::normalize(tag).is_some_and(|t| self.feed.excluded().contains(&t))
    }

    /// Stops excluding a tag, saves the exclusions and reloads.
    pub fn include_tag(&mut self, tag: &str) {
        if self.feed.include(tag) {
            self.exclusions_changed();
        }
    }

    /// Excludes a tag of the shown wallpaper and returns to the feed, as that wallpaper may be left out now.
    pub fn exclude_tag_from_detail(&mut self, tag: &str) {
        if let Some(tag) = exclusions::normalize(tag) {
            self.toast(strings::tag_excluded(&tag), ToastKind::Success);
            self.exclude_tag(&tag);
            self.back();
        }
    }

    fn exclusions_changed(&mut self) {
        // When saving fails they still apply to this session.
        let _ = self.preferences.set_excluded_tags(self.feed.excluded());
        self.load();
    }

    /// Stores the API key, or removes it when blank. Returns the key to show in the box.
    pub fn set_key(&mut self, key: &str) -> String {
        match self.preferences.set_key(key) {
            Ok(purity) => {
                self.report(purity);
                self.refresh();
            }
            Err(failed) => self.report(Err(failed)),
        }
        self.preferences.key().unwrap_or_default().to_owned()
    }

    /// Changes the purity levels to browse.
    pub fn set_purity(&mut self, purity: Purity) {
        match self.preferences.set_purity(purity) {
            Ok(true) => self.refresh(),
            Ok(false) => {}
            Err(failed) => self.report(Err(failed)),
        }
    }

    /// Changes the theme.
    pub fn set_theme(&mut self, theme: Theme) {
        let result = self.preferences.set_theme(theme);
        self.report(result);
    }

    /// Changes the download folder.
    pub fn set_download_folder(&mut self, folder: PathBuf) {
        let result = self.preferences.set_download_folder(folder);
        self.report(result);
    }

    /// Turns starting at sign-in on or off.
    pub fn set_launch_at_startup(&mut self, enabled: bool) {
        let result = self.preferences.set_launch_at_startup(enabled);
        self.report(result);
    }

    fn report(&mut self, result: Result<(), SaveFailed>) {
        if result.is_err() {
            self.toast(strings::TOAST_SAVE_FAILED, ToastKind::Error);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::feed::tests::{failure, page, wallpaper};
    use super::*;
    use crate::paths::Paths;
    use crate::wallhaven::{ErrorKind, WallpaperDetails};
    use std::io;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<State>>);

    #[derive(Default)]
    struct State {
        key: Option<String>,
        enabled: bool,
        monitors: Vec<Monitor>,
        fail_secrets: bool,
        fail_sign_in: bool,
    }

    impl SecretStore for Fake {
        fn get(&self) -> Option<String> {
            self.0.lock().unwrap().key.clone()
        }
        fn set(&self, key: Option<&str>) -> io::Result<()> {
            let mut state = self.0.lock().unwrap();
            if state.fail_secrets {
                return Err(io::Error::other("no"));
            }
            state.key = key.map(str::to_owned);
            Ok(())
        }
    }

    impl SignInRegistration for Fake {
        fn is_enabled(&self) -> bool {
            self.0.lock().unwrap().enabled
        }
        fn set_enabled(&self, enabled: bool) -> io::Result<()> {
            let mut state = self.0.lock().unwrap();
            if state.fail_sign_in {
                return Err(io::Error::other("no"));
            }
            state.enabled = enabled;
            Ok(())
        }
    }

    impl Platform for Fake {
        fn monitors(&self) -> Vec<Monitor> {
            self.0.lock().unwrap().monitors.clone()
        }
        fn primary_resolution(&self) -> Option<(i32, i32)> {
            Some((2560, 1440))
        }
    }

    struct Fixture {
        dir: tempfile::TempDir,
        fake: Fake,
        shell: Shell,
    }

    impl Fixture {
        fn new(state: State, settings: &str) -> Self {
            let dir = tempfile::tempdir().unwrap();
            let folder = dir.path().join("Salt.er");
            std::fs::create_dir(&folder).unwrap();
            if !settings.is_empty() {
                std::fs::write(folder.join("settings.json"), settings).unwrap();
            }
            let fake = Fake(Arc::new(Mutex::new(state)));
            let shell = Self::shell(&dir, &fake);
            Self { dir, fake, shell }
        }

        fn shell(dir: &tempfile::TempDir, fake: &Fake) -> Shell {
            let paths = Paths::resolve(&dir.path().join("bin"), dir.path(), &dir.path().join("pictures"));
            let store = SettingsStore::open(paths);
            Shell::new(store, Box::new(fake.clone()), Box::new(fake.clone()), Box::new(fake.clone()))
        }

        /// The shell as it would start again.
        fn restarted(&self) -> Shell {
            Self::shell(&self.dir, &self.fake)
        }

        fn break_saving(&self) {
            std::fs::create_dir(self.dir.path().join("Salt.er/settings.json.tmp")).unwrap();
        }

        /// Answers the last queued search with the given ids.
        fn load(&mut self, ids: &[&str]) {
            let generation = match self.shell.take_tasks().pop() {
                Some(Task::Search { generation, .. }) => generation,
                _ => panic!("expected a search"),
            };
            self.shell.finish(Outcome::Search { generation, result: Ok(page(ids, 1, 1)) });
        }

        /// The queries queued since the last call.
        fn searches(&mut self) -> Vec<crate::wallhaven::SearchQuery> {
            let queries = self.shell.take_tasks().into_iter().filter_map(|t| match t {
                Task::Search { query, .. } => Some(query),
                _ => None,
            });
            queries.collect()
        }

        fn toast(&self) -> (&str, ToastKind) {
            assert!(self.shell.toast.is_visible(Instant::now()));
            (self.shell.toast.message(), self.shell.toast.kind())
        }
    }

    fn ready() -> Fixture {
        let mut f = Fixture::new(State::default(), "");
        f.shell.opened();
        f.load(&["a", "b"]);
        f
    }

    fn monitors(count: usize) -> Vec<Monitor> {
        let monitor = |i: usize| Monitor {
            id: format!("m{i}"),
            name: strings::display_name(i),
            width: 1920,
            height: 1080,
            primary: i == 1,
        };
        (1..=count).map(monitor).collect()
    }

    const SAVE_FAILED: (&str, ToastKind) = (strings::TOAST_SAVE_FAILED, ToastKind::Error);

    #[test]
    fn the_feed_loads_once_when_first_opened() {
        let mut f = Fixture::new(State::default(), "");
        assert!(f.searches().is_empty());
        f.shell.opened();
        assert_eq!(f.searches()[0].at_least, Some((2560, 1440)));
        f.shell.opened();
        assert!(f.searches().is_empty());
    }

    #[test]
    fn escape_goes_back_and_then_hides() {
        let mut f = ready();
        assert!(!f.shell.escape());
        f.shell.open_wallpaper(0);
        assert_eq!(f.shell.page(), Page::Detail);
        assert!(f.shell.escape());
        assert_eq!(f.shell.page(), Page::Feed);
        f.shell.show_settings();
        assert!(f.shell.escape());
        assert_eq!(f.shell.page(), Page::Feed);
        f.shell.open_wallpaper(9);
        assert_eq!(f.shell.page(), Page::Feed);
    }

    #[test]
    fn details_are_shown_unless_stale() {
        let mut f = ready();
        f.shell.open_wallpaper(0);
        let Some(Task::Details { generation, id, cancel }) = f.shell.take_tasks().pop() else { panic!() };
        assert_eq!(id, "a");
        assert_eq!(f.shell.detail.wallpaper().unwrap().summary(), "3840 × 2160 · 4.1 MB");
        assert_eq!(f.shell.detail.attribution(), "by unknown · via wallhaven.cc");
        let details = WallpaperDetails { tags: vec!["fog".into()], uploader: Some("ann".into()) };
        f.shell.open_wallpaper(1);
        assert!(cancel.is_cancelled());
        f.shell.finish(Outcome::Details { generation, result: Ok(details.clone()) });
        assert!(f.shell.detail.tags().is_empty());
        let generation = f.shell.detail.generation();
        f.shell.finish(Outcome::Details { generation, result: Ok(details) });
        assert_eq!(f.shell.detail.tags(), ["fog"]);
        assert_eq!(f.shell.detail.attribution(), "by ann · via wallhaven.cc");
        f.shell.open_wallpaper(0);
        assert!(f.shell.detail.tags().is_empty());
        let generation = f.shell.detail.generation();
        f.shell.finish(Outcome::Details { generation, result: failure(ErrorKind::Network) });
        f.shell.apply();
        assert!(f.shell.detail.is_applying());
    }

    #[test]
    fn displays_can_be_chosen_when_there_are_several() {
        let mut f = ready();
        f.fake.0.lock().unwrap().monitors = monitors(1);
        f.shell.open_wallpaper(0);
        assert!(f.shell.detail.monitors().is_empty());
        f.fake.0.lock().unwrap().monitors = monitors(2);
        f.shell.open_wallpaper(0);
        assert_eq!(f.shell.detail.monitors().len(), 2);
        f.shell.select_target(Some(7));
        assert_eq!(f.shell.detail.target(), None);
        f.shell.select_target(Some(1));
        f.shell.take_tasks();
        f.shell.apply();
        let Some(Task::Apply { monitor, folder, wallpaper }) = f.shell.take_tasks().pop() else { panic!() };
        assert_eq!((monitor.unwrap().id.as_str(), wallpaper.id.as_str()), ("m2", "a"));
        assert_eq!(&folder, f.shell.preferences.download_folder());
        f.shell.finish(Outcome::Applied { success: true });
        assert_eq!(f.toast(), ("Applied to Display 2", ToastKind::Success));
        assert_eq!(f.shell.page(), Page::Feed);
        f.shell.open_wallpaper(0);
        assert_eq!(f.shell.detail.target(), None);
    }

    #[test]
    fn a_failed_apply_stays_on_the_details() {
        let mut f = ready();
        f.shell.open_wallpaper(0);
        f.shell.apply();
        f.shell.take_tasks();
        f.shell.apply();
        f.shell.quick_apply(1);
        assert!(f.shell.take_tasks().is_empty(), "one at a time");
        f.shell.finish(Outcome::Applied { success: false });
        assert_eq!(f.toast(), (strings::TOAST_FAILED, ToastKind::Error));
        assert_eq!((f.shell.page(), f.shell.detail.is_applying()), (Page::Detail, false));
    }

    #[test]
    fn a_late_apply_does_not_navigate() {
        let mut f = ready();
        f.shell.open_wallpaper(0);
        f.shell.apply();
        f.shell.open_wallpaper(1);
        f.shell.finish(Outcome::Applied { success: true });
        assert_eq!(f.shell.page(), Page::Detail);
        f.shell.apply();
        f.shell.show_settings();
        f.shell.finish(Outcome::Applied { success: true });
        assert_eq!(f.shell.page(), Page::Settings);
    }

    #[test]
    fn quick_apply_sets_all_displays_from_the_feed() {
        let mut f = ready();
        f.fake.0.lock().unwrap().monitors = monitors(2);
        f.shell.quick_apply(1);
        let Some(Task::Apply { monitor: None, wallpaper, .. }) = f.shell.take_tasks().pop() else { panic!() };
        assert_eq!(wallpaper.id, "b");
        f.shell.finish(Outcome::Applied { success: true });
        assert_eq!(f.toast(), (strings::TOAST_APPLIED_ALL, ToastKind::Success));
        assert_eq!(f.shell.page(), Page::Feed);
    }

    #[test]
    fn excluded_tags_are_saved_and_reload_the_feed() {
        let mut f = Fixture::new(State::default(), r#"{ "theme": "Dark", "excludedTags": ["people"] }"#);
        assert_eq!(f.shell.feed.excluded(), ["people"]);
        assert!(f.shell.exclude_tag("Car") && f.searches().len() == 1);
        assert!(f.shell.exclude_tag("car") && f.searches().is_empty());
        assert!(!f.shell.exclude_tag("two words") && f.searches().is_empty());
        let restarted = f.restarted();
        assert_eq!(restarted.feed.excluded(), ["people", "car"]);
        assert_eq!(restarted.preferences.theme(), Theme::Dark);
        f.shell.include_tag("people");
        assert_eq!(f.searches()[0].text.as_deref(), Some("-car"));
        assert_eq!(f.restarted().feed.excluded(), ["car"]);
        f.break_saving();
        assert!(f.shell.exclude_tag("cat"));
        assert_eq!(f.searches()[0].text.as_deref(), Some("-car -cat"));
    }

    #[test]
    fn excluding_from_the_details_returns_to_the_feed() {
        let mut f = ready();
        f.shell.open_wallpaper(0);
        f.shell.exclude_tag_from_detail("digital art");
        assert_eq!(f.shell.page(), Page::Detail);
        f.shell.exclude_tag_from_detail("Fog");
        assert_eq!((f.shell.page(), f.toast().0), (Page::Feed, "Excluded #fog"));
        assert_eq!(f.searches().pop().unwrap().text.as_deref(), Some("-fog"));
    }

    #[test]
    fn purity_needs_a_key() {
        let both = Purity { sketchy: true, nsfw: true };
        let mut f = Fixture::new(State::default(), r#"{ "purity": "Sfw, Sketchy" }"#);
        assert_eq!(f.shell.preferences.purity(), Purity::SFW);
        f.shell.set_purity(both);
        assert!(f.searches().is_empty());
        assert_eq!(f.shell.set_key("  "), "");
        f.searches();
        assert_eq!(f.shell.set_key(" secret "), "secret");
        assert_eq!(f.fake.get().as_deref(), Some("secret"));
        assert_eq!(f.searches().len(), 1);
        assert_eq!(f.shell.preferences.purity(), Purity::SFW, "the stored purity was reset at startup");
        f.shell.set_purity(both);
        assert_eq!(f.searches()[0].purity, both);
        assert_eq!(f.restarted().preferences.purity(), both);
        assert_eq!(f.shell.set_key(""), "");
        assert_eq!(f.searches()[0].purity, Purity::SFW);
        assert_eq!((f.fake.get(), f.restarted().preferences.purity()), (None, Purity::SFW));
    }

    #[test]
    fn a_key_that_cannot_be_stored_stays_as_it_was() {
        let state = State { key: Some("old".into()), fail_secrets: true, ..State::default() };
        let mut f = Fixture::new(state, "");
        for key in ["new", ""] {
            assert_eq!(f.shell.set_key(key), "old");
            assert_eq!(f.toast(), SAVE_FAILED);
            assert!(f.searches().is_empty());
        }
    }

    #[test]
    fn a_removed_key_reloads_even_if_the_purity_is_not_saved() {
        let state = State { key: Some("old".into()), ..State::default() };
        let mut f = Fixture::new(state, r#"{ "purity": "Sfw, Nsfw" }"#);
        assert!(f.shell.preferences.purity().nsfw);
        f.break_saving();
        assert_eq!(f.shell.set_key(""), "");
        assert_eq!(f.toast(), SAVE_FAILED);
        assert_eq!(f.searches()[0].purity, Purity::SFW);
        f.shell.set_purity(Purity { sketchy: true, nsfw: false });
        assert_eq!(f.shell.preferences.purity(), Purity::SFW);
    }

    #[test]
    fn settings_are_saved_at_once() {
        let mut f = Fixture::new(State::default(), "");
        f.shell.set_theme(Theme::Light);
        f.shell.set_download_folder("/walls".into());
        f.shell.set_launch_at_startup(true);
        assert!(f.fake.is_enabled());
        let restarted = f.restarted();
        assert_eq!(restarted.preferences.theme(), Theme::Light);
        assert_eq!(restarted.preferences.download_folder(), &PathBuf::from("/walls"));
        assert!(restarted.preferences.launch_at_startup());
        assert!(!f.shell.toast.is_visible(Instant::now()));
    }

    #[test]
    fn failed_saves_keep_the_old_values() {
        let mut f = Fixture::new(State::default(), "");
        let folder = f.shell.preferences.download_folder().clone();
        f.break_saving();
        f.shell.set_theme(Theme::Light);
        assert_eq!((f.shell.preferences.theme(), f.toast()), (Theme::System, SAVE_FAILED));
        f.shell.set_download_folder("/walls".into());
        assert_eq!(f.shell.preferences.download_folder(), &folder);
        f.shell.set_launch_at_startup(true);
        assert!(!f.shell.preferences.launch_at_startup() && !f.fake.is_enabled(), "rolled back");
        f.fake.0.lock().unwrap().fail_sign_in = true;
        f.shell.set_launch_at_startup(true);
        assert!(!f.shell.preferences.launch_at_startup());
    }

    #[test]
    fn wallpapers_keep_their_details_until_the_next_one() {
        let mut f = ready();
        assert!(f.shell.detail.wallpaper().is_none());
        f.shell.apply();
        assert!(f.shell.take_tasks().is_empty(), "nothing is open");
        f.shell.open_wallpaper(0);
        f.shell.back();
        assert_eq!(f.shell.detail.wallpaper(), Some(&wallpaper("a")), "still drawn while the screen fades");
    }
}
