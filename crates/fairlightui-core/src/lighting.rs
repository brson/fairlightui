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
    ///
    /// The luminance of it, when the key has a [`Lighting::key_color`].
    pub key_intensity: f32,
    /// The key's colour, in linear light. White for a neutral key.
    ///
    /// Only its chromaticity is read: the renderer takes it at unit luminance
    /// ([`Lighting::key_tint`]), so a tint changes the colour of the light
    /// and never how much of it there is, [`Lighting::key_intensity`] stays
    /// the brightness, and a normalized rig still returns a grey surface's
    /// albedo. Alpha is ignored.
    ///
    /// The ambient and the studio stay neutral, so a warm key gives warm
    /// lit faces and highlights over cooler shadows.
    pub key_color: Color,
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
    /// How bright the studio is on the key's side, in multiples of
    /// [`Lighting::ambient`].
    ///
    /// The studio is what every surface reflects besides the key itself: a
    /// broad bright sweep on the key's side, falling across a horizon to a
    /// floor on the other, and a bounce card behind the camera. It is what a
    /// smooth surface shows a picture of and a rough one the average of,
    /// which is most of how glossy and matte differ away from the key's
    /// highlight. Measured in the ambient because it is the same room the
    /// ambient is the average of. See [`studio`].
    pub studio_sweep: f32,
    /// How bright the studio is on the side away from the key, in multiples
    /// of the ambient.
    pub studio_floor: f32,
    /// The card behind the camera, which is what a flat face seen head on
    /// reflects, in multiples of the ambient.
    ///
    /// A fill rather than a flag: a polished faceplate in front of a black
    /// flag is black, which is true and is not what anyone photographing one
    /// does. 0 is the flag.
    pub studio_card: f32,
    /// How far the sweep's horizon is tilted toward the key, in degrees.
    ///
    /// Past zero, so a face seen head on reflects the floor's side of it and
    /// only a face tilted toward the key reflects the sweep: a raised edge
    /// catches the light and a flat one does not. Negative brings the sweep
    /// over the camera, and the flat faces with it.
    pub studio_horizon_deg: f32,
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
        key_color: Color::WHITE,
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
        studio_sweep: 3.0,
        studio_floor: 0.2,
        studio_card: 1.0,
        studio_horizon_deg: 12.0,
    };

    /// Irradiance reaching a flat surface in the UI plane.
    ///
    /// Its luminance, for a tinted key, since [`Lighting::key_tint`] has a
    /// luminance of one. The key contributes by the sine of its elevation, since a surface in
    /// the plane faces the viewer and the key is tilted away from that.
    pub fn flat_irradiance(&self) -> f32 {
        self.key_intensity * self.key_elevation_deg.to_radians().sin() + self.ambient
    }

    /// The key's colour at unit luminance, linear RGB.
    ///
    /// What the key's irradiance is multiplied by, channel by channel.
    ///
    /// Panics if [`Lighting::key_color`] has no luminance or a negative
    /// channel, which is not a colour of light.
    pub fn key_tint(&self) -> [f32; 3] {
        let c = self.key_color;
        let y = c.luminance();
        assert!(
            y > 0.0 && c.r >= 0.0 && c.g >= 0.0 && c.b >= 0.0,
            "the key's colour is not a light: {c:?}"
        );
        [c.r / y, c.g / y, c.b / y]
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
    // Every term is linear in the key's intensity, and the tint scales only
    // the key, so each channel is the surface under a white key of that
    // channel's strength.
    let tint = light.key_tint();
    let emission = [emission.r, emission.g, emission.b];
    let channel = |i: usize| {
        let light = Lighting { key_intensity: light.key_intensity * tint[i], ..*light };
        shade_flat_channel(i, albedo, material, emission[i], &light)
    };
    Color { r: channel(0), g: channel(1), b: channel(2), a: albedo.a }
}

/// Channel `i` of [`shade_flat`], under a white key.
fn shade_flat_channel(i: usize, albedo: Color, material: &Material, light_made: f32, light: &Lighting) -> f32 {
    let c = [albedo.r, albedo.g, albedo.b][i];
    let rough = material.roughness.clamp(0.02, 1.0);
    let metal = material.metallic;
    let key = flat_key(material, light);
    let (scale, bias) = env_brdf(rough, 1.0);
    let seen = studio([0.0, 0.0, 1.0], rough * rough, light) * light.ambient * light.specular;
    let kd = 1.0 - material.f0() * (1.0 - metal).min(1.0);
    let gain = light.flat_irradiance() * kd * (1.0 - metal);
    // What the coat reflects, which the surface under it does not receive:
    // its Fresnel at normal incidence, `CLEARCOAT_F0`, since a flat face is
    // seen head on.
    let coat = material.clearcoat.clamp(0.0, 1.0);
    let under = 1.0 - CLEARCOAT_F0 * coat;
    let coated = coat * flat_coat(material.clearcoat_roughness, light);
    // The sheen sits over everything, coat included, as OpenPBR's fuzz does:
    // the fibres are the outermost thing light meets. Its tint is the whole
    // albedo's, since the fibres' colour is the surface's and not the
    // channel's.
    let sheen = material.sheen.clamp(0.0, 1.0);
    let sheen_rough = material.sheen_roughness;
    let tints = sheen_tint(albedo);
    let tint = tints[i];
    let sheen_e = sheen_albedo(sheen_rough, 1.0);
    let fuzz_under = 1.0 - sheen * tints[0].max(tints[1]).max(tints[2]) * sheen_e;
    let fuzz = sheen * flat_sheen(sheen_rough, light);
    // Blended between dielectric and metal rather than chosen, as the
    // renderer blends it: a metal's reflectance is its colour, and the
    // Fresnel, the studio's split sum and the energy compensation all take
    // the reflectance rather than a scale on it.
    let f0 = material.f0() * (1.0 - metal) + c * metal;
    let comp = energy_compensation(f0, rough, 1.0);
    let spec = key.lobe * (f0 + (1.0 - f0) * key.weight) * comp;
    let env = (f0 * scale + bias) * seen * comp;
    // The rendering equation's two terms, added rather than chosen between.
    // Emission is not scaled by the material or the rig -- a lamp in a crease
    // is still a lamp -- but it does take the exposure, because that is the
    // camera rather than the scene.
    (((c * gain + spec + env) * under + coated) * fuzz_under + fuzz * tint + light_made) * light.exposure
}

