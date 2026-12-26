//! One frame being built: drawing commands, the nodes that take input, and the Fluent widgets that make both.

use crate::anim::Transitions;
use crate::edit::Edit;
use crate::paint::{Align, Color, Command, Measure, Paint, Point, Rect, TextStyle};
use crate::theme::Theme;
use std::time::{Duration, Instant};

/// Segoe Fluent Icons code points.
pub mod glyph {
    pub const ACCEPT: &str = "\u{E73E}";
    pub const BACK: &str = "\u{E72B}";
    pub const BLOCK: &str = "\u{ED1A}";
    pub const CLOSE: &str = "\u{E711}";
    pub const DELETE: &str = "\u{E74D}";
    pub const DESKTOP: &str = "\u{E7F4}";
    pub const ERROR: &str = "\u{E783}";
    pub const FAILED: &str = "\u{EB90}";
    pub const FILTER: &str = "\u{E71C}";
    pub const FOLDER: &str = "\u{E8B7}";
    pub const FOLDER_OPEN: &str = "\u{E838}";
    pub const KEY: &str = "\u{E8D7}";
    pub const OPEN: &str = "\u{E8A7}";
    pub const PALETTE: &str = "\u{E790}";
    pub const POWER: &str = "\u{E7E8}";
    pub const REFRESH: &str = "\u{E72C}";
    pub const RESET: &str = "\u{E894}";
    pub const REVEAL: &str = "\u{E7B3}";
    pub const SAVE: &str = "\u{E74E}";
    pub const SEARCH: &str = "\u{E721}";
    pub const SETTINGS: &str = "\u{E713}";
    pub const SHIELD: &str = "\u{EA18}";
    pub const SUCCEEDED: &str = "\u{EC61}";
}

/// What a node is for; together with an index it identifies the node across frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
#[allow(missing_docs)]
pub enum Part {
    Root,
    Label,
    Filters,
    Settings,
    Search,
    ClearSearch,
    Ratio,
    Resolution,
    Color,
    Exclusion,
    ClearExclusion,
    RemoveExclusion,
    Genre,
    Sort,
    Card,
    Set,
    Refresh,
    Retry,
    RetryMore,
    ResetFilters,
    Loading,
    Back,
    OpenInBrowser,
    Tag,
    Target,
    Apply,
    Key,
    RevealKey,
    GetKey,
    SaveKey,
    RemoveKey,
    Sfw,
    Sketchy,
    Nsfw,
    Folder,
    Startup,
    Theme,
    GitHub,
    License,
    Scrollbar,
    Menu,
    Toast,
    Page,
}

/// Identifies a node across frames: its part and, for lists, its position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Id(pub Part, pub u32);

impl From<Part> for Id {
    fn from(part: Part) -> Self {
        Self(part, 0)
    }
}

/// The kind of control a node is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Kind {
    Button,
    Link,
    Toggle(bool),
    Switch(bool),
    Check(bool),
    Radio(bool),
    Tab(bool),
    Edit,
    MenuItem,
    Heading,
    Text,
    /// A message screen readers announce when it appears.
    Status,
    Progress,
    /// Takes the pointer but is not announced.
    Handle,
}

impl Kind {
    /// Whether the keyboard can reach it.
    pub fn is_control(self) -> bool {
        !matches!(self, Self::Heading | Self::Text | Self::Status | Self::Progress | Self::Handle)
    }
}

/// A list whose items share one tab stop; the arrow keys move within it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(missing_docs)]
pub enum Group {
    Ratio,
    Resolution,
    Color,
    Genre,
    Sort,
    Cards,
    Tags,
    Target,
    Theme,
}

/// A scrolling area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[allow(missing_docs)]
pub enum Pane {
    Genres,
    Feed,
    Detail,
    Settings,
}

