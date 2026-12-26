use super::{HEADER, SIDE, scroll_bar, scrolled};
use crate::flyout::ViewState;
use crate::frame::{Frame, Group, Id, Kind, Pane, Part, glyph};
use crate::paint::{Align, Point, Rect, TextStyle};
use salter_core::model::Preferences;
use salter_core::settings::Theme;
use salter_core::strings as s;

/// Where a card's text starts, right of its icon.
const TEXT_X: f32 = SIDE + 15.0 + 34.0;

/// The settings screen: group headers, then cards with an icon, a title and a description on the left and the
/// control on the right, or below when it needs the width.
pub fn settings(f: &mut Frame, preferences: &Preferences, view: &mut ViewState, area: Rect) {
    f.title_button(Part::Back, Kind::Button, Point { x: 8.0, y: 8.0 }, glyph::BACK, 16.0, s::DETAIL_BACK);
    f.heading(s::SETTINGS_TITLE, TextStyle::TITLE, Rect::new(48.0, 0.0, area.w - 60.0, HEADER));
    f.divider(HEADER - 1.0, area.w);

    let content = Rect::new(0.0, HEADER, area.w, area.h - HEADER);
    let mut scroll = std::mem::take(&mut view.settings_scroll);
    scrolled(f, Pane::Settings, content, &mut scroll, |f, top| {
        let mut page = Page { width: area.w, y: top };
        page.section(f, s::SETTINGS_SECTION_ACCOUNT);
        page.key(f, view);
        page.content(f, preferences);
        page.section(f, s::SETTINGS_SECTION_DOWNLOADS);
        page.folder(f, preferences);
        page.section(f, s::SETTINGS_GENERAL);
        page.startup(f, preferences);
        page.theme(f, preferences);
        page.section(f, s::SETTINGS_SECTION_ABOUT);
        page.about(f);
        // The last line stays clear of the toast.
        page.y + 64.0 - top
    });
    scroll_bar(f, content, &scroll);
    view.settings_scroll = scroll;
}

struct Page {
    width: f32,
    y: f32,
}

impl Page {
    fn section(&mut self, f: &mut Frame, title: &str) {
        self.y += 16.0;
        f.heading(title, TextStyle::BODY_STRONG, Rect::new(SIDE + 2.0, self.y, self.width - 2.0 * SIDE, 20.0));
        self.y += 26.0;
    }

    /// Draws a card whose content was laid out from `self.y`; `content` returns where it ends. The card goes below
    /// the content although its height is known only afterwards.
    fn card(&mut self, f: &mut Frame, content: impl FnOnce(&mut Frame, f32) -> f32) {
        let top = self.y;
        let first = f.commands.len();
        let bottom = content(f, top + 13.0) + 13.0;
        let drawn = f.commands.split_off(first);
        f.card(Rect::new(SIDE, top, self.width - 2.0 * SIDE, bottom - top));
        f.commands.extend(drawn);
        self.y = bottom + 4.0;
    }

    /// The right edge of a card's content.
    fn right(&self) -> f32 {
        self.width - SIDE - 15.0
    }

    /// The icon, title and descriptions of a card. Returns where they end.
    fn text(f: &mut Frame, y: f32, right: f32, icon: &str, title: &str, lines: &[&str]) -> f32 {
        f.icon(icon, 16.0, Rect::new(SIDE + 15.0, y + 2.0, 20.0, 16.0), f.theme.text);
        let at = Rect::new(TEXT_X, y, right - TEXT_X, 20.0);
        f.label(title, TextStyle::BODY, at, f.theme.text, Align::Left);
        let mut y = y + 22.0;
        for line in lines {
            y += f.block(line, TextStyle::CAPTION, Rect { y, ..at }, f.theme.text_secondary, Align::Left) + 2.0;
        }
        y - 2.0
    }

    fn key(&mut self, f: &mut Frame, view: &mut ViewState) {
        let right = self.right();
        self.card(f, |f, y| {
            let mut y = Self::text(f, y, right, glyph::KEY, s::SETTINGS_KEY, &[s::SETTINGS_KEY_HINT]);
            f.link(Part::GetKey, Point { x: TEXT_X - 6.0, y }, s::SETTINGS_KEY_GET);
            y += 32.0;
            let id = Id::from(Part::Key);
            let rect = Rect::new(TEXT_X, y, right - TEXT_X, 32.0);
            // As with the system's password boxes, only a key being typed can be shown, not a stored one.
            let can_reveal = f.is_focused(id) && view.key.is_edited() && !view.key.text().is_empty();
            let reveal = Id::from(Part::RevealKey);
            let revealed = can_reveal && f.input.pressed == Some(reveal);
            let names = (s::SETTINGS_KEY, s::SETTINGS_KEY_PLACEHOLDER);
            f.edit(id, rect, (11.0, 34.0), TextStyle::BODY, &mut view.key, names, revealed);
            if can_reveal {
                f.edit_button(reveal, rect, glyph::REVEAL, "");
            }
            y += 42.0;
            let save = f.button_width(s::SETTINGS_KEY_SAVE);
            f.button(Part::SaveKey, Rect::new(TEXT_X, y, save, 32.0), glyph::SAVE, s::SETTINGS_KEY_SAVE);
            let remove = Rect::new(TEXT_X + save + 6.0, y, f.button_width(s::SETTINGS_KEY_REMOVE), 32.0);
            f.button(Part::RemoveKey, remove, glyph::DELETE, s::SETTINGS_KEY_REMOVE);
            y + 32.0
        });
    }

