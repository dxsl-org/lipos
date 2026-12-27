// SPDX-License-Identifier: MIT OR Apache-2.0
//! Fonts and shaped text: the [`Fonts`] registry layout and paint share,
//! [`TextRun`], a line as positioned glyphs that every backend draws
//! ([`Canvas::draw_text_run`](crate::render::Canvas::draw_text_run)), line
//! layout ([`TextLayout`]), and how widgets style text ([`TextStyle`]).

extern crate alloc;
use alloc::string::String;

pub use lipos_text::bidi::TextDirection;
pub use lipos_text::fallback::{font_covers, FallbackSource, FontData};
pub use lipos_text::fonts::{FontId, Fonts};
pub use lipos_text::layout::{LayoutOptions, Line, TextLayout, ELLIPSIS};
pub use lipos_text::run::{BidiRun, ShapedGlyph, TextRun};

/// How heavy a face is drawn. Each maps to the nearest face available.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum FontWeight {
    /// Regular.
    #[default]
    Normal,
    /// Semi-bold.
    SemiBold,
    /// Bold (the bundled UI face draws it semi-bold).
    Bold,
}

/// Which family text is drawn in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum FontFamily {
    /// The bundled UI face (Inter).
    #[default]
    Ui,
    /// The bundled monospace face (JetBrains Mono).
    Mono,
    /// A font registered under this name (`Fonts::register`); variants are
    /// looked up as `name-bold-italic`, `name-bold`, `name-italic`, `name`.
    Named(String),
}

impl From<&str> for FontFamily {
    /// `"ui"`, `"mono"`, or a registered name.
    fn from(name: &str) -> Self {
        match name {
            "ui" => Self::Ui,
            "mono" => Self::Mono,
            other => Self::Named(String::from(other)),
        }
    }
}

/// The look of a piece of text, apart from its color.
#[derive(Clone, Debug, Default, PartialEq)]
#[non_exhaustive]
pub struct TextStyle {
    /// Size in pixels; `None` is the app's text size.
    pub size: Option<f32>,
    /// Weight.
    pub weight: FontWeight,
    /// Slanted.
    pub italic: bool,
    /// Family.
    pub family: FontFamily,
    /// Pixels added after every glyph.
    pub letter_spacing: f32,
    /// Paragraph direction (default: from each paragraph's first strong
    /// character, so Hebrew and Arabic read right to left).
    pub direction: TextDirection,
}

impl TextStyle {
    /// Default text style (inherits app font size, UI family, normal weight).
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the text size in logical pixels.
    pub fn with_size(mut self, size: f32) -> Self {
        self.size = Some(size);
        self
    }

    /// Set the font weight.
    pub fn with_weight(mut self, weight: FontWeight) -> Self {
        self.weight = weight;
        self
    }

    /// Enable or disable italic slant.
    pub fn with_italic(mut self, italic: bool) -> Self {
        self.italic = italic;
        self
    }

    /// Set the font family.
    pub fn with_family(mut self, family: impl Into<FontFamily>) -> Self {
        self.family = family.into();
        self
    }

    /// Set extra spacing after each glyph in pixels.
    pub fn with_letter_spacing(mut self, px: f32) -> Self {
        self.letter_spacing = px;
        self
    }

    /// Set the paragraph base text direction.
    pub fn with_direction(mut self, direction: TextDirection) -> Self {
        self.direction = direction;
        self
    }

    /// The font in `fonts` this style draws with.
    pub fn font(&self, fonts: &Fonts) -> FontId {
        let heavy = self.weight != FontWeight::Normal;
        match &self.family {
            FontFamily::Ui => match (heavy, self.italic) {
                (false, false) => FontId::UI,
                (true, false) => FontId::UI_SEMIBOLD,
                (false, true) => FontId::UI_ITALIC,
                (true, true) => FontId::UI_SEMIBOLD_ITALIC,
            },
            FontFamily::Mono if heavy => FontId::MONO_BOLD,
            FontFamily::Mono => FontId::MONO,
            FontFamily::Named(name) => {
                let suffixes: &[&str] = match (heavy, self.italic) {
                    (true, true) => &["-bold-italic", "-bold", "-italic", ""],
                    (true, false) => &["-bold", ""],
                    (false, true) => &["-italic", ""],
                    (false, false) => &[""],
                };
                suffixes
                    .iter()
                    .find_map(|s| fonts.by_name(&alloc::format!("{name}{s}")))
                    .unwrap_or(FontId::UI)
            }
        }
    }
}

/// Where lines sit across the box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HorizontalAlignment {
    /// At the left edge.
    #[default]
    Left,
    /// Centered.
    Center,
    /// At the right edge.
    Right,
}

/// Where the block of lines sits down the box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum VerticalAlignment {
    /// At the top.
    #[default]
    Top,
    /// Centered.
    Center,
    /// At the bottom.
    Bottom,
}

/// Whether text breaks into lines to fit its width (`\n` always breaks).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextWrap {
    /// One line per paragraph.
    #[default]
    NoWrap,
    /// Break at spaces; a word wider than the line breaks between characters.
    WordWrap,
}

/// What happens to a line wider than its box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum TextOverflow {
    /// It is cut at the box's edge.
    #[default]
    Clip,
    /// It is shortened to fit and ends with `…`.
    Elide,
}
