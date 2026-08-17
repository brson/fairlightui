//! The lighting rig, and what a node's color actually means.
//!
//! # Reflectance, not pixels
//!
//! A node's [`Brush`](crate::color::Brush) color is **albedo**: the fraction
//! of incident light the surface returns. It is not the pixel that ends up on
//! screen. What ends up on screen is
//!
//! ```text
//! radiance = albedo * irradiance + albedo * emission
//! ```
//!
//! and only then does the output transform encode it for the display.
//!
//! This distinction is the one that makes the rest of the toolkit coherent. If
//! a color is already the finished pixel, then the deferred pass's ambient
//! occlusion and specular are being added on top of something that was drawn
//! as though it were already lit, the light-angle control cannot move a
//! highlight that was painted in, and there is no principled difference
//! between a surface that is pale and a surface that is glowing. Authoring
//! albedo fixes all three at once.
//!
//! # Consequences for a palette
//!
//! Albedo is a physical quantity and has a range. Nothing absorbs all light
//! and nothing returns all of it: real materials run from about 0.02 for coal
//! to about 0.9 for fresh snow. A theme value outside that range is asking for
//! a surface that cannot exist, and is a sign that the element wants to be
//! emissive instead — which is usually true, because the bright saturated
//! colors in an audio UI are indicator LEDs and backlights, not paint.

use crate::color::Color;
use crate::surface::Material;

/// The darkest real material, roughly coal or fresh asphalt.
///
/// Values below this are not surfaces. A UI element that wants to be darker is
/// either in shadow, which is a lighting question, or is a void rather than a
/// thing.
pub const ALBEDO_FLOOR: f32 = 0.02;

/// The brightest real material, roughly fresh snow.
///
/// Values above this want to be emissive.
pub const ALBEDO_CEILING: f32 = 0.9;

/// The dimmest a bare metal's base colour can plausibly be.
///
/// Metals are a separate case, and the reason is physical rather than
/// conventional. A dielectric returns light in two ways: a few percent bounces
/// straight off the surface as a colourless specular highlight, and the rest
/// enters the material, scatters, and comes back out coloured. That second
/// path is diffuse albedo. A metal has free electrons that absorb transmitted
/// light within a fraction of a wavelength, so **there is no second path**:
/// metals have no diffuse reflection at all, and their base colour is the
/// colour of the specular reflection instead.
///
/// Specular reflectance for real metals is high. Aluminium is about 0.92,
/// silver 0.97, gold 1.0 in red falling to 0.34 in blue. Nothing metallic sits
/// down where a dark paint does, so a base colour below this paired with
/// `metallic` near 1 describes a material that does not exist.
pub const METAL_BASE_FLOOR: f32 = 0.5;

/// Specular reflectance at normal incidence for common metals, linear.
///
/// From Lagarde's tables. These are laboratory-pure values and are references
/// rather than targets; real surfaces are oxidised and dirty, which is
/// modelled with roughness and a dielectric layer rather than by darkening the
/// metal.
pub mod metal_f0 {
    pub const ALUMINIUM: [f32; 3] = [0.9132, 0.9215, 0.9245];
    pub const SILVER: [f32; 3] = [0.9715, 0.9599, 0.9153];
    pub const GOLD: [f32; 3] = [1.0000, 0.7656, 0.3361];
    pub const COPPER: [f32; 3] = [0.9550, 0.6374, 0.5382];
    pub const CHROMIUM: [f32; 3] = [0.5496, 0.5561, 0.5543];
    pub const TITANIUM: [f32; 3] = [0.5419, 0.4968, 0.4494];
}

