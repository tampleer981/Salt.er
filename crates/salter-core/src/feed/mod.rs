//! What the feed can show: genres, filters and excluded tags, and the query they make.

pub mod exclusions;

use crate::strings;
use crate::wallhaven::{Categories, Purity, Ratio, SearchQuery, Sorting};

/// A browsing genre: a wallhaven tag, or a whole category selection.
#[derive(Debug, PartialEq, Eq)]
pub struct Genre {
    /// The user-visible name.
    pub label: &'static str,
    /// The tag searched for, or `None` to search the whole category selection.
    pub tag: Option<&'static str>,
    /// The categories searched.
    pub categories: Categories,
}

const fn tag(label: &'static str, tag: &'static str) -> Genre {
    Genre { label, tag: Some(tag), categories: Categories::GENERAL }
}

/// All genres, in display order; the first one is selected initially and while a search is shown.
pub static GENRES: [Genre; 9] = [
    Genre { label: "All", tag: None, categories: Categories::ALL },
    tag("Nature", "nature"),
    Genre { label: "Anime", tag: None, categories: Categories::ANIME },
    tag("Space", "space"),
    tag("City", "city"),
    tag("Architecture", "architecture"),
    tag("Abstract", "abstract"),
    tag("Cars", "cars"),
    tag("Minimal", "minimal"),
];

/// The colour swatches offered: a name and the wallhaven colour as `rrggbb`.
pub static COLORS: [(&str, &str); 8] = [
    ("Red", "cc0000"),
    ("Orange", "ff6600"),
    ("Yellow", "ffcc33"),
    ("Green", "77cc33"),
    ("Teal", "66cccc"),
    ("Blue", "0066cc"),
    ("Violet", "993399"),
    ("Mono", "999999"),
];

/// The minimum resolution of feed results.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Resolution {
    /// At least the primary monitor's resolution.
    #[default]
    Native,
    /// At least 3840 × 2160.
    Uhd,
    /// No minimum.
    Any,
}

impl Resolution {
    /// All options, in display order.
    pub const ALL: [Self; 3] = [Self::Native, Self::Uhd, Self::Any];

    /// The user-visible name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Native => strings::FILTER_NATIVE,
            Self::Uhd => strings::FILTER_4K,
            Self::Any => strings::FILTER_ANY,
        }
    }
}

/// The user's ratio, resolution and colour filters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Filters {
    /// The aspect ratio.
    pub ratio: Ratio,
    /// The minimum resolution.
    pub resolution: Resolution,
    /// An index into [`COLORS`], or `None` for any colour.
    pub color: Option<usize>,
}

/// Everything that decides what the feed shows, apart from the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    /// An index into [`GENRES`]; ignored while `search` is not blank.
    pub genre: usize,
    /// The submitted search text; searched across general and anime.
    pub search: String,
    /// The result ordering.
    pub sorting: Sorting,
    /// The filters.
    pub filters: Filters,
    /// Tags whose wallpapers are left out.
    pub excluded: Vec<String>,
    /// The purity levels to include.
    pub purity: Purity,
}

impl Selection {
    /// Builds the query for one page. `primary` is the primary monitor's resolution, or `None` when unknown.
    pub fn query(&self, page: u32, seed: Option<&str>, primary: Option<(i32, i32)>) -> SearchQuery {
        let genre = &GENRES[self.genre];
        let search = self.search.trim();
        let (text, categories) =
            if search.is_empty() { (genre.tag, genre.categories) } else { (Some(search), Categories::ALL) };
        SearchQuery {
            text: exclusions::append(text, &self.excluded),
            categories,
            purity: self.purity,
            sorting: self.sorting,
            ratio: self.filters.ratio,
            at_least: self.minimum(primary),
            color: self.filters.color.and_then(|i| COLORS.get(i)).map(|c| c.1),
            page,
            seed: seed.filter(|_| self.sorting == Sorting::Random).map(str::to_owned),
        }
    }

