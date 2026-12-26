//! The flyout: turns input into changes of the shell and lays out frames.

use crate::anim::{Transitions, ease_out, progress};
use crate::edit::Edit;
use crate::frame::{Channel, EditArea, Frame, Group, Id, Interaction, Kind, Node, Pane, Part, glyph};
use crate::paint::{Command, Measure, Paint, Point, Rect};
use crate::scroll::Scroll;
use crate::theme::Theme;
use crate::views::{self, CARD_STEP};
use salter_core::feed::{Resolution, exclusions};
use salter_core::layout::is_near_end;
use salter_core::model::{Outcome, Page, Shell};
use salter_core::strings as s;
use salter_core::wallhaven::{Purity, Ratio, Sorting};
use std::time::{Duration, Instant};

/// How the flyout looks and moves, from the system's settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Appearance {
    /// The colours.
    pub theme: Theme,
    /// Whether the window has an acrylic backdrop; otherwise the flyout fills its background.
    pub acrylic: bool,
    /// Whether the flyout draws the window's outline, where the system does not.
    pub outline: bool,
    /// Whether Windows animation effects are on.
    pub animations: bool,
    /// How far one notch of the mouse wheel scrolls, in logical pixels.
    pub wheel: f32,
    /// How long the caret stays on or off; `None` when it does not blink.
    pub caret_blink: Option<Duration>,
}

/// Knows which images have been loaded.
pub trait ImageSource {
    /// Whether the image can be drawn.
    fn is_loaded(&self, url: &str) -> bool;
}

/// Something only the host can do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Hide the window.
    Hide,
    /// Open a page in the browser.
    OpenUrl(String),
    /// Let the user pick the download folder.
    PickFolder,
    /// Put a text on the clipboard.
    Copy(String),
    /// Read the clipboard and pass its text to [`Flyout::paste`].
    Paste,
}

/// A frame to draw.
pub struct Scene {
    /// The drawing commands.
    pub commands: Vec<Command>,
    /// The images to load, most urgent first; all others can be released.
    pub images: Vec<String>,
    /// Whether the next frame should follow at once.
    pub animating: bool,
    /// When the next frame is due otherwise.
    pub wake: Option<Instant>,
    /// The caret of the focused text box, for input methods.
    pub caret: Option<Rect>,
}

/// A mouse button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Button {
    Left,
    Right,
}

/// The modifier keys held down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[allow(missing_docs)]
pub struct Modifiers {
    pub ctrl: bool,
    pub shift: bool,
}

/// A key the flyout reacts to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Key {
    Escape,
    Tab,
    Enter,
    Space,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Backspace,
    Delete,
    ContextMenu,
    /// A letter, upper case; only useful together with Ctrl.
    Letter(char),
}

/// What the screens keep between frames.
pub(crate) struct ViewState {
    pub search: Edit,
    pub exclusion: Edit,
    pub key: Edit,
    pub genre_scroll: Scroll,
    pub feed_scroll: Scroll,
    pub detail_scroll: Scroll,
    pub settings_scroll: Scroll,
    /// The images this frame needs, most urgent first.
    pub images: Vec<String>,
}

pub(crate) struct Menu {
    pub at: Point,
    pub items: Vec<MenuEntry>,
    pub selected: Option<usize>,
}

pub(crate) struct MenuEntry {
    pub label: String,
    pub glyph: Option<&'static str>,
    pub enabled: bool,
    action: MenuAction,
}

#[derive(Clone)]
enum MenuAction {
    Exclude(String),
    Undo(Id),
    Cut(Id),
    Copy(Id),
    Paste(Id),
    SelectAll(Id),
}

/// What moving the pointer does while it is held down.
enum Drag {
    /// Extends the selection of a text box.
    Select(Id),
    /// Moves the scroll bar; holds the pointer's distance from its top.
    Scrollbar(f32),
    /// Follows a finger.
    Touch { start: Point, last: Point, at: Instant, velocity: f32, pane: Option<Pane>, moved: bool },
}

const PAGE_FADE: Duration = Duration::from_millis(150);
const OPEN_FADE: Duration = Duration::from_millis(180);
const ENTRANCE: f32 = 12.0;
const TIP_DELAY: Duration = Duration::from_millis(700);
const LONG_PRESS: Duration = Duration::from_millis(500);

/// The whole flyout.
pub struct Flyout {
    /// The state behind the screens.
    pub shell: Shell,
    view: ViewState,
    appearance: Appearance,
    motion: Transitions<(Id, Channel)>,
    interaction: Interaction,
    pointer: Option<Point>,
    hover_since: Instant,
    caret_since: Instant,
    drag: Option<Drag>,
    menu: Option<Menu>,
    window: Rect,
    nodes: Vec<Node>,
    edits: Vec<EditArea>,
    areas: Vec<(Pane, Rect)>,
    requests: Vec<Request>,
    /// The screen last drawn, and the generations of its content.
    page: Page,
    feed_generation: u64,
    detail_generation: u64,
    entered: Instant,
    opened: Instant,
    last_frame: Instant,
}

