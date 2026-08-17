//! Colors and materials, ported from the compressor UI's `Theme` global.
//!
//! The Slint theme carried 24 colors, of which 14 existed only to fake rim
//! lighting: eight knob rim gradient stops, four panel rim stops, and two knob
//! surfaces. Those are gone. What a rim looks like is now a consequence of
//! elevation, profile and material, computed by the deferred pass, which means
//! it also tracks the light angle instead of being baked at 180 degrees.

use fairlightui_core::prelude::*;

// ---------------------------------------------------------------------------
// Reflective surfaces: these are ALBEDO, not pixels.
//
// Every value here is the fraction of light the surface returns, and is
// multiplied by the rig's irradiance before it reaches a display. Under the
// default rig, whose flat irradiance is 1.0, a swatch renders as itself, so
// these can still be picked by eye.
//
// They are all inside the physical range: nothing is darker than coal (0.02)
// or brighter than snow (0.9). Three of the original values were not. The
// backdrop, the inset and the chassis were darker than any real material,
// which is why the published PBR Neutral tone mapper crushed them to
// near-zero -- it subtracts an assumed ambient lift that a hand-authored
// near-black does not have. Lifting them into range is the fix; dropping the
// tone mapper's toe was only the immediate one.
// ---------------------------------------------------------------------------

/// The void behind the device, sitting at the physical albedo floor.
pub const BG_BACKDROP: Color = Color::hex(0x27272d);
/// A recess in the chassis.
pub const BG_INSET: Color = Color::hex(0x2b2b31);
/// Chassis, about the albedo of black anodised aluminium.
pub const BG: Color = Color::hex(0x343434);
/// Panel face, about fresh asphalt.
pub const BG_PANEL: Color = Color::hex(0x3f3f3f);
/// Machined aluminium, faintly cool. The rings that used to fake its shading
/// are gone; the material and the dome profile do that now.
pub const KNOB_SURFACE: Color = Color::hex(0x424648);
/// Printed legend. Already a legal albedo, so unchanged.
pub const TEXT_LABEL: Color = Color::hex(0x9898a8);

// ---------------------------------------------------------------------------
// Emissive surfaces: these are chromaticity, and intensity comes from the
// material's emissive term times the node's multiplier.
//
// Two of the three were impossible as albedo -- #ff8a65 has a red channel at
// exactly 1.0, meaning a surface that returns every photon of red it receives.
// That is not paint, it is an indicator, and treating it as one is both more
// physical and what makes it able to exceed diffuse white.
// ---------------------------------------------------------------------------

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
    fn every_reflective_color_is_a_possible_material() {
        // The check that keeps a palette honest. A failure here does not mean
        // the renderer is wrong; it means the element wants to be emissive.
        for (name, c) in [
            ("bg-backdrop", BG_BACKDROP),
            ("bg-inset", BG_INSET),
            ("bg", BG),
            ("bg-panel", BG_PANEL),
            ("knob-surface", KNOB_SURFACE),
            ("text-label", TEXT_LABEL),
        ] {
            assert!(is_plausible_albedo(c), "{name} is not a physical albedo: {c:?}");
        }
    }

    #[test]
    fn the_accents_are_not_paint() {
        // Recorded because it is the reason they are emissive. Two of the
        // three ask for more light back than falls on them.
        assert!(!is_plausible_albedo(ACCENT_INPUT));
        assert!(!is_plausible_albedo(ACCENT_GR));
        assert_eq!(ACCENT_GR.r, 1.0, "a perfect red reflector is not a surface");
    }

    #[test]
    fn the_palette_keeps_its_ordering() {
        // The redesign lifted three values into range; it must not have
        // reshuffled the depth reading they encode.
        let lum = |c: Color| c.luminance();
        assert!(lum(BG_BACKDROP) < lum(BG_INSET));
        assert!(lum(BG_INSET) < lum(BG));
        assert!(lum(BG) < lum(BG_PANEL));
        assert!(lum(BG_PANEL) < lum(KNOB_SURFACE));
        assert!(lum(KNOB_SURFACE) < lum(TEXT_LABEL));
    }

    #[test]
    fn a_driven_indicator_reaches_the_display_above_white() {
        // The whole chain, on the CPU: albedo and emission, through the rig,
        // through the SDR transform, to an encoded pixel.
        let mats = Materials::new();
        let led = mats.table.get(mats.emissive);
        let lit = shade_flat(ACCENT_INPUT, led, 1.0, &Lighting::STUDIO);
        assert!(lit.is_over_white(), "an LED must exceed diffuse white: {lit:?}");

        let panel = shade_flat(BG_PANEL, mats.table.get(mats.plastic), 1.0, &Lighting::STUDIO);
        assert!(!panel.is_over_white());

        // And after tone mapping the indicator is still clearly the brighter.
        let t = OutputTransform::Sdr;
        assert!(t.apply(lit).luminance() > t.apply(panel).luminance() * 4.0);
    }
}