/// Something in the frame that takes input or is read by screen readers.
#[derive(Debug, Clone)]
pub struct Node {
    /// Its identity.
    pub id: Id,
    /// What it is.
    pub kind: Kind,
    /// Its name: the label, or what an icon button does.
    pub name: String,
    /// The text of an edit box, unless it is a secret.
    pub value: Option<String>,
    /// Its whole area.
    pub rect: Rect,
    /// The part of the area that is not scrolled out of view.
    pub visible: Rect,
    /// Whether it can be used.
    pub enabled: bool,
    /// Whether pointing at it shows its name.
    pub tip: bool,
    /// The list it belongs to.
    pub group: Option<Group>,
    /// The area it scrolls in.
    pub pane: Option<Pane>,
}

/// Which node the pointer and the keyboard are on.
#[derive(Debug, Clone, Copy, Default)]
pub struct Interaction {
    pub hover: Option<Id>,
    pub pressed: Option<Id>,
    pub focus: Option<Id>,
    /// Whether the focus is outlined: only while the keyboard is used.
    pub outline: bool,
}

/// Where the text of an edit box was drawn, to map the pointer to characters.
pub struct EditArea {
    pub id: Id,
    pub x: f32,
    pub style: TextStyle,
}

/// Something animated about a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Channel {
    Hover,
    Selected,
    Overlay,
    Image,
    Toast,
}

/// Pointer feedback, as in the WinUI templates.
pub const FEEDBACK: Duration = Duration::from_millis(83);
/// Overlays and images.
pub const FADE: Duration = Duration::from_millis(150);

/// A frame under construction.
pub struct Frame<'a> {
    pub theme: &'a Theme,
    pub measure: &'a dyn Measure,
    pub input: Interaction,
    pub motion: &'a mut Transitions<(Id, Channel)>,
    pub now: Instant,
    pub commands: Vec<Command>,
    pub nodes: Vec<Node>,
    pub edits: Vec<EditArea>,
    /// When the next frame is due although nothing moves, for example to blink the caret.
    pub wake: Option<Instant>,
    /// The caret's position in the focused edit box.
    pub caret: Option<Rect>,
    /// When the caret last moved, and how fast it blinks.
    pub blink: (Instant, Option<Duration>),
    /// Applied to everything drawn.
    pub alpha: f32,
    /// Moves everything drawn.
    pub shift: f32,
    pub group: Option<Group>,
    pub pane: Option<Pane>,
    /// The scrolling areas of this frame.
    pub areas: Vec<(Pane, Rect)>,
    clips: Vec<Rect>,
    labels: u32,
}

impl<'a> Frame<'a> {
    pub fn new(
        theme: &'a Theme,
        measure: &'a dyn Measure,
        input: Interaction,
        motion: &'a mut Transitions<(Id, Channel)>,
        now: Instant,
        window: Rect,
    ) -> Self {
        Self {
            theme,
            measure,
            input,
            motion,
            now,
            commands: Vec::with_capacity(256),
            nodes: Vec::with_capacity(64),
            edits: Vec::new(),
            wake: None,
            caret: None,
            blink: (now, None),
            alpha: 1.0,
            shift: 0.0,
            group: None,
            pane: None,
            areas: Vec::new(),
            clips: vec![window],
            labels: 0,
        }
    }

    // Drawing.

    pub fn fill(&mut self, rect: Rect, radius: f32, color: Color) {
        self.fill_with(rect, radius, Paint::Solid(color));
    }

    pub fn fill_with(&mut self, rect: Rect, radius: f32, paint: Paint) {
        if let Some((rect, paint)) = self.place(rect, paint) {
            self.commands.push(Command::Fill { rect, radius, paint });
        }
    }

    pub fn stroke(&mut self, rect: Rect, radius: f32, width: f32, color: Color) {
        if let Some((rect, Paint::Solid(color))) = self.place(rect, color.into()) {
            self.commands.push(Command::Stroke { rect, radius, width, color });
        }
    }

    pub fn text(&mut self, text: impl Into<String>, style: TextStyle, rect: Rect, color: Color, align: Align) {
        self.draw_text(text.into(), style, rect, color, align, false);
    }

    /// Draws text broken into lines and returns its height.
    pub fn paragraph(&mut self, text: &str, style: TextStyle, at: Rect, color: Color, align: Align) -> f32 {
        let height = self.measure.size(text, style, Some(at.w)).h;
        self.draw_text(text.to_owned(), style, Rect { h: height, ..at }, color, align, true);
        height
    }

