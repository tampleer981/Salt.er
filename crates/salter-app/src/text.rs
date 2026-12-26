//! Fonts, text layouts and measuring with DirectWrite.

use salter_ui::{Align, Font, Measure, Size, TextStyle};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use windows::Win32::Graphics::DirectWrite::*;
use windows::core::{BOOL, HSTRING, Result, w};

/// A null-terminated UTF-16 copy of a text.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct FormatKey {
    font: Font,
    /// In 1/64 of a physical pixel.
    size: u32,
    line: u32,
    strong: bool,
    wrap: bool,
    center: bool,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct LayoutKey {
    text: String,
    format: FormatKey,
    width: u32,
    height: u32,
}

struct Cached {
    layout: IDWriteTextLayout,
    used: u32,
}

/// Lays out text. Layouts are kept while they are used, since most text is the same from frame to frame.
pub struct Fonts {
    factory: IDWriteFactory,
    text: HSTRING,
    display: HSTRING,
    icon: HSTRING,
    locale: HSTRING,
    scale: Cell<f32>,
    formats: RefCell<HashMap<FormatKey, IDWriteTextFormat>>,
    layouts: RefCell<HashMap<LayoutKey, Cached>>,
    frame: Cell<u32>,
}

/// Wider than any text; stands for "no limit".
const UNLIMITED: f32 = 16_000.0;

impl Fonts {
    /// Finds the fonts: those of Windows 11, or the ones Windows 10 has instead.
    pub fn new() -> Result<Self> {
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut installed = None;
            factory.GetSystemFontCollection(&mut installed, false)?;
            let pick = |names: &[&str]| {
                let has = |name: &str| {
                    let (mut index, mut exists) = (0, BOOL(0));
                    let found =
                        installed.as_ref().map(|c| c.FindFamilyName(&HSTRING::from(name), &mut index, &mut exists));
                    matches!(found, Some(Ok(()))) && exists.as_bool()
                };
                HSTRING::from(names.iter().find(|n| has(n)).copied().unwrap_or(names[names.len() - 1]))
            };
            Ok(Self {
                text: pick(&["Segoe UI Variable Text", "Segoe UI"]),
                display: pick(&["Segoe UI Variable Display", "Segoe UI"]),
                icon: pick(&["Segoe Fluent Icons", "Segoe MDL2 Assets"]),
                locale: w!("en-US").to_hstring(),
                factory,
                scale: Cell::new(1.0),
                formats: RefCell::default(),
                layouts: RefCell::default(),
                frame: Cell::new(0),
            })
        }
    }

    /// Changes how many physical pixels a logical pixel has.
    pub fn set_scale(&self, scale: f32) {
        if self.scale.replace(scale) != scale {
            self.clear();
        }
    }

    /// Forgets every layout.
    pub fn clear(&self) {
        self.formats.borrow_mut().clear();
        self.layouts.borrow_mut().clear();
    }

    /// Ends a frame: drops the layouts it did not use.
    pub fn end_frame(&self) {
        let frame = self.frame.get();
        self.layouts.borrow_mut().retain(|_, cached| frame.wrapping_sub(cached.used) < 2);
        self.frame.set(frame.wrapping_add(1));
    }

    fn format(&self, key: &FormatKey) -> Result<IDWriteTextFormat> {
        if let Some(format) = self.formats.borrow().get(key) {
            return Ok(format.clone());
        }
        let family = match key.font {
            Font::Text => &self.text,
            Font::Display => &self.display,
            Font::Icon => &self.icon,
        };
        let weight = if key.strong { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
        let (size, line) = (key.size as f32 / 64.0, key.line as f32 / 64.0);
        let format = unsafe {
            let format = self.factory.CreateTextFormat(
                family,
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                &self.locale,
            )?;
            if key.font != Font::Icon {
                // Centres Segoe UI's letters in the line whatever fallback fonts a text needs.
                format.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_UNIFORM, line, (line / 2.0 + 0.414 * size).round())?;
            }
            if key.center {
                format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            }
            if !key.wrap {
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                let trimming =
                    DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
                format.SetTrimming(&trimming, &self.factory.CreateEllipsisTrimmingSign(&format)?)?;
            }
            format
        };
        self.formats.borrow_mut().insert(key.clone(), format.clone());
        Ok(format)
    }

    /// Lays out a text in a box of physical pixels.
    pub fn layout(
        &self,
        text: &str,
        style: TextStyle,
        width: f32,
        height: f32,
        align: Align,
        wrap: bool,
    ) -> Result<IDWriteTextLayout> {
        let scale = self.scale.get();
        let units = |v: f32| (v * 64.0).round() as u32;
        let key = LayoutKey {
            text: text.to_owned(),
            format: FormatKey {
                font: style.font,
                size: units(style.size * scale),
                line: units(style.line * scale),
                strong: style.strong,
                wrap,
                center: align == Align::Center,
            },
            width: units(width),
            height: units(height),
        };
        let mut layouts = self.layouts.borrow_mut();
        if let Some(cached) = layouts.get_mut(&key) {
            cached.used = self.frame.get();
            return Ok(cached.layout.clone());
        }
        let format = self.format(&key.format)?;
        let units: Vec<u16> = text.encode_utf16().collect();
        let layout = unsafe { self.factory.CreateTextLayout(&units, &format, width.max(0.0), height.max(0.0))? };
        layouts.insert(key, Cached { layout: layout.clone(), used: self.frame.get() });
        Ok(layout)
    }

    fn line(&self, text: &str, style: TextStyle) -> Result<IDWriteTextLayout> {
        self.layout(text, style, UNLIMITED, style.line * self.scale.get(), Align::Left, false)
    }
}

impl Measure for Fonts {
    fn size(&self, text: &str, style: TextStyle, width: Option<f32>) -> Size {
        let scale = self.scale.get();
        let layout = match width {
            Some(width) => self.layout(text, style, width * scale, UNLIMITED, Align::Left, true),
            None => self.line(text, style),
        };
        let mut metrics = DWRITE_TEXT_METRICS::default();
        match layout.and_then(|l| unsafe { l.GetMetrics(&mut metrics) }) {
            Ok(()) => Size { w: metrics.widthIncludingTrailingWhitespace / scale, h: metrics.height / scale },
            Err(_) => Size { w: 0.0, h: style.line },
        }
    }

    fn position(&self, text: &str, style: TextStyle, index: usize) -> f32 {
        if index >= text.len() {
            return self.size(text, style, None).w;
        }
        let units = text[..index].encode_utf16().count() as u32;
        let (mut x, mut y, mut metrics) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
        let result = self
            .line(text, style)
            .and_then(|l| unsafe { l.HitTestTextPosition(units, false, &mut x, &mut y, &mut metrics) });
        if result.is_ok() { x / self.scale.get() } else { 0.0 }
    }

    fn index_at(&self, text: &str, style: TextStyle, x: f32) -> usize {
        let (mut trailing, mut inside, mut metrics) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default());
        let x = x * self.scale.get();
        let result = self
            .line(text, style)
            .and_then(|l| unsafe { l.HitTestPoint(x, 1.0, &mut trailing, &mut inside, &mut metrics) });
        if result.is_err() {
            return text.len();
        }
        let target = metrics.textPosition + if trailing.as_bool() { metrics.length } else { 0 };
        let mut units = 0;
        for (i, c) in text.char_indices() {
            if units >= target {
                return i;
            }
            units += c.len_utf16() as u32;
        }
        text.len()
    }
}
