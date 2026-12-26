//! Parsing and validating wallhaven's responses. Ids become file names and API path segments, image URLs are
//! fetched and written to disk, and the page URL is opened in the browser, so anything outside the expected
//! shapes is rejected.

use super::{Error, ErrorKind, SearchPage, Wallpaper, WallpaperDetails};
use serde::Deserialize;

const HOST: &str = "wallhaven.cc";

#[derive(Deserialize)]
struct SearchDto {
    data: Vec<WallpaperDto>,
    meta: MetaDto,
}

#[derive(Deserialize)]
struct MetaDto {
    current_page: u32,
    last_page: u32,
    seed: Option<String>,
}

#[derive(Deserialize)]
struct WallpaperDto {
    id: String,
    url: String,
    path: String,
    dimension_x: u32,
    dimension_y: u32,
    file_size: u64,
    file_type: String,
    thumbs: ThumbsDto,
}

#[derive(Deserialize)]
struct ThumbsDto {
    large: String,
}

#[derive(Deserialize)]
struct DetailsResponseDto {
    data: DetailsDto,
}

#[derive(Deserialize)]
struct DetailsDto {
    #[serde(default)]
    tags: Option<Vec<TagDto>>,
    #[serde(default)]
    uploader: Option<UploaderDto>,
}

#[derive(Deserialize)]
struct TagDto {
    name: String,
}

#[derive(Deserialize)]
struct UploaderDto {
    username: Option<String>,
}

pub(super) fn parse_search(json: &[u8]) -> Result<SearchPage, Error> {
    let dto: SearchDto = serde_json::from_slice(json).map_err(|e| invalid(&e.to_string()))?;
    Ok(SearchPage {
        items: dto.data.into_iter().map(wallpaper).collect::<Result<_, _>>()?,
        current_page: dto.meta.current_page,
        last_page: dto.meta.last_page,
        seed: dto.meta.seed,
    })
}

pub(super) fn parse_details(json: &[u8]) -> Result<WallpaperDetails, Error> {
    let dto: DetailsResponseDto = serde_json::from_slice(json).map_err(|e| invalid(&e.to_string()))?;
    Ok(WallpaperDetails {
        tags: dto.data.tags.unwrap_or_default().into_iter().map(|t| t.name).collect(),
        uploader: dto.data.uploader.and_then(|u| u.username),
    })
}

fn invalid(details: &str) -> Error {
    Error::new(ErrorKind::InvalidResponse, format!("wallhaven returned an unexpected response: {details}"))
}

fn wallpaper(dto: WallpaperDto) -> Result<Wallpaper, Error> {
    if dto.id.is_empty() || !dto.id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(invalid("unexpected wallpaper id"));
    }
    let host = https_host(&dto.url).ok_or_else(|| invalid("expected an https page URL"))?.to_ascii_lowercase();
    if host != HOST && !host.ends_with(&format!(".{HOST}")) {
        return Err(invalid("expected a wallhaven.cc page URL"));
    }
    if https_host(&dto.path).is_none() || https_host(&dto.thumbs.large).is_none() {
        return Err(invalid("expected https image URLs"));
    }
    Ok(Wallpaper {
        id: dto.id,
        page_url: dto.url,
        image_url: dto.path,
        thumbnail_url: dto.thumbs.large,
        width: dto.dimension_x,
        height: dto.dimension_y,
        file_size: dto.file_size,
        file_type: dto.file_type,
    })
}

/// The host of a plain https URL; `None` for other schemes, user names, ports and odd characters.
pub(crate) fn https_host(url: &str) -> Option<&str> {
    let rest = url.get(..8).filter(|s| s.eq_ignore_ascii_case("https://")).map(|_| &url[8..])?;
    let host = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    let valid = |b: u8| b.is_ascii_alphanumeric() || b == b'.' || b == b'-';
    (!host.is_empty()
        && host.bytes().all(valid)
        && url.bytes().all(|b| b.is_ascii_graphic() && b != b'\\' && b != b'"'))
    .then_some(host)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEARCH: &str = include_str!("../../tests/fixtures/search.json");
    const DETAILS: &str = include_str!("../../tests/fixtures/wallpaper.json");

    #[test]
    fn search_pages_are_parsed() {
        let page = parse_search(SEARCH.as_bytes()).unwrap();
        assert!(!page.items.is_empty());
        let json: serde_json::Value = serde_json::from_str(SEARCH).unwrap();
        let first = &json["data"][0];
        assert_eq!(page.items[0].id, first["id"]);
        assert_eq!(page.items[0].image_url, first["path"]);
        assert_eq!(page.items[0].thumbnail_url, first["thumbs"]["large"]);
        assert_eq!(page.items[0].width, first["dimension_x"]);
        assert_eq!(page.last_page, json["meta"]["last_page"]);
        assert_eq!(page.has_more(), page.current_page < page.last_page);
    }

    #[test]
    fn details_have_tags_and_uploader() {
        let details = parse_details(DETAILS.as_bytes()).unwrap();
        let json: serde_json::Value = serde_json::from_str(DETAILS).unwrap();
        assert_eq!(details.tags[0], json["data"]["tags"][0]["name"]);
        assert_eq!(details.uploader.as_deref(), json["data"]["uploader"]["username"].as_str());
        assert_eq!(parse_details(b"{\"data\":{}}").unwrap(), WallpaperDetails::default());
    }

    #[test]
    fn malformed_responses_are_invalid() {
        for json in ["", "{", "null", "{}", "{\"data\":[]}", "{\"data\":[null],\"meta\":{}}"] {
            assert_eq!(parse_search(json.as_bytes()).unwrap_err().kind, ErrorKind::InvalidResponse);
        }
        assert_eq!(parse_details(b"{}").unwrap_err().kind, ErrorKind::InvalidResponse);
    }

    fn with(field: &str, value: &str) -> Result<SearchPage, Error> {
        let mut json: serde_json::Value = serde_json::from_str(SEARCH).unwrap();
        let first = &mut json["data"][0];
        match field {
            "thumb" => first["thumbs"]["large"] = value.into(),
            _ => first[field] = value.into(),
        }
        parse_search(json.to_string().as_bytes())
    }

    #[test]
    fn untrusted_ids_and_urls_are_rejected() {
        for (field, value) in [
            ("id", "../evil"),
            ("id", ""),
            ("id", "abc\n"),
            ("url", "http://wallhaven.cc/w/a"),
            ("url", "https://evil.example/w/a"),
            ("url", "https://wallhaven.cc.evil.example/w/a"),
            ("url", "https://user@wallhaven.cc/w/a"),
            ("url", "https://evil.example\\.wallhaven.cc/"),
            ("path", "file:///c:/windows/x.jpg"),
            ("path", "http://w.wallhaven.cc/a.jpg"),
            ("thumb", "relative.jpg"),
        ] {
            assert_eq!(with(field, value).unwrap_err().kind, ErrorKind::InvalidResponse, "{field}={value}");
        }
        assert!(with("url", "https://www.WALLHAVEN.cc/w/a").is_ok());
    }

    #[test]
    fn extensions_follow_the_mime_type() {
        for (mime, extension) in [("image/jpeg", "jpg"), ("image/png", "png"), ("image/webp", "webp")] {
            assert_eq!(with("file_type", mime).unwrap().items[0].extension(), extension);
        }
    }
}
