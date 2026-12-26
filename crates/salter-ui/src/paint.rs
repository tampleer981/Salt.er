//! Geometry, colours and drawing commands. All coordinates are logical pixels from the flyout's top-left corner.

/// A point.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    /// Horizontal position.
    pub x: f32,
    /// Vertical position.
    pub y: f32,
}

/// A size.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Size {
    /// Width.
    pub w: f32,
    /// Height.
    pub h: f32,
}

/// A rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub w: f32,
    /// Height.
    pub h: f32,
}

impl Rect {
    /// Creates a rectangle.
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    /// The right edge.
    pub const fn right(&self) -> f32 {
        self.x + self.w
    }

    /// The bottom edge.
    pub const fn bottom(&self) -> f32 {
        self.y + self.h
    }

    /// The centre.
    pub const fn center(&self) -> Point {
        Point { x: self.x + self.w / 2.0, y: self.y + self.h / 2.0 }
    }

    /// Whether the point is inside.
    pub fn contains(&self, p: Point) -> bool {
        p.x >= self.x && p.x < self.right() && p.y >= self.y && p.y < self.bottom()
    }

    /// Shrinks every side by `by`; negative values grow it.
    pub const fn inset(&self, by: f32) -> Self {
        Self::new(self.x + by, self.y + by, self.w - 2.0 * by, self.h - 2.0 * by)
    }

    /// Moves the rectangle.
    pub const fn offset(&self, x: f32, y: f32) -> Self {
        Self::new(self.x + x, self.y + y, self.w, self.h)
    }

    /// The part inside `other`; empty when they do not overlap.
    pub fn clip(&self, other: Self) -> Self {
        let (x, y) = (self.x.max(other.x), self.y.max(other.y));
        let (right, bottom) = (self.right().min(other.right()), self.bottom().min(other.bottom()));
        Self::new(x, y, (right - x).max(0.0), (bottom - y).max(0.0))
    }

    /// Whether it covers no area.
    pub fn is_empty(&self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }
}

/// A colour with straight alpha, each part from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
#[allow(missing_docs)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    /// Nothing.
    pub const TRANSPARENT: Self = argb(0);

    /// The same colour with its alpha multiplied.
    pub const fn fade(self, alpha: f32) -> Self {
        Self { a: self.a * alpha, ..self }
    }

    /// Blends towards `to`. A transparent end takes the other's colour, so fades never pass through black.
    pub fn mix(self, to: Self, t: f32) -> Self {
        let from = if self.a == 0.0 { Self { a: 0.0, ..to } } else { self };
        let to = if to.a == 0.0 { Self { a: 0.0, ..from } } else { to };
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Self { r: mix(from.r, to.r), g: mix(from.g, to.g), b: mix(from.b, to.b), a: mix(from.a, to.a) }
    }
}

/// Creates a colour from `0xAARRGGBB`.
pub const fn argb(value: u32) -> Color {
    Color {
        a: (value >> 24) as f32 / 255.0,
        r: (value >> 16 & 0xFF) as f32 / 255.0,
        g: (value >> 8 & 0xFF) as f32 / 255.0,
        b: (value & 0xFF) as f32 / 255.0,
    }
}

/// How a shape is filled.
#[derive(Debug, Clone, PartialEq)]
pub enum Paint {
    /// One colour.
    Solid(Color),
    /// A vertical gradient between two positions; stops run from 0 at `top` to 1 at `bottom`.
    Vertical {
        /// Where the gradient starts.
        top: f32,
        /// Where it ends.
        bottom: f32,
        /// Positions and colours.
        stops: Vec<(f32, Color)>,
    },
}

impl From<Color> for Paint {
    fn from(color: Color) -> Self {
        Self::Solid(color)
    }
}

/// A font role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Font {
    /// Segoe UI Variable Text.
    Text,
    /// Segoe UI Variable Display, for titles.
    Display,
    /// Segoe Fluent Icons.
    Icon,
}

/// How a text looks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    /// The font.
    pub font: Font,
    /// The size in logical pixels.
    pub size: f32,
    /// The line height in logical pixels.
    pub line: f32,
    /// Whether the text is semi-bold.
    pub strong: bool,
}

impl TextStyle {
    /// 12 px, for descriptions.
    pub const CAPTION: Self = Self { font: Font::Text, size: 12.0, line: 16.0, strong: false };
    /// 14 px, for most text.
    pub const BODY: Self = Self { font: Font::Text, size: 14.0, line: 20.0, strong: false };
    /// 14 px semi-bold, for group headers.
    pub const BODY_STRONG: Self = Self { strong: true, ..Self::BODY };
    /// 14 px semi-bold in the display cut, for the app name.
    pub const APP_NAME: Self = Self { font: Font::Display, strong: true, ..Self::BODY };
    /// 20 px semi-bold in the display cut, for screen titles.
    pub const TITLE: Self = Self { font: Font::Display, size: 20.0, line: 28.0, strong: true };