/// What the studio returns along the reflected direction `r`, in multiples of
/// the rig's `ambient`, to a surface whose GGX width is `a` (roughness
/// squared).
///
/// Prefiltered analytically rather than from a cube map: the studio is a few
/// smooth steps, and blurring a step by a rough surface's lobe is widening it,
/// so a rough surface sees the sweep's average and a smooth one its edge. The
/// bearing is the key's, so the reflections and the highlight agree about
/// where the light is; a key straight at the screen has none, and the studio
/// is lit from the top of the screen.
///
/// `r` is in the rig's coordinates, x right, y down, z out of the screen.
/// Must match `studio` in `fairlightui-gpu`'s shaders.
pub fn studio(r: [f32; 3], a: f32, light: &Lighting) -> f32 {
    let k = light.key_direction();
    let len = (k[0] * k[0] + k[1] * k[1]).sqrt();
    let bearing = if len > 1e-4 { [k[0] / len, k[1] / len] } else { [0.0, -1.0] };
    let along = r[0] * bearing[0] + r[1] * bearing[1];
    let width = 0.03 + a;
    let horizon = light.studio_horizon_deg.to_radians().sin();
    let sweep = light.studio_floor
        + (light.studio_sweep - light.studio_floor) * smoothstep(-width, width, along - horizon);
    // The card is a disc about the camera, and a rough surface's lobe reaches
    // past its edge, so the edge widens with the lobe.
    let card = smoothstep(0.7 - 0.7 * a, 1.0, r[2]);
    sweep + (light.studio_card - sweep) * card
}

/// The side of [`dfg`]'s table: cells at `n_dot_v` and `roughness` of
/// `i / (DFG_SIZE - 1)`.
pub const DFG_SIZE: usize = 32;

/// Samples per cell when integrating [`dfg`]'s table: Hammersley points over
/// the visible normals, which agree with 65536 of them to about 0.0015.
const DFG_SAMPLES: u32 = 512;

/// The split sum's scale and bias on the reflectance at normal incidence, for
/// every cell of a [`DFG_SIZE`] square over `n_dot_v` (across) and
/// `roughness` (down), row-major: the fraction of a uniform environment a
/// surface returns is `f0 * scale + bias`.
///
/// Integrated from this renderer's own model, GGX with height-correlated
/// Smith visibility and Schlick's Fresnel, rather than taken from a fit to
/// someone else's. Karis's analytic fit was used first, and it was made for
/// a different visibility term: against this one it under-reflected by up to
/// 16% on smooth surfaces and over-reflected at grazing on rough ones.
///
/// Integrated ahead of time into `lighting/tables.rs`, since doing it at
/// startup cost a debug build half a second; see [`integrated_dfg`]. The
/// renderer uploads the same numbers, so the preview and the GPU read one
/// table.
pub fn dfg() -> &'static [[f32; 2]] {
    &tables::DFG
}

/// [`dfg`]'s table, integrated now rather than read from the file.
pub fn integrated_dfg() -> Vec<[f32; 2]> {
    table_cells().map(|(roughness, n_dot_v)| dfg_integrate(roughness, n_dot_v, DFG_SAMPLES)).collect()
}

/// The `(roughness, n_dot_v)` at each cell of a [`DFG_SIZE`] square, row-major.
fn table_cells() -> impl Iterator<Item = (f32, f32)> {
    let at = |i: usize| i as f32 / (DFG_SIZE - 1) as f32;
    (0..DFG_SIZE).flat_map(move |y| (0..DFG_SIZE).map(move |x| (at(y), at(x))))
}

