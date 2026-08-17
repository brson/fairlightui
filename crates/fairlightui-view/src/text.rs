//! Glyph outlines for a display list, if a font can be found.
//!
//! Font discovery is a list of likely paths rather than fontconfig, which is a
//! dependency the toolkit does not want yet. If nothing is found, text simply
//! does not draw and everything else still does.

use fairlightui_core::display::DisplayList;
use fairlightui_gpu::{GlyphAtlas, GlyphPlacement};
use fairlightui_text::system;

/// Shape and extract outlines. Cheap enough to redo per frame at this scale;
/// caching belongs here when it stops being.
pub fn atlas_for(list: &DisplayList) -> GlyphAtlas {
    let Some(shaper) = system::shaper() else {
        return GlyphAtlas::default();
    };
    let built = fairlightui_text::atlas::build(list, &shaper);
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
            })
            .collect(),
    }
}