    fn draw_text(&mut self, text: String, style: TextStyle, rect: Rect, color: Color, align: Align, wrap: bool) {
        if let Some((rect, Paint::Solid(color))) = self.place(rect, color.into()) {
            self.commands.push(Command::Text { text, style, rect, color, align, wrap });
        }
    }

    pub fn icon(&mut self, glyph: &str, size: f32, rect: Rect, color: Color) {
        self.text(glyph, TextStyle::icon(size), rect, color, Align::Center);
    }

    pub fn image(&mut self, url: &str, rect: Rect, radius: f32, opacity: f32) {
        let rect = rect.offset(0.0, self.shift);
        let opacity = opacity * self.alpha;
        if opacity > 0.0 && !rect.clip(self.clip()).is_empty() {
            self.commands.push(Command::Image { url: url.to_owned(), rect, radius, opacity });
        }
    }

    /// The indeterminate progress ring: an arc that grows, shrinks and turns.
    pub fn ring(&mut self, center: Point, size: f32, color: Color) {
        let turn = if self.motion.enabled {
            self.motion.keep_going();
            // Frames share one clock, so the ring never jumps.
            let millis = self.now.duration_since(self.blink.0).as_millis() % 2000;
            millis as f32 / 2000.0
        } else {
            0.25
        };
        let grow = (std::f32::consts::PI * turn).sin();
        self.commands.push(Command::Arc {
            center: Point { x: center.x, y: center.y + self.shift },
            radius: size / 2.0 - 1.5,
            width: 2.0,
            start: turn * 3.0 % 1.0,
            sweep: 0.08 + 0.42 * grow,
            color: color.fade(self.alpha),
        });
    }

    /// Applies the frame's movement and opacity; `None` when nothing would show.
    fn place(&self, rect: Rect, paint: Paint) -> Option<(Rect, Paint)> {
        let rect = rect.offset(0.0, self.shift);
        if rect.clip(self.clip()).is_empty() || self.alpha <= 0.0 {
            return None;
        }
        let paint = match paint {
            Paint::Solid(color) if color.a == 0.0 => return None,
            Paint::Solid(color) => color.fade(self.alpha).into(),
            Paint::Vertical { top, bottom, mut stops } => {
                for stop in &mut stops {
                    stop.1 = stop.1.fade(self.alpha);
                }
                Paint::Vertical { top: top + self.shift, bottom: bottom + self.shift, stops }
            }
        };
        Some((rect, paint))
    }

    fn clip(&self) -> Rect {
        self.clips[self.clips.len() - 1]
    }

    /// Limits drawing and input to a rectangle while `content` runs.
    pub fn clipped(&mut self, rect: Rect, content: impl FnOnce(&mut Self)) {
        let clip = rect.offset(0.0, self.shift).clip(self.clip());
        self.clips.push(clip);
        self.commands.push(Command::PushClip(clip));
        content(self);
        self.commands.push(Command::PopClip);
        self.clips.pop();
    }

    /// Runs `content` with nodes added to a list.
    pub fn grouped(&mut self, group: Group, content: impl FnOnce(&mut Self)) {
        let outer = self.group.replace(group);
        content(self);
        self.group = outer;
    }

    /// Asks for a frame at `at` at the latest.
    pub fn wake_at(&mut self, at: Instant) {
        self.wake = Some(self.wake.map_or(at, |wake| wake.min(at)));
    }

    // Nodes.

    pub fn node(&mut self, id: impl Into<Id>, kind: Kind, name: impl Into<String>, rect: Rect) -> &mut Node {
        // Input uses the final position, so nothing moves away from a click during an entrance.
        let visible = rect.clip(self.clip().offset(0.0, -self.shift));
        self.nodes.push(Node {
            id: id.into(),
            kind,
            name: name.into(),
            value: None,
            rect,
            visible,
            enabled: true,
            tip: false,
            group: self.group,
            pane: self.pane,
        });
        let last = self.nodes.len() - 1;
        &mut self.nodes[last]
    }

