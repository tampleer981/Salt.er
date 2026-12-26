use super::feed::thumbnail;
use super::{HEADER, SIDE, scrolled};
use crate::flyout::{ImageSource, ViewState};
use crate::frame::{Frame, Group, Id, Kind, Pane, Part, glyph, wrap};
use crate::paint::{Align, Point, Rect, TextStyle};
use salter_core::model::Detail;
use salter_core::strings as s;

const FOOTER: f32 = 85.0;

/// The detail screen of one wallpaper.
pub fn detail(f: &mut Frame, detail: &Detail, view: &mut ViewState, images: &dyn ImageSource, area: Rect) {
    let Some(wallpaper) = detail.wallpaper() else { return };
    let width = area.w;
    f.title_button(Part::Back, Kind::Button, Point { x: 8.0, y: 8.0 }, glyph::BACK, 16.0, s::DETAIL_BACK);
    let summary = Rect::new(48.0, 0.0, width - 96.0, HEADER);
    f.label(&wallpaper.summary(), TextStyle::BODY, summary, f.theme.text_secondary, Align::Center);
    let open = Point { x: width - 40.0, y: 8.0 };
    f.title_button(Part::OpenInBrowser, Kind::Link, open, glyph::OPEN, 15.0, s::DETAIL_OPEN_IN_BROWSER);
    f.divider(HEADER - 1.0, width);

    view.images.push(wallpaper.thumbnail_url.clone());
    let content = Rect::new(0.0, HEADER, width, area.h - HEADER - FOOTER);
    let inner = width - 2.0 * SIDE;
    scrolled(f, Pane::Detail, content, &mut view.detail_scroll, |f, top| {
        let mut y = top + SIDE;
        thumbnail(f, Part::Page.into(), &wallpaper.thumbnail_url, images, Rect::new(SIDE, y, inner, 196.0));
        y += 208.0;
        y += tags(f, detail, Point { x: SIDE, y }, inner);
        if !detail.monitors().is_empty() {
            y += 16.0;
            f.heading(s::DETAIL_APPLY_TO, TextStyle::BODY_STRONG, Rect::new(SIDE, y, inner, 20.0));
            y += 28.0;
            let mut labels = vec![s::DETAIL_ALL_DISPLAYS];
            labels.extend(detail.monitors().iter().map(|m| m.name.as_str()));
            let selected = detail.target().map_or(0, |i| i + 1);
            let host = Rect::new(SIDE, y, inner, 0.0);
            f.grouped(Group::Target, |f| y += f.segments(Part::Target, host, labels.len().min(3), &labels, selected));
        }
        y + SIDE - top
    });

    let y = area.h - FOOTER;
    f.divider(y, width);
    let apply = Rect::new(SIDE, y + 13.0, inner, 36.0);
    f.primary_button(Part::Apply, apply, glyph::DESKTOP, s::DETAIL_SET, detail.is_applying());
    let credit = Rect::new(SIDE, y + 57.0, inner, 16.0);
    f.label(&detail.attribution(), TextStyle::CAPTION, credit, f.theme.text_tertiary, Align::Center);
}

/// Tag pills; right-click one to exclude its tag. Returns their height.
fn tags(f: &mut Frame, detail: &Detail, at: Point, width: f32) -> f32 {
    let labels: Vec<String> = detail.tags().iter().map(|tag| format!("#{tag}")).collect();
    let widths: Vec<f32> = labels.iter().map(|l| (f.width(l, TextStyle::CAPTION) + 22.0).min(width)).collect();
    let (places, height) = wrap(&widths, width, 26.0, 6.0);
    f.grouped(Group::Tags, |f| {
        for (i, ((label, place), w)) in labels.iter().zip(places).zip(widths).enumerate() {
            let id = Id(Part::Tag, i as u32);
            let rect = Rect::new(at.x + place.x, at.y + place.y, w, 26.0);
            f.node(id, Kind::Button, label.as_str(), rect);
            f.fill(rect, 13.0, f.theme.subtle_hover);
            let stroke = if f.is_hovered(id) { f.theme.control_strong } else { f.theme.control_stroke };
            f.stroke(rect, 13.0, 1.0, stroke);
            f.text(label.as_str(), TextStyle::CAPTION, rect.inset(2.0), f.theme.text_secondary, Align::Center);
            f.focus_ring(id, rect, 13.0);
        }
    });
    height
}
