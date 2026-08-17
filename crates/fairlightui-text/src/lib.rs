//! Fonts, layout and glyph outlines for fairlightui.
//!
//! # Why outlines rather than an atlas
//!
//! Glyphs are rasterized on the GPU straight from their Bézier outlines, by
//! the Slug algorithm (Lengyel, JCGT 6(2) 2017; see
//! `botdocs/fairlightui-design.md` Appendix A). No texture atlas, no signed
//! distance field, no per-size cache.
//!
//! Two reasons, both specific to this project. Our UIs scale continuously, so
//! font sizes are arbitrary and fractional and never repeat — an atlas either
//! blurs or thrashes. And the fragment shader computes analytic coverage,
//! which means the material pass gets exact per-glyph coverage and text can be
//! engraved or embossed rather than sitting flat on the surface.
//!
//! # Layout
//!
//! Deliberately simple for now: one line, real advances, no shaping. The
//! design calls for parley, and this is a staging decision rather than a
//! reversal — text input is out of MVP scope, so parley's editor is not needed
//! yet, and the genuinely novel risk in this milestone is the shader rather
//! than the layout. [`Shaper`] is the seam parley slots into.

pub mod atlas;
pub mod outline;
pub mod system;

use std::sync::Arc;

use fairlightui_core::geom::Size;
use fairlightui_core::text::{TextMeasure, TextSpec};
use skrifa::MetadataProvider;
use skrifa::prelude::*;
use skrifa::instance::Size as SkSize;

pub use atlas::{Placement, TextAtlas};
pub use outline::{GlyphOutlines, Quad};

/// A loaded font.
///
/// Owns its bytes so that `skrifa`'s zero-copy views stay valid, and is cheap
/// to clone because everything behind it is shared.
#[derive(Clone)]
pub struct Font {
    data: Arc<Vec<u8>>,
    units_per_em: f32,
    ascent: f32,
    descent: f32,
    line_gap: f32,
}

impl Font {
    pub fn from_bytes(data: Vec<u8>) -> Option<Font> {
        let data = Arc::new(data);
        let f = FontRef::new(&data).ok()?;
        let m = f.metrics(SkSize::unscaled(), LocationRef::default());
        let upem = m.units_per_em as f32;
        Some(Font {
            units_per_em: upem,
            ascent: m.ascent,
            descent: m.descent,
            line_gap: m.leading,
            data: data.clone(),
        })
    }

    pub fn load(path: impl AsRef<std::path::Path>) -> Option<Font> {
        Font::from_bytes(std::fs::read(path).ok()?)
    }

    /// The first font found among a list of candidate paths.
    ///
    /// A stand-in for fontconfig, which is a dependency this crate does not
    /// want yet. Callers that care should load a specific file.
    pub fn find_any(paths: &[&str]) -> Option<Font> {
        paths.iter().find_map(Font::load)
    }

    fn font_ref(&self) -> FontRef<'_> {
        FontRef::new(&self.data).expect("validated on construction")
    }

    pub fn units_per_em(&self) -> f32 {
        self.units_per_em
    }

    /// Distance from the baseline to the top of the tallest glyph, in ems.
    pub fn ascent_em(&self) -> f32 {
        self.ascent / self.units_per_em
    }

    /// Negative: the baseline to the bottom of the deepest descender, in ems.
    pub fn descent_em(&self) -> f32 {
        self.descent / self.units_per_em
    }

    /// Default line spacing, in ems.
    pub fn line_height_em(&self) -> f32 {
        (self.ascent - self.descent + self.line_gap) / self.units_per_em
    }

    pub fn glyph_for(&self, ch: char) -> Option<GlyphId> {
        self.font_ref().charmap().map(ch)
    }

    /// Horizontal advance in ems.
    pub fn advance_em(&self, glyph: GlyphId) -> f32 {
        let f = self.font_ref();
        f.glyph_metrics(SkSize::unscaled(), LocationRef::default())
            .advance_width(glyph)
            .unwrap_or(0.0)
            / self.units_per_em
    }
}

/// One glyph placed on a line.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PlacedGlyph {
    pub glyph: GlyphId,
    /// Pen position of this glyph's origin, in logical pixels, relative to the
    /// run's origin. The baseline is at y = 0.
    pub x: f32,
    pub y: f32,
}

/// A laid-out line of text.
#[derive(Clone, Debug, Default)]
pub struct ShapedRun {
    pub glyphs: Vec<PlacedGlyph>,
    /// Total advance, in logical pixels.
    pub width: f32,
    /// Distance from the run's top edge down to the baseline.
    pub baseline: f32,
    pub height: f32,
    pub font_size: f32,
}

