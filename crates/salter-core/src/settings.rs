//! The user's settings and where they are stored.

use crate::feed::exclusions;
use crate::paths::Paths;
use crate::wallhaven::Purity;
use serde::{Deserialize, Deserializer, Serialize, de};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// The app theme the user prefers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    /// Follow the Windows app theme.
    #[default]
    System,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

/// The persisted settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    /// The folder wallpapers are downloaded to.
    pub download_folder: PathBuf,
    /// Whether the app starts when the user signs in.
    pub launch_at_startup: bool,
    /// The preferred theme.
    pub theme: Theme,
    /// The purity levels to browse.
    pub purity: Purity,
    /// The tags whose wallpapers the feed leaves out.
    pub excluded_tags: Vec<String>,
}

impl Settings {
    /// The settings used before the user changes anything.
    pub fn defaults(paths: &Paths) -> Self {
        Self {
            download_folder: paths.default_downloads().to_owned(),
            launch_at_startup: false,
            theme: Theme::System,
            purity: Purity::SFW,
            excluded_tags: Vec::new(),
        }
    }
}

/// Keeps the settings in a JSON file, compatible with every earlier version of the app.
///
/// Missing, unknown or out-of-range values fall back to their defaults. A file that cannot be parsed is renamed to
/// `settings.json.bak` and the defaults are used. Saving writes a temporary file and then replaces the settings
/// file, so a crash never leaves a half-written one.
pub struct SettingsStore {
    paths: Paths,
    file: PathBuf,
    current: Settings,
    /// False while the file exists but could not be read; it is read again before the next save.
    loaded: bool,
}

impl SettingsStore {
    /// Loads the settings. Never fails: an unreadable file yields the defaults and is left untouched.
    pub fn open(paths: Paths) -> Self {
        let file = paths.settings_file();
        let (current, loaded) = load(&file, &paths);
        Self { paths, file, current, loaded }
    }

    /// The current settings.
    pub fn get(&self) -> &Settings {
        &self.current
    }

    /// Changes the settings and saves them. When saving fails nothing changes.
    pub fn update(&mut self, change: impl FnOnce(&mut Settings)) -> io::Result<()> {
        if !self.loaded {
            // Another program held the file at startup; do not replace what it holds with the defaults.
            let (current, loaded) = load(&self.file, &self.paths);
            if !loaded {
                return Err(io::Error::other("the settings file cannot be read"));
            }
            (self.current, self.loaded) = (current, true);
        }
        let mut next = self.current.clone();
        change(&mut next);
        save(&self.file, &next, &self.paths)?;
        self.current = next;
        Ok(())
    }
}

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct Dto {
    download_folder: Option<String>,
    launch_at_startup: Option<bool>,
    #[serde(deserialize_with = "read_theme")]
    theme: Option<String>,
    #[serde(deserialize_with = "read_purity")]
    purity: Option<String>,
    excluded_tags: Option<Vec<Option<String>>>,
}

const THEMES: [(&str, Theme); 3] = [("System", Theme::System), ("Light", Theme::Light), ("Dark", Theme::Dark)];

#[derive(Deserialize)]
#[serde(untagged)]
enum NameOrNumber {
    Name(String),
    Number(i64),
}

/// Reads an enum name in any case, or its number; numbers out of range count as missing.
fn read_theme<'de, D: Deserializer<'de>>(source: D) -> Result<Option<String>, D::Error> {
    match Option::deserialize(source)? {
        None => Ok(None),
        Some(NameOrNumber::Number(n)) => {
            Ok(usize::try_from(n).ok().and_then(|i| THEMES.get(i)).map(|t| t.0.to_owned()))
        }
        Some(NameOrNumber::Name(name)) => {
            let theme = THEMES.iter().find(|t| t.0.eq_ignore_ascii_case(name.trim()));
            theme.map(|t| Some(t.0.to_owned())).ok_or_else(|| de::Error::custom("unknown theme"))
        }
    }
}

/// Reads purity flags as names ("Sfw, Sketchy") or their sum (3); sums out of range count as missing.
fn read_purity<'de, D: Deserializer<'de>>(source: D) -> Result<Option<String>, D::Error> {
    let bits = match Option::deserialize(source)? {
        None => return Ok(None),
        Some(NameOrNumber::Number(n)) => n,
        Some(NameOrNumber::Name(names)) => {
            let mut bits = 0;
            for name in names.split(',') {
                bits |= match name.trim().to_ascii_lowercase().as_str() {
                    "sfw" => 1,
                    "sketchy" => 2,
                    "nsfw" => 4,
                    _ => return Err(de::Error::custom("unknown purity")),
                };
            }
            bits
        }
    };
    if !(1..=7).contains(&bits) {
        return Ok(None);
    }
    Ok(Some(purity_names(Purity { sketchy: bits & 2 != 0, nsfw: bits & 4 != 0 })))
}