#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
/// A single key light plus uniform ambient.
///
/// Deliberately minimal. The UI is a flat plane seen head-on, so a full
/// environment probe would buy nothing that a key and a fill do not, and the
/// controls a designer actually reaches for are "where is the light" and "how
/// contrasty is it".
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Lighting {
    /// Direction the key light comes from, in degrees clockwise from the top
    /// of the screen. 0 lights from above, 90 from the right.
    pub key_azimuth_deg: f32,
    /// How high the key sits above the UI plane, in degrees. 90 is head-on and
    /// flattens every bevel; low angles rake across them and are what makes
    /// relief read.
    pub key_elevation_deg: f32,
    /// Irradiance from the key at a surface facing it squarely.
    pub key_intensity: f32,
    /// Uniform irradiance from every direction, which is what keeps a surface
    /// facing away from the key from going black.
    pub ambient: f32,
    /// Overall gain applied after shading, the equivalent of a camera stop.
    pub exposure: f32,
}

impl Default for Lighting {
    fn default() -> Self {
        Lighting::STUDIO
    }
}

impl Lighting {
    /// The default rig, normalized so a flat front-facing surface returns its
    /// albedo unchanged.
    ///
    /// That normalization is what makes a palette readable: a swatch of 0.35
    /// renders at 0.35, so albedo can be picked by eye in the usual way, and
    /// relief and material response are then departures from it rather than
    /// the whole story.
    pub const STUDIO: Lighting = Lighting {
        key_azimuth_deg: 7.0,
        key_elevation_deg: 55.0,
        key_intensity: 1.0509038,
        ambient: 0.14,
        exposure: 1.0,
    };

    /// Irradiance reaching a flat surface in the UI plane.
    ///
    /// The key contributes by the sine of its elevation, since a surface in
    /// the plane faces the viewer and the key is tilted away from that.
    pub fn flat_irradiance(&self) -> f32 {
        self.key_intensity * self.key_elevation_deg.to_radians().sin() + self.ambient
    }

    /// Unit vector toward the key, in UI coordinates where x is right, y is
    /// down and z is out of the screen.
    pub fn key_direction(&self) -> [f32; 3] {
        let az = self.key_azimuth_deg.to_radians();
        let el = self.key_elevation_deg.to_radians();
        [az.sin() * el.cos(), -az.cos() * el.cos(), el.sin()]
    }

    /// Rebalance so [`Lighting::flat_irradiance`] is exactly 1.0, keeping the
    /// key-to-ambient ratio.
    pub fn normalized(self) -> Lighting {
        let i = self.flat_irradiance();
        if i <= 0.0 {
            return self;
        }
        Lighting { key_intensity: self.key_intensity / i, ambient: self.ambient / i, ..self }
    }
}

/// How much light an emitter's lens returns, as a fraction of its colour.
///
/// An indicator is a dark tinted window, not a white one. The colour authored
/// for it is the light it *emits*; the lens reflects only a fraction of that
/// hue, which is why a cyan LED reads as near-black when idle and why a
/// barely-driven one still has somewhere to go.
///
/// This applies whenever a surface emits at all. An indicator's "off" state is
/// therefore [`Emission::DIM`](crate::paint_kind::Emission::DIM) rather than
/// zero: a lens is still a lens when it is not lit, and a surface with exactly
/// zero emission is an ordinary one.
pub const LENS_REFLECTANCE: f32 = 0.15;

/// Whether a color could be the albedo of a real surface.
///
/// Used by theme tests. A failure is not a bug in the renderer; it means the
/// element wants to be emissive.
pub fn is_plausible_albedo(c: Color) -> bool {
    let max = c.r.max(c.g).max(c.b);
    let min = c.r.min(c.g).min(c.b);
    min >= 0.0 && (ALBEDO_FLOOR..=ALBEDO_CEILING).contains(&max)
}

/// Whether a base colour and a material describe a surface that could exist.
///
/// The pairing matters because [`Material::metallic`] changes what the base
/// colour *means*: for a dielectric it is diffuse albedo, for a metal it is
/// specular reflectance. A dark base colour is perfectly ordinary paint and
/// physically impossible metal, and nothing catches that except checking the
/// two together.
///
/// A dark surface that should look metallic is almost always anodised,
/// painted or powder-coated, all of which are dielectric coatings over the
/// metal. Model those as dielectrics.
pub fn is_plausible_pairing(base: Color, material: &Material) -> bool {
    if material.metallic > 0.5 {
        let max = base.r.max(base.g).max(base.b);
        (METAL_BASE_FLOOR..=1.0).contains(&max)
    } else {
        is_plausible_albedo(base)
    }
}

