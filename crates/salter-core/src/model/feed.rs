use super::Task;
use crate::feed::{Filters, GENRES, Resolution, Selection, exclusions};
use crate::random::{Random, SystemRandom, shuffle};
use crate::strings;
use crate::time::Cancel;
use crate::wallhaven::{Error, ErrorKind, Purity, Ratio, SearchPage, Sorting, Wallpaper};
use std::collections::HashSet;

/// How many leading pages of a sorted feed a refresh shuffles.
pub const MAX_SHUFFLE_PAGES: u32 = 20;

/// What the feed is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeedState {
    /// Nothing has been loaded yet.
    Idle,
    /// The first page is loading.
    Loading,
    /// Wallpapers are shown.
    Ready,
    /// The query has no results.
    Empty,
    /// The first page failed.
    Error,
}

/// The conditions a new query starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Conditions {
    pub purity: Purity,
    pub primary: Option<(i32, i32)>,
}

/// The wallpaper feed: the selection and its endlessly scrolling results.
///
/// Every change of selection starts a new query that cancels the previous one; results of older queries are
/// discarded.
pub struct Feed {
    items: Vec<Wallpaper>,
    ids: HashSet<String>,
    genre: usize,
    sorting: Sorting,
    filters: Filters,
    search: String,
    excluded: Vec<String>,
    /// Whether the filter panel is open.
    pub filters_open: bool,
    state: FeedState,
    error: Option<&'static str>,
    more_failed: bool,
    query: Option<Query>,
    generation: u64,
    random: Box<dyn Random>,
}

/// The fixed parameters and paging state of the current query.
struct Query {
    generation: u64,
    selection: Selection,
    primary: Option<(i32, i32)>,
    cancel: Cancel,
    /// The seed returned by the server.
    seed: Option<String>,
    /// The order a shuffled refresh loads its pages in; empty for the ordinary order.
    order: Vec<u32>,
    page: u32,
    loaded: usize,
    last_page: u32,
    has_more: bool,
    in_flight: bool,
}

impl Query {
    fn next_page(&self) -> u32 {
        self.order.get(self.loaded).copied().unwrap_or(self.page + 1)
    }

    fn task(&mut self) -> Task {
        self.in_flight = true;
        Task::Search {
            generation: self.generation,
            query: self.selection.query(self.next_page(), self.seed.as_deref(), self.primary),
            cancel: self.cancel.clone(),
        }
    }
}

impl Feed {
    /// Creates an idle feed with the stored exclusions.
    pub(super) fn new(excluded: &[String]) -> Self {
        Self {
            items: Vec::new(),
            ids: HashSet::new(),
            genre: 0,
            sorting: Sorting::Toplist,
            filters: Filters::default(),
            search: String::new(),
            excluded: excluded.to_vec(),
            filters_open: false,
            state: FeedState::Idle,
            error: None,
            more_failed: false,
            query: None,
            generation: 0,
            random: Box::new(SystemRandom::new()),
        }
    }

    /// The wallpapers loaded so far, without duplicates.
    pub fn items(&self) -> &[Wallpaper] {
        &self.items
    }

    /// The selected genre, an index into [`GENRES`]; 0 while a search is shown.
    pub fn genre(&self) -> usize {
        self.genre
    }

    /// The result ordering.
    pub fn sorting(&self) -> Sorting {
        self.sorting
    }

    /// The filters.
    pub fn filters(&self) -> Filters {
        self.filters
    }

    /// The excluded tags, in the order they were added.
    pub fn excluded(&self) -> &[String] {
        &self.excluded
    }

    /// What the feed is showing.
    pub fn state(&self) -> FeedState {
        self.state
    }

