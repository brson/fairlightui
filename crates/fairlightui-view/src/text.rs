//! Glyph outlines for a display list.
//!
//! Uses the bundled font, so this never has a no-font path: the same bytes
//! that measured the layout are the ones that draw it.

use fairlightui_core::display::DisplayList;
use fairlightui_gpu::{GlyphAtlas, GlyphPlacement};
use fairlightui_text::bundled;

/// Shape and extract outlines. Cheap enough to redo per frame at this scale;
/// caching belongs here when it stops being.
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
