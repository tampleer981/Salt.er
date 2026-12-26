use crate::flyout::Menu;
use crate::frame::{Channel, Frame, Id, Kind, Node, Part, glyph};
use crate::paint::{Align, Rect, TextStyle};
use salter_core::model::{Toast, ToastKind};
use std::time::Duration;

/// The toast along the bottom, clear of the refresh button. It takes no clicks.
pub fn toast(f: &mut Frame, toast: &Toast, window: Rect) {
    let visible = toast.is_visible(f.now);
    let id = Id::from(Part::Toast);
    let shown = f.motion.value((id, Channel::Toast), if visible { 1.0 } else { 0.0 }, Duration::from_millis(180));
    if let Some(deadline) = toast.deadline(f.now) {
        f.wake_at(deadline);
    }
    if shown <= 0.0 {
        return;
    }
    let rect = Rect::new(64.0, window.h - 52.0, window.w - 76.0, 36.0);
    if visible {
        f.node(id, Kind::Status, toast.message(), rect);
    }
    f.alpha = shown;
    f.floating(rect, 8.0, f.theme.floating);
    let (icon, color) = match toast.kind() {
        ToastKind::Success => (glyph::SUCCEEDED, f.theme.success),
        ToastKind::Error => (glyph::FAILED, f.theme.critical),
    };
    f.icon(icon, 14.0, Rect::new(rect.x + 12.0, rect.y, 14.0, rect.h), color);
    let text = Rect::new(rect.x + 36.0, rect.y, rect.w - 50.0, rect.h);
    f.text(toast.message(), TextStyle::BODY, text, f.theme.text, Align::Left);
    f.alpha = 1.0;
}

const ROW: f32 = 32.0;

/// A context menu, kept inside the window.
pub fn menu(f: &mut Frame, menu: &Menu, window: Rect) {
    let icons = menu.items.iter().any(|item| item.glyph.is_some());
    let indent = if icons { 40.0 } else { 14.0 };
    let widest = menu.items.iter().map(|item| f.width(&item.label, TextStyle::BODY)).fold(80.0, f32::max);
    let (w, h) = (widest + indent + 22.0, menu.items.len() as f32 * ROW + 8.0);
    let x = menu.at.x.min(window.w - w - 8.0).max(8.0).round();
    let y = if menu.at.y + h + 8.0 > window.h { (menu.at.y - h).max(8.0) } else { menu.at.y }.round();
    let rect = Rect::new(x, y, w, h);
    f.floating(rect, 8.0, f.theme.popup);
    for (i, item) in menu.items.iter().enumerate() {
        let id = Id(Part::Menu, i as u32);
        let row = Rect::new(x + 4.0, y + 4.0 + i as f32 * ROW, w - 8.0, ROW);
        f.node(id, Kind::MenuItem, item.label.as_str(), row).enabled = item.enabled;
        if item.enabled && (f.is_hovered(id) || menu.selected == Some(i)) {
            f.fill(row.inset(1.0), 4.0, f.theme.subtle_hover);
        }
        let color = if item.enabled { f.theme.text } else { f.theme.text_disabled };
        if let Some(glyph) = item.glyph {
            f.icon(glyph, 14.0, Rect::new(row.x + 10.0, row.y, 14.0, ROW), color);
        }
        let text = Rect::new(x + indent, row.y, w - indent - 12.0, ROW);
        f.text(item.label.as_str(), TextStyle::BODY, text, color, Align::Left);
    }
}

/// The name of the node under the pointer, next to it.
pub fn tooltip(f: &mut Frame, node: &Node, window: Rect) {
    let most = window.w - 32.0;
    let size = f.measure.size(&node.name, TextStyle::CAPTION, Some(most - 18.0));
    let (w, h) = (size.w.ceil() + 19.0, size.h + 14.0);
    let x = (node.rect.center().x - w / 2.0).clamp(8.0, window.w - w - 8.0).round();
    let below = node.rect.bottom() + 8.0;
    let y = if below + h + 8.0 > window.h { node.rect.y - h - 8.0 } else { below };
    let rect = Rect::new(x, y, w, h);
    f.floating(rect, 4.0, f.theme.popup);
    let text = Rect::new(x + 9.0, y + 6.0, w - 18.0, size.h);
    f.paragraph(&node.name, TextStyle::CAPTION, text, f.theme.text, Align::Left);
}
