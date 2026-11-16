//! The lighting rig, and what a node's color actually means.
//!
//! # Reflectance, not pixels
//!
//! A node's [`Brush`](crate::color::Brush) color is **albedo**: the fraction
//! of incident light the surface returns. It is not the pixel that ends up on
//! screen. What ends up on screen is
//!
//! ```text
//! radiance = albedo * irradiance + emission
//! ```
//!
//! Two terms, added. That is the rendering equation's own shape, and it is
//! what lets a surface be a dark window with a bright lamp behind it: the
//! albedo says what it returns, the emission says what it makes, and neither
//! has to stand in for the other.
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
//! Albedo is a physical quantity and is bounded above: nothing returns more
//! light than fell on it, and about 0.9 — fresh snow — is as far as a real
//! surface gets. A theme value above that is asking for something that cannot
//! exist, and is a sign that the element wants to be emissive instead — which
//! is usually true, because the bright saturated colors in an audio UI are
//! indicator LEDs and backlights, not paint.
//!
//! It is not bounded below. Real materials do bottom out around 0.02, and
//! there was a floor there for that reason, but see [`ALBEDO_CEILING`] for why
//! a material fact made a poor rule about pixels.

use crate::color::Color;
use crate::material::{Grain, Material};

/// The brightest real material, roughly fresh snow.
///
/// Values above this want to be emissive.
///
/// There is deliberately no matching floor. One did exist, at 0.02 — coal —
/// and it was wrong for a reason worth recording, because the argument for it
/// is a good one that does not survive contact with the output transform.
///
/// The ceiling carries a *distinction*: above it a colour has stopped being
/// paint and become light, and which of the two it is decides how it shades,
/// what material it defaults to and whether bloom sees it. That is the whole
/// two-kind colour model, and the number is where the kinds meet.
///
/// A floor carries nothing of the sort. There is no kind of thing that a
/// too-dark surface is *instead* — the old diagnostic's advice to "use
/// Emission" was incoherent, which is the tell. And because the SDR transform
/// is the identity below its knee (see [`crate::output::pbr_neutral_no_toe`]),
/// authored albedo *is* the displayed pixel; a floor stated as a fact about
/// materials silently became a rule about the darkest pixel a UI may contain,
/// which nobody chose and which put piano black out of reach.
///
/// [`METAL_BASE_FLOOR`] is a different matter and stays: for a metal the base
/// colour is specular reflectance rather than diffuse albedo, and dark metal
/// really does not exist.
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

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// A single key light plus uniform ambient.
///
/// Deliberately minimal. The UI is a flat plane seen head-on, so a full
/// environment probe would buy nothing that a key and a fill do not, and the
/// controls a designer actually reaches for are "where is the light" and "how
/// contrasty is it".
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Lighting {
    /// Direction the key light comes from, in degrees clockwise from the top
    /// of the screen. 0 lights from above, 90 from the right, -90 from the
    /// left.
    pub key_azimuth_deg: f32,
    /// How high the key sits above the UI plane, in degrees. 90 is head-on and
    /// flattens every bevel; low angles rake across them and are what makes
    /// relief read.
    ///
    /// Also sets how far a step throws its shadow: a step `h` high casts one
    /// `h / tan(elevation)` long. See [`Lighting::shadow_strength`].
    pub key_elevation_deg: f32,
    /// Irradiance from the key at a surface facing it squarely.
    pub key_intensity: f32,
    /// How large the key is, as the angle it subtends seen from the scene, in
    /// degrees.
    ///
    /// What makes a shadow soft. A light of any size is partly hidden over a
    /// band whose width grows with the distance to whatever hides it, so a
    /// shadow is crisp where a step meets the floor and blurs as it reaches
    /// away -- and a tall step, whose shadow reaches further, casts a softer
    /// one. 0 is a point light and a hard edge everywhere.
    pub key_softness_deg: f32,
    /// How dark the key's shadows are, 0 to 1. 0 turns them off.
    ///
    /// 1 is physical: a shadowed point gets the ambient and nothing of the
    /// key. The studio rig stays short of it, because its ambient is low
    /// enough that a full shadow is nearly black.
    pub shadow_strength: f32,
    /// Uniform irradiance from every direction, which is what keeps a surface
    /// facing away from the key from going black.
    pub ambient: f32,
    /// Overall gain applied after shading, the equivalent of a camera stop.
    pub exposure: f32,
    /// Multiplier on the specular response, 1.0 for the material's own.
    ///
    /// A rig control rather than a material one: turning it down asks what the
    /// sheen is contributing to a whole scene, which is the question an author
    /// has when a palette looks washed out. 0 leaves only the diffuse term.
    pub specular: f32,
    /// Multiplier on the elevation field when normals are derived from it, 1.0
    /// for the relief as authored.
    ///
    /// 0 makes every normal face front, so the whole frame shades as if it were
    /// flat. That is the toolkit's central claim made switchable: what is left
    /// is what a painted UI would have had.
    ///
    /// Independent of [`Lighting::ao_strength`] and the shadows, which read the
    /// elevation field directly rather than through a normal, so occlusion
    /// survives this.
    pub relief: f32,
    /// How hard the relief darkens the ambient light around it. 0 turns
    /// ambient occlusion off.
    ///
    /// Estimated from the elevation field: a point is darkened by how far it
    /// sits below the average height around it, measured at several radii
    /// from [`Lighting::ao_radius`] up. So the darkening spreads further and
    /// softer around a taller step, and ignores the key entirely, because
    /// ambient light is the sky rather than the sun. It attenuates *light
    /// arriving*, not the surface, and emission is left alone, because a lamp
    /// in a crease is still a lamp.
    ///
    /// The key's own shadows are separate, and are [`Lighting::shadow_strength`].
    pub ao_strength: f32,
    /// How much of the light above [`Lighting::bloom_threshold`] spreads into
    /// its surroundings. 0 turns bloom off.
    ///
    /// Not a stylistic afterthought in this pipeline: emission is unbounded and
    /// an SDR panel flattens everything past diffuse white, so a 6x indicator
    /// and a 12x alarm otherwise arrive as the same pixel. Spreading the excess
    /// over *area* is how a display without the headroom to spend on intensity
    /// still says which one is brighter.
    pub bloom_strength: f32,
    /// Radiance above which a surface starts to glow, in multiples of diffuse
    /// white.
    ///
    /// 1.0 in the studio rig, and that is a consequence of the model rather
    /// than a tuned number: [`Albedo`](crate::paint_kind::Albedo) cannot
    /// exceed 0.9 and a normalized rig returns a flat surface's albedo, so no
    /// ordinary surface reaches it and only emitters and specular glints
    /// bloom. Below 1.0 the palest paint, lit squarely, glows too. The Slint
    /// pipeline this replaces thresholded at 0.45 of a 0-to-1 luminance,
    /// which caught every pale surface.
    pub bloom_threshold: f32,
    /// How far, in logical pixels, a glow spreads from what emits it.
    pub bloom_radius: f32,
    /// The smallest radius, in logical pixels, at which ambient occlusion
    /// compares a point with its surroundings.
    ///
    /// It also measures at four doublings of this, so it reaches sixteen
    /// times as far for a step tall enough to matter there.
    pub ao_radius: f32,
}

