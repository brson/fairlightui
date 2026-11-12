//! What a colour emoji font has beyond outlines: layers and a palette.
//!
//! The bundled face is COLRv0. Each emoji is a stack of ordinary glyphs, each
//! filled with one flat colour from the palette, painted bottom to top. That
//! is exactly the shape of the glyph pipeline: a layer is a glyph with a
//! colour, so an emoji is drawn as several placements rather than as anything
//! new in the shader. COLRv1, which adds gradients, blend modes and transforms,
//! would not be; this is why the face is Twemoji and not Noto Color Emoji.
//!
//! Sequences -- flags, skin tones, keycaps, zero-width-joined families -- are
//! the face's GSUB ligatures, and shaping forms them like any other.

use std::collections::HashMap;

use fairlightui_core::color::Color;
use skrifa::GlyphId;
use skrifa::raw::TableProvider;

use crate::Font;

/// One layer of a colour glyph.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Layer {
    pub glyph: GlyphId,
    /// `None` is the palette's "current colour": whatever the text is in.
    pub color: Option<Color>,
}

/// The colour tables of one font, read once.
#[derive(Clone, Debug, Default)]
pub struct EmojiTables {
    layers: HashMap<u32, Vec<Layer>>,
}

impl EmojiTables {
    /// Read the tables from `font`, which must have COLR and CPAL.
    ///
    /// Only ever given the bundled face, so a malformed table is a bad file in
    /// `fonts/` and the tests below say so; it panics rather than drawing
    /// emoji monochrome and looking almost right.
    pub fn read(font: &Font) -> EmojiTables {
        let f = font.font_ref_for_outlines();
        EmojiTables {
            layers: read_layers(&f),
        }
    }

    /// The layers `glyph` is painted with, bottom first, if it is a colour
    /// glyph.
    pub fn layers(&self, glyph: GlyphId) -> Option<&[Layer]> {
        self.layers.get(&glyph.to_u32()).map(Vec::as_slice)
    }

    /// How many colour glyphs the font has.
    pub fn colour_glyphs(&self) -> usize {
        self.layers.len()
    }
}

fn read_layers(f: &skrifa::FontRef<'_>) -> HashMap<u32, Vec<Layer>> {
    const BAD: &str = "the emoji face's COLR and CPAL tables are checked by a test";
    let colr = f.colr().expect(BAD);
    let cpal = f.cpal().expect(BAD);
    let bases = colr.base_glyph_records().expect(BAD).expect(BAD);
    let layers = colr.layer_records().expect(BAD).expect(BAD);
    let records = cpal.color_records_array().expect(BAD).expect(BAD);
    // Palette 0 is the default; its entries start at its first index.
    let start = cpal.color_record_indices()[0].get() as usize;
    let palette: Vec<Color> = records[start..]
        .iter()
        .map(|r| {
            Color::hexa(
                (r.alpha() as u32) << 24
                    | (r.red() as u32) << 16
                    | (r.green() as u32) << 8
                    | r.blue() as u32,
            )
        })
        .collect();

    let mut out = HashMap::new();
    for base in bases {
        let first = base.first_layer_index() as usize;
        let stack = layers[first..first + base.num_layers() as usize]
            .iter()
            .map(|l| Layer {
                glyph: GlyphId::from(l.glyph_id().to_u16()),
                // Past the palette is 0xFFFF, the spec's "use the text colour".
                color: palette.get(l.palette_index() as usize).copied(),
            })
            .collect();
        out.insert(base.glyph_id().to_u32(), stack);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tables() -> &'static EmojiTables {
        crate::bundled::emoji_tables()
    }

    fn gid(ch: char) -> GlyphId {
        crate::bundled::emoji()
            .glyph_for(ch)
            .unwrap_or_else(|| panic!("no glyph for {ch:?}"))
    }

    #[test]
    fn a_smiley_is_a_stack_of_coloured_layers() {
        let layers = tables().layers(gid('\u{1F600}')).expect("a colour glyph");
        assert!(layers.len() >= 2, "{layers:?}");
        assert!(
            layers.iter().all(|l| l.color.is_some()),
            "Twemoji names every colour"
        );
        // The face is yellow: more red and green than blue.
        let c = layers[0].color.unwrap();
        assert!(c.r > c.b && c.g > c.b, "{c:?}");
    }

    #[test]
    fn the_font_has_thousands_of_colour_glyphs() {
        assert!(
            tables().colour_glyphs() > 3000,
            "{}",
            tables().colour_glyphs()
        );
    }

    /// The emoji glyphs `text` shapes to.
    fn shaped(text: &'static str) -> Vec<GlyphId> {
        use fairlightui_core::text::{Face, Font as SpecFont, TextSpec};
        crate::bundled::shaper()
            .shape(&TextSpec::new(text, SpecFont::new(12.0).face(Face::Emoji)))
            .glyphs
            .iter()
            .map(|g| g.glyph)
            .collect()
    }

    #[test]
    fn two_regional_indicators_become_one_flag() {
        let g = shaped("\u{1F1FA}\u{1F1F8}");
        assert_eq!(g.len(), 1, "{g:?}");
        assert!(
            tables().layers(g[0]).is_some(),
            "the flag should be a colour glyph"
        );
    }

    #[test]
    fn a_zwj_family_is_one_glyph() {
        // MAN, ZWJ, WOMAN, ZWJ, GIRL.
        let g = shaped("\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}");
        assert_eq!(g.len(), 1, "{g:?}");
        assert!(tables().layers(g[0]).is_some());
    }

    #[test]
    fn a_skin_tone_joins_its_base_and_nothing_else() {
        let toned = shaped("\u{1F44D}\u{1F3FD}");
        assert_eq!(toned.len(), 1);
        assert_ne!(
            toned[0],
            gid('\u{1F44D}'),
            "the toned thumb is its own picture"
        );
        assert_eq!(
            shaped("\u{1F44D}\u{1F600}"),
            [gid('\u{1F44D}'), gid('\u{1F600}')]
        );
    }
}