    /// A text that screen readers can reach.
    fn label_node(&mut self, kind: Kind, text: &str, rect: Rect) {
        self.labels += 1;
        self.node(Id(Part::Label, self.labels), kind, text, rect);
    }

    /// Draws one line of text and describes it.
    pub fn label(&mut self, text: &str, style: TextStyle, rect: Rect, color: Color, align: Align) {
        self.label_node(Kind::Text, text, rect);
        self.text(text, style, rect, color, align);
    }

    /// Draws a heading and describes it.
    pub fn heading(&mut self, text: &str, style: TextStyle, rect: Rect) {
        self.label_node(Kind::Heading, text, rect);
        self.text(text, style, rect, self.theme.text, Align::Left);
    }

    /// Draws wrapping text, describes it and returns its height.
    pub fn block(&mut self, text: &str, style: TextStyle, at: Rect, color: Color, align: Align) -> f32 {
        let h = self.paragraph(text, style, at, color, align);
        self.label_node(Kind::Text, text, Rect { h, ..at });
        h
    }

    pub fn width(&self, text: &str, style: TextStyle) -> f32 {
        self.measure.size(text, style, None).w.ceil()
    }

    pub fn is_hovered(&self, id: Id) -> bool {
        self.input.hover == Some(id) && self.input.pressed.is_none_or(|p| p == id)
    }

    pub fn is_pressed(&self, id: Id) -> bool {
        self.input.pressed == Some(id) && self.input.hover == Some(id)
    }

    pub fn is_focused(&self, id: Id) -> bool {
        self.input.focus == Some(id)
    }

    /// Picks between resting, hovered and pressed colours, fading into the hovered one.
    fn feedback(&mut self, id: Id, rest: Color, hover: Color, pressed: Color) -> Color {
        let target = if self.is_hovered(id) { 1.0 } else { 0.0 };
        let t = self.motion.value((id, Channel::Hover), target, FEEDBACK);
        if self.is_pressed(id) { pressed } else { rest.mix(hover, t) }
    }

    /// Outlines the node with the keyboard focus.
    pub fn focus_ring(&mut self, id: Id, rect: Rect, radius: f32) {
        if self.is_focused(id) && self.input.outline {
            self.stroke(rect.inset(-3.0), radius + 3.0, 2.0, self.theme.focus_outer);
            self.stroke(rect.inset(-1.0), radius + 1.0, 1.0, self.theme.focus_inner);
        }
    }

    // Widgets.

    /// A 32 px icon button of a title bar, highlighted while `open`.
    pub fn title_button(&mut self, id: impl Into<Id>, kind: Kind, at: Point, glyph: &str, size: f32, name: &str) {
        let (id, t) = (id.into(), self.theme);
        let rect = Rect::new(at.x, at.y, 32.0, 32.0);
        let open = kind == Kind::Toggle(true);
        let rest = if open { t.subtle_hover } else { Color::TRANSPARENT };
        let hover = if open { t.subtle_pressed } else { t.subtle_hover };
        self.node(id, kind, name, rect).tip = true;
        let fill = self.feedback(id, rest, hover, t.subtle_pressed);
        self.fill(rect, 4.0, fill);
        let color = match kind {
            Kind::Toggle(true) | Kind::Link => t.accent_text,
            _ if self.is_pressed(id) => t.text_secondary,
            _ => t.text,
        };
        self.icon(glyph, size, rect, color);
        self.focus_ring(id, rect, 4.0);
    }

    /// The width a [`Frame::button`] needs for its icon and label.
    pub fn button_width(&self, label: &str) -> f32 {
        self.width(label, TextStyle::BODY) + 14.0 + 8.0 + 24.0
    }

    /// An outlined button with an icon and a label.
    pub fn button(&mut self, id: impl Into<Id>, rect: Rect, glyph: &str, label: &str) {
        let (id, t) = (id.into(), self.theme);
        self.node(id, Kind::Button, label, rect);
        let fill = self.feedback(id, t.control, t.control_hover, t.control_pressed);
        self.fill(rect, 4.0, fill);
        self.raised_edge(rect, 4.0);
        let color = if self.is_pressed(id) { t.text_secondary } else { t.text };
        self.icon_and_label(rect, Some(glyph), 14.0, label, TextStyle::BODY, color);
        self.focus_ring(id, rect, 4.0);
    }