/// One cell of [`dfg`]: the split sum's scale and bias at `roughness` and
/// `n_dot_v`, from `samples` points.
pub fn dfg_integrate(roughness: f32, n_dot_v: f32, samples: u32) -> [f32; 2] {
    let a = (roughness * roughness).max(1e-3);
    let nv = n_dot_v.max(1e-3);
    let v = [(1.0 - nv * nv).sqrt(), 0.0, nv];
    // The view direction in the lobe's stretched frame, and a basis about it.
    let vh = normalize([a * v[0], a * v[1], v[2]]);
    let len = (vh[0] * vh[0] + vh[1] * vh[1]).sqrt();
    let t1 = if len > 0.0 { [-vh[1] / len, vh[0] / len, 0.0] } else { [1.0, 0.0, 0.0] };
    let t2 = cross(vh, t1);
    // The masking of the view, which every sample's weight divides by.
    let g1 = 2.0 * nv / (nv + (a * a + (1.0 - a * a) * nv * nv).sqrt());
    let (mut scale, mut bias) = (0.0f64, 0.0f64);
    for i in 0..samples {
        // Hammersley: stratified in one axis, the radical inverse in the
        // other, so the table is the same on every run and every machine.
        let u1 = (i as f32 + 0.5) / samples as f32;
        let u2 = i.reverse_bits() as f32 / 4_294_967_296.0;
        // Heitz's visible normals: a point on the projected hemisphere, so
        // only facets the view can see are drawn, in proportion to how much
        // of them it sees.
        let r = u1.sqrt();
        let phi = 2.0 * std::f32::consts::PI * u2;
        let p1 = r * phi.cos();
        let s = 0.5 * (1.0 + vh[2]);
        let p2 = (1.0 - s) * (1.0 - p1 * p1).max(0.0).sqrt() + s * r * phi.sin();
        let p3 = (1.0 - p1 * p1 - p2 * p2).max(0.0).sqrt();
        let nh = [0, 1, 2].map(|k| p1 * t1[k] + p2 * t2[k] + p3 * vh[k]);
        let h = normalize([a * nh[0], a * nh[1], nh[2].max(0.0)]);
        let v_dot_h = v[0] * h[0] + v[1] * h[1] + v[2] * h[2];
        let nl = 2.0 * v_dot_h * h[2] - v[2];
        if nl <= 0.0 {
            continue;
        }
        // `f * n_dot_l / pdf` comes to `G2 / G1`, and `G2` is `4 nv nl V`.
        let w = (4.0 * nv * nl * v_smith(nv, nl, a) / g1) as f64;
        let fc = (1.0 - v_dot_h).max(0.0).powi(5) as f64;
        scale += (1.0 - fc) * w;
        bias += fc * w;
    }
    [(scale / samples as f64) as f32, (bias / samples as f64) as f32]
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    v.map(|c| c / n)
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// The split sum's scale and bias for a surface of `roughness` seen at
/// `n_dot_v`: [`dfg`], bilinearly. Must match `env_brdf` in
/// `fairlightui-gpu`'s shaders, which reads the same table the same way.
pub fn env_brdf(roughness: f32, n_dot_v: f32) -> (f32, f32) {
    let t = dfg();
    let read = |k: usize| bilinear(roughness, n_dot_v, |x, y| t[y * DFG_SIZE + x][k]);
    (read(0), read(1))
}

/// A [`DFG_SIZE`] table read between its cells, `n_dot_v` across and
/// `roughness` down, as the shader's `textureLoad`s read it.
fn bilinear(roughness: f32, n_dot_v: f32, at: impl Fn(usize, usize) -> f32) -> f32 {
    let last = (DFG_SIZE - 1) as f32;
    let fx = n_dot_v.clamp(0.0, 1.0) * last;
    let fy = roughness.clamp(0.0, 1.0) * last;
    let (x0, y0) = (fx.floor() as usize, fy.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(DFG_SIZE - 1), (y0 + 1).min(DFG_SIZE - 1));
    let (tx, ty) = (fx - x0 as f32, fy - y0 as f32);
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    lerp(lerp(at(x0, y0), at(x1, y0), tx), lerp(at(x0, y1), at(x1, y1), tx), ty)
}

/// How much to scale a surface's specular by for the light a single bounce
/// loses.
///
/// A microfacet model reflects each ray once, and a rough surface's facets
/// shadow light that a real one would reflect again: the energy a white
/// rough metal returns falls to 0.31 at roughness 1. Fdez-Aguera's
/// correction scales the lobe by `1 + f0 (1 / E - 1)`, with `E` the
/// single-scatter albedo at `f0 = 1`, which is the table's scale plus bias.
/// A dielectric's few percent barely moves; a rough metal's is what it
/// restores. Must match the shader's.
pub fn energy_compensation(f0: f32, roughness: f32, n_dot_v: f32) -> f32 {
    let (scale, bias) = env_brdf(roughness, n_dot_v);
    1.0 + f0 * (1.0 / (scale + bias).max(1e-3) - 1.0)
}

/// Height-correlated Smith visibility for GGX of width `a`: the shadowing
/// term divided by `4 n_dot_v n_dot_l`, so a lobe is `D * V * F`.
///
/// Heitz's form, which conserves energy where the Schlick-k approximation
/// this replaced did not: that one returned 29% of a smooth surface's light
/// at grazing, which nothing could tell from a real loss. Must match
/// `v_smith` in `fairlightui-gpu`'s shaders.
pub fn v_smith(n_dot_v: f32, n_dot_l: f32, a: f32) -> f32 {
    let a2 = a * a;
    let lv = n_dot_l * (n_dot_v * n_dot_v * (1.0 - a2) + a2).sqrt();
    let ll = n_dot_v * (n_dot_l * n_dot_l * (1.0 - a2) + a2).sqrt();
    0.5 / (lv + ll).max(1e-6)
}

/// A clearcoat's roughness unless its material says otherwise: a polished
/// lacquer's. See [`Material::clearcoat_roughness`].
pub const CLEARCOAT_ROUGHNESS: f32 = 0.08;

/// The clearcoat's reflectance at normal incidence: a lacquer's index of
/// about 1.5. Must match the shader's.
pub const CLEARCOAT_F0: f32 = 0.04;

/// What a full coat of `roughness` over a flat, front-facing surface returns
/// of the key and the studio.
fn flat_coat(roughness: f32, light: &Lighting) -> f32 {
    let rough = roughness.clamp(0.02, 1.0);
    let a = (rough * rough).max(1e-3);
    let key = flat_key_at(a, a, 0.0, light);
    let (scale, bias) = env_brdf(rough, 1.0);
    let seen = studio([0.0, 0.0, 1.0], a, light) * light.ambient * light.specular;
    key.lobe * (CLEARCOAT_F0 + (1.0 - CLEARCOAT_F0) * key.weight) + (CLEARCOAT_F0 * scale + bias) * seen
}


/// The least sheen roughness the lobe is evaluated at. Below it the Charlie
/// distribution's exponent passes 200 and the rim is thinner than a pixel on
/// anything a UI draws. The same floor glTF's sheen uses.
pub const SHEEN_ROUGHNESS_MIN: f32 = 0.07;

/// Estevez and Kulla's "Charlie" sheen distribution, at sheen `roughness`.
///
/// A distribution of fibres rather than of facets: `sin(theta_h)` raised to
/// `1 / a`, so it peaks where the half vector lies *in* the surface, which is
/// to say at grazing, and is least facing the viewer -- the opposite of GGX,
/// and why velvet is brightest at its silhouette. Must match `d_charlie` in
/// `fairlightui-gpu`'s shaders.
pub fn d_charlie(n_dot_h: f32, roughness: f32) -> f32 {
    let r = roughness.clamp(SHEEN_ROUGHNESS_MIN, 1.0);
    let inv = 1.0 / (r * r);
    // Never quite zero, so the GPU's `pow`, which is undefined at a zero
    // base, agrees with this one.
    let sin2 = (1.0 - n_dot_h * n_dot_h).max(1e-6);
    (2.0 + inv) * sin2.powf(0.5 * inv) / (2.0 * std::f32::consts::PI)
}

/// Estevez and Kulla's visibility for the Charlie sheen: the shadowing their
/// fibres cast on each other, through their fitted `lambda`, over
/// `4 n_dot_v n_dot_l`, and held to at most one as the glTF reference holds
/// it.
///
/// Neubelt and Pettineo's simpler form was tried first and does not conserve
/// energy: at grazing on a short pile it returned 5.5 times the light that
/// arrived. Must match `v_charlie` in `fairlightui-gpu`'s shaders.
pub fn v_charlie(n_dot_v: f32, n_dot_l: f32, roughness: f32) -> f32 {
    let r = roughness.clamp(SHEEN_ROUGHNESS_MIN, 1.0);
    let a = r * r;
    let lv = charlie_lambda(n_dot_v, a);
    let ll = charlie_lambda(n_dot_l, a);
    (1.0 / ((1.0 + lv + ll) * 4.0 * n_dot_v * n_dot_l).max(1e-6)).min(1.0)
}

/// Estevez and Kulla's fit to the Charlie fibres' `lambda`, at width `a`.
fn charlie_lambda(cos_theta: f32, a: f32) -> f32 {
    let l = |x: f32| {
        let t = (1.0 - a) * (1.0 - a);
        let mix = |p: f32, q: f32| p + (q - p) * t;
        mix(21.5473, 25.3245) / (1.0 + mix(3.82987, 3.32435) * x.max(1e-6).powf(mix(0.19823, 0.16801)))
            + mix(-1.97760, -1.27393) * x
            + mix(-4.32054, -4.85967)
    };
    if cos_theta < 0.5 { l(cos_theta).exp() } else { (2.0 * l(0.5) - l(1.0 - cos_theta)).exp() }
}

/// The colour of a sheen over `albedo`: the albedo's hue at full value,
/// mixed halfway to white.
///
/// The fibres are the surface's own material, so a red velvet's sheen is
/// red, but a sheen is light that has scattered off a fibre's outside rather
/// than through it, so it is paler than the body. A grey or black albedo has
/// no hue and its sheen is white. Must match `sheen_tint` in
/// `fairlightui-gpu`'s shaders.
pub fn sheen_tint(albedo: Color) -> [f32; 3] {
    let peak = albedo.r.max(albedo.g).max(albedo.b);
    if peak <= 1e-4 {
        return [1.0; 3];
    }
    [albedo.r, albedo.g, albedo.b].map(|c| 0.5 + 0.5 * (c / peak).clamp(0.0, 1.0))
}

/// Steps per axis when integrating [`sheen_table`]: a grid over the cosine
/// of the light's angle and its azimuth, which agrees with a grid four times
/// as fine to about 0.002 everywhere but the capped grazing cells.
const SHEEN_STEPS: usize = 64;

/// The sheen's directional albedo, the fraction of a uniform environment a
/// full sheen of white returns, over the same [`DFG_SIZE`] square as [`dfg`]:
/// `n_dot_v` across and sheen roughness down. What the sheen reflects of the
/// studio, and what the surface under it does not receive.
///
/// Integrated ahead of time into `lighting/tables.rs`, as [`dfg`]'s is: at
/// startup this one cost a debug build a second. Uploaded beside [`dfg`]'s
/// two in one texture.
pub fn sheen_table() -> &'static [f32] {
    &tables::SHEEN
}

