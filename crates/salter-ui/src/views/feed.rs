use super::{HEADER, SIDE, scrolled};
use crate::flyout::{ImageSource, ViewState};
use crate::frame::{Channel, FADE, Frame, Group, Id, Kind, Pane, Part, glyph, wrap};
use crate::paint::{Align, Color, Paint, Point, Rect, TextStyle, argb};
use salter_core::feed::{COLORS, GENRES, Resolution};
use salter_core::model::{Feed, FeedState, Shell};
use salter_core::strings as s;
use salter_core::wallhaven::{Ratio, Sorting, Wallpaper};
use std::ops::Range;
use std::time::Duration;

const CARD: f32 = 196.0;
/// The distance from one wallpaper card to the next.
pub const CARD_STEP: f32 = CARD + 8.0;
/// The space above the first card.
const TOP: f32 = 8.0;

/// The feed screen.
pub fn feed(f: &mut Frame, shell: &Shell, view: &mut ViewState, images: &dyn ImageSource, area: Rect) {
    let width = area.w;
    header(f, &shell.feed, width);
    let mut y = HEADER + 12.0;
    search_box(f, view, Rect::new(SIDE, y, width - 2.0 * SIDE, 36.0));
    y += 36.0 + 8.0;
    if shell.feed.filters_open {
        y += filters(f, &shell.feed, view, Rect::new(SIDE, y, width - 2.0 * SIDE, 0.0)) + 8.0;
    }
    genres(f, &shell.feed, view, Rect::new(0.0, y, width, 34.0));
    y += 34.0;
    sort_tabs(f, &shell.feed, y);
    y += 47.0;
    f.divider(y - 1.0, width);

    let results = Rect::new(0.0, y, width, area.h - y);
    match shell.feed.state() {
        FeedState::Ready => wallpapers(f, &shell.feed, view, images, results),
        FeedState::Idle | FeedState::Loading => placeholders(f, results),
        FeedState::Empty => {
            message(
                f,
                results,
                glyph::SEARCH,
                s::STATE_EMPTY,
                true,
                Part::ResetFilters,
                glyph::RESET,
                s::STATE_RESET_FILTERS,
            );
        }
        FeedState::Error => {
            let text = shell.feed.error().unwrap_or_default();
            message(f, results, glyph::ERROR, text, false, Part::Retry, glyph::REFRESH, s::STATE_RETRY);
        }
    }
    let refresh = Point { x: SIDE, y: area.h - 54.0 };
    f.floating_button(Part::Refresh, refresh, glyph::REFRESH, s::FEED_REFRESH);
}

fn header(f: &mut Frame, feed: &Feed, width: f32) {
    // The tray icon's wallpaper strip.
    let mark = Rect::new(16.0, 16.0, 11.0, 16.0);
    let stops = [
        (0.0, 0xFFFF_A6D9),
        (0.30, 0xFFFF_B38A),
        (0.48, 0xFFF2_588F),
        (0.62, 0xFF4A_1F4F),
        (0.70, 0xFFC9_A4FF),
        (0.86, 0xFF8A_5CF0),
        (1.0, 0xFF4B_2F9E),
    ];
    let stops = stops.map(|(at, color)| (at, argb(color))).to_vec();
    f.fill_with(mark, 3.0, Paint::Vertical { top: mark.y, bottom: mark.bottom(), stops });
    f.stroke(mark, 3.0, 1.0, argb(0xD9FF_FFFF));

    let mut x = 37.0;
    let title = Rect::new(x, 0.0, 60.0, HEADER);
    f.heading(s::APP_NAME, TextStyle::APP_NAME, Rect { w: 0.0, ..title });
    for (text, color) in [("Salt", f.theme.text), (".", f.theme.accent_text), ("er", f.theme.text)] {
        f.text(text, TextStyle::APP_NAME, Rect { x, ..title }, color, Align::Left);
        x += f.measure.size(text, TextStyle::APP_NAME, None).w;
    }
    let filters = Point { x: width - 76.0, y: 8.0 };
    f.title_button(Part::Filters, Kind::Toggle(feed.filters_open), filters, glyph::FILTER, 16.0, s::FEED_FILTERS);
    let settings = Point { x: width - 40.0, y: 8.0 };
    f.title_button(Part::Settings, Kind::Button, settings, glyph::SETTINGS, 16.0, s::FEED_SETTINGS);
    f.divider(HEADER - 1.0, width);
}

