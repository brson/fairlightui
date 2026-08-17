//! Colors and materials, ported from the compressor UI's `Theme` global.
//!
//! The Slint theme carried 24 colors, of which 14 existed only to fake rim
//! lighting: eight knob rim gradient stops, four panel rim stops, and two knob
//! surfaces. Those are gone. What a rim looks like is now a consequence of
//! elevation, profile and material, computed by the deferred pass, which means
//! it also tracks the light angle instead of being baked at 180 degrees.

use fairlightui_core::prelude::*;

// Backgrounds.
pub const BG_BACKDROP: Color = Color::hex(0x101014);
pub const BG: Color = Color::hex(0x262626);
pub const BG_PANEL: Color = Color::hex(0x323232);
pub const BG_INSET: Color = Color::hex(0x141418);

/// The one knob color that survives; the rings were lighting, not paint.
pub const KNOB_SURFACE: Color = Color::hex(0x393c3e);

// Text.
pub const TEXT_LABEL: Color = Color::hex(0x9898a8);

// Accents.
pub const ACCENT_INPUT: Color = Color::hex(0x4fc3f7);
pub const ACCENT_GR: Color = Color::hex(0xff8a65);
pub const ACCENT_OUTPUT: Color = Color::hex(0xaed581);

/// Elevation deltas in logical pixels, replacing the `Heights` global.
///
/// These were unitless fudge factors feeding a grayscale buffer. They are now
/// displacements, so they compose down the tree and mean the same thing
/// everywhere.
pub mod elevation {
    pub const PANEL: f32 = 1.0;
    pub const TOOLBAR: f32 = 1.0;
    pub const BUTTON: f32 = 1.0;
    pub const KNOB: f32 = 4.0;
    pub const METER_INSET: f32 = -1.0;
    pub const SLIDER_THUMB: f32 = 1.0;
    pub const DETENT_DOT: f32 = 1.0;
    pub const TRACK: f32 = -0.5;
}

/// The material palette the deferred pass shades against.
pub struct Materials {
    pub table: MaterialTable,
    pub aluminium: MaterialId,
    pub plastic: MaterialId,
    pub paint: MaterialId,
    pub emissive: MaterialId,
}

impl Materials {
    pub fn new() -> Self {
        let mut table = MaterialTable::new();
        let aluminium = table.push(Material {
            name: "brushed-aluminium",
            roughness: 0.35,
            metallic: 1.0,
            specular: 0.9,
            emissive: 0.0,
        });
        let plastic = table.push(Material {
            name: "matte-plastic",
            roughness: 0.75,
            metallic: 0.0,
            specular: 0.35,
            emissive: 0.0,
        });
        let paint = table.push(Material {
            name: "satin-paint",
            roughness: 0.55,
            metallic: 0.0,
            specular: 0.5,
            emissive: 0.0,
        });
        // Six times diffuse white. On an SDR display the output transform
        // rolls this off to white; with headroom it is what makes an active
        // control read as lit rather than merely pale.
        let emissive = table.push(Material {
            name: "backlit",
            roughness: 0.9,
            metallic: 0.0,
            specular: 0.2,
            emissive: 6.0,
        });
        Materials { table, aluminium, plastic, paint, emissive }
    }
}

impl Default for Materials {
    fn default() -> Self {
        Self::new()
    }
}

/// The font every label in the compressor UI uses.
pub fn label_font(size: f32) -> Font {
    Font { family: Str::Static("Inter"), size, weight: 400, letter_spacing: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_backlit_material_exceeds_diffuse_white() {
        // The whole point of the HDR pipeline: an active control emits more
        // light than a white surface can reflect.
        let m = Materials::new();
        assert!(m.table.get(m.emissive).emissive > 1.0);
        assert_eq!(m.table.get(m.plastic).emissive, 0.0);
    }

    #[test]
    fn materials_have_distinct_ids() {
        let m = Materials::new();
        let ids = [m.aluminium, m.plastic, m.paint, m.emissive];
        for i in 0..ids.len() {
            for j in (i + 1)..ids.len() {
                assert_ne!(ids[i], ids[j]);
            }
        }
        assert_eq!(m.table.get(m.aluminium).metallic, 1.0);
    }

    #[test]
    fn accents_survived_the_port_unchanged() {
        // These are the colors that carry meaning rather than fake lighting,
        // so they must match the Slint theme byte for byte.
        assert_eq!(ACCENT_INPUT.to_srgb8(), [0x4f, 0xc3, 0xf7, 0xff]);
        assert_eq!(ACCENT_GR.to_srgb8(), [0xff, 0x8a, 0x65, 0xff]);
        assert_eq!(ACCENT_OUTPUT.to_srgb8(), [0xae, 0xd5, 0x81, 0xff]);
        assert_eq!(TEXT_LABEL.to_srgb8(), [0x98, 0x98, 0xa8, 0xff]);
    }
}
