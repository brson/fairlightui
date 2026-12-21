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
    /// Whether the text may break across lines: at the places Unicode allows
    /// a line break, where it would otherwise pass the width it is given, and
    /// at every line break written into it. Without it, text is one line
    /// whatever its box, and a newline in it is not drawn.
    pub wrap: bool,
    /// The most lines wrapped text is set in. Past it the rest is cut, and
    /// with [`Overflow::Elide`] the last line kept ends in an ellipsis.
    /// `None` is as many as it takes. Ignored without [`TextSpec::wrap`].
    pub max_lines: Option<u16>,
    /// Colours over parts of the text, in order and not overlapping. A glyph
    /// is drawn in the tint over the byte it starts at, and in the command's
    /// finish where there is none. Tints colour; they do not change how the
    /// text is set.
    pub tints: Arc<[Tint]>,
}

/// A colour over the bytes `start..end` of a [`TextSpec`]'s text.
///
/// It takes the place of the finish's albedo for the glyphs it covers, and
/// leaves the material, the lighting and the finish's alpha as they are.
#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tint {
    pub start: u32,
    pub end: u32,
    pub color: crate::color::Color,
}

impl Tint {
    /// The tint over byte `at` of tints in order, if any.
    pub fn at(tints: &[Tint], at: u32) -> Option<&Tint> {
        let i = tints.partition_point(|t| t.end <= at);
        tints.get(i).filter(|t| t.start <= at)
    }
}

impl TextSpec {
    pub fn new(text: impl Into<Str>, font: Font) -> Self {
        TextSpec { text: text.into(), font, ..Default::default() }
    }
}

/// The width text is measured against.
///
/// Layout asks three questions of wrapping text, and they are different
/// questions rather than one with a missing number: how wide it is on as few
/// lines as it can manage, how narrow it can go before a word has to break,
/// and how tall it is at a given width. Text that does not wrap has one answer
/// to all three.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Available {
    /// As narrow as it goes without breaking inside a word: the widest word.
    MinContent,
    /// As wide as it likes: a line per paragraph.
    MaxContent,
    /// Exactly this wide.
    Definite(f32),
}

/// Supplies the size of a run of text.
pub trait TextMeasure {
    /// Measure `spec` against the width `available`.
    fn measure(&mut self, spec: &TextSpec, available: Available) -> Size;

    /// Which measurements this gives: two measurers of one identity measure
    /// every text alike, so what one measured the other may reuse.
    ///
    /// A layout kept from frame to frame keeps its text's sizes too, and lays
    /// all of it out again when the identity changes.
    fn identity(&self) -> u64;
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
    /// The two ratios, which are all it measures by, with the top bit clear,
    /// which `fairlightui-text`'s shaper's never is.
    fn identity(&self) -> u64 {
        (u64::from(self.advance_ratio.to_bits()) << 32 | u64::from(self.line_height_ratio.to_bits())) & !(1 << 63)
    }

    fn measure(&mut self, spec: &TextSpec, available: Available) -> Size {
        let size = spec.font.size;
        let line_h = size * self.line_height_ratio;
        let run = |n: usize| {
            if n == 0 {
                0.0
            } else {
                n as f32 * size * self.advance_ratio + (n - 1) as f32 * spec.font.letter_spacing
            }
        };
        if !spec.wrap {
            // An empty label still occupies a line, which is what Slint does
            // and what several layouts in the compressor UI depend on.
            return Size::new(run(spec.text.chars().count()), line_h);
        }

        // Wrapping, in the simplest form that has the right shape: words are
        // runs between spaces, a word wider than the line gets a line of its
        // own rather than being broken, and min-content is the widest word.
        let limit = match available {
            Available::MinContent => 0.0,
            Available::MaxContent => f32::INFINITY,
            Available::Definite(w) => w,
        };
        let (mut lines, mut widest) = (0usize, 0.0f32);
        for para in spec.text.split('\n') {
            let mut line = 0usize;
            for word in para.split(' ').map(|w| w.chars().count()) {
                let joined = if line == 0 { word } else { line + 1 + word };
                if line > 0 && run(joined) > limit {
                    widest = widest.max(run(line));
                    lines += 1;
                    line = word;
                } else {
                    line = joined;
                }
            }
            widest = widest.max(run(line));
            lines += 1;
        }
        let lines = spec.max_lines.map_or(lines, |m| lines.min(m.max(1) as usize));
        Size::new(widest, lines as f32 * line_h)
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
        let a = m.measure(&spec, Available::MaxContent);
        let b = m.measure(&spec, Available::MaxContent);
        assert_eq!(a, b);
        assert_eq!(a, Size::new(20.0, 12.0));

        let spec = TextSpec::new("ABCD", Font::new(20.0));
        assert_eq!(m.measure(&spec, Available::MaxContent), Size::new(40.0, 24.0));
    }

    #[test]
    fn letter_spacing_applies_between_glyphs_only() {
        let mut m = FixedMetrics::default();
        let spec = TextSpec::new("AB", Font::new(10.0).tracking(3.0));
        // Two glyphs at 5.0 advance, one gap of 3.0.
        assert_eq!(m.measure(&spec, Available::MaxContent).w, 13.0);
    }

    fn wrapped(text: &'static str, available: Available) -> Size {
        let spec = TextSpec { wrap: true, ..TextSpec::new(text, Font::new(10.0)) };
        FixedMetrics::default().measure(&spec, available)
    }

    #[test]
    fn fixed_metrics_wrap_at_spaces() {
        // 5 per character at size 10: "AAA BBB" is 35 wide on one line.
        assert_eq!(wrapped("AAA BBB", Available::MaxContent), Size::new(35.0, 12.0));
        assert_eq!(wrapped("AAA BBB", Available::Definite(20.0)), Size::new(15.0, 24.0));
        assert_eq!(wrapped("AAA BBBBB", Available::MinContent), Size::new(25.0, 24.0));
        assert_eq!(wrapped("A\nB", Available::MaxContent).h, 24.0, "a newline always breaks");
    }

    #[test]
    fn empty_text_still_has_line_height() {
        let mut m = FixedMetrics::default();
        let s = m.measure(&TextSpec::new("", Font::new(10.0)), Available::MaxContent);
        assert_eq!(s, Size::new(0.0, 12.0));
    }
}