fn search_box(f: &mut Frame, view: &mut ViewState, rect: Rect) {
    let id = Id::from(Part::Search);
    let empty = view.search.text().is_empty();
    let clear = !empty && f.is_focused(id);
    let right = if empty { 56.0 } else { 34.0 };
    f.edit(id, rect, (36.0, right), TextStyle::BODY, &mut view.search, (s::SEARCH_NAME, s::SEARCH_PLACEHOLDER), false);
    f.icon(glyph::SEARCH, 14.0, Rect::new(rect.x + 12.0, rect.y, 14.0, rect.h), f.theme.text_secondary);
    if clear {
        f.edit_button(Part::ClearSearch, rect, glyph::CLOSE, "");
    } else if empty {
        let style = TextStyle::CAPTION.sized(11.0);
        let w = f.width(s::SEARCH_SHORTCUT, style) + 14.0;
        let hint = Rect::new(rect.right() - 8.0 - w, rect.y + 8.0, w, 20.0);
        f.stroke(hint, 4.0, 1.0, f.theme.control_stroke);
        f.text(s::SEARCH_SHORTCUT, style, hint, f.theme.text_tertiary, Align::Center);
    }
}

/// The filters panel. Returns its height.
fn filters(f: &mut Frame, feed: &Feed, view: &mut ViewState, at: Rect) -> f32 {
    let label_x = at.x + 13.0;
    let x = label_x + 82.0;
    let width = at.right() - 13.0 - x;
    let chips: Vec<String> = feed.excluded().iter().map(|tag| format!("#{tag}")).collect();
    let widths: Vec<f32> = chips.iter().map(|c| (f.width(c, TextStyle::CAPTION) + 36.0).min(width)).collect();
    let (places, chips_height) = wrap(&widths, width, 26.0, 4.0);
    let extra = if chips.is_empty() { 0.0 } else { 6.0 + chips_height };
    let height = 13.0 + 26.0 + 10.0 + 26.0 + 10.0 + 22.0 + 10.0 + 30.0 + extra + 13.0;
    f.card(Rect { h: height, ..at });

    let filters = feed.filters();
    let mut y = at.y + 13.0;
    let label = |f: &mut Frame, text: &str, y: f32, h: f32| {
        f.label(text, TextStyle::CAPTION, Rect::new(label_x, y, 72.0, h), f.theme.text_secondary, Align::Left);
    };
    label(f, s::FILTER_RATIO, y, 26.0);
    let ratios = Ratio::ALL.map(|r| (r.label(), r == filters.ratio));
    choice_row(f, Group::Ratio, Part::Ratio, Point { x, y }, &ratios);
    y += 36.0;
    label(f, s::FILTER_RESOLUTION, y, 26.0);
    let resolutions = Resolution::ALL.map(|r| (r.label(), r == filters.resolution));
    choice_row(f, Group::Resolution, Part::Resolution, Point { x, y }, &resolutions);
    y += 36.0;
    label(f, s::FILTER_COLOR, y, 22.0);
    f.grouped(Group::Color, |f| {
        for (i, (name, hex)) in COLORS.iter().enumerate() {
            let color = argb(0xFF00_0000 | u32::from_str_radix(hex, 16).unwrap_or(0));
            let at = Point { x: x + i as f32 * 26.0, y };
            f.swatch(Id(Part::Color, i as u32), at, color, name, filters.color == Some(i));
        }
    });
    y += 32.0;
    label(f, s::FILTER_EXCLUDE, y, 30.0);
    let id = Id::from(Part::Exclusion);
    let rect = Rect::new(x, y, width, 30.0);
    let names = (s::FILTER_EXCLUDE_NAME, s::FILTER_EXCLUDE_PLACEHOLDER);
    f.edit(id, rect, (10.0, 32.0), TextStyle::CAPTION, &mut view.exclusion, names, false);
    if f.is_focused(id) && !view.exclusion.text().is_empty() {
        f.edit_button(Part::ClearExclusion, rect, glyph::CLOSE, "");
    }
    y += 36.0;
    for (i, ((chip, place), w)) in chips.iter().zip(&places).zip(&widths).enumerate() {
        let rect = Rect::new(x + place.x, y + place.y, *w, 26.0);
        f.fill(rect, 13.0, f.theme.control_hover);
        f.stroke(rect, 13.0, 1.0, f.theme.control_stroke);
        let text = Rect::new(rect.x + 11.0, rect.y, rect.w - 34.0, rect.h);
        f.label(chip, TextStyle::CAPTION, text, f.theme.text, Align::Left);
        remove_button(f, i, rect, &feed.excluded()[i]);
    }
    height
}