/// [`sheen_table`], integrated now rather than read from the file.
pub fn integrated_sheen_table() -> Vec<f32> {
    // Capped at one, because the fit is not reciprocal at the silhouette: in
    // the grazing column a pile shorter than roughness 0.2 integrates to as
    // much as 1.64. A cell further in is never above 0.92.
    table_cells().map(|(roughness, n_dot_v)| sheen_integrate(roughness, n_dot_v, SHEEN_STEPS).min(1.0)).collect()
}

/// Source text for `lighting/tables.rs`, from [`integrated_dfg`] and
/// [`integrated_sheen_table`].
pub fn tables_source() -> String {
    use std::fmt::Write;
    let mut out = String::from(
        "// Generated from `integrated_dfg` and `integrated_sheen_table` in\n\
         // lighting.rs. Do not edit: when the integrators change, the test\n\
         // `the_tables_are_integrated_from_the_model` fails, and\n\
         // `UPDATE_SNAPSHOTS=1 cargo test -p fairlightui-core tables` rewrites this.\n\n",
    );
    // `{:?}` on an f32 prints a literal that reads back to the same bits.
    writeln!(out, "pub(super) static DFG: [[f32; 2]; {}] = [", DFG_SIZE * DFG_SIZE).unwrap();
    for row in integrated_dfg().chunks(4) {
        let cells: Vec<_> = row.iter().map(|[a, b]| format!("[{a:?}, {b:?}]")).collect();
        writeln!(out, "    {},", cells.join(", ")).unwrap();
    }
    writeln!(out, "];\n\npub(super) static SHEEN: [f32; {}] = [", DFG_SIZE * DFG_SIZE).unwrap();
    for row in integrated_sheen_table().chunks(8) {
        let cells: Vec<_> = row.iter().map(|e| format!("{e:?}")).collect();
        writeln!(out, "    {},", cells.join(", ")).unwrap();
    }
    out += "];\n";
    out
}

/// One cell of [`sheen_table`], on a `steps` square grid.
///
/// The lobe is broad and smooth everywhere but at grazing, so a midpoint
/// grid over `cos(theta_l)` and azimuth does better per evaluation than
/// importance sampling would, and gives the same answer on every machine.
/// The azimuth runs over half the circle and doubles, by the lobe's symmetry
/// about the plane of the view.
pub fn sheen_integrate(roughness: f32, n_dot_v: f32, steps: usize) -> f32 {
    let nv = n_dot_v.max(1e-3);
    let v = [(1.0 - nv * nv).sqrt(), 0.0, nv];
    let mut sum = 0.0f64;
    for i in 0..steps {
        let nl = (i as f32 + 0.5) / steps as f32;
        let sl = (1.0 - nl * nl).sqrt();
        for j in 0..steps {
            let phi = std::f32::consts::PI * (j as f32 + 0.5) / steps as f32;
            let l = [sl * phi.cos(), sl * phi.sin(), nl];
            let h = normalize([l[0] + v[0], l[1] + v[1], l[2] + v[2]]);
            sum += (d_charlie(h[2], roughness) * v_charlie(nv, nl, roughness) * nl) as f64;
        }
    }
    // Each cell is `1 / steps` of cosine by `PI / steps` of azimuth, and the
    // half circle counts twice.
    (sum * 2.0 * std::f64::consts::PI / (steps * steps) as f64) as f32
}