    /// The accent button of a screen; `busy` disables it and shows a ring in place of the icon.
    pub fn primary_button(&mut self, id: impl Into<Id>, rect: Rect, glyph: &str, label: &str, busy: bool) {
        let (id, t) = (id.into(), self.theme);
        self.node(id, Kind::Button, label, rect).enabled = !busy;
        let color = if busy {
            self.fill(rect, 4.0, t.accent_disabled);
            t.on_accent_disabled
        } else {
            let fill = self.feedback(id, t.accent, t.accent_hover, t.accent_pressed);
            self.fill(rect, 4.0, fill);
            if self.is_pressed(id) { t.on_accent_pressed } else { t.on_accent }
        };
        let icon = self.icon_and_label(rect, (!busy).then_some(glyph), 16.0, label, TextStyle::BODY, color);
        if busy {
            self.ring(icon.center(), 16.0, color);
        }
        self.focus_ring(id, rect, 4.0);
    }

    /// The small accent button on a wallpaper; the node is added by the caller.
    pub fn compact_button(&mut self, id: Id, rect: Rect, label: &str) {
        let t = self.theme;
        let fill = self.feedback(id, t.accent, t.accent_hover, t.accent_pressed);
        self.fill(rect, 4.0, fill);
        let color = if self.is_pressed(id) { t.on_accent_pressed } else { t.on_accent };
        self.text(label, TextStyle::CAPTION, rect, color, Align::Center);
        self.focus_ring(id, rect, 4.0);
    }

    /// Draws an icon and a label side by side in the middle of `rect`; returns the icon's box.
    fn icon_and_label(
        &mut self,
        rect: Rect,
        glyph: Option<&str>,
        size: f32,
        label: &str,
        style: TextStyle,
        color: Color,
    ) -> Rect {
        let width = self.width(label, style);
        let x = (rect.x + (rect.w - size - 8.0 - width) / 2.0).round();
        let icon = Rect::new(x, rect.y, size, rect.h);
        if let Some(glyph) = glyph {
            self.icon(glyph, size, icon, color);
        }
        self.text(label, style, Rect::new(x + size + 8.0, rect.y, width + 1.0, rect.h), color, Align::Left);
        icon
    }

    /// An outline that is heavier along one edge, which lifts the shape off the surface: the lit upper edge of a dark
    /// theme, the shaded lower one of a light theme.
    fn raised_edge(&mut self, rect: Rect, radius: f32) {
        let t = self.theme;
        self.stroke(rect, radius, 1.0, t.control_stroke);
        let y = if t.dark { rect.y } else { rect.bottom() - 1.0 };
        let extra = t.control_edge.fade(0.5);
        self.clipped(Rect::new(rect.x, y, rect.w, 1.0), |f| f.stroke(rect, radius, 1.0, extra));
    }

    /// A pill that is one choice of a group.
    pub fn chip(&mut self, id: Id, rect: Rect, label: &str, selected: bool) {
        let t = self.theme;
        let radius = rect.h / 2.0;
        self.node(id, Kind::Radio(selected), label, rect);
        let s = self.motion.value((id, Channel::Selected), if selected { 1.0 } else { 0.0 }, FEEDBACK);
        self.fill(rect, radius, t.control.mix(t.accent, s));
        if !selected || t.high_contrast {
            self.stroke(rect, radius, 1.0, t.control_stroke);
        }
        let layer = self.feedback(id, Color::TRANSPARENT, t.subtle_hover, t.subtle_pressed);
        self.fill(rect, radius, layer);
        let style = TextStyle { strong: selected, ..TextStyle::CAPTION };
        self.text(label, style, rect, if selected { t.on_accent } else { t.text }, Align::Center);
        self.focus_ring(id, rect, radius);
    }

    /// The width of a chip whose label may turn semi-bold.
    pub fn chip_width(&self, label: &str, padding: f32) -> f32 {
        self.width(label, TextStyle::CAPTION.strong()) + 2.0 * padding
    }