impl Default for Lighting {
    fn default() -> Self {
        Lighting::STUDIO
    }
}

impl Lighting {
    /// The studio rig, normalized so a flat front-facing surface returns its
    /// albedo unchanged.
    ///
    /// **Not the default a document gets.** That is the `lighting` block of
    /// `uilib/prelude.fui`, which is where the rig is decided; this is the
    /// same numbers written out for code with no document to read them from --
    /// the renderer's tests, and a host's state before the first frame tells it
    /// otherwise. `fairlightui-lang`'s `tests/prelude.rs` holds the two equal,
    /// so changing one without the other fails there.
    ///
    /// That normalization is what makes a palette readable: a swatch of 0.35
    /// renders at 0.35, so albedo can be picked by eye in the usual way, and
    /// relief and material response are then departures from it rather than
    /// the whole story.
    ///
    /// The key sits up and to the left rather than overhead. An azimuth near
    /// zero throws every shadow straight down the screen, which reads as a
    /// uniform darkening under each edge rather than as relief; off-axis, the
    /// two sides of a bevel differ and the shape is legible.
    pub const STUDIO: Lighting = Lighting {
        key_azimuth_deg: -15.0,
        key_elevation_deg: 55.0,
        key_intensity: 1.0498662,
        key_softness_deg: 30.0,
        shadow_strength: 0.4,
        ambient: 0.14,
        exposure: 1.0,
        specular: 1.0,
        relief: 1.0,
        ao_strength: 1.4,
        ao_radius: 5.0,
        bloom_strength: 0.05,
        bloom_threshold: 1.0,
        bloom_radius: 4.0,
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

    /// Scale the lengths in this rig by `k`.
    ///
    /// `ao_radius` and `bloom_radius` are in logical pixels, exactly like the
    /// lengths in a display list, so a host that presents a scene at another
    /// size has to scale them too or the picture changes with the zoom. This is
    /// the [`DisplayList::fitted`](crate::display::DisplayList) rule applied to
    /// the half of a frame that does not travel in the display list.
    ///
    /// Intensities, angles and the exposure are not lengths and do not scale.
    pub fn scaled(self, k: f32) -> Lighting {
        Lighting { ao_radius: self.ao_radius * k, bloom_radius: self.bloom_radius * k, ..self }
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


/// Whether a color could be the albedo of a real surface.
///
/// Used by theme tests. A failure is not a bug in the renderer; it means the
/// element wants to be emissive. Bounded above only: nothing returns more light
/// than fell on it, and nothing returns a negative amount, but a surface may
/// return arbitrarily little. See [`ALBEDO_CEILING`] for why there is no floor.
pub fn is_plausible_albedo(c: Color) -> bool {
    let max = c.r.max(c.g).max(c.b);
    let min = c.r.min(c.g).min(c.b);
    min >= 0.0 && max <= ALBEDO_CEILING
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
/// `emission` is the light the surface makes, from
/// [`Finish::emission`](crate::finish::Finish::emission). It is added to the
/// reflected term rather than replacing it, so a dark window with a lamp
/// behind it is one surface rather than two.
pub fn shade_flat(albedo: Color, material: &Material, emission: Color, light: &Lighting) -> Color {
    let spec = flat_specular(material, light);
    let kd = 1.0 - material.f0() * (1.0 - material.metallic).min(1.0);
    let gain = light.flat_irradiance() * kd * (1.0 - material.metallic);
    let e = light.exposure;
    // A metal has no diffuse path, so its whole response is the specular term
    // tinted by its base colour.
    let metal = material.metallic;
    let mk = spec * metal;
    // The rendering equation's two terms, added rather than chosen between.
    // Emission is not scaled by the material or the rig -- a lamp in a crease
    // is still a lamp -- but it does take the exposure, because that is the
    // camera rather than the scene.
    Color {
        r: (albedo.r * (gain + mk) + spec * (1.0 - metal) + emission.r) * e,
        g: (albedo.g * (gain + mk) + spec * (1.0 - metal) + emission.g) * e,
        b: (albedo.b * (gain + mk) + spec * (1.0 - metal) + emission.b) * e,
        a: albedo.a,
    }
}

/// Split a GGX roughness into the two the grain runs along and across.
///
/// Burley's mapping. `anisotropy` spends the lobe's width along the grain
/// rather than adding any: the product `ax * ay` is `a * a` whatever the
/// strength, so the highlight stretches without also getting brighter or
/// dimmer overall. That is what lets a radial grain average back to roughly
/// the isotropic response.
///
/// The 0.9 is the standard ceiling and stops `ay` reaching zero, which would
/// be a lobe of zero width and infinite height.
pub fn anisotropy_axes(a: f32, anisotropy: f32) -> (f32, f32) {
    let aspect = (1.0 - 0.9 * anisotropy.clamp(0.0, 1.0)).sqrt();
    (a / aspect, a * aspect)
}

/// The anisotropic GGX distribution, given the half vector resolved onto the
/// grain (`h_dot_t`), across it (`h_dot_b`) and along the normal.
///
/// An exact generalisation of the isotropic form: at `ax == ay` the two agree
/// term for term, which is why the renderer runs this one always rather than
/// branching on whether a surface has a grain.
pub fn d_ggx_aniso(h_dot_t: f32, h_dot_b: f32, n_dot_h: f32, ax: f32, ay: f32) -> f32 {
    // Scaled by `ax * ay` so that at `ax == ay` this is the isotropic form
    // term for term, guard included. Writing the textbook
    // `1 / (PI * ax * ay * d * d)` instead clamps a different quantity, and at
    // roughness 0.04 that alone moved the peak by a factor of 48000.
    let d = ax * ay * ((h_dot_t / ax).powi(2) + (h_dot_b / ay).powi(2) + n_dot_h * n_dot_h);
    ax * ay / (std::f32::consts::PI * d * d).max(1e-6)
}

/// The specular response of a flat, front-facing surface: GGX with the key.
///
/// This is the term that makes an authored colour and a rendered one differ.
/// It is additive and independent of base colour, because a dielectric
/// reflects a few percent whatever it is made of, so it is a couple of sRGB
/// levels on a light surface and noticeably more on a dark one. Reproduced
/// here so the CPU preview predicts the renderer rather than flattering it.
///
/// A [`Grain::Radial`] surface has no single direction, so this reports the
/// mean over the grain angle. That is the area average of a turned cap rather
/// than a fudge -- on a full annulus every angle occurs equally often -- and it
/// is the only defensible single number. Picking one direction instead is not:
/// measured across the grain angle at roughness 0.25 the response spans 0.246
/// to 0.974, so previewing along x alone is wrong by up to 47%.
///
/// The mean tracks the isotropic response to within about 1% for light
/// brushing and drifts to 17% at the strongest, because conserving the lobe's
/// *area* does not conserve a nonlinear response to it.
/// `a_radial_preview_is_the_mean_over_the_grain_angle` pins both halves.
pub fn flat_specular(material: &Material, light: &Lighting) -> f32 {
    let Grain::Radial = material.grain else {
        return flat_specular_at(material, light);
    };
    // Enough samples that the mean has stopped moving; see the test.
    const N: usize = 32;
    let mut sum = 0.0;
    for i in 0..N {
        let angle = std::f32::consts::PI * i as f32 / N as f32;
        let m = Material { grain: Grain::Linear(angle), ..material.clone() };
        sum += flat_specular_at(&m, light);
    }
    sum / N as f32
}

/// [`flat_specular`] for a grain that has a direction.
fn flat_specular_at(material: &Material, light: &Lighting) -> f32 {
    let l = light.key_direction();
    // n and v are both (0, 0, 1) for a flat surface seen head on.
    let hn = (l[0] * l[0] + l[1] * l[1] + (l[2] + 1.0) * (l[2] + 1.0)).sqrt();
    if hn <= 0.0 {
        return 0.0;
    }
    let n_dot_h = (l[2] + 1.0) / hn;
    let h_dot_v = n_dot_h;
    let n_dot_l = l[2].max(0.0);
    if n_dot_l <= 0.0 {
        return 0.0;
    }
    let rough = material.roughness.clamp(0.02, 1.0);
    let a = (rough * rough).max(1e-3);

    // The half vector lies in the plane spanned by the grain and its
    // perpendicular, so its components along each are all the lobe needs.
    let Grain::Linear(angle) = material.grain else {
        unreachable!("`flat_specular` resolves a radial grain before it gets here")
    };
    let (ct, st) = (angle.cos(), angle.sin());
    let (hx, hy) = (l[0] / hn, l[1] / hn);
    let (ax, ay) = anisotropy_axes(a, material.anisotropy);
    let ndf = d_ggx_aniso(hx * ct + hy * st, -hx * st + hy * ct, n_dot_h, ax, ay);

    let k = (rough + 1.0) * (rough + 1.0) / 8.0;
    let gv = 1.0 / (1.0 * (1.0 - k) + k);
    let gl = n_dot_l / (n_dot_l * (1.0 - k) + k);

    let f0 = if material.metallic > 0.5 { 1.0 } else { material.f0() };
    let fresnel = f0 + (1.0 - f0) * (1.0 - h_dot_v).powi(5);

    let key = ndf * gv * gl * fresnel / (4.0 * n_dot_l).max(1e-4) * light.key_intensity * n_dot_l;
    // Ambient specular, standing in for an environment. A metal has no diffuse
    // path, so without this it is black wherever the key's highlight misses.
    // Weighted by metalness; see the shader for why a dielectric is excluded.
    let ambient = f0 * light.ambient * (2.0 - rough) * material.metallic;
    key + ambient
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn the_default_rig_returns_albedo_plus_a_sheen() {
        // The rig is normalized so the *diffuse* response is the albedo. On top
        // of that a dielectric reflects a few percent specularly whatever it is
        // made of, so a rendered swatch reads a little lighter than authored:
        // a level or two on a light colour, and more on a dark one, because the
        // sheen is additive rather than proportional.
        // To f32 precision rather than `close`'s 1e-3, which passes a key
        // 0.1% hot.
        let flat = Lighting::STUDIO.flat_irradiance();
        assert!((flat - 1.0).abs() < 1e-6, "{flat}");
        let sheen = flat_specular(&Material::default(), &Lighting::STUDIO);
        assert!(sheen > 0.0 && sheen < 0.02, "sheen out of the expected range: {sheen}");

        let albedo = Color::linear(0.35, 0.2, 0.1, 1.0);
        let out = shade_flat(albedo, &Material::default(), Color::BLACK, &Lighting::STUDIO);
        // Diffuse is albedo scaled by what did not reflect specularly.
        let kd = 1.0 - Material::default().f0();
        assert!(close(out.r, 0.35 * kd + sheen), "{out:?}");
        assert!(out.r > 0.35 * 0.9 && out.r < 0.35 * 1.1, "still recognisably its albedo: {out:?}");
    }

    #[test]
    fn the_sheen_matters_more_to_a_dark_surface() {
        // Recorded because it is the reason the authoring guide cannot promise
        // an exact round trip. The lift is constant, so its share is not.
        let sheen = flat_specular(&Material::default(), &Lighting::STUDIO);
        let dark = shade_flat(Color::linear(0.02, 0.02, 0.02, 1.0), &Material::default(), Color::BLACK, &Lighting::STUDIO);
        let light = shade_flat(Color::linear(0.5, 0.5, 0.5, 1.0), &Material::default(), Color::BLACK, &Lighting::STUDIO);
        let (dark_lift, light_lift) = (dark.r / 0.02 - 1.0, light.r / 0.5 - 1.0);
        assert!(dark_lift > 0.05, "a dark surface is lifted appreciably: {dark:?}");
        assert!(light_lift < 0.01, "a light one barely at all: {light:?}");
        assert!(dark_lift > light_lift * 10.0, "{dark_lift} against {light_lift}");
        assert!(sheen > 0.0);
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
    fn an_indicator_is_its_window_plus_its_lamp() {
        // The two terms are independent now, so a dark window with a bright
        // lamp behind it is one surface. It used to need the lamp's own colour
        // to stand in for the window, darkened by a constant, because emission
        // was a scalar on the one colour a node had.
        let m = Material::default();
        let hue = Color::linear(0.1, 0.5, 0.93, 1.0);
        let window = hue.scale(0.15);
        let idle = shade_flat(window, &m, hue.scale(0.5), &Lighting::STUDIO);
        let on = shade_flat(window, &m, hue.scale(6.0), &Lighting::STUDIO);
        assert!(idle.b < hue.b, "an idle lens should be darker than its own hue: {idle:?}");
        assert!(on.b > idle.b * 5.0, "and lighting it should be a big change");
        // And the window is what it is regardless of the lamp: turning the
        // lamp off does not turn the surface into paint the way it used to.
        let off = shade_flat(window, &m, Color::BLACK, &Lighting::STUDIO);
        assert!((off.b - window.b).abs() < 0.05, "the unlit window moved: {off:?}");
    }

    #[test]
    fn emission_does_not_change_what_a_surface_reflects() {
        // The two terms are independent. Adding a lamp behind a surface used
        // to darken its diffuse to 15% -- the lens factor, applied because an
        // emitter had no albedo of its own to read. It has one now.
        let c = Color::linear(0.3, 0.3, 0.3, 1.0);
        let paint = shade_flat(c, &Material::default(), Color::BLACK, &Lighting::STUDIO);
        let lit = shade_flat(c, &Material::default(), Color::linear(0.0, 0.0, 0.01, 1.0), &Lighting::STUDIO);
        assert!((paint.r - 0.3).abs() < 0.02, "{paint:?}");
        assert_eq!(lit.r, paint.r, "emitting changed what the surface reflects");
        assert!(lit.b > paint.b, "and the lamp is not adding light: {lit:?}");
    }

    #[test]
    fn emission_ignores_the_lighting() {
        // Turning the lights off must not dim an LED.
        let dark = Lighting { key_intensity: 0.0, ambient: 0.0, ..Lighting::STUDIO };
        let hue = Color::linear(0.0, 0.5, 1.0, 1.0);
        let out = shade_flat(Color::BLACK, &Material::default(), hue.scale(6.0), &dark);
        assert!(close(out.b, 6.0), "{out:?}");
        assert!(close(out.r, 0.0));
    }

    #[test]
    fn emission_preserves_hue() {
        let c = Color::linear(0.08, 0.55, 0.93, 1.0);
        let out = shade_flat(Color::BLACK, &Material::default(), c.scale(6.0), &Lighting::STUDIO);
        // Ratios survive, so a blue LED driven hard is still blue.
        assert!(close(out.g / out.b, c.g / c.b), "{out:?}");
        assert!(out.b > 1.0, "a driven LED must exceed diffuse white: {out:?}");
    }

    #[test]
    fn a_dimmed_led_scales_smoothly() {
        let c = Color::linear(0.1, 0.5, 1.0, 1.0);
        let hot = shade_flat(Color::BLACK, &Material::default(), c.scale(6.0), &Lighting::STUDIO);
        let cold = shade_flat(Color::BLACK, &Material::default(), c.scale(1.5), &Lighting::STUDIO);
        assert!(cold.b < hot.b);
        assert!(cold.b > 1.0, "even a quarter-driven LED clears white: {cold:?}");
    }

    #[test]
    fn exposure_is_a_global_stop() {
        let c = Color::linear(0.3, 0.3, 0.3, 1.0);
        let one = shade_flat(c, &Material::default(), Color::BLACK, &Lighting::STUDIO);
        let two = shade_flat(c, &Material::default(), Color::BLACK, &Lighting { exposure: 2.0, ..Lighting::STUDIO });
        assert!(close(two.r, one.r * 2.0), "{one:?} then {two:?}");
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
    fn albedo_is_bounded_above_and_not_below() {
        // Coal and snow, the usual endpoints.
        assert!(is_plausible_albedo(Color::linear(0.04, 0.04, 0.04, 1.0)));
        assert!(is_plausible_albedo(Color::linear(0.81, 0.81, 0.81, 1.0)));
        // Darker than coal is a darker surface, not an impossible one. See
        // `ALBEDO_CEILING` for why this direction is unbounded.
        assert!(is_plausible_albedo(Color::linear(0.005, 0.005, 0.005, 1.0)));
        assert!(is_plausible_albedo(Color::BLACK));
        // Returning more light than fell on it is still impossible, and a
        // saturated indicator colour is still not paint.
        assert!(!is_plausible_albedo(Color::linear(0.95, 0.95, 0.95, 1.0)));
        assert!(!is_plausible_albedo(Color::linear(0.08, 0.55, 0.93, 1.0)));
        // Negative light does not exist in either direction.
        assert!(!is_plausible_albedo(Color::linear(-0.01, 0.1, 0.1, 1.0)));
    }

    /// The isotropic GGX lobe, as it was written before the grain existed.
    fn d_ggx_isotropic(n_dot_h: f32, a: f32) -> f32 {
        let a2 = a * a;
        let d = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
        a2 / (std::f32::consts::PI * d * d).max(1e-6)
    }

    #[test]
    fn the_anisotropic_lobe_reduces_to_the_isotropic_one() {
        // The renderer runs the anisotropic form on every fragment rather than
        // branching, which is only defensible if the two agree exactly where a
        // surface has no grain.
        for rough in [0.04, 0.25, 0.6, 1.0] {
            let a = rough * rough;
            let (ax, ay) = anisotropy_axes(a, 0.0);
            assert!(close(ax, ay), "no grain must leave the two axes equal");
            for deg in [0, 10, 30, 60, 85] {
                let theta = (deg as f32).to_radians();
                let (n_dot_h, ht) = (theta.cos(), theta.sin());
                let want = d_ggx_isotropic(n_dot_h, a);
                let got = d_ggx_aniso(ht, 0.0, n_dot_h, ax, ay);
                assert!(
                    (got - want).abs() <= want * 1e-4,
                    "rough {rough} at {deg} deg: {got} vs {want}"
                );
                // And it cannot depend on which way round the half vector lies
                // when there is no grain to lie relative to.
                assert!(close(d_ggx_aniso(0.0, ht, n_dot_h, ax, ay) / want, 1.0));
            }
        }
    }

    #[test]
    fn a_grain_spends_the_lobes_width_rather_than_adding_to_it() {
        // `ax * ay` is invariant, which is what stops a brushed surface simply
        // reading as brighter than the same surface unbrushed.
        for rough in [0.1, 0.3, 0.7] {
            let a = rough * rough;
            let (ax0, ay0) = anisotropy_axes(a, 0.0);
            for aniso in [0.3, 0.6, 0.9, 1.0] {
                let (ax, ay) = anisotropy_axes(a, aniso);
                assert!(ax > ay, "the grain must widen one axis and narrow the other");
                let ratio = (ax * ay) / (ax0 * ay0);
                assert!((ratio - 1.0).abs() < 1e-3, "area moved by {ratio} at {aniso}");
            }
        }
    }

    #[test]
    fn a_grain_stretches_the_highlight_along_itself() {
        let a = 0.3f32 * 0.3;
        let (ax, ay) = anisotropy_axes(a, 0.9);
        // Same angle off the normal, once along the grain and once across it.
        let (n_dot_h, off) = (0.98f32, 0.2f32);
        let along = d_ggx_aniso(off, 0.0, n_dot_h, ax, ay);
        let across = d_ggx_aniso(0.0, off, n_dot_h, ax, ay);
        assert!(along > across * 4.0, "along {along} was not far brighter than across {across}");
    }

    #[test]
    fn a_radial_preview_is_the_mean_over_the_grain_angle() {
        // Two claims: the 32 samples the preview uses have converged, and the
        // direction genuinely matters, so taking one is not an option.
        let light = Lighting::STUDIO;
        for rough in [0.25, 0.62] {
            for aniso in [0.3, 0.9] {
                let m = Material {
                    roughness: rough,
                    metallic: 1.0,
                    anisotropy: aniso,
                    grain: Grain::Radial,
                    ..Default::default()
                };
                const N: usize = 512;
                let mut sum = 0.0;
                let (mut lo, mut hi) = (f32::MAX, f32::MIN);
                for i in 0..N {
                    let angle = std::f32::consts::PI * i as f32 / N as f32;
                    let v = flat_specular(
                        &Material { grain: Grain::Linear(angle), ..m.clone() },
                        &light,
                    );
                    sum += v;
                    lo = lo.min(v);
                    hi = hi.max(v);
                }
                let reference = sum / N as f32;
                let got = flat_specular(&m, &light);
                assert!(
                    (got / reference - 1.0).abs() < 0.01,
                    "rough {rough} aniso {aniso}: 32 samples gave {got}, 512 gave {reference}"
                );
                if aniso > 0.5 {
                    assert!(hi > lo * 2.0, "the grain angle stopped mattering: {lo}..{hi}");
                }
            }
        }
    }

    #[test]
    fn a_radial_grain_averages_to_about_isotropic() {
        // `flat_specular` previews a radial grain along x, which is only honest
        // if no direction is special. Averaging the response over the grain
        // angle says how far that is from the truth, and the answer is a few
        // percent -- because `anisotropy_axes` conserves the lobe's area.
        let light = Lighting::STUDIO;
        let base = Material { roughness: 0.25, metallic: 1.0, ..Default::default() };
        let iso = flat_specular(&base, &light);
        let mut worst = 0.0f32;
        for aniso in [0.3, 0.6, 0.9] {
            let mut sum = 0.0;
            const N: usize = 64;
            for i in 0..N {
                let angle = std::f32::consts::PI * i as f32 / N as f32;
                let m = Material {
                    anisotropy: aniso,
                    grain: Grain::Linear(angle),
                    ..base.clone()
                };
                sum += flat_specular(&m, &light);
            }
            let mean = sum / N as f32;
            worst = worst.max((mean / iso - 1.0).abs());
        }
        // Measured, not chosen: 0.5% at aniso 0.3 and 15.5% at 0.9 on this
        // material. The bound is what stops that growing unnoticed.
        assert!(worst < 0.16, "a radial grain averaged {:.1}% off isotropic", worst * 100.0);
    }
}