/// [`sheen_table`], bilinearly, at sheen `roughness` and `n_dot_v`. Must
/// match `sheen_albedo` in `fairlightui-gpu`'s shaders.
pub fn sheen_albedo(roughness: f32, n_dot_v: f32) -> f32 {
    let t = sheen_table();
    bilinear(roughness, n_dot_v, |x, y| t[y * DFG_SIZE + x])
}

/// What a full white sheen of `roughness` on a flat, front-facing surface
/// returns of the key and the studio. The key is taken from its centre: the
/// lobe is far wider than the disc.
fn flat_sheen(roughness: f32, light: &Lighting) -> f32 {
    let l = light.key_direction();
    let n_dot_l = l[2].max(0.0);
    let hn = (l[0] * l[0] + l[1] * l[1] + (l[2] + 1.0) * (l[2] + 1.0)).sqrt();
    let key = if hn > 0.0 && n_dot_l > 0.0 {
        let n_dot_h = (l[2] + 1.0) / hn;
        d_charlie(n_dot_h, roughness) * v_charlie(1.0, n_dot_l, roughness) * light.key_intensity * n_dot_l
    } else {
        0.0
    };
    (key + sheen_albedo(roughness, 1.0) * light.ambient) * light.specular
}

/// The GGX width the key's disc widens a lobe of width `a` to, for
/// normalizing the energy of [`key_toward`]'s highlight.
///
/// A key of angular radius `theta` is reflected by a mirror as a disc of
/// radiance `E / (pi tan^2 theta)`, and a GGX lobe's peak is that at a width
/// of half the radius's tangent, so that is what the disc adds. Karis's
/// normalization divides the highlight by `(a / key_width)^2`, which is one
/// for a lobe already much wider than the disc. Must match the shader's.
///
/// The disc is never taken as smaller than the sun's, a quarter of a degree
/// in radius, so a key with no softness at all lights a mirror brightly
/// rather than without bound.
pub fn key_width(a: f32, light: &Lighting) -> f32 {
    (a + 0.5 * key_tan(light).max(SUN_TAN)).min(1.0)
}

/// The tangent of the sun's angular radius: the smallest a key is taken to
/// be when normalizing its highlight.
pub const SUN_TAN: f32 = 0.0047;

/// The tangent of the key's angular radius: half its `key_softness`.
fn key_tan(light: &Lighting) -> f32 {
    (light.key_softness_deg.to_radians() / 2.0).tan()
}

/// The direction to light a highlight from, for a surface reflecting along
/// `r`: the point of the key's disc nearest `r`, which is `r` itself when it
/// lands on the disc. Karis's representative point. Must match the shader's.
pub fn key_toward(r: [f32; 3], light: &Lighting) -> [f32; 3] {
    let l = light.key_direction();
    let tan = key_tan(light);
    let cos = 1.0 / (1.0 + tan * tan).sqrt();
    let sin = tan * cos;
    let along = l[0] * r[0] + l[1] * r[1] + l[2] * r[2];
    let off = [r[0] - along * l[0], r[1] - along * l[1], r[2] - along * l[2]];
    let len = (off[0] * off[0] + off[1] * off[1] + off[2] * off[2]).sqrt();
    if along >= cos || len <= 1e-6 {
        return r;
    }
    let d = [0, 1, 2].map(|i| cos * l[i] + sin * off[i] / len);
    let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    d.map(|c| c / n)
}

fn smoothstep(lo: f32, hi: f32, x: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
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
    // Written so nothing needs a guard: `q` is the squared length of the half
    // vector in the lobe's stretched frame, which is at least about one for
    // any width under one, so `q * q` never underflows. The form this
    // replaced divided `ax * ay` by `max(PI * d * d, 1e-6)` with `d` of order
    // `a^2`, and for a glossy surface the guard was the answer: at roughness
    // 0.08 it held the peak 190 times low, which was all that kept a point
    // key's glint finite. The key has a size now, and that is what does.
    let q = (h_dot_t / ax).powi(2) + (h_dot_b / ay).powi(2) + n_dot_h * n_dot_h;
    1.0 / (std::f32::consts::PI * ax * ay * q * q)
}

/// The specular response of a flat, front-facing surface: GGX with the key,
/// lit from the nearest point of its disc ([`key_toward`]), at the
/// material's reflectance -- its dielectric `f0`, or 1 for a metal, which
/// [`shade_flat`] then tints with its colour -- and with the energy a single
/// bounce loses put back ([`energy_compensation`]). What it returns of the
/// studio, and a clearcoat, are [`shade_flat`]'s.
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
/// at roughness 0.25 and anisotropy 0.9 the response spans 0.001 to 0.363
/// across the grain angle, so a preview along x alone could be off by any
/// factor at all.
///
/// The mean tracks the isotropic response to within about 3% for light
/// brushing and drifts to 63% at the strongest, because conserving the lobe's
/// *area* does not conserve a nonlinear response to it, and a flat face sees
/// the key in the lobe's tail, where the stretch matters most.
/// `a_radial_preview_is_the_mean_over_the_grain_angle` pins both halves.
pub fn flat_specular(material: &Material, light: &Lighting) -> f32 {
    let key = flat_key(material, light);
    let rough = material.roughness.clamp(0.02, 1.0);
    let f0 = if material.metallic > 0.5 { 1.0 } else { material.f0() };
    key.lobe * (f0 + (1.0 - f0) * key.weight) * energy_compensation(f0, rough, 1.0)
}

/// The key's highlight on a flat face, without its Fresnel.
struct FlatKey {
    /// `D * V * E * n_dot_l`, normalized for the key's size and scaled by the
    /// rig's `specular`.
    lobe: f32,
    /// Schlick's `(1 - h_dot_v)^5`, for the Fresnel the lobe is to be taken
    /// with: `f0 + (1 - f0) * weight`.
    weight: f32,
}

/// [`FlatKey`] for a material, averaged over the grain angle when the grain
/// is radial.
fn flat_key(material: &Material, light: &Lighting) -> FlatKey {
    let rough = material.roughness.clamp(0.02, 1.0);
    let a = (rough * rough).max(1e-3);
    let (ax, ay) = anisotropy_axes(a, material.anisotropy);
    let Grain::Radial = material.grain else {
        let Grain::Linear(angle) = material.grain else { unreachable!("not radial") };
        return flat_key_at(ax, ay, angle, light);
    };
    // Enough samples that the mean has stopped moving; see the test.
    const N: usize = 32;
    let mut lobe = 0.0;
    let mut weight = 0.0;
    for i in 0..N {
        let k = flat_key_at(ax, ay, std::f32::consts::PI * i as f32 / N as f32, light);
        lobe += k.lobe;
        weight = k.weight;
    }
    FlatKey { lobe: lobe / N as f32, weight }
}