    /// A segmented control: `labels` side by side, `columns` to a row. Returns its height.
    pub fn segments(&mut self, part: Part, at: Rect, columns: usize, labels: &[&str], selected: usize) -> f32 {
        let t = self.theme;
        let rows = labels.len().div_ceil(columns);
        let height = rows as f32 * 32.0 - 2.0 + 6.0;
        let track = Rect { h: height, ..at };
        self.fill(track, 6.0, t.track);
        self.stroke(track, 6.0, 1.0, t.control_stroke);
        let width = (at.w - 6.0 - 2.0 * (columns as f32 - 1.0)) / columns as f32;
        for (i, label) in labels.iter().enumerate() {
            let id = Id(part, i as u32);
            let (column, row) = ((i % columns) as f32, (i / columns) as f32);
            let rect = Rect::new(at.x + 3.0 + column * (width + 2.0), at.y + 3.0 + row * 32.0, width, 30.0);
            let on = i == selected;
            self.node(id, Kind::Radio(on), *label, rect);
            let s = self.motion.value((id, Channel::Selected), if on { 1.0 } else { 0.0 }, FEEDBACK);
            self.fill(rect, 4.0, Color::TRANSPARENT.mix(t.segment, s));
            if on {
                self.stroke(rect, 4.0, 1.0, t.card_stroke);
            }
            let layer = self.feedback(id, Color::TRANSPARENT, t.subtle_hover, t.subtle_pressed);
            self.fill(rect, 4.0, layer);
            let style = TextStyle { strong: on, ..TextStyle::BODY.sized(13.0) };
            let color = if on { t.segment_text() } else { t.text_secondary };
            self.text(*label, style, rect.inset(4.0), color, Align::Center);
            self.focus_ring(id, rect, 4.0);
        }
        height
    }

    /// A round colour swatch; a ring marks the selected one.
    pub fn swatch(&mut self, id: Id, at: Point, color: Color, name: &str, selected: bool) {
        let t = self.theme;
        let rect = Rect::new(at.x, at.y, 22.0, 22.0);
        self.node(id, Kind::Radio(selected), name, rect).tip = true;
        if selected {
            self.stroke(rect, 11.0, 2.0, t.text);
        }
        self.fill(rect.inset(3.0), 8.0, color);
        let stroke = self.feedback(id, t.control_stroke, t.control_strong, t.text_secondary);
        self.stroke(rect.inset(3.0), 8.0, 1.0, stroke);
        self.focus_ring(id, rect, 11.0);
    }

    /// A text link. Returns its width.
    pub fn link(&mut self, id: impl Into<Id>, at: Point, label: &str) -> f32 {
        let (id, t) = (id.into(), self.theme);
        let rect = Rect::new(at.x, at.y, self.width(label, TextStyle::CAPTION) + 12.0, 24.0);
        self.node(id, Kind::Link, label, rect);
        let fill = self.feedback(id, Color::TRANSPARENT, t.subtle_hover, t.subtle_pressed);
        self.fill(rect, 4.0, fill);
        self.text(label, TextStyle::CAPTION, rect, t.accent_text, Align::Center);
        self.focus_ring(id, rect, 4.0);
        rect.w
    }

    /// A check box with its label. Returns its width.
    pub fn check_box(&mut self, id: impl Into<Id>, at: Point, label: &str, checked: bool, enabled: bool) -> f32 {
        let (id, t) = (id.into(), self.theme);
        let width = self.width(label, TextStyle::BODY) + 28.0;
        let rect = Rect::new(at.x, at.y, width, 32.0);
        self.node(id, Kind::Check(checked), label, rect).enabled = enabled;
        let square = Rect::new(at.x, at.y + 6.0, 20.0, 20.0);
        if checked {
            let fill = match enabled {
                true => self.feedback(id, t.accent, t.accent_hover, t.accent_pressed),
                false => t.accent_disabled,
            };
            self.fill(square, 4.0, fill);
            if t.high_contrast {
                self.stroke(square, 4.0, 1.0, t.control_strong_disabled);
            }
            self.icon(glyph::ACCEPT, 12.0, square, if enabled { t.on_accent } else { t.on_accent_disabled });
        } else {
            let fill = self.feedback(id, t.track, t.track_hover, t.track_hover);
            self.fill(square, 4.0, fill);
            self.stroke(square, 4.0, 1.0, if enabled { t.control_strong } else { t.control_strong_disabled });
        }
        let color = if enabled { t.text } else { t.text_disabled };
        self.text(label, TextStyle::BODY, Rect::new(at.x + 28.0, at.y, width - 27.0, 32.0), color, Align::Left);
        self.focus_ring(id, rect, 4.0);
        width
    }