/// Turns a [`TextSpec`] into positioned glyphs.
///
/// The seam parley replaces: swapping in real shaping means implementing this
/// differently and changing nothing else.
pub struct Shaper {
    pub font: Font,
}

impl Shaper {
    pub fn new(font: Font) -> Self {
        Shaper { font }
    }

    pub fn shape(&self, spec: &TextSpec) -> ShapedRun {
        let size = spec.font.size;
        let mut glyphs = Vec::with_capacity(spec.text.len());
        let mut pen = 0.0f32;
        let mut first = true;
        for ch in spec.text.chars() {
            if !first {
                pen += spec.font.letter_spacing;
            }
            first = false;
            let Some(gid) = self.font.glyph_for(ch) else { continue };
            glyphs.push(PlacedGlyph { glyph: gid, x: pen, y: 0.0 });
            pen += self.font.advance_em(gid) * size;
        }
        ShapedRun {
            glyphs,
            width: pen,
            baseline: self.font.ascent_em() * size,
            height: self.font.line_height_em() * size,
            font_size: size,
        }
    }
}

impl TextMeasure for Shaper {
    fn measure(&mut self, spec: &TextSpec, _available_width: Option<f32>) -> Size {
        let run = self.shape(spec);
        Size::new(run.width, run.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::text::Font as SpecFont;

    fn font() -> Option<Font> {
        crate::system::find_font()
    }

    #[test]
    fn a_font_reports_sane_metrics() {
        let Some(f) = font() else {
            eprintln!("no font; skipping");
            return;
        };
        assert!(f.units_per_em() >= 16.0);
        assert!(f.ascent_em() > 0.5 && f.ascent_em() < 1.5, "{}", f.ascent_em());
        assert!(f.descent_em() < 0.0, "descent is below the baseline");
        assert!(f.line_height_em() > f.ascent_em());
    }

    #[test]
    fn advances_are_real_and_differ_per_glyph() {
        let Some(f) = font() else { return };
        let i = f.glyph_for('i').unwrap();
        let m = f.glyph_for('M').unwrap();
        assert!(f.advance_em(m) > f.advance_em(i) * 1.5, "M should be much wider than i");
        assert!(f.advance_em(m) < 2.0);
    }

    #[test]
    fn a_run_advances_by_the_sum_of_its_glyphs() {
        let Some(f) = font() else { return };
        let s = Shaper::new(f.clone());
        let run = s.shape(&TextSpec::new("MMM", SpecFont::new(100.0)));
        assert_eq!(run.glyphs.len(), 3);
        let one = f.advance_em(f.glyph_for('M').unwrap()) * 100.0;
        assert!((run.width - one * 3.0).abs() < 0.01, "{} vs {}", run.width, one * 3.0);
        assert!((run.glyphs[1].x - one).abs() < 0.01);
    }

    #[test]
    fn letter_spacing_lands_between_glyphs_only() {
        let Some(f) = font() else { return };
        let s = Shaper::new(f);
        let plain = s.shape(&TextSpec::new("AB", SpecFont::new(20.0)));
        let spaced = s.shape(&TextSpec::new("AB", SpecFont::new(20.0).tracking(5.0)));
        assert!((spaced.width - plain.width - 5.0).abs() < 0.01);
    }

    #[test]
    fn measuring_scales_with_size() {
        let Some(f) = font() else { return };
        let mut s = Shaper::new(f);
        let a = s.measure(&TextSpec::new("HELLO", SpecFont::new(10.0)), None);
        let b = s.measure(&TextSpec::new("HELLO", SpecFont::new(20.0)), None);
        assert!((b.w - a.w * 2.0).abs() < 0.01, "{} {}", a.w, b.w);
        assert!((b.h - a.h * 2.0).abs() < 0.01);
    }

    #[test]
    fn an_unmapped_character_is_skipped_rather_than_panicking() {
        let Some(f) = font() else { return };
        let s = Shaper::new(f);
        let run = s.shape(&TextSpec::new("A\u{10FFFF}B", SpecFont::new(12.0)));
        assert!(run.glyphs.len() <= 3);
        assert!(run.width > 0.0);
    }

    #[test]
    fn empty_text_has_width_zero_but_a_line_height() {
        let Some(f) = font() else { return };
        let s = Shaper::new(f);
        let run = s.shape(&TextSpec::new("", SpecFont::new(14.0)));
        assert_eq!(run.width, 0.0);
        assert!(run.height > 0.0);
    }
}