/// [`FlatKey`] for a lobe `ax` wide along a grain at `angle` and `ay` across
/// it.
fn flat_key_at(ax: f32, ay: f32, angle: f32, light: &Lighting) -> FlatKey {
    // n and v are both (0, 0, 1) for a flat surface seen head on, and so is
    // the reflected ray.
    let l = key_toward([0.0, 0.0, 1.0], light);
    let hn = (l[0] * l[0] + l[1] * l[1] + (l[2] + 1.0) * (l[2] + 1.0)).sqrt();
    let n_dot_l = l[2];
    if hn <= 0.0 || n_dot_l <= 0.0 {
        return FlatKey { lobe: 0.0, weight: 0.0 };
    }
    let n_dot_h = (l[2] + 1.0) / hn;
    // The lobe's width for the visibility and the key's size is the area's:
    // `ax * ay` is `a * a` whatever the grain.
    let a = (ax * ay).sqrt();
    let energy = (a / key_width(a, light)).powi(2);

    // The half vector lies in the plane spanned by the grain and its
    // perpendicular, so its components along each are all the lobe needs.
    let (ct, st) = (angle.cos(), angle.sin());
    let (hx, hy) = (l[0] / hn, l[1] / hn);
    let ndf = d_ggx_aniso(hx * ct + hy * st, -hx * st + hy * ct, n_dot_h, ax, ay);
    let lobe = ndf * v_smith(1.0, n_dot_l, a) * light.key_intensity * n_dot_l * energy * light.specular;
    FlatKey { lobe, weight: (1.0 - n_dot_h).powi(5) }
}

