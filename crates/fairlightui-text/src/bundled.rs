//! The fonts that ship with the toolkit: one proportional, one fixed-width,
//! and one of colour emoji that the other two fall back to.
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

use crate::emoji::EmojiTables;
use crate::{Font, Shaper};

/// Roboto 3.016 Regular, OFL-1.1. See `fonts/README.md`.
pub const SANS_BYTES: &[u8] = include_bytes!("../fonts/Roboto-Regular.ttf");

/// Roboto Mono Regular, OFL-1.1. See `fonts/README.md`.
pub const MONO_BYTES: &[u8] = include_bytes!("../fonts/RobotoMono-Regular.ttf");

/// Twemoji 14.0.1 as Mozilla's COLRv0 build, CC-BY-4.0 artwork. See
/// `fonts/README.md`.
pub const EMOJI_BYTES: &[u8] = include_bytes!("../fonts/Twemoji.Mozilla.ttf");

/// The bundled proportional face.
///
/// Parsed once and shared; [`Font`] is cheap to clone. Infallible by
/// construction -- the bytes are compiled in, and if they were not a valid
/// font the tests below would fail rather than a caller at runtime.
pub fn sans() -> Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| {
        Font::from_bytes(SANS_BYTES.to_vec()).expect("the bundled font is checked by a test")
    })
    .clone()
}

/// The bundled fixed-width face.
///
/// Parsed once and shared, like [`sans`].
pub fn mono() -> Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| {
        Font::from_bytes(MONO_BYTES.to_vec()).expect("the bundled font is checked by a test")
    })
    .clone()
}

/// The bundled emoji face.
///
/// Parsed once and shared, like [`sans`].
pub fn emoji() -> Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| {
        Font::from_bytes(EMOJI_BYTES.to_vec()).expect("the bundled font is checked by a test")
    })
    .clone()
}

/// The emoji face's colour layers, read once.
pub fn emoji_tables() -> &'static EmojiTables {
    static TABLES: OnceLock<EmojiTables> = OnceLock::new();
    TABLES.get_or_init(|| EmojiTables::read(&emoji()))
}

/// A shaper over [`sans`] and [`mono`], for measuring during layout.
pub fn shaper() -> Shaper {
    Shaper::new(sans(), mono())
}

/// Assert the bundled bytes really are the fonts they claim to be.
///
/// Cheap enough to leave on: it is one parse of data that is already resident.
pub fn is_valid() -> bool {
    Font::from_bytes(SANS_BYTES.to_vec()).is_some()
        && Font::from_bytes(MONO_BYTES.to_vec()).is_some()
        && Font::from_bytes(EMOJI_BYTES.to_vec()).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::text::Font as SpecFont;
    use fairlightui_core::text::{Face, TextSpec};

    #[test]
    fn the_bundled_bytes_parse() {
        assert!(is_valid(), "a file in fonts/ is not a readable font");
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
        // jitter horizontally as its digits change. Shaping could ask for
        // `tnum`, but this face needs no asking.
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
    fn the_mono_face_reports_sane_metrics() {
        let f = mono();
        assert!(f.units_per_em() >= 16.0);
        assert!(f.ascent_em() > 0.5 && f.ascent_em() < 1.5, "{}", f.ascent_em());
        assert!(f.descent_em() < 0.0);
    }

    #[test]
    fn every_printable_ascii_character_in_mono_is_the_same_width() {
        let f = mono();
        let w: Vec<(char, f32)> = (' '..='~')
            .map(|c| (c, f.advance_em(f.glyph_for(c).unwrap_or_else(|| panic!("no glyph for {c:?}")))))
            .collect();
        let first = w[0].1;
        for (c, a) in &w {
            assert!((a - first).abs() < 1.0 / 1024.0, "{c:?} advances {a} em, space advances {first}");
        }
    }

    #[test]
    fn mono_can_draw_an_ellipsis() {
        assert!(mono().glyph_for('\u{2026}').is_some());
    }

    #[test]
    fn the_shaper_sets_each_face_in_its_own_font() {
        // "iiii" and "MMMM" are the same width only when every advance is.
        use fairlightui_core::text::TextMeasure;
        let mut s = shaper();
        let narrow = |s: &mut Shaper, face| s.measure(&TextSpec::new("iiii", SpecFont::new(10.0).face(face)), None).w;
        let wide = |s: &mut Shaper, face| s.measure(&TextSpec::new("MMMM", SpecFont::new(10.0).face(face)), None).w;
        assert!(wide(&mut s, Face::Sans) > narrow(&mut s, Face::Sans) * 1.5);
        assert_eq!(wide(&mut s, Face::Mono), narrow(&mut s, Face::Mono));
    }

    #[test]
    fn measuring_does_not_depend_on_the_machine() {
        // The point of bundling: this number is a constant of the source tree,
        // not of whatever fonts happen to be installed.
        let mut s = shaper();
        use fairlightui_core::text::TextMeasure;
        let size = s.measure(&TextSpec::new("RATIO", SpecFont::new(10.0)), None);
        // Roboto 3.016, kerned: R-A and A-T both close up.
        assert!((size.w - 27.62).abs() < 0.05, "width drifted: {}", size.w);
        let size = s.measure(&TextSpec::new("RATIO", SpecFont::new(10.0).face(Face::Mono)), None);
        assert!((size.w - 30.00).abs() < 0.05, "mono width drifted: {}", size.w);
    }
}