impl Flyout {
    /// Creates the flyout.
    pub fn new(shell: Shell, appearance: Appearance) -> Self {
        let now = Instant::now();
        let long_ago = now.checked_sub(Duration::from_secs(1)).unwrap_or(now);
        let mut key = Edit::secret();
        key.set(shell.preferences.key().unwrap_or_default());
        Self {
            view: ViewState {
                search: Edit::default(),
                exclusion: Edit::with_limit(40),
                key,
                genre_scroll: Scroll::default(),
                feed_scroll: Scroll::default(),
                detail_scroll: Scroll::default(),
                settings_scroll: Scroll::default(),
                images: Vec::new(),
            },
            shell,
            appearance,
            motion: Transitions::new(now),
            interaction: Interaction::default(),
            pointer: None,
            hover_since: now,
            caret_since: now,
            drag: None,
            menu: None,
            window: Rect::default(),
            nodes: Vec::new(),
            edits: Vec::new(),
            areas: Vec::new(),
            requests: Vec::new(),
            page: Page::Feed,
            feed_generation: 0,
            detail_generation: 0,
            entered: long_ago,
            opened: long_ago,
            last_frame: now,
        }
    }

    /// Changes the look, for example when the Windows theme changes.
    pub fn set_appearance(&mut self, appearance: Appearance) {
        self.appearance = appearance;
    }