fn remove_button(f: &mut Frame, index: usize, chip: Rect, tag: &str) {
    let id = Id(Part::RemoveExclusion, index as u32);
    let rect = Rect::new(chip.right() - 23.0, chip.y + 3.0, 20.0, 20.0);
    f.node(id, Kind::Button, s::remove_exclusion(tag), rect).tip = true;
    let hover = if f.is_hovered(id) { f.theme.subtle_hover } else { Color::TRANSPARENT };
    f.fill(rect, 10.0, hover);
    f.icon(glyph::CLOSE, 8.0, rect, f.theme.text);
    f.focus_ring(id, rect, 10.0);
}

fn choice_row(f: &mut Frame, group: Group, part: Part, at: Point, choices: &[(&str, bool)]) {
    f.grouped(group, |f| {
        let mut x = at.x;
        for (i, (label, selected)) in choices.iter().enumerate() {
            let w = f.chip_width(label, 11.0);
            f.chip(Id(part, i as u32), Rect::new(x, at.y, w, 26.0), label, *selected);
            x += w + 4.0;
        }
    });
}

fn genres(f: &mut Frame, feed: &Feed, view: &mut ViewState, area: Rect) {
    let widths: Vec<f32> = GENRES.iter().map(|g| f.chip_width(g.label, 13.0)).collect();
    let extent = 2.0 * SIDE + widths.iter().sum::<f32>() + 6.0 * (widths.len() - 1) as f32;
    let scroll = &mut view.genre_scroll;
    scroll.layout(area.w, extent);
    let mut x = SIDE - scroll.offset();
    f.areas.push((Pane::Genres, area));
    let outer = f.pane.replace(Pane::Genres);
    // Taller than the pills, so their focus outline is not cut off.
    f.clipped(Rect::new(area.x, area.y - 4.0, area.w, 38.0), |f| {
        f.grouped(Group::Genre, |f| {
            for (i, (genre, w)) in GENRES.iter().zip(widths).enumerate() {
                f.chip(Id(Part::Genre, i as u32), Rect::new(x, area.y, w, 30.0), genre.label, i == feed.genre());
                x += w + 6.0;
            }
        });
    });
    f.pane = outer;
}

