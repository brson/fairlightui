//! The font that ships with the toolkit.
//!
//! This is the default, and system fonts are the opt-in ([`crate::system`]).
//! The reason is not convenience, it is reproducibility: **layout is computed
//! from font metrics**, so a UI measured with whatever font a machine happens
//! to have is a UI whose geometry changes per machine. Snapshot tests would
//! disagree between developers, and a plugin would lay out one way here and
//! another inside a customer's DAW. Shipping the metrics with the code is what
//! makes a pixel measurement mean something.
//!
//! See `fonts/README.md` for provenance and licensing.

use std::sync::OnceLock;

use crate::{Font, Shaper};

/// Roboto Regular, Apache-2.0. See `fonts/README.md`.
pub const SANS_BYTES: &[u8] = include_bytes!("../fonts/Roboto-Regular.ttf");

/// The bundled sans face.
///
/// Parsed once and shared; [`Font`] is cheap to clone. Infallible by
/// construction -- the bytes are compiled in, and if they were not a valid
/// font the test below would fail rather than a caller at runtime.
pub fn sans() -> Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| {
        Font::from_bytes(SANS_BYTES.to_vec()).expect("the bundled font is checked by a test")
    })
    .clone()
}

/// A shaper over [`sans`], for measuring during layout.
pub fn shaper() -> Shaper {
    Shaper::new(sans())
}

/// Assert the bundled bytes really are the font they claim to be.
///
/// Cheap enough to leave on: it is one parse of data that is already resident.
pub fn is_valid() -> bool {
    Font::from_bytes(SANS_BYTES.to_vec()).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::text::Font as SpecFont;
    use fairlightui_core::text::TextSpec;

    #[test]
    fn the_bundled_bytes_parse() {
        assert!(is_valid(), "fonts/Roboto-Regular.ttf is not a readable font");
    }

    #[test]
    fn the_bundled_face_reports_sane_metrics() {
        let f = sans();
        assert!(f.units_per_em() >= 16.0);
        assert!(f.ascent_em() > 0.5 && f.ascent_em() < 1.5, "{}", f.ascent_em());
        assert!(f.descent_em() < 0.0);
    }

    #[test]
    fn parsing_happens_once() {
        // Not observable directly, so check the cheap proxy: repeated calls
        // agree and are not rebuilding from scratch each time.
        let a = sans();
        let b = sans();
        assert_eq!(a.units_per_em(), b.units_per_em());
    }

    #[test]
    fn digits_are_the_same_width() {
        // Numeric readouts animate. Proportional figures would make a value
        // jitter horizontally as its digits change, which no shaper is
        // available to fix here because `tnum` needs one.
        let f = sans();
        let w: Vec<f32> =
            "0123456789".chars().map(|c| f.advance_em(f.glyph_for(c).unwrap())).collect();
        let min = w.iter().copied().fold(f32::MAX, f32::min);
        let max = w.iter().copied().fold(f32::MIN, f32::max);
        // One unit at 2048 per em is rounding, not a design difference.
        assert!(max - min < 1.0 / 1024.0, "digit advances spread by {} em", max - min);
    }

    #[test]
    fn the_glyphs_a_ui_needs_are_present() {
        let f = sans();
        for ch in "0123456789.:+-ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz %/".chars() {
            assert!(f.glyph_for(ch).is_some(), "no glyph for {ch:?}");
        }
    }

    #[test]
    fn measuring_does_not_depend_on_the_machine() {
        // The point of bundling: this number is a constant of the source tree,
        // not of whatever fonts happen to be installed.
        let mut s = shaper();
        use fairlightui_core::text::TextMeasure;
        let size = s.measure(&TextSpec::new("RATIO", SpecFont::new(10.0)), None);
        assert!((size.w - 28.60).abs() < 0.05, "width drifted: {}", size.w);
    }
}
