//! The palette, as materials rather than pixels.
//!
//! # How to read this file
//!
//! Every reflective colour is an [`Albedo`] -- the fraction of light a surface
//! returns -- and every luminous one is an [`Emission`]. The compiler enforces
//! the difference: `Albedo::hex` of an impossible value is a build error, not
//! a runtime surprise.
//!
//! Authoring is otherwise ordinary. The rig is normalized so a flat,
//! front-facing, non-emissive surface returns its albedo unchanged, and the
//! SDR tone curve is the identity below its knee, so an authored `#3f3f3f`
//! reaches the display as `#3f3f3f`. Pick colours by eye as usual; run
//! `cargo test -p fairlightui-widgets --test swatches` to see the whole
//! palette resolved through the pipeline.
//!
//! What departs from the authored value is what should: relief catching the
//! key light, occlusion in a crease, specular on the metal, and emission.

use fairlightui_core::prelude::*;
use fairlightui_core::surface::{Material, MaterialTable};

// ---------------------------------------------------------------------------
// Reflective surfaces
// ---------------------------------------------------------------------------

/// The void behind the device, at the physical floor for a surface.
pub const BG_BACKDROP: Albedo = Albedo::hex(0x27272d);
/// A recess in the chassis.
pub const BG_INSET: Albedo = Albedo::hex(0x2b2b31);
/// Chassis, about the albedo of black anodised aluminium.
pub const BG: Albedo = Albedo::hex(0x343434);
/// Panel face, about fresh asphalt.
pub const BG_PANEL: Albedo = Albedo::hex(0x3f3f3f);
/// Machined aluminium, faintly cool. The rings that used to fake its shading
/// are gone; the material and the dome profile do that now.
pub const KNOB_SURFACE: Albedo = Albedo::hex(0x424648);
/// Printed legend.
pub const TEXT_LABEL: Albedo = Albedo::hex(0x9898a8);
/// A legend printed on a lit button, dark against the light.
pub const TEXT_ON_LIT: Albedo = Albedo::hex(0x343434);

// ---------------------------------------------------------------------------
// Emissive surfaces
//
// These were never paint. `#ff8a65` has a red channel of exactly 1.0, a
// surface returning every red photon that lands on it; `Albedo::hex` of it
// does not compile. They are indicators, and being emissive is what lets them
// exceed diffuse white on a display with headroom.
// ---------------------------------------------------------------------------

pub const ACCENT_INPUT: Emission = Emission::hex(0x4fc3f7);
pub const ACCENT_GR: Emission = Emission::hex(0xff8a65);
pub const ACCENT_OUTPUT: Emission = Emission::hex(0xaed581);

/// Fixed material identities, so widgets do not have to carry a table around.
///
/// The indices must match the order [`standard_materials`] builds them in,
/// which `material_ids_match_the_table` asserts.
pub mod material {
    use fairlightui_core::surface::MaterialId;

    pub const DEFAULT: MaterialId = MaterialId(0);
    pub const ALUMINIUM: MaterialId = MaterialId(1);
    pub const PLASTIC: MaterialId = MaterialId(2);
    pub const PAINT: MaterialId = MaterialId(3);
    pub const BACKLIT: MaterialId = MaterialId(4);
}

/// The material table the renderer uploads once per frame.
pub fn standard_materials() -> MaterialTable {
    let mut t = MaterialTable::new();
    t.push(Material { name: "brushed-aluminium", roughness: 0.35, metallic: 1.0, specular: 0.9, emissive: 0.0 });
    t.push(Material { name: "matte-plastic", roughness: 0.75, metallic: 0.0, specular: 0.35, emissive: 0.0 });
    t.push(Material { name: "satin-paint", roughness: 0.55, metallic: 0.0, specular: 0.5, emissive: 0.0 });
    t.push(Material { name: "backlit", roughness: 0.9, metallic: 0.0, specular: 0.2, emissive: 1.0 });
    t
}

/// Elevation deltas in logical pixels.
///
/// Displacements, so they compose down the tree and mean the same thing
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

/// The font every label in the compressor UI uses.
pub fn label_font(size: f32) -> Font {
    Font { family: Str::Static("Inter"), size, weight: 400, letter_spacing: 0.0 }
}

/// A reflective surface: what it is made of and how it is shaped.
pub fn reflective(mat: MaterialId, elevation: f32, profile: Profile) -> Surface {
    Surface { elevation, profile, material: mat, emissive: 0.0 }
}

/// An emissive surface driven at `strength` multiples of diffuse white.
pub fn emissive(strength: f32, elevation: f32, profile: Profile) -> Surface {
    Surface { elevation, profile, material: material::BACKLIT, emissive: strength }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn material_ids_match_the_table() {
        // The consts exist so widgets need no `&Materials` parameter; this is
        // what keeps them honest.
        let t = standard_materials();
        assert_eq!(t.find("brushed-aluminium"), Some(material::ALUMINIUM));
        assert_eq!(t.find("matte-plastic"), Some(material::PLASTIC));
        assert_eq!(t.find("satin-paint"), Some(material::PAINT));
        assert_eq!(t.find("backlit"), Some(material::BACKLIT));
        assert_eq!(t.get(material::DEFAULT).name, "default");
        assert_eq!(t.len(), 5);
    }

    #[test]
    fn the_backlit_material_carries_unit_emission() {
        // Strength lives on the surface, so one material serves every
        // brightness rather than needing a material per level.
        let t = standard_materials();
        assert_eq!(t.get(material::BACKLIT).emissive, 1.0);
        assert_eq!(t.get(material::PLASTIC).emissive, 0.0);
    }

    #[test]
    fn the_palette_keeps_its_ordering() {
        let lum = |a: Albedo| a.color().luminance();
        assert!(lum(BG_BACKDROP) < lum(BG_INSET));
        assert!(lum(BG_INSET) < lum(BG));
        assert!(lum(BG) < lum(BG_PANEL));
        assert!(lum(BG_PANEL) < lum(KNOB_SURFACE));
        assert!(lum(KNOB_SURFACE) < lum(TEXT_LABEL));
    }

    #[test]
    fn a_driven_indicator_clears_white_and_stays_ahead_after_tone_mapping() {
        let t = standard_materials();
        let led = t.get(material::BACKLIT);
        let lit = shade_flat(ACCENT_INPUT.chroma, led, ACCENT_INPUT.strength, &Lighting::STUDIO);
        assert!(lit.is_over_white(), "{lit:?}");

        let panel = shade_flat(BG_PANEL.color(), t.get(material::PLASTIC), 0.0, &Lighting::STUDIO);
        assert!(!panel.is_over_white());

        let out = OutputTransform::Sdr;
        assert!(out.apply(lit).luminance() > out.apply(panel).luminance() * 4.0);
    }
}
