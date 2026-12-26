//! Where the flyout is shown, which monitors exist and when the feed loads more.

/// A rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PixelRect {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width.
    pub width: i32,
    /// Height.
    pub height: i32,
}

impl PixelRect {
    /// Creates a rectangle.
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self { x, y, width, height }
    }

    /// The exclusive right edge.
    pub const fn right(&self) -> i32 {
        self.x + self.width
    }

    /// The exclusive bottom edge.
    pub const fn bottom(&self) -> i32 {
        self.y + self.height
    }
}

/// The screen edge the taskbar is docked to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskbarEdge {
    /// Docked to the bottom edge.
    Bottom,
    /// Docked to the top edge.
    Top,
    /// Docked to the left edge.
    Left,
    /// Docked to the right edge.
    Right,
}

/// Infers the taskbar edge from the gap between a monitor and its work area: the edge with the largest gap, or the
/// bottom when there is none.
pub fn taskbar_edge(monitor: PixelRect, work: PixelRect) -> TaskbarEdge {
    let mut edge = TaskbarEdge::Bottom;
    let mut best = (monitor.bottom() - work.bottom()).max(0);
    for (candidate, gap) in [
        (TaskbarEdge::Top, work.y - monitor.y),
        (TaskbarEdge::Left, work.x - monitor.x),
        (TaskbarEdge::Right, monitor.right() - work.right()),
    ] {
        if gap > best {
            edge = candidate;
            best = gap;
        }
    }
    edge
}

/// Computes the flyout rectangle, anchored to the corner of the work area nearest the tray. The height shrinks to
/// keep the margin above and below; a flyout larger than the work area keeps its top-left corner inside.
pub fn place_flyout(monitor: PixelRect, work: PixelRect, width: i32, height: i32, margin: i32) -> PixelRect {
    let height = height.min(work.height - 2 * margin).max(1);
    let right = work.right() - margin - width;
    let bottom = work.bottom() - margin - height;
    let (x, y) = match taskbar_edge(monitor, work) {
        TaskbarEdge::Top => (right, work.y + margin),
        TaskbarEdge::Left => (work.x + margin, bottom),
        TaskbarEdge::Bottom | TaskbarEdge::Right => (right, bottom),
    };
    PixelRect::new(x.max(work.x), y.max(work.y), width, height)
}

/// A monitor a wallpaper can be applied to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Monitor {
    /// The platform's identifier.
    pub id: String,
    /// The user-visible name, such as "Display 2".
    pub name: String,
    /// Width in physical pixels.
    pub width: i32,
    /// Height in physical pixels.
    pub height: i32,
    /// Whether this is the primary monitor.
    pub primary: bool,
}

/// Names monitors by their 1-based position. Entries without a positive size (inactive or phantom monitors) are
/// left out before numbering. The first one at the desktop origin is primary, or else the first one.
pub fn describe_monitors(monitors: impl IntoIterator<Item = (String, PixelRect)>) -> Vec<Monitor> {
    let monitors: Vec<_> = monitors.into_iter().filter(|(_, r)| r.width > 0 && r.height > 0).collect();
    let primary = monitors.iter().position(|(_, r)| r.x == 0 && r.y == 0).unwrap_or(0);
    monitors
        .into_iter()
        .enumerate()
        .map(|(i, (id, r))| Monitor {
            id,
            name: crate::strings::display_name(i + 1),
            width: r.width,
            height: r.height,
            primary: i == primary,
        })
        .collect()
}

/// How close to the end of the list, in logical pixels, the next page starts loading.
pub const LOAD_MORE_THRESHOLD: f32 = 600.0;

/// Whether the list is scrolled close enough to its end to load the next page; `false` before the first layout.
pub fn is_near_end(offset: f32, viewport: f32, extent: f32) -> bool {
    viewport > 0.0 && extent - (offset + viewport) <= LOAD_MORE_THRESHOLD
}

#[cfg(test)]
mod tests {
    use super::*;

    const MONITOR: PixelRect = PixelRect::new(0, 0, 1920, 1080);

    #[test]
    fn flyout_sits_next_to_the_taskbar() {
        for (work, expected) in [
            (PixelRect::new(0, 0, 1920, 1032), PixelRect::new(1536, 360, 372, 660)),
            (PixelRect::new(0, 48, 1920, 1032), PixelRect::new(1536, 60, 372, 660)),
            (PixelRect::new(48, 0, 1872, 1080), PixelRect::new(60, 408, 372, 660)),
            (PixelRect::new(0, 0, 1872, 1080), PixelRect::new(1488, 408, 372, 660)),
            (MONITOR, PixelRect::new(1536, 408, 372, 660)),
        ] {
            assert_eq!(place_flyout(MONITOR, work, 372, 660, 12), expected);
        }
    }

    #[test]
    fn flyout_uses_the_monitor_of_the_tray() {
        let monitor = PixelRect::new(1920, 0, 2560, 1440);
        let work = PixelRect::new(1920, 0, 2560, 1368);
        assert_eq!(place_flyout(monitor, work, 558, 990, 18), PixelRect::new(3904, 360, 558, 990));
    }

    #[test]
    fn flyout_shrinks_and_stays_inside_a_small_work_area() {
        let work = PixelRect::new(0, 0, 1280, 552);
        let placed = place_flyout(PixelRect::new(0, 0, 1280, 600), work, 372, 660, 12);
        assert_eq!((placed.y, placed.height), (12, 528));
        let tiny = PixelRect::new(100, 100, 300, 10);
        let placed = place_flyout(PixelRect::new(100, 100, 300, 58), tiny, 372, 660, 12);
        assert_eq!(placed, PixelRect::new(100, 100, 372, 1));
    }

    #[test]
    fn the_largest_gap_is_the_taskbar() {
        assert_eq!(taskbar_edge(MONITOR, PixelRect::new(20, 0, 1900, 1032)), TaskbarEdge::Bottom);
        assert_eq!(taskbar_edge(MONITOR, PixelRect::new(60, 0, 1860, 1032)), TaskbarEdge::Left);
    }

    fn monitor(id: &str, x: i32, y: i32, w: i32, h: i32) -> (String, PixelRect) {
        (id.to_owned(), PixelRect::new(x, y, w, h))
    }

    #[test]
    fn monitors_are_named_in_order() {
        let list = describe_monitors([
            monitor("a", -1920, 0, 1920, 1080),
            monitor("ghost", 0, 0, 0, 0),
            monitor("b", 0, 0, 2560, 1440),
        ]);
        assert_eq!(
            list.iter().map(|m| (m.name.as_str(), m.primary)).collect::<Vec<_>>(),
            [("Display 1", false), ("Display 2", true)]
        );
        assert_eq!((list[1].width, list[1].height), (2560, 1440));
        assert!(describe_monitors([]).is_empty());
    }

    #[test]
    fn exactly_one_monitor_is_primary() {
        let none = describe_monitors([monitor("a", 10, 0, 1, 1), monitor("b", 20, 0, 1, 1)]);
        assert!(none[0].primary && !none[1].primary);
        let both = describe_monitors([monitor("a", 0, 0, 1, 1), monitor("b", 0, 0, 1, 1)]);
        assert!(both[0].primary && !both[1].primary);
    }

    #[test]
    fn near_end_is_within_600_px() {
        assert!(is_near_end(400.0, 500.0, 1500.0));
        assert!(!is_near_end(399.0, 500.0, 1500.0));
        assert!(is_near_end(0.0, 500.0, 300.0));
        assert!(!is_near_end(0.0, 0.0, 0.0));
    }
}
