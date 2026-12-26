/// A wallpaper as listed in search results. Everything in it has been validated (see `json`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wallpaper {
    /// The wallhaven id: ASCII letters and digits only.
    pub id: String,
    /// The wallpaper's page on wallhaven.cc.
    pub page_url: String,
    /// The full-resolution image.
    pub image_url: String,
    /// The large thumbnail.
    pub thumbnail_url: String,
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// File size in bytes.
    pub file_size: u64,
    /// The MIME type, for example `image/jpeg`.
    pub file_type: String,
}

impl Wallpaper {
    /// The dimensions formatted as `width × height`.
    pub fn resolution(&self) -> String {
        format!("{} × {}", self.width, self.height)
    }

    /// The resolution and file size, for example `3840 × 2160 · 4.1 MB`.
    pub fn summary(&self) -> String {
        format!("{} · {}", self.resolution(), crate::format::file_size(self.file_size))
    }

    /// The file extension without a dot: from the MIME type, then the image URL, defaulting to jpg.
    pub fn extension(&self) -> String {
        match self.file_type.as_str() {
            "image/jpeg" => "jpg".to_owned(),
            "image/png" => "png".to_owned(),
            "image/webp" => "webp".to_owned(),
            _ => extension_of(&self.image_url).unwrap_or_else(|| "jpg".to_owned()),
        }
    }
}

fn extension_of(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next()?;
    let (_, extension) = path.rsplit('/').next()?.rsplit_once('.')?;
    ((1..=5).contains(&extension.len()) && extension.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then(|| extension.to_ascii_lowercase())
}

/// One page of search results.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SearchPage {
    /// The wallpapers on this page.
    pub items: Vec<Wallpaper>,
    /// The 1-based page number.
    pub current_page: u32,
    /// The last available page.
    pub last_page: u32,
    /// The seed of a random order, if any.
    pub seed: Option<String>,
}

impl SearchPage {
    /// Whether further pages are available.
    pub fn has_more(&self) -> bool {
        self.current_page < self.last_page
    }
}

/// A wallpaper's tags and uploader.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WallpaperDetails {
    /// The tag names.
    pub tags: Vec<String>,
    /// The uploader's name, if known.
    pub uploader: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::extension_of;

    #[test]
    fn extensions_come_from_the_url_path() {
        assert_eq!(extension_of("https://w.wallhaven.cc/full/a/b.JPG?x=1.gif").as_deref(), Some("jpg"));
        assert_eq!(extension_of("https://w.wallhaven.cc/full/a/b"), None);
        assert_eq!(extension_of("https://w.wallhaven.cc/full/a/b.toolong"), None);
        assert_eq!(extension_of("https://w.wallhaven.cc/full/a/b.j%67"), None);
    }
}