    /// A 40 × 20 px on/off switch.
    pub fn switch(&mut self, id: impl Into<Id>, at: Point, name: &str, on: bool) {
        let (id, t) = (id.into(), self.theme);
        let rect = Rect::new(at.x, at.y, 40.0, 20.0);
        self.node(id, Kind::Switch(on), name, rect);
        let s = self.motion.value((id, Channel::Selected), if on { 1.0 } else { 0.0 }, FADE);
        let hover = self.motion.value((id, Channel::Hover), if self.is_hovered(id) { 1.0 } else { 0.0 }, FEEDBACK);
        self.fill(rect, 10.0, t.track.mix(t.accent, s));
        if s < 1.0 || t.high_contrast {
            self.stroke(rect, 10.0, 1.0, t.control_strong.fade(if on { 1.0 - s } else { 1.0 }));
        }
        let size = 12.0 + 2.0 * hover;
        let center = at.x + 10.0 + 20.0 * s;
        let knob = Rect::new(center - size / 2.0, at.y + 10.0 - size / 2.0, size, size);
        self.fill(knob, size / 2.0, t.text_secondary.mix(t.on_accent, s));
        self.focus_ring(id, rect, 10.0);
    }

    /// A single-line text box. `insets` is the space left of and right of the text.
    #[allow(clippy::too_many_arguments)]
    pub fn edit(
        &mut self,
        id: impl Into<Id>,
        rect: Rect,
        insets: (f32, f32),
        style: TextStyle,
        edit: &mut Edit,
        (name, placeholder): (&str, &str),
        revealed: bool,
    ) {
        let (id, t) = (id.into(), self.theme);
        let focused = self.is_focused(id);
        let shown = match edit.is_secret() && !revealed {
            true => "\u{25CF}".repeat(edit.text().chars().count()),
            false => edit.text().to_owned(),
        };
        let value = (!edit.is_secret()).then(|| edit.text().to_owned());
        self.node(id, Kind::Edit, name, rect).value = value;

        let hover = self.feedback(id, t.control, t.control_hover, t.control_hover);
        self.fill(rect, 4.0, if focused { t.control_input } else { hover });
        self.stroke(rect, 4.0, 1.0, t.control_stroke);
        // The line along the bottom edge, following the rounded corners.
        let (height, color) = if focused { (2.0, t.accent) } else { (1.0, t.control_strong) };
        self.clipped(Rect::new(rect.x, rect.bottom() - height, rect.w, height), |f| f.stroke(rect, 4.0, height, color));

        let inner = Rect::new(rect.x + insets.0, rect.y, rect.w - insets.0 - insets.1, rect.h);
        if shown.is_empty() {
            self.text(placeholder, style, inner, t.text_secondary, Align::Left);
        }
        // Positions refer to the drawn text, where a secret's characters are dots.
        let position = |f: &Self, index: usize| match edit.is_secret() && !revealed {
            true => f.measure.position(&shown, style, edit.text()[..index].chars().count() * "\u{25CF}".len()),
            false => f.measure.position(&shown, style, index),
        };
        let caret = position(self, edit.caret());
        let selection = edit.selection();
        let range = (position(self, selection.start), position(self, selection.end));
        let width = self.measure.size(&shown, style, None).w;
        let furthest = (width + 1.0 - inner.w).max(0.0);
        edit.scroll = if focused { edit.scroll.clamp(caret + 1.0 - inner.w, caret).clamp(0.0, furthest) } else { 0.0 };
        let x = inner.x - edit.scroll;
        self.edits.push(EditArea { id, x, style });
        let line = Rect::new(x, rect.y + (rect.h - style.line) / 2.0, 1.0, style.line);
        let bounds = Rect { x: inner.x - 1.0, w: inner.w + 2.0, ..inner };
        self.clipped(bounds, |f| {
            if focused && !selection.is_empty() {
                let marked = Rect { x: x + range.0, w: range.1 - range.0, ..line };
                f.fill(marked, 0.0, t.accent.fade(if t.high_contrast { 1.0 } else { 0.4 }));
            }
            if !shown.is_empty() {
                f.text(shown, style, Rect { x, w: width + 2.0, ..rect }, t.text, Align::Left);
            }
            if focused {
                let caret = Rect { x: (x + caret).round(), ..line };
                f.caret = Some(caret);
                if f.caret_visible() {
                    f.fill(caret, 0.0, t.text);
                }
            }
        });
    }

