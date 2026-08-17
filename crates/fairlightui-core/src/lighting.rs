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

/// How much light an emitter's lens returns when it is not driven.
///
/// An indicator is a dark tinted window, not a white one. Without this an
/// emitter would reflect as brightly as it glows, so a barely-driven LED would
/// already be near white and would have nowhere left to go.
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

/// Shade a flat, front-facing surface.
///
/// Bevels, domes and grooves need normals and belong in the deferred pass;
/// this is the case that covers most of a UI and, being on the CPU, makes the
/// whole chain from palette to encoded pixel testable without a GPU.
///
/// `emissive_scale` is the per-node multiplier from
/// [`Surface::emissive`](crate::surface::Surface::emissive); emission is
/// independent of the lighting, which is the entire point of it.
pub fn shade_flat(
    albedo: Color,
    material: &Material,
    emissive_scale: f32,
    light: &Lighting,
) -> Color {
    // An emitter's colour is its emission chromaticity, and its lens is dark
    // when unlit; a reflective surface returns all of what falls on it.
    let reflect = if material.emissive > 0.0 { LENS_REFLECTANCE } else { 1.0 };
    let gain = reflect * light.flat_irradiance() + material.emissive * emissive_scale;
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
        let out = shade_flat(albedo, &Material::default(), 1.0, &Lighting::STUDIO);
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
    fn an_undriven_emitter_is_a_dark_lens() {
        // Not a white one: an indicator that reflects as brightly as it glows
        // has nowhere to go when it lights up.
        let led = Material { emissive: 1.0, ..Default::default() };
        let c = Color::linear(0.1, 0.5, 0.93, 1.0);
        let off = shade_flat(c, &led, 0.0, &Lighting::STUDIO);
        assert!(off.b < c.b * 0.3, "an unlit lens should be dark: {off:?}");
        let on = shade_flat(c, &led, 6.0, &Lighting::STUDIO);
        assert!(on.b > off.b * 10.0, "and lighting it should be a big change");
    }

    #[test]
    fn emission_ignores_the_lighting() {
        // Turning the lights off must not dim an LED.
        let led = Material { emissive: 6.0, ..Default::default() };
        let dark = Lighting { key_intensity: 0.0, ambient: 0.0, ..Lighting::STUDIO };
        let out = shade_flat(Color::linear(0.0, 0.5, 1.0, 1.0), &led, 1.0, &dark);
        assert!(close(out.b, 6.0), "{out:?}");
        assert!(close(out.r, 0.0));
    }

    #[test]
    fn emission_preserves_hue() {
        let led = Material { emissive: 6.0, ..Default::default() };
        let c = Color::linear(0.08, 0.55, 0.93, 1.0);
        let out = shade_flat(c, &led, 1.0, &Lighting::STUDIO);
        // Ratios survive, so a blue LED driven hard is still blue.
        assert!(close(out.g / out.b, c.g / c.b), "{out:?}");
        assert!(out.b > 1.0, "a driven LED must exceed diffuse white: {out:?}");
    }

    #[test]
    fn a_dimmed_led_scales_smoothly() {
        let led = Material { emissive: 6.0, ..Default::default() };
        let c = Color::linear(0.1, 0.5, 1.0, 1.0);
        let hot = shade_flat(c, &led, 1.0, &Lighting::STUDIO);
        let cold = shade_flat(c, &led, 0.25, &Lighting::STUDIO);
        assert!(cold.b < hot.b);
        assert!(cold.b > 1.0, "even a quarter-driven LED clears white: {cold:?}");
    }

    #[test]
    fn exposure_is_a_global_stop() {
        let c = Color::linear(0.3, 0.3, 0.3, 1.0);
        let l = Lighting { exposure: 2.0, ..Lighting::STUDIO };
        assert!(close(shade_flat(c, &Material::default(), 1.0, &l).r, 0.6));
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
