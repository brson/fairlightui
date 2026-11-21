//! Glyph outlines for a display list.
//!
//! Uses the bundled font, so this never has a no-font path: the same bytes
//! that measured the layout are the ones that draw it.

use fairlightui_core::display::DisplayList;
use fairlightui_gpu::{GlyphAtlas, GlyphPlacement};
use fairlightui_text::bundled;

/// Shape and extract outlines, from nothing: for one picture. A host drawing
/// frame after frame holds a [`Glyphs`].
pub fn atlas_for(list: &DisplayList) -> GlyphAtlas {
    let built = fairlightui_text::atlas::build(list, &bundled::shaper());
    GlyphAtlas {
        curves: built.curves,
        placements: built
            .placements
            .iter()
            .map(|p| GlyphPlacement {
                cmd: p.cmd,
                origin: p.origin,
                font_size: p.font_size,
                bounds: p.bounds,
                first_curve: p.first_curve,
                curve_count: p.curve_count,
                color: p.color,
            })
            .collect(),
    }
}

/// The glyph atlas for frame after frame of one scene.
///
/// Shaping and outline extraction are remembered between frames (see
/// `fairlightui_text::atlas::TextCache`), so a frame that draws the text it
/// drew last time only places it. Measured on `swatches/appear.fui`, that was
/// a third of a millisecond every frame when it was redone each time.
pub struct Glyphs {
    cache: fairlightui_text::atlas::TextCache,
    atlas: GlyphAtlas,
    placed: Vec<fairlightui_text::atlas::Placement>,
}

impl Glyphs {
    pub fn new() -> Self {
        Glyphs {
            cache: fairlightui_text::atlas::TextCache::new(bundled::shaper()),
            atlas: GlyphAtlas { curves: Vec::new(), placements: Vec::new() },
            placed: Vec::new(),
        }
    }

    /// The atlas for `list`: its glyphs placed, over every curve extracted
    /// so far.
    pub fn update(&mut self, list: &DisplayList) -> &GlyphAtlas {
        self.cache.place(list, &mut self.placed);
        // Curves are only ever appended, so only the new ones are copied.
        let had = self.atlas.curves.len();
        self.atlas
            .curves
            .extend(self.cache.curves()[had..].iter().map(|q| [q.p0[0], q.p0[1], q.p1[0], q.p1[1], q.p2[0], q.p2[1]]));
        self.atlas.placements.clear();
        self.atlas.placements.extend(self.placed.iter().map(|p| GlyphPlacement {
            cmd: p.cmd,
            origin: p.origin,
            font_size: p.font_size,
            bounds: p.bounds,
            first_curve: p.first_curve,
            curve_count: p.curve_count,
            color: p.color,
        }));
        &self.atlas
    }
}

impl Default for Glyphs {
    fn default() -> Self {
        Glyphs::new()
    }
}
