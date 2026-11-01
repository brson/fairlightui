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
use fairlightui_core::material::{Grain, Material, MaterialTable};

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
/// Gold, copper and chromium, on the same footing as [`BARE_METAL`].
///
/// A metal's colour *is* its specular reflectance, so these are what make one
/// metal look unlike another — the material only says how polished it is.
/// Measured values, from `lighting::metal_f0`.
pub const GOLD_METAL: Color = metal(fairlightui_core::lighting::metal_f0::GOLD);
pub const COPPER_METAL: Color = metal(fairlightui_core::lighting::metal_f0::COPPER);
pub const STEEL_METAL: Color = metal(fairlightui_core::lighting::metal_f0::CHROMIUM);

const fn metal(f0: [f32; 3]) -> Color {
    Color::linear(f0[0], f0[1], f0[2], 1.0)
}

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
    use fairlightui_core::material::MaterialId;

    pub const DEFAULT: MaterialId = MaterialId(0);
    pub const RUBBER: MaterialId = MaterialId(1);
    pub const PLASTIC: MaterialId = MaterialId(2);
    pub const PAINT: MaterialId = MaterialId(3);
    /// Anodised aluminium: a dielectric oxide coating over metal, so it takes
    /// a dark diffuse albedo.
    pub const ANODISED: MaterialId = MaterialId(4);
    /// An indicator's window. Emission is a property of the node, not of this.
    pub const LENS: MaterialId = MaterialId(5);
    pub const GLOSS_LACQUER: MaterialId = MaterialId(6);
    pub const GLASS: MaterialId = MaterialId(7);
    pub const CAST_METAL: MaterialId = MaterialId(8);
    /// Genuine bare metal, which must be paired with a metal base colour.
    pub const BARE_ALUMINIUM: MaterialId = MaterialId(9);
    pub const POLISHED_METAL: MaterialId = MaterialId(10);
    /// Brushed along the x axis: a faceplate, a fader cap, a rack ear.
    pub const BRUSHED_METAL: MaterialId = MaterialId(11);
    /// Turned about the centre, which is what a lathe leaves on a knob cap.
    pub const TURNED_METAL: MaterialId = MaterialId(12);
}

