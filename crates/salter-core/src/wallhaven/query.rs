use std::fmt::Write;

/// The categories to search. wallhaven's "people" category is intentionally not supported.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Categories {
    /// The general category.
    pub general: bool,
    /// The anime category.
    pub anime: bool,
}

impl Categories {
    /// General and anime.
    pub const ALL: Self = Self { general: true, anime: true };
    /// General only.
    pub const GENERAL: Self = Self { general: true, anime: false };
    /// Anime only.
    pub const ANIME: Self = Self { general: false, anime: true };
}

/// The purity levels to include. SFW is always included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Purity {
    /// Whether sketchy wallpapers are included; needs an API key.
    pub sketchy: bool,
    /// Whether NSFW wallpapers are included; needs an API key.
    pub nsfw: bool,
}

impl Purity {
    /// Safe for work only.
    pub const SFW: Self = Self { sketchy: false, nsfw: false };
}

/// The result ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sorting {
    /// Most popular over the last month.
    Toplist,
    /// Most recently added.
    Latest,
    /// Currently hot.
    Hot,
    /// Random order, stable for a given seed.
    Random,
}

impl Sorting {
    /// All orderings, in display order.
    pub const ALL: [Self; 4] = [Self::Toplist, Self::Latest, Self::Hot, Self::Random];

    /// The user-visible name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Toplist => "Toplist",
            Self::Latest => "Latest",
            Self::Hot => "Hot",
            Self::Random => "Random",
        }
    }
}

/// An aspect ratio filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Ratio {
    /// No ratio filter.
    #[default]
    Any,
    /// 16:9.
    Wide,
    /// 21:9.
    Ultrawide,
    /// 9:16.
    Portrait,
}

impl Ratio {
    /// All ratios, in display order.
    pub const ALL: [Self; 4] = [Self::Any, Self::Wide, Self::Ultrawide, Self::Portrait];

    /// The user-visible name.
    pub fn label(self) -> &'static str {
        match self {
            Self::Any => crate::strings::FILTER_ANY,
            Self::Wide => "16:9",
            Self::Ultrawide => "21:9",
            Self::Portrait => "9:16",
        }
    }
}

/// A wallhaven search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchQuery {
    /// Free text, or `None`.
    pub text: Option<String>,
    /// The categories to include.
    pub categories: Categories,
    /// The purity levels to include.
    pub purity: Purity,
    /// The result ordering.
    pub sorting: Sorting,
    /// The aspect ratio filter.
    pub ratio: Ratio,
    /// The minimum resolution, or `None`.
    pub at_least: Option<(i32, i32)>,
    /// Hex colour without `#`, or `None`.
    pub color: Option<&'static str>,
    /// The 1-based page number.
    pub page: u32,
    /// The seed of a random order.
    pub seed: Option<String>,
}

impl SearchQuery {
    /// Builds the relative URL, such as `search?q=nature&categories=100&purity=100&sorting=hot&page=1`.
    pub fn to_url(&self) -> String {
        let bit = |set: bool| if set { '1' } else { '0' };
        let mut url = String::from("search?");
        if let Some(text) = self.text.as_deref().filter(|t| !t.trim().is_empty()) {
            let _ = write!(url, "q={}&", escape(text));
        }
        // The third category digit is "people", which is always off.
        let _ = write!(
            url,
            "categories={}{}0&purity=1{}{}&sorting={}",
            bit(self.categories.general),
            bit(self.categories.anime),
            bit(self.purity.sketchy),
            bit(self.purity.nsfw),
            match self.sorting {
                Sorting::Toplist => "toplist&topRange=1M",
                Sorting::Latest => "date_added",
                Sorting::Hot => "hot",
                Sorting::Random => "random",
            }
        );
        url.push_str(match self.ratio {
            Ratio::Any => "",
            Ratio::Wide => "&ratios=16x9",
            Ratio::Ultrawide => "&ratios=21x9",
            Ratio::Portrait => "&ratios=9x16",
        });
        if let Some((width, height)) = self.at_least {
            let _ = write!(url, "&atleast={width}x{height}");
        }
        if let Some(color) = self.color {
            let _ = write!(url, "&colors={color}");
        }
        if let (Sorting::Random, Some(seed)) = (self.sorting, self.seed.as_deref().filter(|s| !s.is_empty())) {
            let _ = write!(url, "&seed={}", escape(seed));
        }
        let _ = write!(url, "&page={}", self.page);
        url
    }
}

/// Percent-encodes everything but unreserved characters (RFC 3986).
pub(super) fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            escaped.push(char::from(byte));
        } else {
            let _ = write!(escaped, "%{byte:02X}");
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    fn query(sorting: Sorting) -> SearchQuery {
        SearchQuery {
            text: None,
            categories: Categories::GENERAL,
            purity: Purity::SFW,
            sorting,
            ratio: Ratio::Any,
            at_least: None,
            color: None,
            page: 1,
            seed: None,
        }
    }

    #[test]
    fn toplist_with_text() {
        let q = SearchQuery { text: Some("nature".into()), ..query(Sorting::Toplist) };
        assert_eq!(q.to_url(), "search?q=nature&categories=100&purity=100&sorting=toplist&topRange=1M&page=1");
    }

    #[test]
    fn only_the_toplist_has_a_range() {
        let q = SearchQuery { categories: Categories::ALL, page: 3, ..query(Sorting::Latest) };
        assert_eq!(q.to_url(), "search?categories=110&purity=100&sorting=date_added&page=3");
        assert_eq!(query(Sorting::Hot).to_url(), "search?categories=100&purity=100&sorting=hot&page=1");
    }

    #[test]
    fn seeds_are_only_sent_for_random() {
        let q = SearchQuery { seed: Some("aB3".into()), page: 2, ..query(Sorting::Random) };
        assert_eq!(q.to_url(), "search?categories=100&purity=100&sorting=random&seed=aB3&page=2");
        assert!(!SearchQuery { sorting: Sorting::Hot, ..q }.to_url().contains("seed"));
        assert!(!query(Sorting::Random).to_url().contains("seed"));
    }

    #[test]
    fn filters_come_in_the_documented_order() {
        let q = SearchQuery {
            categories: Categories::ANIME,
            purity: Purity { sketchy: true, nsfw: false },
            ratio: Ratio::Ultrawide,
            at_least: Some((3840, 2160)),
            color: Some("66cccc"),
            ..query(Sorting::Hot)
        };
        assert_eq!(
            q.to_url(),
            "search?categories=010&purity=110&sorting=hot&ratios=21x9&atleast=3840x2160&colors=66cccc&page=1"
        );
        assert!(SearchQuery { ratio: Ratio::Wide, ..query(Sorting::Hot) }.to_url().contains("ratios=16x9"));
        assert!(SearchQuery { ratio: Ratio::Portrait, ..query(Sorting::Hot) }.to_url().contains("ratios=9x16"));
    }

    #[test]
    fn text_is_encoded_and_blank_text_left_out() {
        let q = SearchQuery { text: Some("чай & кофе -x".into()), ..query(Sorting::Hot) };
        assert!(q.to_url().starts_with("search?q=%D1%87%D0%B0%D0%B9%20%26%20%D0%BA%D0%BE%D1%84%D0%B5%20-x&"));
        let q = SearchQuery { text: Some("  ".into()), ..query(Sorting::Hot) };
        assert!(q.to_url().starts_with("search?categories"));
    }
}