fn sort_tabs(f: &mut Frame, feed: &Feed, y: f32) {
    let mut x = 4.0;
    f.grouped(Group::Sort, |f| {
        for (i, sorting) in Sorting::ALL.into_iter().enumerate() {
            let id = Id(Part::Sort, i as u32);
            let on = sorting == feed.sorting();
            let w = f.width(sorting.label(), TextStyle::BODY);
            let rect = Rect::new(x, y + 4.0, w + 24.0, 40.0);
            f.node(id, Kind::Tab(on), sorting.label(), rect);
            let color = if f.is_pressed(id) {
                f.theme.text_tertiary
            } else if f.is_hovered(id) && !on {
                f.theme.text_secondary
            } else {
                f.theme.text
            };
            f.text(sorting.label(), TextStyle::BODY, rect, color, Align::Center);
            let grown = f.motion.value((id, Channel::Selected), if on { 1.0 } else { 0.0 }, FADE);
            if grown > 0.0 {
                let bar = Rect::new(rect.center().x - 8.0 * grown, rect.bottom() - 5.0, 16.0 * grown, 3.0);
                f.fill(bar, 1.5, f.theme.accent);
            }
            f.focus_ring(id, rect.inset(4.0), 4.0);
            x += rect.w;
        }
    });
}

/// The cards within `offset..offset + viewport` of the list.
pub fn card_range(offset: f32, viewport: f32, count: usize) -> Range<usize> {
    let first = ((offset - TOP) / CARD_STEP).floor().max(0.0) as usize;
    let last = ((offset + viewport - TOP) / CARD_STEP).ceil().max(0.0) as usize;
    first.min(count)..last.min(count)
}

fn wallpapers(f: &mut Frame, feed: &Feed, view: &mut ViewState, images: &dyn ImageSource, area: Rect) {
    let items = feed.items();
    let mut scroll = std::mem::take(&mut view.feed_scroll);
    let offset = scroll.offset();
    // Load a screen above and two below what is visible, nearest first.
    let visible = card_range(offset, area.h, items.len());
    let around = card_range(offset - area.h, 4.0 * area.h, items.len());
    let ahead = visible.end..around.end;
    let behind = around.start..visible.start;
    view.images.extend(visible.clone().chain(ahead).chain(behind.rev()).map(|i| items[i].thumbnail_url.clone()));

    scrolled(f, Pane::Feed, area, &mut scroll, |f, top| {
        f.grouped(Group::Cards, |f| {
            for i in visible {
                let y = top + TOP + i as f32 * CARD_STEP;
                card(f, i, &items[i], images, Rect::new(SIDE, y, area.w - 2.0 * SIDE, CARD));
            }
        });
        let end = TOP + items.len() as f32 * CARD_STEP;
        end + footer(f, feed, Rect::new(SIDE, top + end, area.w - 2.0 * SIDE, 0.0))
    });
    view.feed_scroll = scroll;
}

fn card(f: &mut Frame, index: usize, wallpaper: &Wallpaper, images: &dyn ImageSource, rect: Rect) {
    let (id, set) = (Id(Part::Card, index as u32), Id(Part::Set, index as u32));
    f.node(id, Kind::Button, wallpaper.resolution(), rect);
    thumbnail(f, id, &wallpaper.thumbnail_url, images, rect);

    let active = [id, set].iter().any(|i| f.is_hovered(*i) || (f.is_focused(*i) && f.input.outline));
    let shown = f.motion.value((id, Channel::Overlay), if active { 1.0 } else { 0.0 }, FADE);
    if shown > 0.0 {
        let alpha = f.alpha;
        f.alpha *= shown;
        let strip = Rect::new(rect.x, rect.bottom() - 64.0, rect.w, 64.0);
        let stops = vec![(0.0, argb(0)), (1.0, argb(0x9900_0000))];
        let shade = Paint::Vertical { top: strip.y, bottom: strip.bottom(), stops };
        f.clipped(strip, |f| f.fill_with(rect, 8.0, shade));
        f.stroke(rect, 8.0, 1.0, argb(0x59FF_FFFF));
        let width = f.width(s::FEED_SET, TextStyle::CAPTION) + 24.0;
        let button = Rect::new(rect.right() - 10.0 - width, rect.bottom() - 36.0, width, 26.0);
        let label = Rect::new(rect.x + 12.0, button.y, 160.0, button.h);
        f.text(wallpaper.resolution(), TextStyle::CAPTION.strong(), label, argb(0xFFFF_FFFF), Align::Left);
        // Takes clicks only while it is shown.
        if active {
            f.node(set, Kind::Button, s::DETAIL_SET, button);
        }
        f.compact_button(set, button, s::FEED_SET);
        f.alpha = alpha;
    }
    f.focus_ring(id, rect, 8.0);
}