/// Shade a flat, front-facing surface.
///
/// Bevels, domes and grooves need normals and belong in the deferred pass;
/// this is the case that covers most of a UI and, being on the CPU, makes the
/// whole chain from palette to encoded pixel testable without a GPU.
///
/// A Lambertian surface returns `albedo * irradiance / pi`, and there is no
/// pi here on purpose: it is folded into the rig, which is normalized so a
/// flat surface returns its albedo. Adding one back would be arithmetically
/// tidier and would silently darken every palette in the tree by 3.14.
///
/// `emissive_scale` is the per-node multiplier from
/// [`Surface::emissive`](crate::surface::Surface::emissive); emission is
/// independent of the lighting, which is the entire point of it.
pub fn shade_flat(
    albedo: Color,
    _material: &Material,
    emission: f32,
    light: &Lighting,
) -> Color {
    // An emitter's lens is dark when unlit; an ordinary surface returns all of
    // what falls on it.
    let reflect = if emission > 0.0 { LENS_REFLECTANCE } else { 1.0 };
    let gain = reflect * light.flat_irradiance() + emission;
    let e = light.exposure;
    Color { r: albedo.r * gain * e, g: albedo.g * gain * e, b: albedo.b * gain * e, a: albedo.a }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn the_default_rig_returns_albedo_unchanged() {
        // The property a palette is picked against.
        assert!(close(Lighting::STUDIO.flat_irradiance(), 1.0), "{}", Lighting::STUDIO.flat_irradiance());
        let albedo = Color::linear(0.35, 0.2, 0.1, 1.0);
        let out = shade_flat(albedo, &Material::default(), 0.0, &Lighting::STUDIO);
        assert!(close(out.r, 0.35) && close(out.g, 0.2) && close(out.b, 0.1), "{out:?}");
    }

    #[test]
    fn normalizing_preserves_the_key_to_ambient_ratio() {
        let l = Lighting { key_intensity: 4.0, ambient: 1.0, ..Lighting::STUDIO };
        let n = l.normalized();
        assert!(close(n.flat_irradiance(), 1.0));
        assert!(close(l.key_intensity / l.ambient, n.key_intensity / n.ambient));
    }

    #[test]
    fn the_key_points_up_and_out_of_the_screen_by_default() {
        let d = Lighting::STUDIO.key_direction();
        // Screen y grows downward, so a light from above has negative y.
        assert!(d[1] < 0.0, "{d:?}");
        assert!(d[2] > 0.0, "the key must be in front of the plane: {d:?}");
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        assert!(close(len, 1.0), "not a unit vector: {len}");
    }

    #[test]
    fn ambient_alone_still_lights_the_scene() {
        let l = Lighting { key_intensity: 0.0, ambient: 0.5, ..Lighting::STUDIO };
        assert!(close(l.flat_irradiance(), 0.5));
    }

    #[test]
    fn an_idle_indicator_is_a_dark_lens() {
        // Not a white one: an indicator that reflects as brightly as it glows
        // has nowhere to go when it lights up. "Idle" is a low drive rather
        // than zero, because a lens is still a lens when it is not lit.
        let m = Material::default();
        let c = Color::linear(0.1, 0.5, 0.93, 1.0);
        let idle = shade_flat(c, &m, 0.5, &Lighting::STUDIO);
        let on = shade_flat(c, &m, 6.0, &Lighting::STUDIO);
        assert!(idle.b < c.b, "an idle lens should be darker than its own colour: {idle:?}");
        assert!(on.b > idle.b * 5.0, "and lighting it should be a big change");
    }

    #[test]
    fn zero_emission_is_an_ordinary_surface() {
        // The boundary is worth stating: a surface that emits nothing is not a
        // dark lens, it is paint, and returns everything that falls on it.
        let c = Color::linear(0.3, 0.3, 0.3, 1.0);
        let out = shade_flat(c, &Material::default(), 0.0, &Lighting::STUDIO);
        assert!((out.r - 0.3).abs() < 1e-3, "{out:?}");
    }

    #[test]
    fn emission_ignores_the_lighting() {
        // Turning the lights off must not dim an LED.
        let dark = Lighting { key_intensity: 0.0, ambient: 0.0, ..Lighting::STUDIO };
        let out = shade_flat(Color::linear(0.0, 0.5, 1.0, 1.0), &Material::default(), 6.0, &dark);
        assert!(close(out.b, 6.0), "{out:?}");
        assert!(close(out.r, 0.0));
    }

    #[test]
    fn emission_preserves_hue() {
        let c = Color::linear(0.08, 0.55, 0.93, 1.0);
        let out = shade_flat(c, &Material::default(), 6.0, &Lighting::STUDIO);
        // Ratios survive, so a blue LED driven hard is still blue.
        assert!(close(out.g / out.b, c.g / c.b), "{out:?}");
        assert!(out.b > 1.0, "a driven LED must exceed diffuse white: {out:?}");
    }

    #[test]
    fn a_dimmed_led_scales_smoothly() {
        let c = Color::linear(0.1, 0.5, 1.0, 1.0);
        let hot = shade_flat(c, &Material::default(), 6.0, &Lighting::STUDIO);
        let cold = shade_flat(c, &Material::default(), 1.5, &Lighting::STUDIO);
        assert!(cold.b < hot.b);
        assert!(cold.b > 1.0, "even a quarter-driven LED clears white: {cold:?}");
    }

    #[test]
    fn exposure_is_a_global_stop() {
        let c = Color::linear(0.3, 0.3, 0.3, 1.0);
        let l = Lighting { exposure: 2.0, ..Lighting::STUDIO };
        assert!(close(shade_flat(c, &Material::default(), 0.0, &l).r, 0.6));
    }

    #[test]
    fn a_dark_metal_is_not_a_material() {
        // The check that caught our own knob. A base colour fine for paint
        // describes a metal that does not exist.
        let metal = Material { metallic: 1.0, ..Default::default() };
        let dielectric = Material { metallic: 0.0, ..Default::default() };
        let dark = Color::linear(0.055, 0.06, 0.065, 1.0);
        assert!(is_plausible_pairing(dark, &dielectric), "dark paint is ordinary");
        assert!(!is_plausible_pairing(dark, &metal), "dark metal is not");

        let al = metal_f0::ALUMINIUM;
        let bare = Color::linear(al[0], al[1], al[2], 1.0);
        assert!(is_plausible_pairing(bare, &metal));
        // And bare metal is far too bright to be paint.
        assert!(!is_plausible_pairing(bare, &dielectric));
    }

    #[test]
    fn the_metal_references_are_all_bright() {
        for (name, f0) in [
            ("aluminium", metal_f0::ALUMINIUM),
            ("silver", metal_f0::SILVER),
            ("gold", metal_f0::GOLD),
            ("copper", metal_f0::COPPER),
            ("chromium", metal_f0::CHROMIUM),
            ("titanium", metal_f0::TITANIUM),
        ] {
            let max = f0[0].max(f0[1]).max(f0[2]);
            assert!(max >= METAL_BASE_FLOOR, "{name} is below the metal floor: {max}");
            assert!(max <= 1.0, "{name} exceeds unity: {max}");
        }
    }

    #[test]
    fn albedo_bounds_match_real_materials() {
        // Coal and snow, the usual endpoints.
        assert!(is_plausible_albedo(Color::linear(0.04, 0.04, 0.04, 1.0)));
        assert!(is_plausible_albedo(Color::linear(0.81, 0.81, 0.81, 1.0)));
        // Below coal is not a surface.
        assert!(!is_plausible_albedo(Color::linear(0.005, 0.005, 0.005, 1.0)));
        // A saturated indicator colour is not paint.
        assert!(!is_plausible_albedo(Color::linear(0.08, 0.55, 0.93, 1.0)));
    }
}