fn purity_names(purity: Purity) -> String {
    let mut names = String::from("Sfw");
    if purity.sketchy {
        names.push_str(", Sketchy");
    }
    if purity.nsfw {
        names.push_str(", Nsfw");
    }
    names
}

fn load(file: &Path, paths: &Paths) -> (Settings, bool) {
    let defaults = Settings::defaults(paths);
    let bytes = match fs::read(file) {
        Ok(bytes) => bytes,
        Err(e) => return (defaults, e.kind() == io::ErrorKind::NotFound),
    };
    // Some editors add a byte order mark.
    let json = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
    // An object only: serde would also fill the fields from an array, by position.
    let object = serde_json::from_slice::<serde_json::Value>(json).ok().filter(serde_json::Value::is_object);
    let Some(dto) = object.and_then(|value| serde_json::from_value::<Dto>(value).ok()) else {
        let _ = fs::rename(file, with_suffix(file, ".bak"));
        return (defaults, true);
    };
    let settings = Settings {
        download_folder: dto
            .download_folder
            .filter(|f| !f.trim().is_empty())
            .map_or(defaults.download_folder, |f| paths.from_stored(Path::new(&f))),
        launch_at_startup: dto.launch_at_startup.unwrap_or(false),
        theme: dto.theme.and_then(|name| THEMES.iter().find(|t| t.0 == name)).map_or(Theme::System, |t| t.1),
        purity: dto.purity.map_or(Purity::SFW, |p| Purity { sketchy: p.contains("Sketchy"), nsfw: p.contains("Nsfw") }),
        excluded_tags: exclusions::normalize_all(dto.excluded_tags.unwrap_or_default().into_iter().flatten()),
    };
    (settings, true)
}

fn save(file: &Path, settings: &Settings, paths: &Paths) -> io::Result<()> {
    let dto = Dto {
        download_folder: Some(paths.to_stored(&settings.download_folder).to_string_lossy().into_owned()),
        launch_at_startup: Some(settings.launch_at_startup),
        theme: THEMES.iter().find(|t| t.1 == settings.theme).map(|t| t.0.to_owned()),
        purity: Some(purity_names(settings.purity)),
        excluded_tags: Some(settings.excluded_tags.iter().cloned().map(Some).collect()),
    };
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    let temp = with_suffix(file, ".tmp");
    let mut writer = fs::File::create(&temp)?;
    writer.write_all(&serde_json::to_vec_pretty(&dto)?)?;
    writer.sync_all()?;
    drop(writer);
    fs::rename(&temp, file)
}

