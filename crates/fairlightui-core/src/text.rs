//! Text specification and the measurement seam.
//!
//! This crate deliberately has no font dependency. Layout needs to know how
//! big a string is, so it asks a [`TextMeasure`] and the caller decides what
//! provides one. In a running UI that is `fairlightui-text`'s shaper; in tests
//! it is [`FixedMetrics`], which keeps layout snapshots hermetic and
//! independent of installed fonts.

use std::sync::Arc;

use crate::geom::Size;

/// A cheaply-cloned string that avoids allocating for literals.
///
/// The tree is rebuilt every frame, so the many constant labels in a UI should
/// not each cost an allocation per frame.
#[derive(Clone, Debug)]
pub enum Str {
    Static(&'static str),
    Shared(Arc<str>),
}

impl Str {
    pub fn as_str(&self) -> &str {
        match self {
            Str::Static(s) => s,
            Str::Shared(s) => s,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.as_str().is_empty()
    }
}

impl std::ops::Deref for Str {
    type Target = str;

    fn deref(&self) -> &str {
        self.as_str()
    }
}

impl PartialEq for Str {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for Str {}

impl std::fmt::Display for Str {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Serializes as a plain string. Decoding always yields [`Str::Shared`],
/// since a `&'static str` cannot be produced at runtime; equality is by
/// content, so nothing downstream can tell.
#[cfg(feature = "serde")]
impl rmx::serde::Serialize for Str {
    fn serialize<S: rmx::serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

#[cfg(feature = "serde")]
impl<'de> rmx::serde::Deserialize<'de> for Str {
    fn deserialize<D: rmx::serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(Str::Shared(String::deserialize(d)?.into()))
    }
}

impl From<&'static str> for Str {
    fn from(s: &'static str) -> Self {
        Str::Static(s)
    }
}

impl From<String> for Str {
    fn from(s: String) -> Self {
        Str::Shared(s.into())
    }
}

impl Default for Str {
    fn default() -> Self {
        Str::Static("")
    }
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// Horizontal alignment of text within its box.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// Vertical alignment of text within its box.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum TextValign {
    #[default]
    Top,
    Center,
    Bottom,
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// What to do when text does not fit its box.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Overflow {
    #[default]
    Clip,
    Elide,
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// Which of the bundled faces a run of text is set in.
///
/// A closed set rather than a family name, because both faces ship with the
/// toolkit and layout depends on their metrics: a name that could resolve to
/// whatever a machine has installed would make geometry vary per machine.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Face {
    /// Proportional.
    #[default]
    Sans,
    /// Fixed-width: every character has the same advance.
    Mono,
    /// Colour emoji, with every other character set in [`Face::Sans`].
    ///
    /// Sans and mono text fall back to this face for any character they do
    /// not have, so emoji need no face of their own to appear in a label.
    /// Asking for it outright matters only for the characters that have both
    /// a text and an emoji form -- digits, `#`, `©`, `↔` -- which it draws as
    /// emoji.
    Emoji,
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// Font selection and metrics-affecting attributes.
#[derive(Clone, PartialEq, Debug)]
pub struct Font {
    pub face: Face,
    pub size: f32,
    /// CSS-style weight, 400 is regular and 700 is bold.
    pub weight: u16,
    /// Extra advance added after every glyph, in logical pixels.
    pub letter_spacing: f32,
}

impl Default for Font {
    fn default() -> Self {
        Font { face: Face::Sans, size: 12.0, weight: 400, letter_spacing: 0.0 }
    }
}

impl Font {
    pub fn new(size: f32) -> Self {
        Font { size, ..Default::default() }
    }

    pub fn face(mut self, face: Face) -> Self {
        self.face = face;
        self
    }

    pub fn weight(mut self, weight: u16) -> Self {
        self.weight = weight;
        self
    }