    /// Why the first or a further page failed.
    pub fn error(&self) -> Option<&'static str> {
        self.error
    }

    /// Whether a further page is loading.
    pub fn is_loading_more(&self) -> bool {
        self.state == FeedState::Ready && self.query.as_ref().is_some_and(|q| q.in_flight)
    }

    /// Whether a further page failed; it then waits for [`Feed::retry_more`].
    pub fn more_failed(&self) -> bool {
        self.more_failed
    }

    /// Identifies the current query; changes when the list starts over.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Starts the current selection over in its usual order.
    pub(super) fn load(&mut self, conditions: Conditions) -> Task {
        self.start(conditions, Vec::new())
    }

    /// Shows the selection in a new random order. Random starts over with a new seed; any other sorting loads its
    /// first pages in a random order, each once, with the wallpapers of each page shuffled too. Before any page
    /// has loaded it is an ordinary load.
    pub(super) fn refresh(&mut self, conditions: Conditions) -> Task {
        let last = self.query.as_ref().filter(|q| q.selection.sorting != Sorting::Random).map_or(0, |q| q.last_page);
        let mut order: Vec<u32> = (1..=last.min(MAX_SHUFFLE_PAGES)).collect();
        shuffle(&mut order, &mut *self.random);
        self.start(conditions, order)
    }

    /// Searches for a text, or shows the current genre when it is blank.
    pub(super) fn submit_search(&mut self, text: &str, conditions: Conditions) -> Task {
        self.search = text.trim().to_owned();
        if !self.search.is_empty() {
            self.genre = 0;
        }
        self.load(conditions)
    }

    /// Shows a genre, dropping any search. `typed` tells whether the search box holds text.
    pub(super) fn select_genre(&mut self, genre: usize, typed: bool, conditions: Conditions) -> Option<Task> {
        if genre >= GENRES.len() || (genre == self.genre && !typed && self.search.is_empty()) {
            return None;
        }
        self.search.clear();
        self.genre = genre;
        Some(self.load(conditions))
    }

    /// Changes the ordering.
    pub(super) fn select_sorting(&mut self, sorting: Sorting, conditions: Conditions) -> Option<Task> {
        (sorting != self.sorting).then(|| {
            self.sorting = sorting;
            self.load(conditions)
        })
    }

    pub(super) fn select_ratio(&mut self, ratio: Ratio, conditions: Conditions) -> Option<Task> {
        self.set_filters(Filters { ratio, ..self.filters }, conditions)
    }

    pub(super) fn select_resolution(&mut self, resolution: Resolution, conditions: Conditions) -> Option<Task> {
        self.set_filters(Filters { resolution, ..self.filters }, conditions)
    }

    /// Filters by a colour, or removes the filter when the selected colour is chosen again.
    pub(super) fn toggle_color(&mut self, color: usize, conditions: Conditions) -> Option<Task> {
        let color = (self.filters.color != Some(color)).then_some(color);
        self.set_filters(Filters { color, ..self.filters }, conditions)
    }

    pub(super) fn set_filters(&mut self, filters: Filters, conditions: Conditions) -> Option<Task> {
        (filters != self.filters).then(|| {
            self.filters = filters;
            self.load(conditions)
        })
    }

    /// Adds an excluded tag. Returns whether it was added; invalid, known and surplus tags are ignored.
    pub(super) fn exclude(&mut self, tag: &str) -> bool {
        let Some(tag) = exclusions::normalize(tag) else { return false };
        let added = self.excluded.len() < exclusions::MAX_COUNT && !self.excluded.contains(&tag);
        if added {
            self.excluded.push(tag);
        }
        added
    }

    /// Removes an excluded tag. Returns whether it was there.
    pub(super) fn include(&mut self, tag: &str) -> bool {
        let count = self.excluded.len();
        self.excluded.retain(|t| t != tag);
        self.excluded.len() != count
    }

    /// Loads the next page, unless it is the last, one is loading or the last attempt failed.
    pub(super) fn load_more(&mut self) -> Option<Task> {
        if self.more_failed { None } else { self.retry_more() }
    }

    /// Loads the next page, also after a failure.
    pub(super) fn retry_more(&mut self) -> Option<Task> {
        let ready = self.state == FeedState::Ready;
        let query = self.query.as_mut().filter(|q| ready && q.has_more && !q.in_flight)?;
        self.more_failed = false;
        self.error = None;
        Some(query.task())
    }

    /// Takes the result of a search. Results of older queries are dropped.
    pub(super) fn finish(&mut self, generation: u64, result: Result<SearchPage, Error>) {
        let Some(query) = self.query.as_mut().filter(|q| q.generation == generation && q.in_flight) else { return };
        query.in_flight = false;
        let first = self.state == FeedState::Loading;
        let page = match result {
            Ok(page) => page,
            Err(error) => {
                self.error = Some(message(error.kind));
                if first {
                    self.state = FeedState::Error;
                } else {
                    self.more_failed = true;
                }
                return;
            }
        };
        query.page = query.next_page();
        query.loaded += 1;
        // A shuffled refresh ends with its last page, the ordinary query when the server says so.
        query.has_more = if query.order.is_empty() { page.has_more() } else { query.loaded < query.order.len() };
        query.last_page = query.last_page.max(page.last_page);
        if page.seed.is_some() {
            query.seed = page.seed;
        }
        let mut items = page.items;
        if !query.order.is_empty() || query.selection.sorting == Sorting::Random {
            shuffle(&mut items, &mut *self.random);
        }
        items.retain(|item| self.ids.insert(item.id.clone()));
        self.items.append(&mut items);
        if first {
            self.state = if self.items.is_empty() { FeedState::Empty } else { FeedState::Ready };
        }
    }

    fn start(&mut self, conditions: Conditions, order: Vec<u32>) -> Task {
        if let Some(previous) = &self.query {
            previous.cancel.cancel();
        }
        self.generation += 1;
        self.items.clear();
        self.ids.clear();
        self.error = None;
        self.more_failed = false;
        self.state = FeedState::Loading;
        self.query
            .insert(Query {
                generation: self.generation,
                selection: Selection {
                    genre: self.genre,
                    search: self.search.clone(),
                    sorting: self.sorting,
                    filters: self.filters,
                    excluded: self.excluded.clone(),
                    purity: conditions.purity,
                },
                primary: conditions.primary,
                cancel: Cancel::new(),
                seed: None,
                order,
                page: 0,
                loaded: 0,
                last_page: 0,
                has_more: false,
                in_flight: false,
            })
            .task()
    }
}