fn with_suffix(file: &Path, suffix: &str) -> PathBuf {
    let mut name = file.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::PORTABLE_MARKER;

    struct Fixture {
        dir: tempfile::TempDir,
        paths: Paths,
    }

    impl Fixture {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let paths = Paths::resolve(&dir.path().join("bin"), dir.path(), &dir.path().join("pictures"));
            Self { dir, paths }
        }

        fn with(json: &str) -> Self {
            let fixture = Self::new();
            fs::create_dir_all(fixture.file().parent().unwrap()).unwrap();
            fs::write(fixture.file(), json).unwrap();
            fixture
        }

        fn file(&self) -> PathBuf {
            self.paths.settings_file()
        }

        fn load(&self) -> Settings {
            SettingsStore::open(self.paths.clone()).get().clone()
        }

        fn defaults(&self) -> Settings {
            Settings::defaults(&self.paths)
        }
    }

    #[test]
    fn a_missing_file_yields_the_defaults() {
        let f = Fixture::new();
        let settings = f.load();
        assert_eq!(settings, f.defaults());
        assert_eq!(settings.download_folder, f.dir.path().join("pictures").join("Salt.er"));
        assert!(!settings.launch_at_startup && settings.theme == Theme::System && settings.purity == Purity::SFW);
    }

    #[test]
    fn values_survive_a_round_trip() {
        let f = Fixture::new();
        let mut store = SettingsStore::open(f.paths.clone());
        store
            .update(|s| {
                s.download_folder = f.dir.path().join("walls");
                s.launch_at_startup = true;
                s.theme = Theme::Dark;
                s.purity = Purity { sketchy: true, nsfw: true };
                s.excluded_tags = vec!["people".into(), "car".into()];
            })
            .unwrap();
        assert_eq!(&f.load(), store.get());
        let json: serde_json::Value = serde_json::from_slice(&fs::read(f.file()).unwrap()).unwrap();
        assert_eq!(json["theme"], "Dark");
        assert_eq!(json["purity"], "Sfw, Sketchy, Nsfw");
        assert_eq!(json["launchAtStartup"], true);
        assert_eq!(json["excludedTags"], serde_json::json!(["people", "car"]));
        assert!(!with_suffix(&f.file(), ".tmp").exists());
    }

    #[test]
    fn a_file_written_by_the_first_version_loads() {
        let json =
            r#"{ "downloadFolder": "/walls", "launchAtStartup": false, "theme": "Dark", "purity": "Sfw, Nsfw" }"#;
        let settings = Fixture::with(json).load();
        assert_eq!(settings.download_folder, Path::new("/walls"));
        assert_eq!(settings.theme, Theme::Dark);
        assert_eq!(settings.purity, Purity { sketchy: false, nsfw: true });
        assert!(settings.excluded_tags.is_empty());
    }

    #[test]
    fn corrupt_files_are_backed_up() {
        for json in
            ["", "{ not json", "null", "[]", r#"{"theme":"Blue"}"#, r#"{"purity":"Sfw, x"}"#, r#"{"excludedTags":"a"}"#]
        {
            let f = Fixture::with(json);
            fs::write(with_suffix(&f.file(), ".bak"), "older").unwrap();
            assert_eq!(f.load(), f.defaults(), "{json}");
            assert!(!f.file().exists());
            assert_eq!(fs::read_to_string(with_suffix(&f.file(), ".bak")).unwrap(), json);
        }
    }

    #[test]
    fn missing_and_odd_values_fall_back_one_by_one() {
        let f = Fixture::with(r#"{ "theme": "dark", "futureOption": [1, 2], "downloadFolder": "  ", "purity": 8 }"#);
        assert_eq!(f.load(), Settings { theme: Theme::Dark, ..f.defaults() });
        assert_eq!(Fixture::with(r#"{ "theme": 9, "purity": 0 }"#).load().theme, Theme::System);
        assert_eq!(Fixture::with(r#"{ "purity": 3 }"#).load().purity, Purity { sketchy: true, nsfw: false });
    }

    #[test]
    fn a_byte_order_mark_is_skipped() {
        let f = Fixture::with("\u{feff}{ \"theme\": \"Light\" }");
        assert_eq!(f.load().theme, Theme::Light);
        assert!(f.file().exists());
    }

    #[test]
    fn invalid_excluded_tags_are_dropped() {
        let f = Fixture::with(r#"{ "excludedTags": [" People ", "people", null, "", "digital art", "car"] }"#);
        assert_eq!(f.load().excluded_tags, ["people", "car"]);
        assert!(Fixture::with(r#"{ "excludedTags": null }"#).load().excluded_tags.is_empty());
    }

    #[test]
    fn a_failed_save_changes_nothing() {
        let f = Fixture::with(r#"{ "theme": "Light" }"#);
        let mut store = SettingsStore::open(f.paths.clone());
        // Writes go to settings.json.tmp first; a folder of that name makes them fail.
        fs::create_dir(with_suffix(&f.file(), ".tmp")).unwrap();
        assert!(store.update(|s| s.theme = Theme::Dark).is_err());
        assert_eq!(store.get().theme, Theme::Light);
        assert_eq!(f.load().theme, Theme::Light);
    }

    #[test]
    fn an_unreadable_file_is_never_replaced() {
        let f = Fixture::new();
        fs::create_dir_all(f.file()).unwrap();
        let mut store = SettingsStore::open(f.paths.clone());
        assert_eq!(store.get(), &f.defaults());
        assert!(store.update(|s| s.theme = Theme::Dark).is_err());
        assert!(f.file().is_dir());
        // Readable again: the stored values win over the defaults.
        fs::remove_dir(f.file()).unwrap();
        fs::write(f.file(), r#"{ "launchAtStartup": true }"#).unwrap();
        store.update(|s| s.theme = Theme::Dark).unwrap();
        assert!(store.get().launch_at_startup && store.get().theme == Theme::Dark);
    }

    #[test]
    fn a_portable_copy_can_be_moved() {
        let dir = tempfile::tempdir().unwrap();
        let (old, new) = (dir.path().join("old"), dir.path().join("new"));
        fs::create_dir(&old).unwrap();
        fs::write(old.join(PORTABLE_MARKER), "").unwrap();
        let resolve = |exe: &Path| Paths::resolve(exe, &dir.path().join("local"), &dir.path().join("pictures"));
        SettingsStore::open(resolve(&old)).update(|s| s.theme = Theme::Dark).unwrap();
        fs::rename(&old, &new).unwrap();
        let settings = SettingsStore::open(resolve(&new)).get().clone();
        assert_eq!(settings.theme, Theme::Dark);
        assert_eq!(settings.download_folder, new.join("data").join("wallpapers"));
        assert!(!dir.path().join("local").exists() && !dir.path().join("pictures").exists());
    }
}