    /// Takes the requests made since the last call.
    pub fn take_requests(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.requests)
    }

    /// The nodes of the last frame.
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    /// The node with the keyboard focus.
    pub fn focus(&self) -> Option<Id> {
        self.interaction.focus
    }

    /// Whether the pointer is over a text box.
    pub fn wants_text_cursor(&self) -> bool {
        self.interaction.hover.and_then(|id| self.node(id)).is_some_and(|n| n.kind == Kind::Edit)
    }

    /// The window has been shown: loads the feed the first time, focuses the screen and starts the entrance.
    pub fn shown(&mut self) {
        self.shell.opened();
        self.opened = Instant::now();
        self.last_frame = self.opened;
        self.interaction = Interaction::default();
        self.focus_page();
    }

    /// The window has been hidden.
    pub fn hidden(&mut self) {
        self.menu = None;
        self.drag = None;
        self.pointer = None;
        self.interaction = Interaction::default();
    }

    /// Hands the result of a task to the shell.
    pub fn finish(&mut self, outcome: Outcome) {
        self.shell.finish(outcome);
        self.sync();
    }

    /// Shows the settings.
    pub fn show_settings(&mut self) {
        self.menu = None;
        self.shell.show_settings();
        self.sync();
    }

    // Frames.

    /// Lays out the next frame. Call [`Shell::take_tasks`] afterwards: nearing the end of the list loads more.
    pub fn scene(&mut self, width: f32, height: f32, measure: &dyn Measure, images: &dyn ImageSource) -> Scene {
        let now = Instant::now();
        self.window = Rect::new(0.0, 0.0, width, height);
        let moving = self.step(now);
        self.motion.enabled = self.appearance.animations;
        self.motion.begin(now);
        self.view.images.clear();

        let tip = self.tip();
        let (view, theme) = (&mut self.view, &self.appearance.theme);
        let mut f = Frame::new(theme, measure, self.interaction, &mut self.motion, now, self.window);
        f.blink = (self.caret_since, self.appearance.caret_blink);
        if self.appearance.acrylic {
            f.fill(self.window, 0.0, theme.glass);
        } else {
            let stops = vec![(0.0, theme.solid[0]), (1.0, theme.solid[1])];
            f.fill_with(self.window, 0.0, Paint::Vertical { top: 0.0, bottom: height, stops });
        }

        let page = self.shell.page();
        let mut entering = false;
        if self.appearance.animations {
            let (faded, opened) = (progress(self.entered, PAGE_FADE, now), progress(self.opened, OPEN_FADE, now));
            entering = faded < 1.0 || opened < 1.0;
            f.alpha = ease_out(faded) * ease_out(opened);
            // The details come up from below, like a sheet; so does the whole flyout as it opens.
            let rise = if page == Page::Detail { 1.0 - ease_out(faded) } else { 0.0 };
            f.shift = ENTRANCE * rise.max(1.0 - ease_out(opened));
        }
        match page {
            Page::Feed => views::feed(&mut f, &self.shell, view, images, self.window),
            Page::Detail => views::detail(&mut f, &self.shell.detail, view, images, self.window),
            Page::Settings => views::settings(&mut f, &self.shell.preferences, view, self.window),
        }
        (f.alpha, f.shift) = (1.0, 0.0);
        views::toast(&mut f, &self.shell.toast, self.window);
        if let Some(menu) = &self.menu {
            // Only the menu takes input; a click elsewhere closes it.
            f.nodes.clear();
            views::menu(&mut f, menu, self.window);
        } else if let Some(node) = tip.and_then(|id| f.nodes.iter().find(|n| n.id == id)).cloned() {
            if now >= self.hover_since + TIP_DELAY {
                views::tooltip(&mut f, &node, self.window);
            } else {
                f.wake_at(self.hover_since + TIP_DELAY);
            }
        }
        if let Some(Drag::Touch { moved: false, at, .. }) = self.drag {
            f.wake_at(at + LONG_PRESS);
        }
        if self.appearance.outline {
            f.stroke(self.window, 0.0, 1.0, theme.rim);
        }

        let Frame { commands, nodes, edits, areas, mut wake, caret, .. } = f;
        (self.nodes, self.edits, self.areas) = (nodes, edits, areas);
        let animating = self.motion.end() || moving || entering;
        // Whatever moved under a resting pointer is hovered in the next frame.
        if self.update_hover(now) {
            wake = Some(now);
        }
        let scroll = &self.view.feed_scroll;
        if page == Page::Feed && is_near_end(scroll.offset(), scroll.viewport(), scroll.viewport() + scroll.max()) {
            self.shell.load_more();
        }
        Scene { commands, images: std::mem::take(&mut self.view.images), animating, wake, caret }
    }

    /// Advances everything that scrolls.
    fn step(&mut self, now: Instant) -> bool {
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.05);
        self.last_frame = now;
        let view = &mut self.view;
        let panes = [&mut view.genre_scroll, &mut view.feed_scroll, &mut view.detail_scroll, &mut view.settings_scroll];
        let mut moving = false;
        for scroll in panes {
            moving |= scroll.step(dt);
        }
        if let Some(Drag::Touch { start, at, moved: false, .. }) = self.drag
            && now >= at + LONG_PRESS
        {
            self.drag = None;
            self.interaction.pressed = None;
            self.context_menu_at(start);
        }
        moving
    }

    /// The hovered node, if pointing at it shows its name.
    fn tip(&self) -> Option<Id> {
        let id = self.interaction.hover.filter(|_| self.interaction.pressed.is_none() && self.drag.is_none())?;
        self.node(id).filter(|n| n.tip && !n.name.is_empty()).map(|n| n.id)
    }

    fn node(&self, id: Id) -> Option<&Node> {
        self.nodes.iter().find(|n| n.id == id)
    }

    fn node_at(&self, p: Point) -> Option<&Node> {
        self.nodes
            .iter()
            .rev()
            .find(|n| n.visible.contains(p) && (n.kind.is_control() || n.kind == Kind::Handle || n.tip))
    }

    /// Brings the view up to date after the shell changed.
    fn sync(&mut self) {
        if self.feed_generation != self.shell.feed.generation() {
            self.feed_generation = self.shell.feed.generation();
            self.view.feed_scroll.reset();
            if let Some(Id(Part::Card | Part::Set, _)) = self.interaction.focus {
                self.interaction.focus = None;
            }
        }
        if self.detail_generation != self.shell.detail.generation() {
            self.detail_generation = self.shell.detail.generation();
            if self.shell.page() == Page::Detail {
                self.view.detail_scroll.reset();
            }
        }
        if self.page != self.shell.page() {
            self.page = self.shell.page();
            self.entered = Instant::now();
            // The focus would otherwise stay on something that is no longer shown.
            self.focus_page();
        }
    }

    fn focus_page(&mut self) {
        if self.shell.page() == Page::Feed {
            self.set_focus(Part::Search.into());
            self.view.search.select_all();
        } else {
            self.set_focus(Part::Back.into());
        }
    }

    fn set_focus(&mut self, id: Id) {
        self.interaction.focus = Some(id);
        self.caret_since = Instant::now();
    }

    // The pointer.

    /// Finds the node under the pointer. Returns whether it changed.
    fn update_hover(&mut self, now: Instant) -> bool {
        let hover = self.pointer.and_then(|p| self.node_at(p)).filter(|n| n.enabled).map(|n| n.id);
        let changed = hover != self.interaction.hover;
        if changed {
            self.interaction.hover = hover;
            self.hover_since = now;
        }
        changed
    }

    /// The pointer moved.
    pub fn pointer_moved(&mut self, p: Point, measure: &dyn Measure) {
        if self.pointer == Some(p) {
            return;
        }
        self.pointer = Some(p);
        match self.drag {
            Some(Drag::Select(id)) => self.place_caret(id, p, true, measure),
            Some(Drag::Scrollbar(grab)) => {
                let scroll = &mut self.view.settings_scroll;
                let Some((_, area)) = self.areas.iter().find(|a| a.0 == Pane::Settings) else { return };
                let length = (area.h * scroll.viewport() / (scroll.viewport() + scroll.max())).max(32.0);
                scroll.to((p.y - grab - area.y) / (area.h - length).max(1.0) * scroll.max(), false);
            }
            _ => {}
        }
        self.update_hover(Instant::now());
    }

    /// The pointer left the window.
    pub fn pointer_left(&mut self) {
        self.pointer = None;
        self.update_hover(Instant::now());
    }

    /// A button went down. `clicks` counts quick presses at the same place.
    pub fn pointer_pressed(&mut self, p: Point, button: Button, clicks: u32, shift: bool, measure: &dyn Measure) {
        self.pointer_moved(p, measure);
        self.interaction.outline = false;
        // Hides a tooltip until the pointer moves to another node.
        self.hover_since = Instant::now() + Duration::from_secs(3600);
        if self.menu.is_some() && self.interaction.hover.is_none() {
            self.menu = None;
            return;
        }
        let Some(node) = self.node_at(p).cloned() else {
            // A press on the background takes the focus from a text box.
            self.interaction.focus = None;
            return;
        };
        if button == Button::Right || !node.enabled {
            return;
        }
        self.interaction.pressed = Some(node.id);
        match node.kind {
            Kind::Edit => {
                self.set_focus(node.id);
                let index = self.index_at(node.id, p, measure);
                match (clicks, self.edit(node.id)) {
                    (2, Some(edit)) => edit.select_word(index),
                    (3.., Some(edit)) => edit.select_all(),
                    _ => {
                        self.place_caret(node.id, p, shift, measure);
                        self.drag = Some(Drag::Select(node.id));
                    }
                }
            }
            Kind::Handle if node.id.0 == Part::Scrollbar => self.drag = Some(Drag::Scrollbar(p.y - node.rect.y)),
            Kind::Handle | Kind::MenuItem => {}
            _ if node.kind.is_control() => self.set_focus(node.id),
            _ => {}
        }
    }

    /// A button went up. A press and release on the same node activates it.
    pub fn pointer_released(&mut self, p: Point, button: Button, measure: &dyn Measure) {
        self.pointer_moved(p, measure);
        if button == Button::Right {
            if self.menu.is_none() {
                self.context_menu_at(p);
            }
            return;
        }
        self.drag = None;
        let pressed = self.interaction.pressed.take();
        if pressed.is_some() && pressed == self.interaction.hover {
            self.activate(pressed);
        }
    }

    /// The button's release will not arrive, for example because another window took the pointer.
    pub fn pointer_cancelled(&mut self) {
        self.interaction.pressed = None;
        self.drag = None;
    }

    /// The wheel turned by `notches`; positive values scroll down or right. Fractions come from touchpads, which
    /// scroll smoothly by themselves.
    pub fn wheel(&mut self, p: Point, notches: f32, horizontal: bool) {
        self.menu = None;
        let pane = match self.areas.iter().find(|a| a.0 == Pane::Genres && a.1.contains(p)) {
            Some(area) => area.0,
            None if horizontal => return,
            None => match self.main_pane() {
                Some(pane) => pane,
                None => return,
            },
        };
        let glide = self.appearance.animations && notches.fract() == 0.0;
        let step = self.appearance.wheel;
        self.scroll(pane).by(notches * step, glide);
    }

    /// The pane the keyboard and the wheel scroll.
    fn main_pane(&self) -> Option<Pane> {
        self.areas.iter().map(|a| a.0).find(|p| *p != Pane::Genres)
    }

    fn scroll(&mut self, pane: Pane) -> &mut Scroll {
        match pane {
            Pane::Genres => &mut self.view.genre_scroll,
            Pane::Feed => &mut self.view.feed_scroll,
            Pane::Detail => &mut self.view.detail_scroll,
            Pane::Settings => &mut self.view.settings_scroll,
        }
    }

    // Touch.

    /// A finger touched the flyout.
    pub fn touch_pressed(&mut self, p: Point, measure: &dyn Measure) {
        self.pointer_pressed(p, Button::Left, 1, false, measure);
        for pane in [Pane::Genres, Pane::Feed, Pane::Detail, Pane::Settings] {
            self.scroll(pane).flick(0.0);
        }
        if !matches!(self.drag, Some(Drag::Scrollbar(_))) {
            let pane = self.areas.iter().find(|a| a.1.contains(p)).map(|a| a.0);
            self.drag = Some(Drag::Touch { start: p, last: p, at: Instant::now(), velocity: 0.0, pane, moved: false });
        }
    }

    /// The finger moved.
    pub fn touch_moved(&mut self, p: Point, measure: &dyn Measure) {
        let Some(Drag::Touch { start, last, at, velocity, pane, moved }) = &mut self.drag else {
            return self.pointer_moved(p, measure);
        };
        if !*moved && (p.x - start.x).hypot(p.y - start.y) < 8.0 {
            return;
        }
        *moved = true;
        self.interaction.pressed = None;
        let horizontal = *pane == Some(Pane::Genres);
        let delta = if horizontal { last.x - p.x } else { last.y - p.y };
        let now = Instant::now();
        let dt = now.duration_since(*at).as_secs_f32().max(0.001);
        *velocity = 0.6 * *velocity + 0.4 * delta / dt;
        (*last, *at) = (p, now);
        if let Some(pane) = *pane {
            self.scroll(pane).by(delta, false);
        }
    }

    /// The finger was lifted.
    pub fn touch_released(&mut self, p: Point, measure: &dyn Measure) {
        if let Some(Drag::Touch { moved: true, velocity, pane, at, .. }) = self.drag {
            self.drag = None;
            if let Some(pane) = pane
                && at.elapsed() < Duration::from_millis(80)
            {
                self.scroll(pane).flick(velocity.clamp(-6000.0, 6000.0));
            }
        } else if self.drag.is_some() || self.interaction.pressed.is_some() {
            self.pointer_released(p, Button::Left, measure);
        }
        // Nothing stays hovered under a finger that is gone.
        self.pointer_left();
    }

    // The keyboard.

    /// A key went down. Returns whether the flyout used it.
    pub fn key(&mut self, key: Key, modifiers: Modifiers) -> bool {
        if self.menu.is_some() {
            return self.menu_key(key);
        }
        if key == Key::Escape {
            if !self.shell.escape() {
                self.requests.push(Request::Hide);
            }
            self.sync();
            return true;
        }
        if modifiers.ctrl && key == Key::Letter('K') {
            self.shell.back();
            self.sync();
            self.focus_page();
            return true;
        }
        if key == Key::Tab {
            self.interaction.outline = true;
            self.move_focus(modifiers.shift);
            return true;
        }
        let focus = self.interaction.focus;
        if let Some(id) = focus.filter(|id| self.edit(*id).is_some()) {
            return self.edit_key(id, key, modifiers);
        }
        match key {
            Key::Enter | Key::Space => {
                self.interaction.outline = true;
                self.activate(focus)
            }
            Key::ContextMenu => {
                if let Some(node) = focus.and_then(|id| self.node(id)) {
                    let at = node.rect.center();
                    self.context_menu_at(at);
                }
                true
            }
            Key::Up | Key::Left => self.arrow(key, -1),
            Key::Down | Key::Right => self.arrow(key, 1),
            Key::PageUp | Key::PageDown | Key::Home | Key::End => {
                let glide = self.appearance.animations;
                let Some(pane) = self.main_pane() else { return false };
                let scroll = self.scroll(pane);
                let page = scroll.viewport() * 0.9;
                match key {
                    Key::PageUp => scroll.by(-page, glide),
                    Key::PageDown => scroll.by(page, glide),
                    Key::Home => scroll.to(0.0, glide),
                    _ => scroll.to(f32::MAX, glide),
                }
                true
            }
            _ => false,
        }
    }

    /// Text was typed.
    pub fn typed(&mut self, text: &str) {
        if self.menu.is_none()
            && let Some(edit) = self.interaction.focus.and_then(|id| self.edit(id))
        {
            edit.insert(text, true);
            self.caret_since = Instant::now();
        }
    }

    /// Inserts text from the clipboard.
    pub fn paste(&mut self, text: &str) {
        if let Some(edit) = self.interaction.focus.and_then(|id| self.edit(id)) {
            edit.insert(text, false);
            self.caret_since = Instant::now();
        }
    }

    fn edit(&mut self, id: Id) -> Option<&mut Edit> {
        match id.0 {
            Part::Search => Some(&mut self.view.search),
            Part::Exclusion => Some(&mut self.view.exclusion),
            Part::Key => Some(&mut self.view.key),
            _ => None,
        }
    }

    fn edit_key(&mut self, id: Id, key: Key, Modifiers { ctrl, shift }: Modifiers) -> bool {
        self.caret_since = Instant::now();
        let Some(edit) = self.edit(id) else { return false };
        match key {
            Key::Left => edit.left(ctrl, shift),
            Key::Right => edit.right(ctrl, shift),
            Key::Home => edit.move_to(0, shift),
            Key::End => edit.move_to(edit.text().len(), shift),
            Key::Backspace => edit.backspace(ctrl),
            Key::Delete if shift => self.edit_command(MenuAction::Cut(id)),
            Key::Delete => edit.delete_forward(ctrl),
            Key::Letter('A') if ctrl => edit.select_all(),
            Key::Letter('Z') if ctrl => edit.undo(),
            Key::Letter('C') if ctrl => self.edit_command(MenuAction::Copy(id)),
            Key::Letter('X') if ctrl => self.edit_command(MenuAction::Cut(id)),
            Key::Letter('V') if ctrl => self.edit_command(MenuAction::Paste(id)),
            Key::Enter => self.submit(id),
            Key::ContextMenu => {
                if let Some(node) = self.node(id) {
                    let at = Point { x: node.rect.x + 12.0, y: node.rect.bottom() };
                    self.edit_menu(id, at);
                }
            }
            Key::Up | Key::Down => return self.arrow(key, if key == Key::Up { -1 } else { 1 }),
            _ => return false,
        }
        true
    }

    /// Enter in a text box.
    fn submit(&mut self, id: Id) {
        match id.0 {
            Part::Search => {
                let text = self.view.search.text().to_owned();
                self.shell.submit_search(&text);
            }
            Part::Exclusion => {
                // The box is done with once its tag is excluded.
                let text = self.view.exclusion.text().to_owned();
                if self.shell.exclude_tag(&text) {
                    self.view.exclusion.set("");
                }
            }
            Part::Key => self.save_key(),
            _ => {}
        }
        self.sync();
    }

    fn save_key(&mut self) {
        let stored = self.shell.set_key(self.view.key.text());
        self.view.key.set(&stored);
    }

    fn index_at(&self, id: Id, p: Point, measure: &dyn Measure) -> usize {
        let Some(area) = self.edits.iter().find(|e| e.id == id) else { return 0 };
        let edit = match id.0 {
            Part::Search => &self.view.search,
            Part::Exclusion => &self.view.exclusion,
            _ => &self.view.key,
        };
        if !edit.is_secret() {
            return measure.index_at(edit.text(), area.style, p.x - area.x);
        }
        let dots = "\u{25CF}".repeat(edit.text().chars().count());
        let count = measure.index_at(&dots, area.style, p.x - area.x) / "\u{25CF}".len();
        edit.text().char_indices().nth(count).map_or(edit.text().len(), |(i, _)| i)
    }

    fn place_caret(&mut self, id: Id, p: Point, extend: bool, measure: &dyn Measure) {
        let index = self.index_at(id, p, measure);
        if let Some(edit) = self.edit(id) {
            edit.move_to(index, extend);
        }
        self.caret_since = Instant::now();
    }

    // The keyboard focus.

    /// Moves the focus to the next or previous control. A list is one stop: its focused, selected or first item.
    fn move_focus(&mut self, backwards: bool) {
        let focus = self.interaction.focus;
        let focused = |n: &Node| {
            focus == Some(n.id) || matches!((focus, n.id), (Some(Id(Part::Set, i)), Id(Part::Card, j)) if i == j)
        };
        let mut stops: Vec<&Node> = Vec::new();
        for node in self.nodes.iter().filter(|n| n.enabled && n.kind.is_control() && n.id.0 != Part::Set) {
            let rank = |n: &Node| match n.kind {
                _ if focused(n) => 2,
                Kind::Radio(true) | Kind::Tab(true) => 1,
                _ => 0,
            };
            match stops.iter_mut().find(|n| n.group.is_some() && n.group == node.group) {
                Some(stop) if rank(node) > rank(stop) => *stop = node,
                Some(_) => {}
                None => stops.push(node),
            }
        }
        let count = stops.len();
        if count == 0 {
            return;
        }
        let next = match (stops.iter().position(|n| focused(n)), backwards) {
            (Some(i), false) => (i + 1) % count,
            (Some(i), true) => (i + count - 1) % count,
            (None, false) => 0,
            (None, true) => count - 1,
        };
        let id = stops[next].id;
        self.focus_and_reveal(id);
        if let Some(edit) = self.edit(id) {
            edit.select_all();
        }
    }

    fn focus_and_reveal(&mut self, id: Id) {
        self.set_focus(id);
        self.reveal(id);
    }

    /// Scrolls a node into view.
    fn reveal(&mut self, id: Id) {
        let Some((pane, rect)) = self.node(id).and_then(|n| Some((n.pane?, n.rect))) else { return };
        let Some((_, area)) = self.areas.iter().find(|a| a.0 == pane).copied() else { return };
        let glide = self.appearance.animations;
        let scroll = self.scroll(pane);
        let (start, length) = match pane {
            Pane::Genres => (rect.x - area.x, rect.w),
            _ => (rect.y - area.y, rect.h),
        };
        let start = start + scroll.offset();
        scroll.reveal(start - 12.0, start + length + 12.0, glide);
    }

    /// Moves within a list, or scrolls the screen when the focus is not in one.
    fn arrow(&mut self, key: Key, step: i32) -> bool {
        self.interaction.outline = true;
        let vertical = matches!(key, Key::Up | Key::Down);
        let focus = self.interaction.focus;
        if let Some(Id(Part::Card | Part::Set, i)) = focus {
            let count = self.shell.feed.items().len() as i32;
            if !vertical {
                self.set_focus(Id(if step > 0 { Part::Set } else { Part::Card }, i));
            } else {
                let next = (i as i32 + step).clamp(0, (count - 1).max(0));
                self.set_focus(Id(Part::Card, next as u32));
                // Positions are computed: the next card may not have been laid out yet.
                let glide = self.appearance.animations;
                let start = next as f32 * CARD_STEP;
                self.view.feed_scroll.reveal(start, start + CARD_STEP + 8.0, glide);
            }
            return true;
        }
        let group = focus.and_then(|id| self.node(id)).and_then(|n| n.group);
        if let (Some(group), Some(focus)) = (group, focus) {
            let members: Vec<Id> = self.nodes.iter().filter(|n| n.group == Some(group)).map(|n| n.id).collect();
            let at = members.iter().position(|id| *id == focus).unwrap_or(0) as i32;
            let next = members[(at + step).rem_euclid(members.len() as i32) as usize];
            self.focus_and_reveal(next);
            // Choices follow the focus, as in any group of radio buttons.
            if group != Group::Tags && next != focus {
                self.activate(Some(next));
            }
            return true;
        }
        let Some(pane) = self.main_pane().filter(|_| vertical) else { return false };
        let (glide, wheel) = (self.appearance.animations, self.appearance.wheel);
        self.scroll(pane).by(step as f32 * wheel / 2.0, glide);
        true
    }

    // Context menus.

    fn menu_key(&mut self, key: Key) -> bool {
        let Some(menu) = &mut self.menu else { return false };
        let enabled: Vec<usize> = (0..menu.items.len()).filter(|i| menu.items[*i].enabled).collect();
        let at = menu.selected.and_then(|s| enabled.iter().position(|i| *i == s));
        match key {
            Key::Down | Key::Tab if !enabled.is_empty() => {
                menu.selected = Some(enabled[at.map_or(0, |i| (i + 1) % enabled.len())]);
            }
            Key::Up if !enabled.is_empty() => {
                menu.selected =
                    Some(enabled[at.map_or(enabled.len() - 1, |i| (i + enabled.len() - 1) % enabled.len())]);
            }
            Key::Enter | Key::Space => {
                let selected = menu.selected;
                self.choose(selected);
            }
            Key::Escape => self.menu = None,
            _ => {}
        }
        true
    }

    fn choose(&mut self, index: Option<usize>) {
        let Some(menu) = self.menu.take() else { return };
        let Some(item) = index.and_then(|i| menu.items.into_iter().nth(i)).filter(|i| i.enabled) else { return };
        match item.action {
            MenuAction::Exclude(tag) => {
                self.shell.exclude_tag_from_detail(&tag);
                self.sync();
            }
            action => self.edit_command(action),
        }
    }

    fn context_menu_at(&mut self, p: Point) {
        let Some(id) = self.node_at(p).map(|n| n.id) else { return };
        if id.0 == Part::Tag {
            self.tag_menu(id.1 as usize, p);
        } else if self.edit(id).is_some() {
            self.set_focus(id);
            self.edit_menu(id, p);
        }
    }

    fn tag_menu(&mut self, index: usize, at: Point) {
        let Some(tag) = self.shell.detail.tags().get(index) else { return };
        // wallhaven has no way to exclude a tag of several words; say so instead of offering it.
        let enabled = exclusions::normalize(tag).is_some();
        let label = if enabled { s::exclude_tag(tag) } else { s::DETAIL_EXCLUDE_UNSUPPORTED.to_owned() };
        let action = MenuAction::Exclude(tag.clone());
        let items = vec![MenuEntry { label, glyph: Some(glyph::BLOCK), enabled, action }];
        self.menu = Some(Menu { at, items, selected: None });
    }

    fn edit_menu(&mut self, id: Id, at: Point) {
        let Some(edit) = self.edit(id) else { return };
        let (selected, any, undo) = (edit.copy().is_some(), !edit.text().is_empty(), edit.can_undo());
        let item = |label: &str, enabled, action| MenuEntry { label: label.to_owned(), glyph: None, enabled, action };
        let items = vec![
            item(s::EDIT_UNDO, undo, MenuAction::Undo(id)),
            item(s::EDIT_CUT, selected, MenuAction::Cut(id)),
            item(s::EDIT_COPY, selected, MenuAction::Copy(id)),
            item(s::EDIT_PASTE, true, MenuAction::Paste(id)),
            item(s::EDIT_SELECT_ALL, any, MenuAction::SelectAll(id)),
        ];
        self.menu = Some(Menu { at, items, selected: None });
    }

    fn edit_command(&mut self, action: MenuAction) {
        let (MenuAction::Undo(id)
        | MenuAction::Cut(id)
        | MenuAction::Copy(id)
        | MenuAction::Paste(id)
        | MenuAction::SelectAll(id)) = action
        else {
            return;
        };
        self.set_focus(id);
        let Some(edit) = self.edit(id) else { return };
        match action {
            MenuAction::Undo(_) => edit.undo(),
            MenuAction::SelectAll(_) => edit.select_all(),
            MenuAction::Paste(_) => self.requests.push(Request::Paste),
            _ => {
                let Some(text) = edit.copy().map(str::to_owned) else { return };
                if matches!(action, MenuAction::Cut(_)) {
                    edit.backspace(false);
                }
                self.requests.push(Request::Copy(text));
            }
        }
    }

    // Actions.

    /// Does what a node is for. Returns whether there was anything to do.
    pub(crate) fn activate(&mut self, id: Option<Id>) -> bool {
        let Some(Id(part, index)) = id else { return false };
        let i = index as usize;
        let shell = &mut self.shell;
        match part {
            Part::Filters => shell.feed.filters_open = !shell.feed.filters_open,
            Part::Settings => shell.show_settings(),
            Part::Ratio => Ratio::ALL.get(i).into_iter().for_each(|r| shell.select_ratio(*r)),
            Part::Resolution => Resolution::ALL.get(i).into_iter().for_each(|r| shell.select_resolution(*r)),
            Part::Color => shell.toggle_color(i),
            Part::RemoveExclusion => {
                if let Some(tag) = shell.feed.excluded().get(i).cloned() {
                    shell.include_tag(&tag);
                    // The chip, and so the focus, is gone; the keyboard stays in the filters.
                    self.set_focus(Part::Exclusion.into());
                }
            }
            Part::Genre => {
                let typed = !self.view.search.text().is_empty();
                shell.select_genre(i, typed);
                self.view.search.set("");
                self.reveal(Id(part, index));
            }
            Part::Sort => Sorting::ALL.get(i).into_iter().for_each(|s| shell.select_sorting(*s)),
            Part::Card => shell.open_wallpaper(i),
            Part::Set => shell.quick_apply(i),
            Part::Refresh => shell.refresh(),
            Part::Retry => shell.load(),
            Part::RetryMore => shell.retry_more(),
            Part::ResetFilters => shell.reset_filters(),
            Part::Back => shell.back(),
            Part::OpenInBrowser => {
                let url = shell.detail.wallpaper().map(|w| w.page_url.clone());
                self.requests.extend(url.map(Request::OpenUrl));
            }
            Part::Tag => {
                if let Some(rect) = self.node(Id(part, index)).map(|n| n.rect) {
                    self.tag_menu(i, Point { x: rect.x, y: rect.bottom() + 4.0 });
                }
            }
            Part::Target => shell.select_target(i.checked_sub(1)),
            Part::Apply => shell.apply(),
            Part::ClearSearch => {
                self.view.search.set("");
                self.set_focus(Part::Search.into());
            }
            Part::ClearExclusion => {
                self.view.exclusion.set("");
                self.set_focus(Part::Exclusion.into());
            }
            Part::SaveKey => self.save_key(),
            Part::RemoveKey => {
                self.view.key.set("");
                self.save_key();
            }
            Part::Sketchy | Part::Nsfw => {
                let mut purity: Purity = shell.preferences.purity();
                let flag = if part == Part::Sketchy { &mut purity.sketchy } else { &mut purity.nsfw };
                *flag = !*flag;
                shell.set_purity(purity);
            }
            Part::Startup => shell.set_launch_at_startup(!shell.preferences.launch_at_startup()),
            Part::Theme => {
                use salter_core::settings::Theme;
                [Theme::System, Theme::Light, Theme::Dark].get(i).into_iter().for_each(|t| shell.set_theme(*t));
            }
            Part::Folder => self.requests.push(Request::PickFolder),
            Part::GetKey => self.requests.push(Request::OpenUrl(s::API_KEY_URL.to_owned())),
            Part::GitHub => self.requests.push(Request::OpenUrl(s::REPOSITORY.to_owned())),
            Part::License => self.requests.push(Request::OpenUrl(s::LICENSE_URL.to_owned())),
            Part::Menu => self.choose(Some(i)),
            _ => return false,
        }
        self.sync();
        true
    }

    /// Moves the focus for a screen reader.
    pub(crate) fn focus_node(&mut self, id: Id) {
        if self.node(id).is_some_and(|n| n.enabled && n.kind.is_control()) {
            self.focus_and_reveal(id);
        }
    }

    /// Scrolls a node into view for a screen reader.
    pub(crate) fn show_node(&mut self, id: Id) {
        self.reveal(id);
    }

    /// Replaces the text of a text box for a screen reader.
    pub(crate) fn set_value(&mut self, id: Id, text: &str) {
        if let Some(edit) = self.edit(id) {
            edit.select_all();
            if text.is_empty() {
                edit.backspace(false);
            } else {
                edit.insert(text, false);
            }
        }
    }
}
