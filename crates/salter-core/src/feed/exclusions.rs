//! Rules for the tags the user excludes. wallhaven drops results carrying a tag written with a leading minus
//! (`q=nature -people -car`).
//!
//! A tag is kept as one lower-case word of letters a–z, digits, `_` and `-`. Tags with spaces are rejected:
//! wallhaven reads `-digital art` as "exclude digital, search art" and has no quoting, so accepting them would
//! silently search for part of the tag instead.

/// The most tags that can be excluded at once; keeps the search text short.
pub const MAX_COUNT: usize = 10;
/// The longest tag accepted, in characters.
pub const MAX_LENGTH: usize = 32;

/// Normalizes a tag typed or picked by the user, or returns `None` if it cannot be excluded.
pub fn normalize(tag: &str) -> Option<String> {
    let value = tag.trim().trim_start_matches(['#', '-', '+']).trim().to_lowercase();
    let valid = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-';
    ((1..=MAX_LENGTH).contains(&value.len()) && value.bytes().all(valid)).then_some(value)
}

/// Normalizes a list: invalid tags and duplicates are dropped and the rest capped at [`MAX_COUNT`].
pub fn normalize_all<S: AsRef<str>>(tags: impl IntoIterator<Item = S>) -> Vec<String> {
    let mut result = Vec::new();
    for value in tags.into_iter().filter_map(|t| normalize(t.as_ref())) {
        if result.len() < MAX_COUNT && !result.contains(&value) {
            result.push(value);
        }
    }
    result
}

/// Appends the exclusions to a search text as `-tag` terms.
pub fn append(text: Option<&str>, tags: &[String]) -> Option<String> {
    let mut terms: Vec<String> = text.map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned).into_iter().collect();
    terms.extend(normalize_all(tags).into_iter().map(|t| format!("-{t}")));
    (!terms.is_empty()).then(|| terms.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_tags_are_normalized() {
        for (tag, value) in [("People", "people"), (" #car ", "car"), ("--sci-fi", "sci-fi"), ("+a_1", "a_1")] {
            assert_eq!(normalize(tag).as_deref(), Some(value));
        }
        assert!(normalize(&"a".repeat(32)).is_some());
    }

    #[test]
    fn invalid_tags_are_rejected() {
        for tag in ["", " ", "#", "digital art", "кот", "a\"b", "a:b", &"a".repeat(33)] {
            assert_eq!(normalize(tag), None, "{tag}");
        }
    }

    #[test]
    fn lists_are_deduplicated_and_capped() {
        assert_eq!(normalize_all(["B", "a", "b", "x y", "", "a"]), ["b", "a"]);
        assert_eq!(normalize_all((0..20).map(|i| format!("t{i}"))).len(), MAX_COUNT);
    }

    #[test]
    fn exclusions_are_appended_as_minus_terms() {
        let tags = ["people".to_owned(), "Bad tag".to_owned()];
        assert_eq!(append(Some(" fox "), &tags).as_deref(), Some("fox -people"));
        assert_eq!(append(None, &tags).as_deref(), Some("-people"));
        assert_eq!(append(Some("fox"), &[]).as_deref(), Some("fox"));
        assert_eq!(append(None, &[]), None);
    }
}