    /// An icon of the given size.
    pub const fn icon(size: f32) -> Self {
        Self { font: Font::Icon, size, line: size, strong: false }
    }

    /// The same style in another size.
    pub const fn sized(self, size: f32) -> Self {
        Self { size, line: size + 4.0, ..self }
    }

    /// The same style, semi-bold.
    pub const fn strong(self) -> Self {
        Self { strong: true, ..self }
    }
}

/// Horizontal alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Align {
    Left,
    Center,
}

/// One drawing step. Later commands draw over earlier ones.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// A filled rectangle with rounded corners.
    Fill {
        /// The shape.
        rect: Rect,
        /// The corner radius.
        radius: f32,
        /// The fill.
        paint: Paint,
    },
    /// An outline drawn inside the rectangle's edge.
    Stroke {
        /// The shape.
        rect: Rect,
        /// The corner radius.
        radius: f32,
        /// The line width.
        width: f32,
        /// The colour.
        color: Color,
    },
    /// An image that covers the rectangle, cropped evenly to its proportions.
    Image {
        /// The image's URL, as listed in [`crate::Scene::images`].
        url: String,
        /// The shape.
        rect: Rect,
        /// The corner radius.
        radius: f32,
        /// From 0 to 1.
        opacity: f32,
    },
    /// Text, centred vertically in the rectangle unless it wraps. Text that does not fit ends in an ellipsis.
    Text {
        /// The text.
        text: String,
        /// The style.
        style: TextStyle,
        /// The box.
        rect: Rect,
        /// The colour.
        color: Color,
        /// The horizontal alignment.
        align: Align,
        /// Whether lines break at the box's width; otherwise the text stays on one line.
        wrap: bool,
    },
    /// Part of a circle with round ends, in turns clockwise from the top.
    Arc {
        /// The centre.
        center: Point,
        /// The radius to the middle of the line.
        radius: f32,
        /// The line width.
        width: f32,
        /// Where the arc starts.
        start: f32,
        /// How far it goes.
        sweep: f32,
        /// The colour.
        color: Color,
    },
    /// Limits the following commands to a rectangle, inside the current limit.
    PushClip(Rect),
    /// Ends the last [`Command::PushClip`].
    PopClip,
}

/// Measures text with the fonts it will be drawn in.
pub trait Measure {
    /// The size of a text, broken into lines when `width` is given.
    fn size(&self, text: &str, style: TextStyle, width: Option<f32>) -> Size;
    /// The horizontal position before the character at a byte index of a single line.
    fn position(&self, text: &str, style: TextStyle, index: usize) -> f32;
    /// The byte index of the character boundary nearest to a horizontal position.
    fn index_at(&self, text: &str, style: TextStyle, x: f32) -> usize;
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Measures every character as half the font size wide.
    pub struct Monospace;

    impl Measure for Monospace {
        fn size(&self, text: &str, style: TextStyle, width: Option<f32>) -> Size {
            let w = text.chars().count() as f32 * style.size / 2.0;
            match width {
                Some(max) if w > max => Size { w: max, h: (w / max).ceil() * style.line },
                _ => Size { w, h: style.line },
            }
        }

        fn position(&self, text: &str, style: TextStyle, index: usize) -> f32 {
            text[..index].chars().count() as f32 * style.size / 2.0
        }

        fn index_at(&self, text: &str, style: TextStyle, x: f32) -> usize {
            let count = (x / (style.size / 2.0)).round().max(0.0) as usize;
            text.char_indices().nth(count).map_or(text.len(), |(i, _)| i)
        }
    }

    #[test]
    fn clipping_and_insets() {
        let r = Rect::new(0.0, 0.0, 10.0, 10.0);
        assert_eq!(r.clip(Rect::new(5.0, 5.0, 10.0, 10.0)), Rect::new(5.0, 5.0, 5.0, 5.0));
        assert!(r.clip(Rect::new(20.0, 0.0, 5.0, 5.0)).is_empty());
        assert_eq!(r.inset(1.0), Rect::new(1.0, 1.0, 8.0, 8.0));
    }

    #[test]
    fn mixing_from_transparent_keeps_the_hue() {
        let white = argb(0xFFFF_FFFF);
        let half = Color::TRANSPARENT.mix(white, 0.5);
        assert_eq!((half.r, half.a), (1.0, 0.5));
        assert_eq!(argb(0x8000_0000).fade(0.5).a, 128.0 / 255.0 / 2.0);
    }
}