fn message(kind: ErrorKind) -> &'static str {
    match kind {
        ErrorKind::Unauthorized => strings::ERROR_KEY_REJECTED,
        ErrorKind::Network => strings::ERROR_NETWORK,
        ErrorKind::RateLimited => strings::ERROR_RATE_LIMITED,
        _ => strings::ERROR_SERVER,
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::wallhaven::SearchQuery;

    const SFW: Conditions = Conditions { purity: Purity::SFW, primary: Some((1920, 1080)) };

    pub fn wallpaper(id: &str) -> Wallpaper {
        Wallpaper {
            id: id.to_owned(),
            page_url: format!("https://wallhaven.cc/w/{id}"),
            image_url: format!("https://w.wallhaven.cc/full/wallhaven-{id}.jpg"),
            thumbnail_url: format!("https://th.wallhaven.cc/lg/{id}.jpg"),
            width: 3840,
            height: 2160,
            file_size: 4_299_162,
            file_type: "image/jpeg".to_owned(),
        }
    }

    pub fn page(ids: &[&str], current: u32, last: u32) -> SearchPage {
        SearchPage {
            items: ids.iter().map(|id| wallpaper(id)).collect(),
            current_page: current,
            last_page: last,
            seed: None,
        }
    }

    pub fn failure<T>(kind: ErrorKind) -> Result<T, Error> {
        Err(Error::new(kind, "test"))
    }

    fn parts(task: Task) -> (u64, SearchQuery, Cancel) {
        match task {
            Task::Search { generation, query, cancel } => (generation, query, cancel),
            _ => panic!("expected a search"),
        }
    }

    fn ids(feed: &Feed) -> Vec<&str> {
        feed.items().iter().map(|w| w.id.as_str()).collect()
    }

    fn loaded(ids: &[&str], last: u32) -> Feed {
        let mut feed = Feed::new(&[]);
        let (generation, ..) = parts(feed.load(SFW));
        feed.finish(generation, Ok(page(ids, 1, last)));
        feed
    }

    /// Always swaps with the first element, which rotates a list by one.
    struct Rotate;
    impl Random for Rotate {
        fn below(&mut self, _: usize) -> usize {
            0
        }
    }

    #[test]
    fn loading_ends_ready_empty_or_failed() {
        let feed = loaded(&["a", "b"], 1);
        assert_eq!((feed.state(), ids(&feed)), (FeedState::Ready, vec!["a", "b"]));
        assert_eq!(loaded(&[], 1).state(), FeedState::Empty);
        for (kind, text) in [
            (ErrorKind::Unauthorized, strings::ERROR_KEY_REJECTED),
            (ErrorKind::Network, strings::ERROR_NETWORK),
            (ErrorKind::RateLimited, strings::ERROR_RATE_LIMITED),
            (ErrorKind::Server, strings::ERROR_SERVER),
            (ErrorKind::InvalidResponse, strings::ERROR_SERVER),
        ] {
            let mut feed = Feed::new(&[]);
            assert_eq!(feed.state(), FeedState::Idle);
            let (generation, ..) = parts(feed.load(SFW));
            assert_eq!(feed.state(), FeedState::Loading);
            feed.finish(generation, failure(kind));
            assert_eq!((feed.state(), feed.error()), (FeedState::Error, Some(text)));
            feed.load(SFW);
            assert_eq!((feed.state(), feed.error()), (FeedState::Loading, None));
        }
    }

    #[test]
    fn genres_and_searches_replace_each_other() {
        let mut feed = loaded(&["a"], 1);
        assert!(feed.select_genre(0, false, SFW).is_none());
        let (_, query, _) = parts(feed.select_genre(1, false, SFW).unwrap());
        assert_eq!(query.text.as_deref(), Some("nature"));
        let (_, query, _) = parts(feed.submit_search(" fox ", SFW));
        assert_eq!((query.text.as_deref(), feed.genre()), (Some("fox"), 0));
        // Text typed but not submitted, or a submitted search, makes the current genre selectable again.
        let (_, query, _) = parts(feed.select_genre(0, false, SFW).unwrap());
        assert_eq!(query.text, None);
        assert!(feed.select_genre(0, true, SFW).is_some());
        feed.select_genre(1, false, SFW);
        let (_, query, _) = parts(feed.submit_search("  ", SFW));
        assert_eq!((query.text.as_deref(), feed.genre()), (Some("nature"), 1));
    }

    #[test]
    fn sorting_and_filters_reload_from_page_one() {
        let mut feed = loaded(&["a"], 9);
        assert!(feed.select_sorting(Sorting::Toplist, SFW).is_none());
        let (_, query, _) = parts(feed.select_sorting(Sorting::Hot, SFW).unwrap());
        assert_eq!((query.sorting, query.page), (Sorting::Hot, 1));
        assert!(feed.items().is_empty());
        let (_, query, _) = parts(feed.select_ratio(Ratio::Wide, SFW).unwrap());
        assert_eq!(query.ratio, Ratio::Wide);
        let (_, query, _) = parts(feed.select_resolution(Resolution::Uhd, SFW).unwrap());
        assert_eq!(query.at_least, Some((3840, 2160)));
        assert!(feed.select_resolution(Resolution::Uhd, SFW).is_none());
        let (_, query, _) = parts(feed.toggle_color(5, SFW).unwrap());
        assert_eq!(query.color, Some("0066cc"));
        let (_, query, _) = parts(feed.toggle_color(5, SFW).unwrap());
        assert_eq!(query.color, None);
        feed.set_filters(Filters::default(), SFW).unwrap();
        assert_eq!(feed.filters(), Filters::default());
    }

    #[test]
    fn further_pages_are_appended_without_duplicates() {
        let mut feed = loaded(&["a", "b"], 2);
        let (generation, query, _) = parts(feed.load_more().unwrap());
        assert_eq!(query.page, 2);
        assert!(feed.is_loading_more());
        assert!(feed.load_more().is_none(), "one page at a time");
        feed.finish(generation, Ok(page(&["b", "c"], 2, 2)));
        assert_eq!(ids(&feed), ["a", "b", "c"]);
        assert!(!feed.is_loading_more() && feed.load_more().is_none());
    }

    #[test]
    fn nothing_more_loads_before_the_first_page() {
        let mut feed = Feed::new(&[]);
        assert!(feed.load_more().is_none());
        feed.load(SFW);
        assert!(feed.load_more().is_none());
    }

    #[test]
    fn a_failed_page_waits_for_the_user() {
        let mut feed = loaded(&["a"], 3);
        let (generation, ..) = parts(feed.load_more().unwrap());
        feed.finish(generation, failure(ErrorKind::Network));
        assert_eq!((feed.state(), feed.more_failed()), (FeedState::Ready, true));
        assert_eq!((feed.error(), ids(&feed)), (Some(strings::ERROR_NETWORK), vec!["a"]));
        assert!(feed.load_more().is_none());
        let (generation, query, _) = parts(feed.retry_more().unwrap());
        assert_eq!((query.page, feed.more_failed(), feed.error()), (2, false, None));
        feed.finish(generation, Ok(page(&["b"], 2, 3)));
        assert_eq!(ids(&feed), ["a", "b"]);
        let (generation, ..) = parts(feed.load_more().unwrap());
        feed.finish(generation, failure(ErrorKind::Server));
        feed.load(SFW);
        assert!(!feed.more_failed() && feed.error().is_none());
    }

    #[test]
    fn stale_results_are_discarded_and_cancelled() {
        let mut feed = Feed::new(&[]);
        let (old, _, cancel) = parts(feed.load(SFW));
        let (new, ..) = parts(feed.select_genre(1, false, SFW).unwrap());
        assert!(cancel.is_cancelled());
        feed.finish(old, Ok(page(&["stale"], 1, 1)));
        assert_eq!((feed.state(), feed.items().len()), (FeedState::Loading, 0));
        feed.finish(old, failure(ErrorKind::Cancelled));
        assert_eq!(feed.state(), FeedState::Loading);
        feed.finish(new, Ok(page(&["a"], 1, 2)));
        let (more, ..) = parts(feed.load_more().unwrap());
        feed.load(SFW);
        feed.finish(more, Ok(page(&["stale"], 2, 2)));
        assert!(feed.items().is_empty());
    }

    #[test]
    fn refresh_shuffles_the_first_pages() {
        let mut feed = loaded(&["a"], 3);
        feed.random = Box::new(Rotate);
        let mut task = feed.refresh(SFW);
        let mut pages = Vec::new();
        loop {
            let (generation, query, _) = parts(task);
            pages.push(query.page);
            let names = [format!("{}x", query.page), format!("{}y", query.page)];
            feed.finish(generation, Ok(page(&[&names[0], &names[1]], query.page, 3)));
            match feed.load_more() {
                Some(next) => task = next,
                None => break,
            }
        }
        assert_eq!(pages, [2, 3, 1]);
        assert_eq!(ids(&feed), ["2y", "2x", "3y", "3x", "1y", "1x"]);
        let (_, query, _) = parts(feed.load(SFW));
        assert_eq!(query.page, 1);
    }

    #[test]
    fn refresh_covers_at_most_twenty_pages_once() {
        let mut feed = loaded(&["a"], 500);
        let mut task = Some(feed.refresh(SFW));
        let mut pages = HashSet::new();
        while let Some(next) = task {
            let (generation, query, _) = parts(next);
            assert!(pages.insert(query.page));
            feed.finish(generation, Ok(page(&[&query.page.to_string()], query.page, 500)));
            task = feed.load_more();
        }
        assert_eq!(pages, (1..=MAX_SHUFFLE_PAGES).collect());
    }

    #[test]
    fn refresh_before_any_page_is_an_ordinary_load() {
        let mut feed = Feed::new(&[]);
        assert_eq!(parts(feed.refresh(SFW)).1.page, 1);
    }

    #[test]
    fn random_takes_a_new_seed_on_refresh_and_shuffles_pages() {
        let mut feed = Feed::new(&[]);
        feed.random = Box::new(Rotate);
        let (generation, ..) = parts(feed.select_sorting(Sorting::Random, SFW).unwrap());
        let first = SearchPage { seed: Some("s1".into()), ..page(&["a", "b", "c"], 1, 9) };
        feed.finish(generation, Ok(first));
        assert_eq!(ids(&feed), ["b", "c", "a"]);
        let (_, query, _) = parts(feed.load_more().unwrap());
        assert_eq!((query.page, query.seed.as_deref()), (2, Some("s1")));
        let (_, query, _) = parts(feed.refresh(SFW));
        assert_eq!((query.page, query.seed), (1, None));
    }

    #[test]
    fn exclusions_are_limited_and_part_of_the_query() {
        let mut feed = Feed::new(&["people".to_owned()]);
        assert!(!feed.exclude("People") && !feed.exclude("two words"));
        assert!(feed.exclude("#Car"));
        assert_eq!(parts(feed.load(SFW)).1.text.as_deref(), Some("-people -car"));
        assert!(feed.include("people") && !feed.include("people"));
        for i in 0..20 {
            feed.exclude(&format!("tag{i}"));
        }
        assert_eq!(feed.excluded().len(), exclusions::MAX_COUNT);
        feed.set_filters(Filters { color: Some(1), ..Filters::default() }, SFW);
        assert_eq!(feed.excluded().len(), exclusions::MAX_COUNT);
    }
}
