//! Every user-visible text. The app is English only.
#![allow(missing_docs)]

pub const APP_NAME: &str = "Salt.er";
pub const REPOSITORY: &str = "https://github.com/tampleer981/salt.er";
pub const LICENSE_URL: &str = "https://github.com/tampleer981/salt.er/blob/main/LICENSE";
pub const API_KEY_URL: &str = "https://wallhaven.cc/settings/account";

pub const TRAY_OPEN: &str = "Open";
pub const TRAY_SETTINGS: &str = "Settings";
pub const TRAY_EXIT: &str = "Exit";

pub const SEARCH_PLACEHOLDER: &str = "Search wallhaven…";
pub const SEARCH_NAME: &str = "Search wallpapers";
pub const SEARCH_SHORTCUT: &str = "Ctrl K";
pub const FEED_FILTERS: &str = "Filters";
pub const FEED_SETTINGS: &str = "Settings";
pub const FEED_REFRESH: &str = "Refresh";
pub const FEED_SET: &str = "Set";
pub const FEED_SORT: &str = "Sort order";
pub const FEED_GENRE: &str = "Genre";
pub const FEED_LOADING: &str = "Loading";

pub const FILTER_RATIO: &str = "Ratio";
pub const FILTER_RESOLUTION: &str = "Resolution";
pub const FILTER_COLOR: &str = "Color";
pub const FILTER_ANY: &str = "Any";
pub const FILTER_NATIVE: &str = "Native";
pub const FILTER_4K: &str = "4K+";
pub const FILTER_EXCLUDE: &str = "Exclude";
pub const FILTER_EXCLUDE_NAME: &str = "Tag to exclude";
pub const FILTER_EXCLUDE_PLACEHOLDER: &str = "Exclude a tag…";

pub const DETAIL_BACK: &str = "Back";
pub const DETAIL_OPEN_IN_BROWSER: &str = "Open on wallhaven";
pub const DETAIL_APPLY_TO: &str = "Apply to";
pub const DETAIL_ALL_DISPLAYS: &str = "All displays";
pub const DETAIL_SET: &str = "Set as wallpaper";
pub const DETAIL_UNKNOWN_UPLOADER: &str = "unknown";
pub const DETAIL_EXCLUDE_UNSUPPORTED: &str = "Only one-word tags can be excluded";

pub const TOAST_APPLIED_ALL: &str = "Applied to all displays";
pub const TOAST_FAILED: &str = "Couldn't set the wallpaper";
pub const TOAST_SAVE_FAILED: &str = "Couldn't save settings";

pub const STATE_EMPTY: &str = "Nothing found";
pub const STATE_RESET_FILTERS: &str = "Reset filters";
pub const STATE_RETRY: &str = "Retry";

pub const ERROR_NETWORK: &str = "Can't reach wallhaven. Check your connection.";
pub const ERROR_RATE_LIMITED: &str = "Too many requests. Try again in a minute.";
pub const ERROR_KEY_REJECTED: &str = "Your API key was rejected. Check it in Settings.";
pub const ERROR_SERVER: &str = "wallhaven is having trouble. Try again later.";

pub const SETTINGS_TITLE: &str = "Settings";
pub const SETTINGS_SECTION_ACCOUNT: &str = "wallhaven";
pub const SETTINGS_KEY: &str = "wallhaven API key";
pub const SETTINGS_KEY_PLACEHOLDER: &str = "Paste your API key";
pub const SETTINGS_KEY_SAVE: &str = "Save";
pub const SETTINGS_KEY_REMOVE: &str = "Remove";
pub const SETTINGS_KEY_HINT: &str = "Optional. Needed for Sketchy and NSFW content.";
pub const SETTINGS_KEY_GET: &str = "Get your API key";
pub const SETTINGS_CONTENT: &str = "Content";
pub const SETTINGS_CONTENT_DESCRIPTION: &str = "Which wallpapers the feed may show.";
pub const SETTINGS_CONTENT_HINT: &str = "Save an API key to include Sketchy and NSFW wallpapers.";
pub const SETTINGS_SFW: &str = "SFW";
pub const SETTINGS_SKETCHY: &str = "Sketchy";
pub const SETTINGS_NSFW: &str = "NSFW";
pub const SETTINGS_SECTION_DOWNLOADS: &str = "Downloads";
pub const SETTINGS_FOLDER: &str = "Download folder";
pub const SETTINGS_FOLDER_CHANGE: &str = "Change";
pub const SETTINGS_GENERAL: &str = "General";
pub const SETTINGS_STARTUP: &str = "Start with Windows";
pub const SETTINGS_STARTUP_DESCRIPTION: &str = "Keep Salt.er in the tray after you sign in.";
pub const SETTINGS_THEME: &str = "Theme";
pub const SETTINGS_THEME_DESCRIPTION: &str = "Follow Windows, or always use light or dark.";
pub const SETTINGS_THEME_SYSTEM: &str = "System";
pub const SETTINGS_THEME_LIGHT: &str = "Light";
pub const SETTINGS_THEME_DARK: &str = "Dark";
pub const SETTINGS_SECTION_ABOUT: &str = "About";
pub const SETTINGS_GITHUB: &str = "GitHub";
pub const SETTINGS_LICENSE: &str = "License";
pub const SETTINGS_DISCLAIMER: &str = "Not affiliated with wallhaven.cc";

pub const EDIT_UNDO: &str = "Undo";
pub const EDIT_CUT: &str = "Cut";
pub const EDIT_COPY: &str = "Copy";
pub const EDIT_PASTE: &str = "Paste";
pub const EDIT_SELECT_ALL: &str = "Select all";

pub fn display_name(number: usize) -> String {
    format!("Display {number}")
}

pub fn remove_exclusion(tag: &str) -> String {
    format!("Remove {tag}")
}

pub fn exclude_tag(tag: &str) -> String {
    format!("Exclude #{tag}")
}

pub fn tag_excluded(tag: &str) -> String {
    format!("Excluded #{tag}")
}

pub fn applied_to(display: &str) -> String {
    format!("Applied to {display}")
}

pub fn attribution(uploader: Option<&str>) -> String {
    format!("by {} · via wallhaven.cc", uploader.unwrap_or(DETAIL_UNKNOWN_UPLOADER))
}