    pub fn tracking(mut self, letter_spacing: f32) -> Self {
        self.letter_spacing = letter_spacing;
        self
    }
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// Everything needed to lay out and draw a run of text.
///
/// In M2 the display list will carry positioned glyphs rather than this, and
/// this becomes the input to shaping rather than something the renderer sees.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct TextSpec {
    pub text: Str,
    pub font: Font,
    pub align: TextAlign,
    pub valign: TextValign,
    pub overflow: Overflow,
    /// Whether the text may break across lines. Every label in the UIs being
    /// ported is single-line.
    pub wrap: bool,
}

impl TextSpec {
    pub fn new(text: impl Into<Str>, font: Font) -> Self {
        TextSpec { text: text.into(), font, ..Default::default() }
    }
}

/// Supplies the size of a run of text.
pub trait TextMeasure {
    /// Measure `spec`, optionally constrained to `available_width`.
    fn measure(&mut self, spec: &TextSpec, available_width: Option<f32>) -> Size;
}

/// A deterministic stand-in for a real font stack.
///
/// Advance and line height are fixed fractions of the font size, so layout
/// results depend only on the tree and not on what fonts a machine has
/// installed. This is what makes layout snapshots reproducible in CI, and it
/// is why M0 can be verified without a GPU or a font.
///
/// The defaults approximate a condensed sans at the sizes the compressor UI
/// uses. They are not a claim about any real typeface.
#[derive(Clone, Copy, Debug)]
pub struct FixedMetrics {
    /// Advance per character as a fraction of font size.
    pub advance_ratio: f32,
    /// Line height as a fraction of font size.
    pub line_height_ratio: f32,
}

impl Default for FixedMetrics {
    fn default() -> Self {
        FixedMetrics { advance_ratio: 0.5, line_height_ratio: 1.2 }
    }
}

impl TextMeasure for FixedMetrics {
    fn measure(&mut self, spec: &TextSpec, _available_width: Option<f32>) -> Size {
        let n = spec.text.chars().count() as f32;
        if n == 0.0 {
            // An empty label still occupies a line, which is what Slint does
            // and what several layouts in the compressor UI depend on.
            return Size::new(0.0, spec.font.size * self.line_height_ratio);
        }
        let w = n * spec.font.size * self.advance_ratio + (n - 1.0) * spec.font.letter_spacing;
        Size::new(w, spec.font.size * self.line_height_ratio)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_strings_do_not_allocate() {
        let s = Str::from("INPUT");
        assert!(matches!(s, Str::Static(_)));
        assert_eq!(&*s, "INPUT");
    }

    #[test]
    fn owned_strings_are_shared() {
        let s = Str::from(format!("{} dB", -6));
        assert!(matches!(s, Str::Shared(_)));
        assert_eq!(&*s, "-6 dB");
    }

    #[test]
    fn equality_is_by_content_not_representation() {
        assert_eq!(Str::from("MAIN"), Str::from("MAIN".to_string()));
    }

    #[test]
    fn fixed_metrics_are_deterministic_and_scale() {
        let mut m = FixedMetrics::default();
        let spec = TextSpec::new("ABCD", Font::new(10.0));
        let a = m.measure(&spec, None);
        let b = m.measure(&spec, None);
        assert_eq!(a, b);
        assert_eq!(a, Size::new(20.0, 12.0));

        let spec = TextSpec::new("ABCD", Font::new(20.0));
        assert_eq!(m.measure(&spec, None), Size::new(40.0, 24.0));
    }

    #[test]
    fn letter_spacing_applies_between_glyphs_only() {
        let mut m = FixedMetrics::default();
        let spec = TextSpec::new("AB", Font::new(10.0).tracking(3.0));
        // Two glyphs at 5.0 advance, one gap of 3.0.
        assert_eq!(m.measure(&spec, None).w, 13.0);
    }

    #[test]
    fn empty_text_still_has_line_height() {
        let mut m = FixedMetrics::default();
        let s = m.measure(&TextSpec::new("", Font::new(10.0)), None);
        assert_eq!(s, Size::new(0.0, 12.0));
    }
}