    fn minimum(&self, primary: Option<(i32, i32)>) -> Option<(i32, i32)> {
        let (width, height) = match self.filters.resolution {
            Resolution::Native => primary.filter(|(w, h)| *w > 0 && *h > 0)?,
            Resolution::Uhd => (3840, 2160),
            Resolution::Any => return None,
        };
        let (long, short) = (width.max(height), width.min(height));
        Some(match self.filters.ratio {
            Ratio::Portrait => (short, long),
            Ratio::Wide | Ratio::Ultrawide => (long, short),
            // No ratio constraint: keep the monitor's own orientation.
            Ratio::Any => (width, height),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn selection() -> Selection {
        Selection {
            genre: 0,
            search: String::new(),
            sorting: Sorting::Toplist,
            filters: Filters::default(),
            excluded: vec![],
            purity: Purity::SFW,
        }
    }

    const QHD: Option<(i32, i32)> = Some((2560, 1440));

    #[test]
    fn catalog_order_and_queries() {
        let labels: Vec<_> = GENRES.iter().map(|g| g.label).collect();
        assert_eq!(labels, ["All", "Nature", "Anime", "Space", "City", "Architecture", "Abstract", "Cars", "Minimal"]);
        let nature = Selection { genre: 1, ..selection() }.query(1, None, QHD);
        assert_eq!((nature.text.as_deref(), nature.categories), (Some("nature"), Categories::GENERAL));
        let anime = Selection { genre: 2, ..selection() }.query(1, None, QHD);
        assert_eq!((anime.text, anime.categories), (None, Categories::ANIME));
        let all = selection().query(1, None, QHD);
        assert_eq!((all.text, all.categories), (None, Categories::ALL));
    }

    #[test]
    fn search_overrides_the_genre() {
        let q = Selection { genre: 1, search: "  red fox ".into(), ..selection() }.query(1, None, QHD);
        assert_eq!((q.text.as_deref(), q.categories), (Some("red fox"), Categories::ALL));
        let q = Selection { genre: 1, search: "   ".into(), ..selection() }.query(1, None, QHD);
        assert_eq!(q.text.as_deref(), Some("nature"));
    }

    #[test]
    fn resolution_sets_the_minimum() {
        use Ratio::*;
        let minimum = |resolution, ratio, primary| {
            let filters = Filters { ratio, resolution, color: None };
            Selection { filters, ..selection() }.query(1, None, primary).at_least
        };
        assert_eq!(minimum(Resolution::Native, Any, QHD), QHD);
        assert_eq!(minimum(Resolution::Native, Portrait, QHD), Some((1440, 2560)));
        assert_eq!(minimum(Resolution::Native, Wide, Some((1080, 1920))), Some((1920, 1080)));
        assert_eq!(minimum(Resolution::Native, Any, Some((1080, 1920))), Some((1080, 1920)));
        assert_eq!(minimum(Resolution::Native, Any, None), None);
        assert_eq!(minimum(Resolution::Native, Any, Some((0, 0))), None);
        assert_eq!(minimum(Resolution::Uhd, Any, None), Some((3840, 2160)));
        assert_eq!(minimum(Resolution::Uhd, Portrait, None), Some((2160, 3840)));
        assert_eq!(minimum(Resolution::Any, Any, QHD), None);
    }

    #[test]
    fn only_random_keeps_its_seed() {
        assert_eq!(selection().query(2, Some("x"), None).seed, None);
        let q = Selection { sorting: Sorting::Random, ..selection() }.query(2, Some("x"), None);
        assert_eq!((q.seed.as_deref(), q.page), (Some("x"), 2));
    }

    #[test]
    fn exclusions_follow_the_text() {
        let excluded = vec!["people".to_owned(), "car".to_owned()];
        let text = |genre, search: &str| {
            Selection { genre, search: search.into(), excluded: excluded.clone(), ..selection() }
                .query(1, None, None)
                .text
        };
        assert_eq!(text(1, "").as_deref(), Some("nature -people -car"));
        assert_eq!(text(0, "fox").as_deref(), Some("fox -people -car"));
        assert_eq!(text(0, "").as_deref(), Some("-people -car"));
    }

    #[test]
    fn colors_are_distinct_hex_values() {
        for (i, (_, hex)) in COLORS.iter().enumerate() {
            assert!(hex.len() == 6 && u32::from_str_radix(hex, 16).is_ok());
            assert!(COLORS[..i].iter().all(|c| c.1 != *hex));
        }
        let filters = Filters { color: Some(4), ..Filters::default() };
        assert_eq!(Selection { filters, ..selection() }.query(1, None, None).color, Some("66cccc"));
    }
}