    fn content(&mut self, f: &mut Frame, preferences: &Preferences) {
        let right = self.right();
        let (purity, enabled) = (preferences.purity(), preferences.key().is_some());
        self.card(f, |f, y| {
            let lines = [s::SETTINGS_CONTENT_DESCRIPTION, s::SETTINGS_CONTENT_HINT];
            let shown = if enabled { &lines[..1] } else { &lines[..] };
            let y = Self::text(f, y, right, glyph::SHIELD, s::SETTINGS_CONTENT, shown) + 4.0;
            let mut x = TEXT_X;
            for (part, label, checked, enabled) in [
                (Part::Sfw, s::SETTINGS_SFW, true, false),
                (Part::Sketchy, s::SETTINGS_SKETCHY, purity.sketchy, enabled),
                (Part::Nsfw, s::SETTINGS_NSFW, purity.nsfw, enabled),
            ] {
                x += f.check_box(part, Point { x, y }, label, checked, enabled) + 12.0;
            }
            y + 32.0
        });
    }

    fn folder(&mut self, f: &mut Frame, preferences: &Preferences) {
        let right = self.right();
        self.card(f, |f, y| {
            let width = f.button_width(s::SETTINGS_FOLDER_CHANGE);
            f.icon(glyph::FOLDER, 16.0, Rect::new(SIDE + 15.0, y + 2.0, 20.0, 16.0), f.theme.text);
            let at = Rect::new(TEXT_X, y, right - width - 12.0 - TEXT_X, 20.0);
            f.label(s::SETTINGS_FOLDER, TextStyle::BODY, at, f.theme.text, Align::Left);
            let path = Rect { y: y + 22.0, h: 16.0, ..at };
            let folder = preferences.download_folder().to_string_lossy();
            f.label(&folder, TextStyle::CAPTION, path, f.theme.text_secondary, Align::Left);
            // The path is usually cut off; pointing at it shows all of it.
            if let Some(node) = f.nodes.last_mut() {
                node.tip = true;
            }
            let button = Rect::new(right - width, y + 3.0, width, 32.0);
            f.button(Part::Folder, button, glyph::FOLDER_OPEN, s::SETTINGS_FOLDER_CHANGE);
            y + 38.0
        });
    }

    fn startup(&mut self, f: &mut Frame, preferences: &Preferences) {
        let right = self.right();
        self.card(f, |f, y| {
            let lines = [s::SETTINGS_STARTUP_DESCRIPTION];
            let end = Self::text(f, y, right - 52.0, glyph::POWER, s::SETTINGS_STARTUP, &lines);
            let at = Point { x: right - 40.0, y: ((y + end) / 2.0 - 10.0).round() };
            f.switch(Part::Startup, at, s::SETTINGS_STARTUP, preferences.launch_at_startup());
            end
        });
    }

    fn theme(&mut self, f: &mut Frame, preferences: &Preferences) {
        let right = self.right();
        let selected = match preferences.theme() {
            Theme::System => 0,
            Theme::Light => 1,
            Theme::Dark => 2,
        };
        self.card(f, |f, y| {
            let lines = [s::SETTINGS_THEME_DESCRIPTION];
            let y = Self::text(f, y, right, glyph::PALETTE, s::SETTINGS_THEME, &lines) + 10.0;
            let labels = [s::SETTINGS_THEME_SYSTEM, s::SETTINGS_THEME_LIGHT, s::SETTINGS_THEME_DARK];
            let host = Rect::new(TEXT_X, y, right - TEXT_X, 0.0);
            let mut height = 0.0;
            f.grouped(Group::Theme, |f| height = f.segments(Part::Theme, host, 3, &labels, selected));
            y + height
        });
    }

    fn about(&mut self, f: &mut Frame) {
        let right = self.right();
        self.card(f, |f, y| {
            let x = SIDE + 9.0;
            let github = f.link(Part::GitHub, Point { x, y }, s::SETTINGS_GITHUB);
            f.link(Part::License, Point { x: x + github + 4.0, y }, s::SETTINGS_LICENSE);
            let version = format!("Version {}", salter_core::http::version());
            let line = Rect::new(SIDE + 15.0, y + 28.0, right - SIDE - 15.0, 16.0);
            f.label(&version, TextStyle::CAPTION, line, f.theme.text_secondary, Align::Left);
            let line = line.offset(0.0, 18.0);
            f.label(s::SETTINGS_DISCLAIMER, TextStyle::CAPTION, line, f.theme.text_tertiary, Align::Left);
            y + 62.0
        });
    }
}