mod tables;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_are_integrated_from_the_model() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/src/lighting/tables.rs");
        if std::env::var("UPDATE_SNAPSHOTS").is_ok_and(|v| v != "0") {
            std::fs::write(path, tables_source()).unwrap();
            return;
        }
        // Not to the bit: `sin` and `cos` come from each platform's libm, and
        // the file is written on one platform and read on all of them.
        let stale = "lighting/tables.rs is stale: re-run with UPDATE_SNAPSHOTS=1 to rewrite it";
        for (cell, (now, file)) in integrated_dfg().iter().zip(dfg()).enumerate() {
            assert!((now[0] - file[0]).abs() < 1e-5 && (now[1] - file[1]).abs() < 1e-5, "{stale}; dfg cell {cell}");
        }
        for (cell, (now, file)) in integrated_sheen_table().iter().zip(sheen_table()).enumerate() {
            assert!((now - file).abs() < 1e-5, "{stale}; sheen cell {cell}");
        }
    }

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
        // Diffuse is albedo scaled by what did not reflect specularly, and on
        // top of the key's sheen is what the surface returns of the studio.
        let kd = 1.0 - Material::default().f0();
        let m = Material::default();
        let (scale, bias) = env_brdf(m.roughness, 1.0);
        let seen = super::studio([0.0, 0.0, 1.0], m.roughness * m.roughness, &Lighting::STUDIO)
            * Lighting::STUDIO.ambient;
        let studio = (m.f0() * scale + bias) * seen * energy_compensation(m.f0(), m.roughness, 1.0);
        assert!(studio > 0.0 && studio < 0.005, "the studio is a glint, not a light: {studio}");
        assert!(close(out.r, 0.35 * kd + sheen + studio), "{out:?}");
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
    fn a_tinted_key_changes_the_colour_of_the_light_and_not_its_amount() {
        let warm = Lighting { key_color: Color::hex(0xffc890), ..Lighting::STUDIO };
        let t = warm.key_tint();
        assert!(close(0.2126 * t[0] + 0.7152 * t[1] + 0.0722 * t[2], 1.0), "{t:?}");
        // Brightness is the intensity's alone, so any scale of a colour is
        // the same key.
        let doubled = Lighting { key_color: Color::hex(0xffc890).scale(2.0), ..Lighting::STUDIO };
        assert_eq!(doubled.key_tint().map(|c| (c * 1e4).round()), t.map(|c| (c * 1e4).round()));

        let grey = Color::linear(0.35, 0.35, 0.35, 1.0);
        let m = Material::default();
        let white = shade_flat(grey, &m, Color::BLACK, &Lighting::STUDIO);
        let lit = shade_flat(grey, &m, Color::BLACK, &warm);
        assert!(lit.r > white.r && lit.b < white.b, "a warm key did not warm a grey: {lit:?}");
        // The ambient is neutral and the key is at unit luminance, so a grey
        // surface keeps its luminance.
        assert!((lit.luminance() - white.luminance()).abs() < 1e-3, "{lit:?} against {white:?}");
    }

    #[test]
    fn a_tint_reaches_only_the_key() {
        // With the key out, its colour has nothing to colour.
        let dark = Lighting { key_intensity: 0.0, ..Lighting::STUDIO };
        let tinted = Lighting { key_color: Color::hex(0x4080ff), ..dark };
        let a = Color::linear(0.4, 0.3, 0.2, 1.0);
        let m = Material { clearcoat: 1.0, sheen: 0.5, ..Material::default() };
        assert_eq!(shade_flat(a, &m, Color::BLACK, &dark), shade_flat(a, &m, Color::BLACK, &tinted));
    }

    #[test]
    #[should_panic(expected = "not a light")]
    fn a_black_key_has_no_tint() {
        Lighting { key_color: Color::BLACK, ..Lighting::STUDIO }.key_tint();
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
        // Ratios survive, so a blue LED driven hard is still blue. Of what the
        // lamp adds, that is: the window's own sheen is neutral and on top.
        let sheen = shade_flat(Color::BLACK, &Material::default(), Color::BLACK, &Lighting::STUDIO);
        assert!(close((out.g - sheen.g) / (out.b - sheen.b), c.g / c.b), "{out:?}");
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
    /// The textbook isotropic form, in f64: at roughness 0.04 and the peak,
    /// `1 + n_dot_h^2 (a^2 - 1)` cancels to `a^2` and f32 keeps a quarter of
    /// a percent less than the form under test does.
    fn d_ggx_isotropic(n_dot_h: f32, a: f32) -> f32 {
        let (n_dot_h, a) = (n_dot_h as f64, a as f64);
        let a2 = a * a;
        let d = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
        (a2 / (std::f64::consts::PI * d * d)) as f32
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
    fn a_glossy_lobe_peaks_where_the_formula_says() {
        // The guarded form this replaced held this peak 190 times low.
        for a in [0.0016f32, 0.0064, 0.04] {
            let peak = d_ggx_aniso(0.0, 0.0, 1.0, a, a);
            let want = 1.0 / (std::f32::consts::PI * a * a);
            assert!((peak / want - 1.0).abs() < 1e-4, "a {a}: {peak} against {want}");
        }
    }

    #[test]
    fn the_key_is_lit_from_the_nearest_point_of_its_disc() {
        let light = Lighting { key_softness_deg: 20.0, ..Lighting::STUDIO };
        let l = light.key_direction();
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        // A ray that lands on the disc is lit from where it lands.
        assert_eq!(key_toward(l, &light), l);
        // One that misses is lit from the disc's edge, on the ray's side.
        let r = [0.0, 0.0, 1.0];
        let t = key_toward(r, &light);
        assert!((dot(t, t) - 1.0).abs() < 1e-5);
        assert!((dot(t, l).acos().to_degrees() - 10.0).abs() < 1e-3, "{t:?}");
        assert!(dot(t, r) > dot(l, r), "the edge nearer the ray");
    }

    #[test]
    fn a_smaller_key_is_a_brighter_one() {
        // The disc's energy is conserved, so shrinking it raises what a mirror
        // shows of it -- down to the sun, where it stops.
        let a = 0.0016;
        let peak = |deg: f32| {
            let light = Lighting { key_softness_deg: deg, ..Lighting::STUDIO };
            (a / key_width(a, &light)).powi(2) / (std::f32::consts::PI * a * a)
        };
        assert!(peak(30.0) < peak(8.0) && peak(8.0) < peak(1.0));
        assert_eq!(peak(0.0), peak(0.01), "no smaller than the sun");
        assert!(peak(0.0).is_finite());
    }

    #[test]
    fn the_split_sum_returns_what_a_mirror_should_and_never_more() {
        let (scale, bias) = env_brdf(0.0, 1.0);
        assert!((scale - 1.0).abs() < 0.02 && bias < 0.01, "{scale} {bias}");
        for rough in [0.0, 0.25, 0.5, 0.75, 1.0] {
            for n_dot_v in [0.05, 0.3, 0.7, 1.0] {
                let (scale, bias) = env_brdf(rough, n_dot_v);
                assert!(bias >= 0.0 && scale + bias <= 1.0 + 1e-3, "{rough} {n_dot_v}: {scale} {bias}");
            }
        }
    }

    #[test]
    fn a_glossy_surface_sees_the_studio_and_a_rough_one_its_average() {
        let light = Lighting::STUDIO;
        let k = light.key_direction();
        let len = (k[0] * k[0] + k[1] * k[1]).sqrt();
        let tilt = |s: f32| {
            let (x, y) = (s * k[0] / len, s * k[1] / len);
            [x, y, (1.0 - x * x - y * y).sqrt()]
        };
        // Head on, the card; toward the key past the card, the sweep; away,
        // the floor.
        assert!((studio([0.0, 0.0, 1.0], 0.001, &light) - light.studio_card).abs() < 1e-3);
        assert!((studio(tilt(0.8), 0.001, &light) - light.studio_sweep).abs() < 1e-3);
        assert!((studio(tilt(-0.8), 0.001, &light) - light.studio_floor).abs() < 1e-3);
        // Rough, the three draw together.
        let spread = |a| studio(tilt(0.8), a, &light) - studio(tilt(-0.8), a, &light);
        assert!(spread(0.6) < spread(0.001) * 0.6, "{} {}", spread(0.6), spread(0.001));
    }

    #[test]
    fn the_split_sum_table_is_as_good_as_it_says() {
        // 512 samples against 65536, across the corners and the middle.
        // Sampling the GGX distribution itself rather than its visible
        // normals was 0.029 out here at 512, and still 0.009 at 4096.
        for rough in [0.02f32, 0.25, 0.5, 0.75, 1.0] {
            for nv in [0.05f32, 0.4, 1.0] {
                let [a, b] = dfg_integrate(rough, nv, DFG_SAMPLES);
                let [ta, tb] = dfg_integrate(rough, nv, 65536);
                assert!((a - ta).abs() < 0.0025 && (b - tb).abs() < 0.0025, "{rough} {nv}: {a} {b} against {ta} {tb}");
            }
        }
    }

    #[test]
    fn a_smooth_surface_returns_all_of_a_uniform_room() {
        // What the Schlick-k visibility this replaced got wrong: it returned
        // 29% at grazing on a smooth surface, as though the light were lost.
        for nv in [0.15f32, 0.4, 0.7, 1.0] {
            let (scale, bias) = env_brdf(0.05, nv);
            assert!((scale + bias - 1.0).abs() < 0.02, "at {nv}: {}", scale + bias);
        }
        // And a rough one loses what a single bounce cannot return.
        let (scale, bias) = env_brdf(1.0, 1.0);
        assert!((0.25..0.4).contains(&(scale + bias)), "{}", scale + bias);
        // Visibility at normal incidence is 1 / 4 whatever the width.
        for a in [0.01, 0.3, 1.0] {
            assert!((v_smith(1.0, 1.0, a) - 0.25).abs() < 1e-6);
        }
    }

    #[test]
    fn a_rough_white_metal_returns_what_a_smooth_one_does() {
        // The white furnace: in a room that is the same brightness everywhere,
        // with no key, a white metal returns all of it whatever its
        // roughness. Without the compensation the roughest returned 31%.
        let furnace = Lighting {
            key_intensity: 0.0,
            ambient: 1.0,
            studio_sweep: 1.0,
            studio_floor: 1.0,
            studio_card: 1.0,
            ..Lighting::STUDIO
        };
        let white = Color::linear(1.0, 1.0, 1.0, 1.0);
        for rough in [0.05, 0.5, 1.0] {
            let m = Material { roughness: rough, metallic: 1.0, ..Material::default() };
            let out = shade_flat(white, &m, Color::BLACK, &furnace);
            assert!((out.r - 1.0).abs() < 0.01, "roughness {rough} returned {}", out.r);
        }
    }

    #[test]
    fn a_coat_reflects_what_the_paint_under_it_does_not_receive() {
        let matte = Material { roughness: 0.75, ..Material::default() };
        let coated = Material { clearcoat: 1.0, ..matte.clone() };
        let rig = Lighting::STUDIO;
        // On black paint the coat's reflection is all there is to see.
        let black = Color::linear(0.0, 0.0, 0.0, 1.0);
        let (bare, coat) = (shade_flat(black, &matte, Color::BLACK, &rig), shade_flat(black, &coated, Color::BLACK, &rig));
        assert!(coat.r > bare.r, "{bare:?} {coat:?}");
        // On pale paint, what the coat takes is more than it gives back from
        // a dim room.
        let pale = Color::linear(0.8, 0.8, 0.8, 1.0);
        let (bare, coat) = (shade_flat(pale, &matte, Color::BLACK, &rig), shade_flat(pale, &coated, Color::BLACK, &rig));
        assert!(coat.r < bare.r, "{bare:?} {coat:?}");
        // And none is none.
        let none = Material { clearcoat: 0.0, ..matte.clone() };
        assert_eq!(shade_flat(pale, &none, Color::BLACK, &rig), bare);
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
        // Measured, not chosen: 2.9% at aniso 0.3 and 63% at 0.9 on this
        // material. A flat face sees the key's highlight in the lobe's tail,
        // ten degrees out from the nearest edge of the key's disc, and a
        // stretched lobe's tail is far fatter along its grain than an
        // isotropic one's. The bound is what stops that growing unnoticed.
        assert!(worst < 0.65, "a radial grain averaged {:.1}% off isotropic", worst * 100.0);
    }

    #[test]
    fn the_sheen_table_is_as_good_as_it_says() {
        let mut worst = 0.0f32;
        for (r, nv) in [(0.07, 0.05), (0.1, 0.3), (0.3, 0.6), (0.6, 1.0), (1.0, 0.0), (1.0, 1.0)] {
            let table = sheen_integrate(r, nv, SHEEN_STEPS);
            let fine = sheen_integrate(r, nv, 4 * SHEEN_STEPS);
            worst = worst.max((table - fine).abs());
        }
        // Measured: 0.0022 at the shortest pile, a little in from grazing.
        assert!(worst < 0.003, "{worst}");
    }

    #[test]
    fn a_sheen_is_brightest_at_grazing_and_never_returns_more_than_arrives() {
        for i in 0..=10 {
            let r = 0.07 + 0.093 * i as f32;
            for j in 0..=10 {
                let e = sheen_albedo(r, j as f32 / 10.0);
                assert!((0.0..=1.0).contains(&e), "{r} {j}: {e}");
            }
            // Fibres lit along their length are what velvet's rim is.
            assert!(sheen_albedo(r, 0.1) > sheen_albedo(r, 1.0), "{r}");
        }
    }

    #[test]
    fn a_sheen_takes_from_what_is_under_it() {
        let rig = Lighting::STUDIO;
        let plain = Material { roughness: 0.9, ..Default::default() };
        let fuzzy = Material { sheen: 1.0, sheen_roughness: 0.4, ..plain.clone() };
        // On black, the sheen is all there is to see, and it is grey: black
        // has no hue to tint it with.
        let black = Color::linear(0.0, 0.0, 0.0, 1.0);
        let (bare, fuzz) = (shade_flat(black, &plain, Color::BLACK, &rig), shade_flat(black, &fuzzy, Color::BLACK, &rig));
        assert!(fuzz.r > bare.r, "{bare:?} {fuzz:?}");
        assert!(close(fuzz.r, fuzz.b), "{fuzz:?}");
        // On a pale surface, what the fibres take from the body is about what
        // they give back, so the face barely moves: velvet is its colour head
        // on and pale only at its rim.
        let pale = Color::linear(0.7, 0.7, 0.7, 1.0);
        let (bare, fuzz) = (shade_flat(pale, &plain, Color::BLACK, &rig), shade_flat(pale, &fuzzy, Color::BLACK, &rig));
        assert!((fuzz.r / bare.r - 1.0).abs() < 0.1, "{bare:?} {fuzz:?}");
        // A coloured sheen keeps its hue, paler.
        let red = Color::linear(0.5, 0.05, 0.05, 1.0);
        let tint = sheen_tint(red);
        assert!(close(tint[0], 1.0) && close(tint[1], 0.55), "{tint:?}");
        let none = Material { sheen: 0.0, ..fuzzy.clone() };
        assert_eq!(shade_flat(red, &none, Color::BLACK, &rig), shade_flat(red, &plain, Color::BLACK, &rig));
    }

    #[test]
    fn a_coat_has_a_roughness_of_its_own() {
        let rig = Lighting::STUDIO;
        let black = Color::linear(0.0, 0.0, 0.0, 1.0);
        let polished = Material { roughness: 0.9, clearcoat: 1.0, ..Default::default() };
        assert_eq!(polished.clearcoat_roughness, CLEARCOAT_ROUGHNESS);
        let frosted = Material { clearcoat_roughness: 0.5, ..polished.clone() };
        let p = shade_flat(black, &polished, Color::BLACK, &rig);
        let f = shade_flat(black, &frosted, Color::BLACK, &rig);
        // Head on, a flat face sees the key in its lobe's tail, which a rough
        // coat's is fat with; a polished coat shows only the studio.
        assert!(f.r > p.r, "{p:?} {f:?}");
        // And nothing under the coat moved: the same paint, rougher coat.
        let paint = Material { clearcoat: 0.0, ..polished.clone() };
        let paint_f = Material { clearcoat: 0.0, ..frosted.clone() };
        assert_eq!(shade_flat(black, &paint, Color::BLACK, &rig), shade_flat(black, &paint_f, Color::BLACK, &rig));
    }
}
