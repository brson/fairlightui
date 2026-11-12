//! What a colour emoji font has beyond outlines: layers, a palette, and the
//! ligatures that turn a sequence of code points into one picture.
//!
//! # Layers
//!
//! The bundled face is COLRv0. Each emoji is a stack of ordinary glyphs, each
//! filled with one flat colour from the palette, painted bottom to top. That
//! is exactly the shape of the glyph pipeline: a layer is a glyph with a
//! colour, so an emoji is drawn as several placements rather than as anything
//! new in the shader. COLRv1, which adds gradients, blend modes and transforms,
//! would not be; this is why the face is Twemoji and not Noto Color Emoji.
//!
//! # Sequences
//!
//! Flags, skin tones, keycaps and every family or profession made with a
//! zero-width joiner are not single code points. The font maps each piece to a
//! glyph and then joins them with one GSUB ligature lookup under `ccmp`.
//! There is no shaper here (see the crate docs), so that one lookup type is
//! applied directly: longest match first, at each position. Only the emoji
//! face gets it; the text faces are still set one character at a time.

use std::collections::HashMap;

use fairlightui_core::color::Color;
use skrifa::GlyphId;
use skrifa::raw::TableProvider;
use skrifa::raw::tables::gsub::{LigatureSubst, SubstitutionLookup};

use crate::Font;

/// One layer of a colour glyph.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Layer {
    pub glyph: GlyphId,
    /// `None` is the palette's "current colour": whatever the text is in.
    pub color: Option<Color>,
}

/// The colour and ligature tables of one font, read once.
#[derive(Clone, Debug, Default)]
pub struct EmojiTables {
    layers: HashMap<u32, Vec<Layer>>,
    /// By first component: the rest of each sequence and what it becomes,
    /// longest first so the first match is the one to take.
    ligatures: HashMap<u32, Vec<(Vec<u32>, GlyphId)>>,
}

impl EmojiTables {
    /// Read the tables from `font`, which must have COLR, CPAL and GSUB.
    ///
    /// Only ever given the bundled face, so a malformed table is a bad file in
    /// `fonts/` and the tests below say so; it panics rather than drawing
    /// emoji monochrome or unjoined and looking almost right.
    pub fn read(font: &Font) -> EmojiTables {
        let f = font.font_ref_for_outlines();
        EmojiTables {
            layers: read_layers(&f),
            ligatures: read_ligatures(&f),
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

    /// Replace each ligated sequence in `glyphs` with its ligature, in place.
    ///
    /// Returns, per output glyph, how many input glyphs it consumed, so the
    /// caller can keep whatever it tracks per character aligned.
    pub fn ligate(&self, glyphs: &mut Vec<GlyphId>) -> Vec<usize> {
        let mut out = Vec::with_capacity(glyphs.len());
        let mut spans = Vec::with_capacity(glyphs.len());
        let mut k = 0;
        while k < glyphs.len() {
            let first = glyphs[k].to_u32();
            let hit = self.ligatures.get(&first).and_then(|cands| {
                cands.iter().find(|(rest, _)| {
                    glyphs.len() - k > rest.len()
                        && rest
                            .iter()
                            .zip(&glyphs[k + 1..])
                            .all(|(a, b)| *a == b.to_u32())
                })
            });
            let (glyph, span) = match hit {
                Some((rest, lig)) => (*lig, rest.len() + 1),
                None => (glyphs[k], 1),
            };
            out.push(glyph);
            spans.push(span);
            k += span;
        }
        *glyphs = out;
        spans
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

fn read_ligatures(f: &skrifa::FontRef<'_>) -> HashMap<u32, Vec<(Vec<u32>, GlyphId)>> {
    const BAD: &str = "the emoji face's GSUB table is checked by a test";
    let gsub = f.gsub().expect(BAD);
    let mut out: HashMap<u32, Vec<(Vec<u32>, GlyphId)>> = HashMap::new();
    for lookup in gsub.lookup_list().expect(BAD).lookups().iter() {
        // Every other lookup type is a shaper's business; Twemoji has none.
        let SubstitutionLookup::Ligature(lookup) = lookup.expect(BAD) else {
            continue;
        };
        for sub in lookup.subtables().iter() {
            let sub = match sub.expect(BAD) {
                LigatureSubst::Format1(sub) => sub,
                // The 24-bit glyph id form, for fonts past 65535 glyphs.
                LigatureSubst::Format2(_) => todo!("GSUB ligatures with 24-bit glyph ids"),
            };
            let firsts = sub.coverage().expect(BAD).iter();
            for (first, set) in firsts.zip(sub.ligature_sets().iter()) {
                for lig in set.expect(BAD).ligatures().iter() {
                    let lig = lig.expect(BAD);
                    let rest = lig
                        .component_glyph_ids()
                        .iter()
                        .map(|g| g.get().to_u32())
                        .collect();
                    out.entry(first.to_u32())
                        .or_default()
                        .push((rest, GlyphId::from(lig.ligature_glyph().to_u16())));
                }
            }
        }
    }
    for cands in out.values_mut() {
        // Stable, so among equal lengths the font's own order is kept.
        cands.sort_by_key(|(rest, _)| std::cmp::Reverse(rest.len()));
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

    #[test]
    fn two_regional_indicators_become_one_flag() {
        let mut g = vec![gid('\u{1F1FA}'), gid('\u{1F1F8}')];
        let spans = tables().ligate(&mut g);
        assert_eq!(spans, [2]);
        assert!(
            tables().layers(g[0]).is_some(),
            "the flag should be a colour glyph"
        );
    }

    #[test]
    fn a_zwj_family_is_one_glyph() {
        // MAN, ZWJ, WOMAN, ZWJ, GIRL.
        let mut g: Vec<GlyphId> = [
            '\u{1F468}',
            '\u{200D}',
            '\u{1F469}',
            '\u{200D}',
            '\u{1F467}',
        ]
        .map(gid)
        .into();
        let spans = tables().ligate(&mut g);
        assert_eq!(spans, [5], "{g:?}");
    }

    #[test]
    fn the_longest_sequence_wins() {
        // A thumbs up with a skin tone is a two-glyph ligature; without the
        // modifier the base stays as it is.
        let mut toned = vec![gid('\u{1F44D}'), gid('\u{1F3FD}')];
        assert_eq!(tables().ligate(&mut toned), [2]);
        let mut plain = vec![gid('\u{1F44D}'), gid('\u{1F600}')];
        assert_eq!(tables().ligate(&mut plain), [1, 1]);
    }
}