/// An image that fades in once it has loaded, on a placeholder.
pub fn thumbnail(f: &mut Frame, id: Id, url: &str, images: &dyn ImageSource, rect: Rect) {
    let loaded = images.is_loaded(url);
    f.fill(rect, 8.0, f.theme.control_hover);
    let opacity = f.motion.value((id, Channel::Image), if loaded { 1.0 } else { 0.0 }, Duration::from_millis(200));
    if loaded {
        f.image(url, rect, 8.0, opacity);
    }
    f.stroke(rect, 8.0, 1.0, f.theme.card_stroke);
}

/// Below the last card: a further page is loading, or it failed and waits for the user. Returns the height.
fn footer(f: &mut Frame, feed: &Feed, at: Rect) -> f32 {
    if feed.more_failed() {
        let text = feed.error().unwrap_or_default();
        let height = f.block(text, TextStyle::CAPTION, at.offset(0.0, 4.0), f.theme.text_secondary, Align::Center);
        let width = f.button_width(s::STATE_RETRY);
        let button = Rect::new((at.center().x - width / 2.0).round(), at.y + 12.0 + height, width, 32.0);
        f.button(Part::RetryMore, button, glyph::REFRESH, s::STATE_RETRY);
        return 12.0 + height + 32.0 + 64.0;
    }
    if feed.is_loading_more() {
        let center = Point { x: at.center().x, y: at.y + 14.0 };
        f.node(Part::Loading, Kind::Progress, s::FEED_LOADING, Rect::new(center.x - 10.0, at.y + 4.0, 20.0, 20.0));
        f.ring(center, 20.0, f.theme.accent);
    }
    // Always there, so the list does not jump when the ring comes and goes.
    88.0
}

fn placeholders(f: &mut Frame, area: Rect) {
    f.node(Part::Loading, Kind::Progress, s::FEED_LOADING, area);
    let pulse = if f.motion.enabled {
        f.motion.keep_going();
        let seconds = f.now.duration_since(f.blink.0).as_secs_f32() / 0.9;
        0.725 + 0.275 * (seconds * std::f32::consts::PI).cos()
    } else {
        1.0
    };
    f.clipped(area, |f| {
        for i in 0..3 {
            let rect = Rect::new(SIDE, area.y + TOP + i as f32 * CARD_STEP, area.w - 2.0 * SIDE, CARD);
            f.fill(rect, 8.0, f.theme.control_hover.fade(pulse));
        }
    });
}

/// An icon, a text and a button in the middle of the results.
#[allow(clippy::too_many_arguments)]
fn message(f: &mut Frame, area: Rect, icon: &str, text: &str, strong: bool, part: Part, glyph: &str, action: &str) {
    let width = area.w - 48.0;
    let style = if strong { TextStyle::BODY_STRONG } else { TextStyle::BODY };
    let text_height = f.measure.size(text, style, Some(width)).h;
    let y = (area.y + (area.h - (32.0 + 12.0 + text_height + 12.0 + 32.0)) / 2.0).round();
    f.icon(icon, 32.0, Rect::new(24.0, y, width, 32.0), f.theme.text_tertiary);
    f.block(text, style, Rect::new(24.0, y + 44.0, width, 0.0), f.theme.text, Align::Center);
    let w = f.button_width(action);
    let button = Rect::new(((area.w - w) / 2.0).round(), y + 56.0 + text_height, w, 32.0);
    f.button(part, button, glyph, action);
}
