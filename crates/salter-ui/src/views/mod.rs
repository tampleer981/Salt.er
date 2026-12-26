//! The screens. Each function lays out one from the state of the shell.

mod detail;
mod feed;
mod overlays;
mod settings;

pub use detail::detail;
pub use feed::{CARD_STEP, feed};
pub use overlays::{menu, toast, tooltip};
pub use settings::settings;

use crate::frame::{Frame, Pane, Part};
use crate::paint::Rect;
use crate::scroll::Scroll;

/// The height of the title bar of every screen.
const HEADER: f32 = 48.0;
/// The space between the content and the window's sides.
const SIDE: f32 = 12.0;

/// A thin scroll bar along the right edge, shown while the content does not fit.
fn scroll_bar(f: &mut Frame, area: Rect, scroll: &Scroll) {
    if scroll.max() <= 0.0 {
        return;
    }
    let extent = scroll.viewport() + scroll.max();
    let length = (area.h * scroll.viewport() / extent).max(32.0);
    let y = area.y + (area.h - length) * scroll.offset() / scroll.max();
    let track = Rect::new(area.right() - 12.0, y, 12.0, length);
    let id = Part::Scrollbar.into();
    f.node(id, crate::frame::Kind::Handle, "", track);
    let wide = f.is_hovered(id) || f.input.pressed == Some(id);
    let width = if wide { 6.0 } else { 2.0 };
    let bar = Rect::new(area.right() - 3.0 - width, y + 3.0, width, length - 6.0);
    f.fill(bar, width / 2.0, f.theme.control_strong);
}

/// Runs `content` in a scrolling area, clipped to it. `content` returns the length it needs.
fn scrolled(f: &mut Frame, pane: Pane, area: Rect, scroll: &mut Scroll, content: impl FnOnce(&mut Frame, f32) -> f32) {
    f.areas.push((pane, area));
    let outer = f.pane.replace(pane);
    let top = area.y - scroll.offset();
    let mut extent = 0.0;
    f.clipped(area, |f| extent = content(f, top));
    scroll.layout(area.h, extent);
    f.pane = outer;
}
