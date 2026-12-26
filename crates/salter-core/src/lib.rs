//! The platform-independent core of Salt.er: the wallhaven client, feed queries, downloads, settings and the
//! state behind every screen. Nothing here touches Windows, so all of it is tested on any platform.

pub mod download;
pub mod feed;
pub mod format;
pub mod http;
pub mod layout;
pub mod model;
pub mod paths;
pub mod random;
pub mod settings;
pub mod startup;
pub mod strings;
pub mod time;
pub mod wallhaven;