/// The material table the renderer uploads once per frame.
pub fn standard_materials() -> MaterialTable {
    // Grouped by kind, roughest to smoothest within each group, which is now a
    // convenience for reading the table rather than a requirement.
    //
    // It used to be load-bearing. The G-buffer carried the id in a channel
    // alpha-blended like every other, so a partly covered pixel at the edge of
    // one material over another got an id *between* them -- meaningless in
    // general, and visibly wrong: a rubber dome on a plastic panel had its
    // antialiased rim shaded as the bare aluminium that happened to sit between
    // them, and a metal has no diffuse term, so a dark colour read as specular
    // reflectance came out near black. Ordering the table so an in-between id
    // was a material genuinely in between was the best an index could do.
    //
    // The buffer carries roughness, metallic and specular themselves now, so
    // nothing depends on where a material sits. New entries can go wherever
    // they read best; `dielectrics_come_before_metals` keeps that tidy.
    let mut t = MaterialTable::new();

    // Dielectrics, roughest first. `default` is pinned at id 0 by the table.
    t.push(Material { name: Str::Static("rubber"), roughness: 0.92, metallic: 0.0, specular: 0.35, ..Default::default() });
    t.push(Material { name: Str::Static("matte_plastic"), roughness: 0.75, metallic: 0.0, specular: 0.5, ..Default::default() });
    t.push(Material { name: Str::Static("satin_paint"), roughness: 0.55, metallic: 0.0, specular: 0.5, ..Default::default() });
    // Anodising grows an oxide layer, and the oxide is what you see, not the
    // metal under it. Flagging this metallic with a dark base colour described
    // a metal seventeen times too dark to exist.
    t.push(Material { name: Str::Static("anodised_aluminium"), roughness: 0.4, metallic: 0.0, specular: 0.5, ..Default::default() });
    // An indicator's window. Glossy, because a lens is, and emission is a
    // property of the node rather than of this.
    t.push(Material { name: Str::Static("lens"), roughness: 0.15, metallic: 0.0, specular: 0.6, ..Default::default() });
    // Coatings: `specular`'s own doc allows these to sit higher than the
    // ordinary 4%, and low roughness with high reflectance is what a lacquered
    // panel looks like.
    t.push(Material { name: Str::Static("gloss_lacquer"), roughness: 0.08, metallic: 0.0, specular: 0.85, ..Default::default() });
    t.push(Material { name: Str::Static("glass"), roughness: 0.04, metallic: 0.0, specular: 1.0, ..Default::default() });

    // Metals, roughest first. What colour a metal is belongs to the node -- its
    // base colour *is* its specular reflectance -- so these say only how
    // polished it is. See `BARE_METAL`, `GOLD_METAL` and friends.
    t.push(Material { name: Str::Static("cast_metal"), roughness: 0.62, metallic: 1.0, specular: 0.5, ..Default::default() });
    t.push(Material { name: Str::Static("bare_aluminium"), roughness: 0.25, metallic: 1.0, specular: 0.5, ..Default::default() });
    t.push(Material { name: Str::Static("polished_metal"), roughness: 0.06, metallic: 1.0, specular: 0.5, ..Default::default() });

    // Brushed and turned. `anisotropy` spends the highlight's width along the
    // grain rather than adding to it, so these are the same metal as
    // `bare_aluminium` with the lobe stretched -- which is what the difference
    // between a bead-blasted panel and a brushed one actually is.
    //
    // 0.85 rather than 1.0: the last of the range compresses the lobe hard
    // enough that the streak thins to a line and the surface stops reading as
    // metal at all.
    t.push(Material {
        name: Str::Static("brushed_metal"),
        roughness: 0.3,
        metallic: 1.0,
        specular: 0.5,
        anisotropy: 0.85,
        grain: Grain::Linear(0.0),
    });
    t.push(Material {
        name: Str::Static("turned_metal"),
        roughness: 0.3,
        metallic: 1.0,
        specular: 0.5,
        anisotropy: 0.85,
        grain: Grain::Radial,
    });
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
    pub const BUTTON_HELD: f32 = -0.5;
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

/// Paint of a given material, making no light: an ordinary surface.
///
/// It took an elevation and a profile while material lived on the node. Those
/// belong to the box rather than to any one surface of it, so they go on
/// [`Node::surface`](fairlightui_core::node::Node::surface) now and this
/// answers the question it is actually named for.
pub fn reflective(albedo: impl Into<Brush>, mat: MaterialId) -> Finish {
    Finish::new(albedo).with_material(mat)
}

/// How much of its own hue an indicator's window returns when no light is
/// behind it.
///
/// This was `LENS_REFLECTANCE` in the renderer, applied to every emitter
/// automatically, and it had to be: emission was a scalar on the node's one
/// colour, so an emitter had no albedo of its own and the shading had to
/// invent a plausible one. Emission is a colour now and the albedo is real, so
/// the renderer knows nothing about lenses. What is left is an authoring
/// choice about how dark an idle indicator looks, which is a theme's business.
pub const LENS_ALBEDO: f32 = 0.15;

/// The dark tinted window an indicator sits behind, unlit.
///
/// A primitive of [`indicator`]. Reach for that unless you are computing a
/// colour rather than building a node.
pub fn lens(e: Emission) -> Color {
    e.chroma.scale(LENS_ALBEDO)
}

/// An indicator: the window and the light behind it, which are one decision
/// and are now one value.
///
/// This used to be a `struct Indicator` holding a colour and a surface,
/// because the window was the node's albedo and the light was on the node's
/// surface and nothing carried both. Both halves are terms of a [`Finish`],
/// so the pair that had to be returned together *is* the return value, and
/// forgetting the window is no longer a thing that can be done: an `Emission`
/// has no conversion to a finish precisely so that this call is the way.
///
/// The strength of `e` reaches the light and not the window, since a lens is
/// as dark as it is whatever is behind it, so a driven indicator and an idle
/// one differ in exactly one place.
pub fn indicator(e: Emission) -> Finish {
    emissive(lens(e), e)
}

/// A lit surface with an albedo that is not a tint of its light.
///
/// [`indicator`] is this with the window it almost always wants. Reach here
/// when the face is genuinely its own colour -- a legend over a coloured
/// panel, a meter bar over its track.
pub fn emissive(albedo: impl Into<Brush>, e: Emission) -> Finish {
    Finish::new(albedo).with_material(material::LENS).with_emission(e.radiance())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn material_ids_match_the_table() {
        // The consts exist so widgets need no `&Materials` parameter; this is
        // what keeps them honest.
        let t = standard_materials();
        assert_eq!(t.find("anodised_aluminium"), Some(material::ANODISED));
        assert_eq!(t.find("matte_plastic"), Some(material::PLASTIC));
        assert_eq!(t.find("satin_paint"), Some(material::PAINT));
        assert_eq!(t.find("lens"), Some(material::LENS));
        assert_eq!(t.find("bare_aluminium"), Some(material::BARE_ALUMINIUM));
        assert_eq!(t.find("rubber"), Some(material::RUBBER));
        assert_eq!(t.find("gloss_lacquer"), Some(material::GLOSS_LACQUER));
        assert_eq!(t.find("glass"), Some(material::GLASS));
        assert_eq!(t.find("polished_metal"), Some(material::POLISHED_METAL));
        assert_eq!(t.find("cast_metal"), Some(material::CAST_METAL));
        assert_eq!(t.find("brushed_metal"), Some(material::BRUSHED_METAL));
        assert_eq!(t.find("turned_metal"), Some(material::TURNED_METAL));
        assert_eq!(t.get(material::DEFAULT).name.as_str(), "default");
        assert_eq!(t.len(), 13);
    }

    #[test]
    fn no_material_carries_emission() {
        // The two sit side by side on a finish rather than one inside the
        // other: the same lens serves an idle indicator and a clipping alarm,
        // and a plastic panel makes no light whatever it is painted.
        assert_eq!(emissive(BG_PANEL, ACCENT_INPUT).material, material::LENS);
        assert_eq!(reflective(BG_PANEL, material::PLASTIC).emission, Color::BLACK);
    }

    #[test]
    fn an_indicator_is_a_dark_window_and_a_light_in_one_value() {
        // The pair that used to be a struct because nothing could hold both.
        // Forgetting the window is what made an indicator read as a sticker,
        // and it cannot be forgotten from here.
        let lit = indicator(ACCENT_INPUT);
        let window = lit.solid();
        assert!(window.b < ACCENT_INPUT.chroma.b, "the window is not a tint of the lamp");
        assert!(lit.emission.b > 1.0, "the lamp is not lit: {:?}", lit.emission);
        assert_eq!(lit.material, material::LENS);
        // And the drive reaches the light alone, so an idle indicator and a
        // driven one differ in exactly one place.
        assert_eq!(indicator(ACCENT_INPUT.scaled(0.1)).solid(), window);
    }

    #[test]
    fn every_dielectric_uses_the_ordinary_four_percent() {
        // Except the ones that have a reason to. `specular`'s own doc names
        // them -- "water, gems and coatings sit a little higher" -- and rubber
        // sits lower, which is what makes it read as dead rather than merely
        // rough. Naming the exceptions keeps the rule: anything else drifting
        // off 4% is a mistake rather than a decision.
        const COATINGS: [&str; 3] = ["rubber", "gloss_lacquer", "glass"];
        let t = standard_materials();
        for m in t.iter().filter(|m| m.metallic < 0.5) {
            if COATINGS.contains(&m.name.as_str()) {
                continue;
            }
            assert!((m.f0() - 0.04).abs() < 0.02, "{} has an odd reflectance: {}", m.name, m.f0());
        }
        // And the exceptions are still physical: nothing reflects more than a
        // gem, and nothing less than a very dull polymer.
        for name in COATINGS {
            let f0 = t.get(t.find(name).unwrap()).f0();
            assert!((0.02..=0.09).contains(&f0), "{name} is not a real coating: {f0}");
        }
    }

    #[test]
    fn dielectrics_come_before_metals() {
        // The id is alpha-blended in the G-buffer, so an antialiased edge
        // between two materials is shaded with an id *between* them. Ordering
        // the table by appearance is what keeps that harmless; the boundary
        // that cannot be crossed harmlessly is dielectric to metal, because a
        // metal has no diffuse term and reads a dark colour as near black.
        //
        // Reordering the table put an end to a dashed dark ring around every
        // rubber dome on a plastic panel.
        let t = standard_materials();
        let first_metal = t.iter().position(|m| m.metallic > 0.5).unwrap();
        assert!(
            t.iter().skip(first_metal).all(|m| m.metallic > 0.5),
            "a dielectric sits after a metal, so an edge between two dielectrics \
             can be shaded as one"
        );
    }

    #[test]
    fn metallic_is_never_partial() {
        // 0 or 1 and nothing between: it decides what the base colour *means*,
        // and half of a meaning is not one. This used to ride along inside the
        // emission test, where it had nothing to do with emission and where
        // adding a second metal broke it.
        for m in standard_materials().iter() {
            assert!(m.metallic == 0.0 || m.metallic == 1.0, "{} is {} metallic", m.name, m.metallic);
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
        let lens_mat = t.get(material::LENS);
        let lit = shade_flat(lens(ACCENT_INPUT), lens_mat, ACCENT_INPUT.radiance(), &Lighting::STUDIO);
        assert!(lit.is_over_white(), "{lit:?}");

        let panel = shade_flat(BG_PANEL.color(), t.get(material::PLASTIC), Color::BLACK, &Lighting::STUDIO);
        assert!(!panel.is_over_white());

        let out = OutputTransform::Sdr;
        assert!(out.apply(lit).luminance() > out.apply(panel).luminance() * 4.0);
    }
}