    fn caret_visible(&mut self) -> bool {
        let (since, Some(interval)) = self.blink else { return true };
        let phase = self.now.saturating_duration_since(since).as_millis() / interval.as_millis().max(1);
        self.wake_at(since + interval * (phase as u32 + 1));
        phase.is_multiple_of(2)
    }

    /// The small button inside a text box: clear, or show the secret.
    pub fn edit_button(&mut self, id: impl Into<Id>, edit: Rect, glyph: &str, name: &str) {
        let (id, t) = (id.into(), self.theme);
        let rect = Rect::new(edit.right() - 30.0, edit.y + (edit.h - 24.0) / 2.0, 26.0, 24.0);
        self.node(id, Kind::Handle, name, rect);
        let fill = self.feedback(id, Color::TRANSPARENT, t.subtle_hover, t.subtle_pressed);
        self.fill(rect, 4.0, fill);
        self.icon(glyph, 11.0, rect, t.text_secondary);
    }

    /// A card: the surface of settings rows and the filters panel.
    pub fn card(&mut self, rect: Rect) {
        self.fill(rect, 8.0, self.theme.card);
        self.stroke(rect, 8.0, 1.0, self.theme.card_stroke);
    }

    /// A hairline across the flyout.
    pub fn divider(&mut self, y: f32, width: f32) {
        self.fill(Rect::new(0.0, y, width, 1.0), 0.0, self.theme.divider);
    }

    /// A surface that floats over the content: refresh button, toast, menus and tooltips.
    pub fn floating(&mut self, rect: Rect, radius: f32, fill: Color) {
        // A soft shadow from a few translucent outlines; it needs no blur and so costs nothing.
        for (grow, alpha) in [(3.0, 0.03), (2.0, 0.05), (1.0, 0.08)] {
            let shadow = Color { a: alpha, ..Color::TRANSPARENT };
            self.fill(rect.inset(-grow).offset(0.0, 1.0), radius + grow, shadow);
        }
        self.fill(rect, radius, fill);
        self.stroke(rect, radius, 1.0, self.theme.floating_stroke);
    }

    /// A round button that floats over the wallpapers.
    pub fn floating_button(&mut self, id: impl Into<Id>, at: Point, glyph: &str, name: &str) {
        let (id, t) = (id.into(), self.theme);
        let rect = Rect::new(at.x, at.y, 40.0, 40.0);
        self.node(id, Kind::Button, name, rect).tip = true;
        let fill = self.feedback(id, t.floating, t.floating_hover, t.floating_pressed);
        self.floating(rect, 20.0, fill);
        self.icon(glyph, 16.0, rect, if self.is_pressed(id) { t.text_secondary } else { t.text });
        self.focus_ring(id, rect, 20.0);
    }
}

/// Lays out boxes of the given widths in rows. Returns their positions and the total height.
pub fn wrap(widths: &[f32], width: f32, height: f32, gap: f32) -> (Vec<Point>, f32) {
    let (mut x, mut y) = (0.0, 0.0);
    let mut places = Vec::with_capacity(widths.len());
    for w in widths {
        if x > 0.0 && x + w > width {
            (x, y) = (0.0, y + height + gap);
        }
        places.push(Point { x, y });
        x += w + gap;
    }
    (places, if widths.is_empty() { 0.0 } else { y + height })
}
