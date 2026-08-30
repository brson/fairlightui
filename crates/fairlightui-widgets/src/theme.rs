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
/// The knob cap: black anodised aluminium, faintly cool.
///
/// Anodising grows an aluminium-oxide layer, which is a *dielectric*, so this
/// is a dark diffuse albedo and not a metal base colour. Bare aluminium
/// reflects about 0.92 and would look like a mirror; the material was
/// originally flagged metallic with this albedo, which described a metal
/// seventeen times too dark to exist.
pub const KNOB_SURFACE: Albedo = Albedo::hex(0x424648);

/// Bare aluminium, for anything that should read as raw metal.
///
/// This is a specular reflectance, not a diffuse albedo, and is far too
/// bright to be paint — pair it only with `material::BARE_ALUMINIUM`.
pub const BARE_METAL: Color = Color::linear(
    fairlightui_core::lighting::metal_f0::ALUMINIUM[0],
    fairlightui_core::lighting::metal_f0::ALUMINIUM[1],
    fairlightui_core::lighting::metal_f0::ALUMINIUM[2],
    1.0,
);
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
    /// Anodised aluminium: a dielectric oxide coating over metal, so it takes
    /// a dark diffuse albedo.
    pub const ANODISED: MaterialId = MaterialId(1);
    pub const PLASTIC: MaterialId = MaterialId(2);
    pub const PAINT: MaterialId = MaterialId(3);
    /// An indicator's window. Emission is a property of the node, not of this.
    pub const LENS: MaterialId = MaterialId(4);
    /// Genuine bare metal, which must be paired with a metal base colour.
    pub const BARE_ALUMINIUM: MaterialId = MaterialId(5);
}

/// The material table the renderer uploads once per frame.
pub fn standard_materials() -> MaterialTable {
    let mut t = MaterialTable::new();
    // Dielectric: anodising grows an oxide layer, and the oxide is what you
    // see, not the metal under it. Flagging this metallic with a dark base
    // colour described a metal seventeen times too dark to exist.
    t.push(Material { name: Str::Static("anodised-aluminium"), roughness: 0.4, metallic: 0.0, specular: 0.5 });
    t.push(Material { name: Str::Static("matte-plastic"), roughness: 0.75, metallic: 0.0, specular: 0.5 });
    t.push(Material { name: Str::Static("satin-paint"), roughness: 0.55, metallic: 0.0, specular: 0.5 });
    // An indicator's window. Glossy, because a lens is, and emission is a
    // property of the node rather than of this.
    t.push(Material { name: Str::Static("lens"), roughness: 0.15, metallic: 0.0, specular: 0.6 });
    t.push(Material { name: Str::Static("bare-aluminium"), roughness: 0.25, metallic: 1.0, specular: 0.5 });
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
    Surface { elevation, profile, material: mat, ..Surface::FLAT }
}

/// An indicator, driven at `strength` multiples of diffuse white.
///
/// The colour emitted is the node's own; a lens reflects only a fraction of
/// its hue when idle, so an indicator reads as a dark window until it lights.
pub fn emissive(strength: f32, elevation: f32, profile: Profile) -> Surface {
    Surface { elevation, profile, material: material::LENS, emissive: strength, ..Surface::FLAT }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn material_ids_match_the_table() {
        // The consts exist so widgets need no `&Materials` parameter; this is
        // what keeps them honest.
        let t = standard_materials();
        assert_eq!(t.find("anodised-aluminium"), Some(material::ANODISED));
        assert_eq!(t.find("matte-plastic"), Some(material::PLASTIC));
        assert_eq!(t.find("satin-paint"), Some(material::PAINT));
        assert_eq!(t.find("lens"), Some(material::LENS));
        assert_eq!(t.find("bare-aluminium"), Some(material::BARE_ALUMINIUM));
        assert_eq!(t.get(material::DEFAULT).name.as_str(), "default");
        assert_eq!(t.len(), 6);
    }

    #[test]
    fn no_material_carries_emission() {
        // Emission is a property of a node, not of a substance: the same lens
        // serves an idle indicator and a clipping alarm.
        let t = standard_materials();
        assert!(t.iter().all(|m| m.metallic == 0.0 || m.name.as_str() == "bare-aluminium"));
        assert_eq!(emissive(6.0, 0.0, Profile::Flat).material, material::LENS);
        assert_eq!(reflective(material::PLASTIC, 0.0, Profile::Flat).emissive, 0.0);
    }

    #[test]
    fn every_dielectric_uses_the_ordinary_four_percent() {
        let t = standard_materials();
        for m in t.iter().filter(|m| m.metallic < 0.5) {
            assert!((m.f0() - 0.04).abs() < 0.02, "{} has an odd reflectance: {}", m.name, m.f0());
        }
    }

    #[test]
    fn every_surface_pairs_a_possible_colour_with_its_material() {
        // Albedo alone is not enough: `metallic` changes what the number
        // means, so the two have to be checked together. This is what caught
        // the knob being flagged as a metal seventeen times too dark to exist.
        let t = standard_materials();
        for (name, base, mat) in [
            ("backdrop", BG_BACKDROP.color(), material::PLASTIC),
            ("inset", BG_INSET.color(), material::PLASTIC),
            ("chassis", BG.color(), material::PLASTIC),
            ("panel", BG_PANEL.color(), material::PLASTIC),
            ("knob", KNOB_SURFACE.color(), material::ANODISED),
            ("legend", TEXT_LABEL.color(), material::PAINT),
            ("bare metal", BARE_METAL, material::BARE_ALUMINIUM),
        ] {
            assert!(
                is_plausible_pairing(base, t.get(mat)),
                "{name} cannot exist as {}",
                t.get(mat).name
            );
        }
    }

    #[test]
    fn the_knob_is_a_dielectric_coating_not_a_metal() {
        let t = standard_materials();
        assert_eq!(t.get(material::ANODISED).metallic, 0.0);
        assert_eq!(t.get(material::BARE_ALUMINIUM).metallic, 1.0);
        // Swapping them would describe an impossible surface, which is the
        // point of the pairing check.
        assert!(!is_plausible_pairing(
            KNOB_SURFACE.color(),
            t.get(material::BARE_ALUMINIUM)
        ));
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
        let lens = t.get(material::LENS);
        let lit = shade_flat(ACCENT_INPUT.chroma, lens, ACCENT_INPUT.strength, &Lighting::STUDIO);
        assert!(lit.is_over_white(), "{lit:?}");

        let panel = shade_flat(BG_PANEL.color(), t.get(material::PLASTIC), 0.0, &Lighting::STUDIO);
        assert!(!panel.is_over_white());

        let out = OutputTransform::Sdr;
        assert!(out.apply(lit).luminance() > out.apply(panel).luminance() * 4.0);
    }
}
