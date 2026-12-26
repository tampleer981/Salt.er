//! The Salt.er flyout without the platform: every frame is laid out from the state in `salter-core` and drawn as a
//! list of [`Command`]s, together with the [`Node`]s that take input and describe the frame to screen readers.
//!
//! The host window feeds input into [`Flyout`], renders its commands and carries out its [`Request`]s.

mod access;
mod anim;
mod edit;
mod flyout;
mod frame;
mod paint;
mod scroll;
mod theme;
mod views;

#[cfg(test)]
mod tests;

pub use flyout::{Appearance, Button, Flyout, ImageSource, Key, Modifiers, Request, Scene};
pub use frame::{Id, Kind, Node};
pub use paint::{Align, Color, Command, Font, Measure, Paint, Point, Rect, Size, TextStyle};
pub use theme::{Accent, Mode, SystemColors, Theme};

/// The flyout's preferred size in logical pixels.
pub const WIDTH: f32 = 372.0;
/// See [`WIDTH`].
pub const HEIGHT: f32 = 660.0;
/// The distance the flyout keeps from the edges of the work area, in logical pixels.
pub const MARGIN: f32 = 12.0;
/// The size thumbnails are drawn at, in logical pixels.
pub const THUMBNAIL: (f32, f32) = (WIDTH - 24.0, 196.0);
