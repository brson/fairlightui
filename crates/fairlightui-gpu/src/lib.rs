//! wgpu renderer: G-buffer, deferred lighting, output transform.
//!
//! The split is the architecture rather than an optimisation. The passes that
//! draw shapes know nothing about light, the lighting pass knows nothing about
//! shapes, and the output pass knows the display and nothing about either --
//! which is why a scene file carries no display capability, and why the same
//! scene can be shown on an SDR panel and one with headroom without being
//! re-authored. In order:
//!
//! - **G-buffer** (`rects`): every primitive writes albedo, surface, material
//!   and emission.
//! - **Layers**: the same primitives again, writing grain direction, the
//!   coat's roughness and the sheen; skipped when nothing in the frame has
//!   them.
//! - **Pyramid** (`height`): the elevation, halved level by level, which the
//!   shadow and the occlusion read; skipped when neither is on.
//! - **Lighting** (`deferred`): the G-buffer lit by the rig.
//! - **Bloom**: a threshold, then down and back up a mip chain; skipped when
//!   the rig has none.
//! - **Output**: adds the bloom and applies the output transform.
//!
//! Everything composites in `Rgba16Float` linear light. Encoding happens once,
//! at the very end.
//!
//! Rects, path strokes, path fills and glyphs each write the G-buffer with a
//! pipeline of their own; everything after that is shared. A column series is
//! one rect instance over its box, its columns in the curve texture.

use bytemuck::{Pod, Zeroable};
use fairlightui_core::color::{Brush, Color};
use fairlightui_core::display::{column_rects, Cmd, Cut, DisplayList, Physical};
use fairlightui_core::finish::Finish;
use fairlightui_core::path;
use fairlightui_core::geom::{Corners, Rect};
use fairlightui_core::node::Border;
use fairlightui_core::lighting::Lighting;
use fairlightui_core::output::OutputTransform;
use fairlightui_core::material::{Grain, Material, MaterialId, MaterialTable};
use fairlightui_core::relief::{Axis, EdgeShape, Profile};
use fairlightui_core::texture::{self, Pattern, Texture};

/// Colour and G-buffer are both float so nothing clamps before the output
/// transform.
const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// The G-buffer's albedo: eight bits a channel, sRGB-encoded so the darks a
/// palette is mostly made of keep their steps, and blended in linear light as
/// any sRGB target is. An albedo is at most 0.9, so nothing needs headroom.
const ALBEDO_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// The G-buffer's material terms -- metallic, specular, clearcoat and the
/// coverage -- each a fraction, so eight bits a channel. Elevation and
/// emission are not fractions and keep `HDR_FORMAT`.
///
/// The G-buffer is written, blended and read back for every layer a pixel is
/// covered by, so its bytes are most of what the rect and deferred passes
/// cost; these two take it from 32 a pixel to 24.
const MATERIAL_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// The elevation pyramid's format: R the average height, G the highest.
///
/// Two channels rather than the HDR targets' four, because the pyramid is read
/// by bandwidth: its first halving costs what copying it out of the G-buffer
/// does, and the shadow's march and the occlusion read it many times a pixel.
const HEIGHT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg16Float;

/// What an [`Image`] is read back from.
const READBACK_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

mod damage;
mod pixels;
use damage::{Drawing, Plan, Region, Retained};
pub use pixels::Magnify;
mod swapchain;
pub use swapchain::{Swapchain, Target};

/// Glyph outlines the renderer can draw, uploaded once and indexed per glyph.
///
/// Produced by `fairlightui-text`. Kept as a plain slice of quadratics so this
/// crate needs no font dependency: the GPU half of Slug does not care where
/// the curves came from.
#[derive(Clone, Debug, Default)]
pub struct GlyphAtlas {
    /// Flattened quadratics: p0, p1, p2 per curve, in em space.
    pub curves: Vec<[f32; 6]>,
    /// Per placed glyph, resolved by the caller: which curves and where.
    pub placements: Vec<GlyphPlacement>,
}

/// One glyph to draw.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct GlyphPlacement {
    /// Index of the `Cmd::Text` this glyph belongs to.
    pub cmd: u32,
    /// Pen origin in logical pixels; y is the baseline.
    pub origin: [f32; 2],
    pub font_size: f32,
    /// Bounding box in em space: min x, min y, max x, max y.
    pub bounds: [f32; 4],
    pub first_curve: u32,
    pub curve_count: u32,
    /// This glyph's own albedo, for one layer of a colour emoji; `None` takes
    /// the text command's. Only the paint: the material, relief and emission
    /// stay the command's, so an emoji in an engraved label is engraved.
    pub color: Option<Color>,
}

/// Everything the renderer needs that is not the display list.
#[derive(Clone, Debug)]
pub struct Frame<'a> {
    pub display: &'a DisplayList,
    pub materials: &'a MaterialTable,
    pub lighting: Lighting,
    pub transform: OutputTransform,
    /// What one unit of diffuse white is, in the target's units.
    ///
    /// A property of the surface rather than of the scene, and 1.0 everywhere
    /// except an scRGB surface on Windows in HDR mode, where the OS anchors 1.0
    /// at 80 nits and diffuse white has to be lifted to the user's setting.
    /// [`DisplayInfo::scrgb_white_scale`] computes it; rendering to an image
    /// wants 1.0. Applied last, after the tone curve, so the curve keeps
    /// working in multiples of diffuse white wherever it runs.
    ///
    /// [`DisplayInfo::scrgb_white_scale`]: fairlightui_core::output::DisplayInfo::scrgb_white_scale
    pub white_scale: f32,
    /// Scene light to display light, applied before the tone curve.
    ///
    /// [`OOTF_UNITY`] leaves the image alone and is the default. A property of
    /// the viewer's room rather than of the scene, which is why it rides here
    /// beside `white_scale` and cannot be set from a document.
    ///
    /// [`OOTF_UNITY`]: fairlightui_core::output::OOTF_UNITY
    pub gamma: f32,
    /// Glyphs to draw. Empty renders no text, which is what happens when no
    /// font is available.
    pub glyphs: &'a GlyphAtlas,
    /// What the frame shows: the lit picture, or a debugging view of it.
    pub view: View,
}

/// What a [`Frame`] shows.
///
/// Per frame rather than per renderer, because a host draws a scene and its
/// own chrome with one renderer, and only the scene is being debugged.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum View {
    /// The picture.
    #[default]
    Lit,
    /// The elevation field the picture is lit from, as a colour ramp from the
    /// lowest height in the frame to the highest, with a faint contour every
    /// [`CONTOUR_MINOR`] logical pixels of height and a strong one every
    /// [`CONTOUR_MAJOR`].
    ///
    /// Contours are drawn only where the height changes, so a plateau that
    /// happens to sit on one is not filled in. Bloom and the tone curve are
    /// skipped, so the colours are the ramp's.
    ///
    /// What the elevation channel holds, so a textured material's relief is
    /// in it, and an antialiased outline is a pixel's ramp to what is behind
    /// it rather than a cliff.
    Height,
}

/// The height between two faint contours in [`View::Height`], in logical
/// pixels.
pub const CONTOUR_MINOR: f32 = 0.5;

/// The height between two strong contours in [`View::Height`], in logical
/// pixels.
pub const CONTOUR_MAJOR: f32 = 2.0;

/// Declare the frame uniform once, for both languages that need it.
///
/// The struct used to be written twice — a `#[repr(C)]` here and a `struct
/// Globals` in the shader — with nothing but care keeping the field order and
/// the padding equal. That is the same problem the constants in
/// [`shader_source`] had, and it gets the same answer: one declaration, two
/// emissions, drift impossible rather than merely tested.
///
/// A field with a WGSL type after `=>` goes to both sides. One without goes
/// only to Rust, which is what padding is: WGSL aligns `vec3` to sixteen bytes
/// and rounds a uniform struct up to a multiple of its alignment on its own,
/// and Rust does neither, so the pads exist to make `size_of` agree with what
/// the shader already believes.
macro_rules! globals {
    ($( $(#[$m:meta])* $name:ident: $rust:ty $(=> $wgsl:literal)?, )*) => {
        #[repr(C)]
        #[derive(Clone, Copy, Pod, Zeroable)]
        struct Globals { $( $(#[$m])* $name: $rust, )* }

        /// The WGSL spelling of [`Globals`], prepended to the shader source.
        fn globals_wgsl() -> String {
            let mut s = String::from("struct Globals {\n");
            $( $( s.push_str(concat!("    ", stringify!($name), ": ", $wgsl, ",\n")); )? )*
            s.push_str("}\n");
            s
        }
    };
}

globals! {
    /// Viewport in physical pixels.
    viewport: [f32; 2] => "vec2<f32>",
    /// Aligns `key_dir` to sixteen bytes, which WGSL does for itself.
    _pad0: [f32; 2],
    /// Unit vector toward the key light; z points out of the screen.
    key_dir: [f32; 3] => "vec3<f32>",
    key_intensity: f32 => "f32",
    /// The key's colour at unit luminance, which its intensity multiplies.
    /// Lands on sixteen bytes after `key_dir` and `key_intensity`, so it
    /// needs no pad.
    key_color: [f32; 3] => "vec3<f32>",
    ambient: f32 => "f32",
    exposure: f32 => "f32",
    /// 0 = SDR (PBR Neutral without its toe), 1 = HDR, 2 = linear passthrough.
    output_mode: u32 => "u32",
    /// Multiples of diffuse white the display can show.
    headroom: f32 => "f32",
    ao_strength: f32 => "f32",
    ao_radius: f32 => "f32",
    /// Tangent of the key's angular radius: how fast a shadow's soft edge
    /// widens with distance from what casts it.
    key_softness: f32 => "f32",
    shadow_strength: f32 => "f32",
    /// The highest elevation anything in the frame reaches, in target pixels,
    /// which bounds how far a shadow can be cast from any point below it.
    height_max: f32 => "f32",
    /// How many levels the elevation pyramid has, as the highest LOD to ask
    /// for plus one.
    height_levels: f32 => "f32",
    bloom_strength: f32 => "f32",
    bloom_threshold: f32 => "f32",
    bloom_radius: f32 => "f32",
    specular: f32 => "f32",
    relief: f32 => "f32",
    /// What one unit of diffuse white is in the target's units. 1.0 everywhere
    /// but an scRGB surface on Windows in HDR mode, where the OS puts 1.0 at 80
    /// nits and the user's white is higher. Applied after the tone curve.
    white_scale: f32 => "f32",
    /// Scene light to display light, before the tone curve. 1.0 leaves the
    /// image alone, which is what sRGB assumes and what every other application
    /// on the desktop does. See `fairlightui_core::output::ootf`.
    ootf_gamma: f32 => "f32",
    /// The studio every surface reflects, in multiples of `ambient`: the
    /// sweep on the key's side, the floor opposite and the card behind the
    /// camera. See `fairlightui_core::lighting::studio`.
    studio_sweep: f32 => "f32",
    studio_floor: f32 => "f32",
    studio_card: f32 => "f32",
    /// The sine of the horizon's tilt toward the key, which is the reflected
    /// ray's component along the key's bearing where the sweep begins.
    studio_horizon: f32 => "f32",
    /// 0 for [`View::Lit`], 1 for [`View::Height`].
    view: u32 => "u32",
    /// The heights the height view's ramp runs between, in logical pixels.
    view_lo: f32 => "f32",
    view_hi: f32 => "f32",
    /// Target pixels to a logical pixel: what the fit scaled the frame by,
    /// which the height view divides back out so its contours are a fixed
    /// height whatever the zoom.
    view_scale: f32 => "f32",
    /// One step of the target's encoding, in encoded units, which the output
    /// pass dithers by before the target rounds; 0 dithers nothing. See
    /// [`dither_step`].
    dither: f32 => "f32",
    /// 1 when the deferred pass reads the key's visibility from the
    /// half-resolution shadow pass, 0 when it marches for every pixel. See
    /// [`Renderer::set_half_shadows`].
    half_shadow: u32 => "u32",
    /// Rounds the struct up to sixteen bytes, which WGSL does for itself.
    _pad1: [f32; 2],
}

// The rule the pads exist to satisfy, checked where it is cheapest: a uniform
// struct's size is a multiple of its alignment, and this one aligns to sixteen
// because it contains vectors. Adding a field without a pad fails to compile
// rather than failing to bind.
const _: () = assert!(std::mem::size_of::<Globals>().is_multiple_of(16));

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
struct GlyphInst {
    rect: [f32; 4],
    origin: [f32; 4],
    range: [f32; 4],
    color: [f32; 4],
    /// elevation, roughness, dim, and the x of the texture's anchor
    surface: [f32; 4],
    clip: [f32; 4],
    /// metallic, specular, its slot in the frame's [`Layers`], and the y of
    /// the texture's anchor
    material: [f32; 4],
    grain: [f32; 4],
    /// Light this primitive makes, premultiplied rgb, and the command's
    /// texture seed, [`Physical::seed`].
    emission: [f32; 4],
    /// The colour the albedo runs to, `color` being where it starts.
    color_b: [f32; 4],
    /// The direction the albedo runs in, zero for a solid, and the size of the
    /// command's box, which it spans from the texture's anchor.
    grad: [f32; 4],
}

/// One stroked path, or one band of it. `range` is the first segment, the
/// segment count, the half width, and 1 where a segment in the range carries a
/// cap's [`path::Cut`], 0 where none does.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
struct StrokeInst {
    rect: [f32; 4],
    range: [f32; 4],
    color: [f32; 4],
    /// elevation, roughness, dim, and the x of the texture's anchor
    surface: [f32; 4],
    clip: [f32; 4],
    /// metallic, specular, its slot in the frame's [`Layers`], and the y of
    /// the texture's anchor
    material: [f32; 4],
    grain: [f32; 4],
    /// Light this primitive makes, premultiplied rgb, and the command's
    /// texture seed, [`Physical::seed`].
    emission: [f32; 4],
    /// As on a [`GlyphInst`]: where the albedo runs to, which way, and over
    /// what box.
    color_b: [f32; 4],
    grad: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
struct Instance {
    rect: [f32; 4],
    radius: [f32; 4],
    /// The face's two colours, the solid or the gradient's start and its end,
    /// as [`pack_unorm16`] packs them: one attribute rather than two, to stay
    /// under [`RECT_ATTRIBUTES`].
    face: [u32; 4],
    grad: [f32; 4],
    border_color: [f32; 4],
    surface: [f32; 4],
    misc: [f32; 4],
    clip: [f32; 4],
    grain: [f32; 4],
    /// Light this primitive makes, premultiplied rgb, and the face's slot in
    /// the frame's [`Layers`]. The band's slot is `grad.z`.
    emission: [f32; 4],
    /// The band's own three terms, for the same reason: a bordered rect is one
    /// instance drawing two surfaces, so it carries two of everything the
    /// shading needs. Equal to the face's where there is no border.
    ///
    /// The spare lane of each carries the band's grain, which is two numbers
    /// rather than four: a radial grain turns about the rect's centre, and the
    /// two surfaces share a rect. `w` here is its strength, `w` on
    /// `border_emission` its angle, and the shader rebuilds the vector with
    /// the centre out of `grain`. A fifteenth varying is one past what the
    /// downlevel limit allows, and the centre is the part that is genuinely
    /// not per-surface.
    border_emission: [f32; 4],
    border_material: [f32; 4],
    /// The command's texture seed, [`Physical::seed`], the angle the band's
    /// colours run at in radians, and for a column series the first of its
    /// columns in the curve texture and how many there are; zero columns is
    /// an ordinary rect. A rect with cuts uses the same two lanes, its count
    /// negated to say so; see [`cut_lanes`]. The face and the band share the seed, as they share
    /// the rect.
    seed: [f32; 4],
    /// The band's second colour, the first being `border_color`. Equal to it
    /// for a solid band, which the shader then draws the same whichever way
    /// the two run.
    border_to: [f32; 4],
}

/// The vertex attributes the rect shaders can have: WebGL2's sixteen, less
/// the two that `vertex_index` and `instance_index` take.
///
/// Mesa's GL counts those built-ins as attributes, and Firefox, which knows
/// Mesa misbehaves past its limit, refuses to link a program over it. wgpu
/// cannot see that, so a native test would pass a pipeline Firefox rejects.
const RECT_ATTRIBUTES: usize = 16 - 2;

const _: () = assert!(std::mem::size_of::<Instance>() / 16 <= RECT_ATTRIBUTES);

/// Two colours as four pairs of 16-bit unorms, as WGSL's `pack2x16unorm`
/// packs them.
fn pack_unorm16(a: [f32; 4], b: [f32; 4]) -> [u32; 4] {
    let q = |x: f32| (0.5 + 65535.0 * x.clamp(0.0, 1.0)).floor() as u32;
    let pair = |lo: f32, hi: f32| q(lo) | (q(hi) << 16);
    [pair(a[0], a[1]), pair(a[2], a[3]), pair(b[0], b[1]), pair(b[2], b[3])]
}

/// Every full-resolution attachment a frame needs, kept between frames.
///
/// These used to be created from scratch on every `render`. Measured on an AMD
/// card at 1800x1120, that was **18.4 ms for a frame containing one rectangle**
/// and 19.9 ms for one containing a thousand -- so the frame cost was almost
/// entirely allocation, and tracked area rather than anything drawn.
///
/// Keyed by size and nothing else, because size is the only thing that decides
/// their shape: the formats are fixed and the bloom chain's depth is a function
/// of the dimensions. Two sizes are kept, the most recent first, because a host
/// in pixel mode draws two every frame -- the scene at its natural size and the
/// sidebar at the window's -- and one slot would rebuild both each time. A
/// resize still drops the older and builds again, once per drag frame at worst.
const TARGET_SIZES: usize = 2;

struct Targets {
    size: (u32, u32),
    albedo: wgpu::TextureView,
    gbuffer: wgpu::TextureView,
    material: wgpu::TextureView,
    emission: wgpu::TextureView,
    aniso: wgpu::TextureView,
    /// The coat's roughness and the sheen: what the layers pass writes beside
    /// the grain. See `GrainTargets` in the shader.
    layers: wgpu::TextureView,
    lit: wgpu::TextureView,
    /// The key's visibility at half resolution and the height it was
    /// marched from: `shadow_fs`, which the deferred pass upsamples where
    /// the shadow mode asks for it. A texel more than half when a side is odd.
    shadow: wgpu::TextureView,
    /// The greatest index of an opaque rect covering each pixel whole, for
    /// the rect passes to test against. See `occluder_vs`.
    depth: wgpu::TextureView,
    /// One zeroed texel, bound in `aniso`'s and `layers`' places when the
    /// frame has no brushed, coated or fuzzed material.
    ///
    /// Worth its own field because the full-res `aniso` costs 16 bytes of
    /// bandwidth per pixel it is used -- eight to clear and eight for the
    /// deferred pass to read -- and at 1800x1120 the whole frame's floor is
    /// about 108. Most frames have no brushed metal in them at all, and a 1x1
    /// sample is a cache hit rather than a fetch.
    ///
    /// It also settles the staleness question better than clearing did. A
    /// pooled `aniso` holds the previous frame's grain, so skipping the pass
    /// used to mean reading it; binding this instead means not reading it.
    grain_stub: wgpu::TextureView,
    /// The elevation field and its blurred halvings, as one mipmapped texture.
    ///
    /// What occlusion reads instead of the G-buffer's elevation: a blurred
    /// level is the average height around a point at that radius, which is
    /// what both the ambient term and a soft shadow want, and sampling between
    /// levels gives every radius in between.
    height: wgpu::TextureView,
    /// The same texture one level at a time, for the passes that build it.
    height_levels: Vec<wgpu::TextureView>,
    /// The bloom mip chain, deepest last. Allocated whether or not this frame
    /// blooms: whether it does is a property of the *rig*, which can change
    /// between frames at the same size, and a chain that came and went would
    /// reintroduce exactly the allocation this exists to avoid.
    bloom: Vec<wgpu::TextureView>,
    /// The bind groups the full-screen passes read through, by whether the
    /// frame is layered. They name only these views, the lookup table and
    /// the sampler, so they last as long as the targets do: building twenty
    /// of them every frame was most of what recording a frame cost.
    binds: [Option<Binds>; 2],
}

/// Every full-screen pass's bind group for one set of [`Targets`], in the
/// order the passes run.
struct Binds {
    deferred: wgpu::BindGroup,
    /// The half-resolution shadow's: the deferred pass's, bar the shadow
    /// itself, which it writes.
    shadow: wgpu::BindGroup,
    output: wgpu::BindGroup,
    /// The elevation pyramid: the G-buffer into its first level, then each
    /// level into the next.
    height: Vec<wgpu::BindGroup>,
    /// The bloom chain: cut from `lit`, down the levels, and back up them.
    /// The output pass adds the top level in as it reads `lit`.
    bloom: Vec<wgpu::BindGroup>,
}

impl Binds {
    /// `layered` decides what is bound in the grain and layers slots: the
    /// full-resolution targets, or the zeroed texel when nothing in the frame
    /// is brushed, coated or fuzzed.
    fn build(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        dfg: &wgpu::TextureView,
        t: &Targets,
        layered: bool,
    ) -> Binds {
        let grain_src = if layered { &t.aniso } else { &t.grain_stub };
        let layers_src = if layered { &t.layers } else { &t.grain_stub };
        let bind_with = |label, slot3: &wgpu::TextureView, glow: &wgpu::TextureView| {
            let view = |binding, v| wgpu::BindGroupEntry { binding, resource: wgpu::BindingResource::TextureView(v) };
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout,
                entries: &[
                    view(0, &t.albedo),
                    view(1, &t.gbuffer),
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(sampler) },
                    view(3, slot3),
                    view(4, &t.material),
                    view(5, &t.emission),
                    view(6, grain_src),
                    view(7, dfg),
                    view(8, layers_src),
                    view(9, glow),
                ],
            })
        };
        // Only the output pass reads the glow; every other pass has the
        // zeroed texel there, and the bloom passes must, since they write it.
        let bind = |label, slot3: &wgpu::TextureView| bind_with(label, slot3, &t.grain_stub);
        let levels = &t.height_levels;
        let mut height = vec![bind("height", &t.albedo)];
        height.extend(levels[..levels.len() - 1].iter().map(|l| bind("height", l)));
        let b = &t.bloom;
        let mut bloom = Vec::with_capacity(b.len() * 2);
        if !b.is_empty() {
            bloom.push(bind("bloom", &t.lit));
            bloom.extend(b[..b.len() - 1].iter().map(|l| bind("bloom", l)));
            bloom.extend((0..b.len() - 1).rev().map(|i| bind("bloom", &b[i + 1])));
        }
        Binds {
            // The deferred pass writes `lit`, so it reads the elevation
            // pyramid in that slot instead; the output pass reads `lit` and
            // writes elsewhere.
            deferred: bind_with("deferred", &t.height, &t.shadow),
            shadow: bind("shadow", &t.height),
            output: bind_with("output", &t.lit, t.bloom.first().unwrap_or(&t.grain_stub)),
            height,
            bloom,
        }
    }
}

impl Targets {
    fn build(device: &wgpu::Device, queue: &wgpu::Queue, width: u32, height: u32) -> Targets {
        let make_as = |label: &str, w: u32, h: u32, format: wgpu::TextureFormat| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let make = |label: &str, w: u32, h: u32| make_as(label, w, h, HDR_FORMAT);
        // The G-buffer's elevation is what `Renderer::heights` reads back.
        let make_copyable = |label: &str, w: u32, h: u32| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: HDR_FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING
                        | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let mut bloom = Vec::new();
        let (mut lw, mut lh) = (width, height);
        for _ in 0..bloom_levels(width, height) {
            lw = (lw / 2).max(1);
            lh = (lh / 2).max(1);
            bloom.push(make("bloom level", lw, lh));
        }
        // Zeroed explicitly rather than trusting the implicit clear, since what
        // it means is "isotropic" and the shading reads it every frame.
        let stub = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("grain stub"),
            size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: HDR_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            stub.as_image_copy(),
            &[0u8; 8],
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(8), rows_per_image: Some(1) },
            wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
        );

        let levels = height_levels(width, height);
        let pyramid = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("height"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: HEIGHT_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let height_levels = (0..levels)
            .map(|l| {
                pyramid.create_view(&wgpu::TextureViewDescriptor {
                    base_mip_level: l,
                    mip_level_count: Some(1),
                    ..Default::default()
                })
            })
            .collect();

        Targets {
            size: (width, height),
            height: pyramid.create_view(&Default::default()),
            height_levels,
            grain_stub: stub.create_view(&Default::default()),
            albedo: make_as("albedo", width, height, ALBEDO_FORMAT),
            gbuffer: make_copyable("gbuffer", width, height),
            material: make_as("material", width, height, MATERIAL_FORMAT),
            emission: make("emission", width, height),
            aniso: make("aniso", width, height),
            layers: make("layers", width, height),
            lit: make("lit", width, height),
            shadow: make("shadow", width.div_ceil(2), height.div_ceil(2)),
            depth: device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("occluders"),
                    size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: DEPTH_FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                    view_formats: &[],
                })
                .create_view(&Default::default()),
            bloom,
            binds: [None, None],
        }
    }
}

/// The shader, with the constants it shares with the model prepended.
///
/// Three numbers have to be the same on both sides of this boundary or the CPU
/// reference and the renderer disagree: the dielectric F0 the specular term is
/// built on, and the two that shape the SDR tone curve. There was a fourth,
/// `LENS_REFLECTANCE`, and it is gone with the model that needed it — an
/// emitter has its own albedo now, so nothing has to invent one.
///
/// The frame uniform is here for the same reason and by the same route; see
/// [`globals_wgsl`].
///
/// Generating them from the Rust definitions makes drift impossible rather than
/// merely tested. The cost is that `shaders.wgsl` no longer compiles on its own
/// — a standalone `naga` run wants this preamble in front of it — which is said
/// at the top of that file.
fn shader_source() -> String {
    use fairlightui_core::output::{DESATURATION, START_COMPRESSION};
    use fairlightui_core::material::DIELECTRIC_F0;

    // `{:?}` on an f32 prints a literal that reads back to the same bits, which
    // is the whole point: an abbreviated decimal would reintroduce the drift.
    use fairlightui_core::output::SDR_EMISSION_ALLOWANCE;
    use fairlightui_core::texture::{
        DIMPLE_MEAN, DIMPLE_SLOPE, NOISE_GAIN, NOISE_SLOPE, OCTAVES, PEBBLE_GROOVE, PEBBLE_MEAN, PEBBLE_SCALE,
        PEBBLE_SLOPE, RELIEF_FINEST, TONE_FINEST,
    };
    const LAYER_ROWS: usize = LAYER_SLOTS * std::mem::size_of::<LayerEntry>() / 16;
    format!(
        "// Generated by `shader_source()` from fairlightui-core. Do not edit.\n\
         const SDR_EMISSION_ALLOWANCE: f32 = {SDR_EMISSION_ALLOWANCE:?};\n\
         const DIELECTRIC_F0: f32 = {DIELECTRIC_F0:?};\n\
         const TONE_START_COMPRESSION: f32 = {START_COMPRESSION:?};\n\
         const TONE_DESATURATION: f32 = {DESATURATION:?};\n\
         const LAYER_SLOTS: u32 = {LAYER_SLOTS}u;\n\
         const LAYER_ROWS: u32 = {LAYER_ROWS}u;\n\
         const TEXTURE_OCTAVES: u32 = {OCTAVES}u;\n\
         const TONE_FINEST: f32 = {TONE_FINEST:?};\n\
         const RELIEF_FINEST: f32 = {RELIEF_FINEST:?};\n\
         const NOISE_GAIN: f32 = {NOISE_GAIN:?};\n\
         const NOISE_SLOPE: f32 = {NOISE_SLOPE:?};\n\
         const DIMPLE_MEAN: f32 = {DIMPLE_MEAN:?};\n\
         const DIMPLE_SLOPE: f32 = {DIMPLE_SLOPE:?};\n\
         const PEBBLE_GROOVE: f32 = {PEBBLE_GROOVE:?};\n\
         const PEBBLE_MEAN: f32 = {PEBBLE_MEAN:?};\n\
         const PEBBLE_SCALE: f32 = {PEBBLE_SCALE:?};\n\
         const PEBBLE_SLOPE: f32 = {PEBBLE_SLOPE:?};\n\
         const CONTOUR_MINOR: f32 = {CONTOUR_MINOR:?};\n\
         const CONTOUR_MAJOR: f32 = {CONTOUR_MAJOR:?};\n\
         {}{}",
        globals_wgsl(),
        include_str!("shaders.wgsl")
    )
}

/// How many levels the elevation pyramid has: down to 1x1 along the shorter
/// side, and no further than occlusion ever reaches.
fn height_levels(width: u32, height: u32) -> u32 {
    (32 - width.min(height).max(1).leading_zeros()).min(9)
}

/// The rects in runs of draw order, each saying whether it writes emission.
///
/// Almost nothing in a frame makes light, yet every rect wrote the emission
/// target, eight bytes a pixel of zeros, and the bloom cut then read them
/// back. A rect that makes none and that no earlier emitter lies under
/// would blend a zero over the cleared zero, which changes nothing, so it
/// is drawn with a pipeline that leaves the target alone. Only the colour is
/// ever read from the target, and it is the alpha such a rect would still
/// have written.
///
/// Rects are drawn before anything else, so only earlier rects can lie
/// under one. Each is asked of the emitters' quads before it; past a few
/// hundred emitters every rect after writes rather than asking.
fn emission_runs(rects: &[Instance]) -> Vec<(std::ops::Range<u32>, bool)> {
    use damage::Drawn;
    const ASKED: usize = 256;
    let mut emitters: Vec<[f32; 4]> = Vec::new();
    let mut runs: Vec<(std::ops::Range<u32>, bool)> = Vec::new();
    for (i, r) in rects.iter().enumerate() {
        let q = r.quad();
        let makes = r.emission[..3].iter().chain(&r.border_emission[..3]).any(|&c| c != 0.0);
        let over = |e: &[f32; 4]| q[0] < e[2] && e[0] < q[2] && q[1] < e[3] && e[1] < q[3];
        let lit = makes || emitters.len() > ASKED || emitters.iter().any(over);
        if makes {
            emitters.push(q);
        }
        let i = i as u32;
        match runs.last_mut() {
            Some((run, was)) if *was == lit => run.end = i + 1,
            _ => runs.push((i..i + 1, lit)),
        }
    }
    runs
}

/// What `upload_geometry` built and uploaded.
struct Geometry {
    glyphs: Vec<GlyphInst>,
    fills: Vec<StrokeInst>,
    strokes: Vec<StrokeInst>,
    /// The curve texture's rows, as written.
    data: Vec<f32>,
    /// The curve texture, or `None` when there was nothing to put in it.
    bind: Option<wgpu::BindGroup>,
}

/// The highest elevation in a display list, and never below the plane, which
/// is what an uncovered pixel stands at.
fn height_max(list: &DisplayList) -> f32 {
    list.cmds
        .iter()
        .filter_map(|c| c.physical())
        .fold(0.0, |m, p| m.max(p.elevation).max(p.plane))
}

/// The lowest elevation anything in the frame reaches, in target pixels: zero,
/// the backdrop's, unless something is sunk below it.
fn height_min(list: &DisplayList) -> f32 {
    list.cmds
        .iter()
        .filter_map(|c| c.physical())
        .fold(0.0, |m, p| m.min(p.elevation).min(p.plane))
}

/// How many levels the bloom chain gets at this size.
///
/// Each level halves, and the chain stops before a level is small enough that
/// its tent filter reads most of the frame. Six is the cap.
fn bloom_levels(width: u32, height: u32) -> u32 {
    let (mut n, mut w, mut h) = (0, width, height);
    while n < 6 && w > 8 && h > 8 {
        w = (w / 2).max(1);
        h = (h / 2).max(1);
        n += 1;
    }
    n
}

/// The profile as the shader reads it: which shape, and its one number.
///
/// A cylinder's axis is in its kind and its number is the tangent of its rim
/// angle, zero for the vertical rim of a true cylinder.
///
/// A capped dome is a kind of its own rather than a sentinel in the parameter,
/// because the shader branches on the shape and the two domes are genuinely
/// different curves -- a half-ellipsoid and a power of `r/R`. The parameter it
/// carries is the *tangent* of the rim angle, since that is what the curve is
/// solved from and the shader would otherwise compute it per fragment.
fn profile_kind(p: Profile) -> (f32, f32) {
    match p {
        Profile::Flat => (0.0, 0.0),
        Profile::Dome(None) => (1.0, 0.0),
        Profile::Bevel(w) => (2.0, w),
        Profile::Groove(w) => (3.0, w),
        Profile::Dome(Some(radians)) => (4.0, radians.tan()),
        Profile::Cylinder(Axis::Horizontal, rim) => (5.0, rim.map_or(0.0, f32::tan)),
        Profile::Cylinder(Axis::Vertical, rim) => (6.0, rim.map_or(0.0, f32::tan)),
        Profile::Edge(_) => unreachable!("an edge profile's lanes come from `profile_lanes`"),
    }
}

/// The profile's kind and parameter as [`profile_kind`] gives them, except
/// that an edge profile's four sides go into `entries`, the curve texture's
/// entries after its glyph curves, and its parameter is the index of the first.
///
/// One entry per side, top, right, bottom, left: the side's [`EdgeShape`] in
/// pixels, resolved here against the rect and the rise because both are known
/// and the shader would otherwise resolve them per fragment. Then one for the
/// corners, top left, top right, bottom right, bottom left as `radius` runs:
/// each one's plateau radius, the larger of its two sides', and no more than
/// half the plateau's shorter side.
fn profile_lanes(physical: &Physical, rect: Rect, entries: &mut Vec<[f32; 4]>, base: usize) -> (f32, f32) {
    let Profile::Edge(sides) = physical.profile else {
        return profile_kind(physical.profile);
    };
    let first = base + entries.len();
    let rise = physical.elevation - physical.plane;
    let halves = [rect.h, rect.w, rect.h, rect.w].map(|v| v * 0.5);
    let mut depth = [0.0; 4];
    for (i, (side, half)) in sides.iter().zip(halves).enumerate() {
        let e = side.map_or(EdgeShape::NONE, |e| e.shape(half, rise));
        entries.push([e.cove, e.round, e.meet, e.tan]);
        depth[i] = e.cove + e.round;
    }
    let [top, right, bottom, left] = sides.map(|e| e.map_or(0.0, |e| e.plateau_radius));
    let room = ((rect.w - depth[1] - depth[3]).min(rect.h - depth[0] - depth[2]) * 0.5).max(0.0);
    entries.push([top.max(left), top.max(right), bottom.max(right), bottom.max(left)].map(|r| r.min(room)));
    // Exact as a float far past any texture the device would accept.
    (7.0, first as f32)
}

/// A rect's cuts as the curve texture holds them, four entries each: the
/// cut's outline as `[left, top, right, bottom]`, its radii in `radius`'s
/// order, the [`EdgeShape`] laid along it, in pixels, and its fillet and its
/// edge's plateau radius. A cut's edge is resolved against half the rect's
/// shorter side and the rect's rise.
///
/// # Panics
///
/// Past [`MAX_CUTS`], which is as many as the shader keeps at once.
fn cut_lanes(cuts: &[Cut], physical: &Physical, rect: Rect, entries: &mut Vec<[f32; 4]>) {
    assert!(cuts.len() <= MAX_CUTS, "a rect has {} cuts, and at most {MAX_CUTS} are drawn", cuts.len());
    let rise = physical.elevation - physical.plane;
    let half = rect.w.min(rect.h) * 0.5;
    for c in cuts {
        let e = c.edge.map_or(EdgeShape::NONE, |e| e.shape(half, rise));
        let plateau = c.edge.map_or(0.0, |e| e.plateau_radius);
        entries.push([c.rect.x, c.rect.y, c.rect.x + c.rect.w, c.rect.y + c.rect.h]);
        entries.push(radius_array(c.radius));
        entries.push([e.cove, e.round, e.meet, e.tan]);
        entries.push([c.fillet, plateau, 0.0, 0.0]);
    }
}

/// How many cuts one rect may have, which the shader's `MAX_CUTS` must match.
const MAX_CUTS: usize = fairlightui_core::relief::MAX_CARVES;

fn rgba(c: Color) -> [f32; 4] {
    [c.r, c.g, c.b, c.a]
}

/// An emission for an instance slot: rgb, since light has no alpha --
/// coverage is carried by the primitive that makes it -- and in the spare
/// lane a rect face's [`Layers`] slot, since the rect instance is at the
/// varying limit and this lane was the one unused, or a glyph's or path's
/// texture seed.
fn lit_slot(c: Color, slot: f32) -> [f32; 4] {
    [c.r, c.g, c.b, slot]
}

/// How many distinct sets of coat, sheen and texture a frame may hold: one
/// per material, which is as many as there can be.
const LAYER_SLOTS: usize = MaterialTable::CAPACITY;

/// The coats and sheens of a frame's materials, each distinct one once: what
/// the `layers` uniform holds and an instance's slot indexes.
///
/// **Why a lookup, when a material's other numbers ride on the instance.**
/// The rect instance carries two surfaces and is at the limit on what a vertex
/// stage may hand a fragment stage, so a coat's roughness and a sheen's two
/// numbers, times two surfaces, had nowhere to go. One slot per surface does.
///
/// **Why it is not the [`MaterialId`](fairlightui_core::material::MaterialId).**
/// The slot is found by the numbers, so two materials layered alike share one,
/// and an instance still changes only when what it draws does --
/// `an_instance_carries_a_materials_numbers_and_not_its_id` holds. And the slot
/// stops at the fragment shader, which writes what it looked up: a slot is an
/// index too, and an index cannot be blended at an edge.
///
/// It holds the frame's table too, since every builder that takes a slot
/// also reads the numbers that ride on the instance, so the two travel as one.
///
/// A material's texture is here too, for the same reason and with room to
/// spare: three rows of four per slot is 12 KB for the table, inside the 16 KB
/// a uniform binding is promised.
struct Layers<'a> {
    table: &'a MaterialTable,
    /// Device pixels per logical pixel, which a texture's lengths are
    /// multiplied by; see [`DisplayList::scale`].
    unit: f32,
    slots: Vec<LayerEntry>,
}

/// One slot of the frame's [`Layers`], as the shader's `layer_table` holds it.
///
/// Row 0 is `(clearcoat, clearcoat_roughness, sheen, sheen_roughness)`. Rows 1
/// and 2 are the texture, `(kind, cell, relief, tone)` and `(gloss, stretch,
/// detail, seed)`, its lengths in device pixels. `kind` is 0 for none, 1 for
/// noise, 2 and 3 for streaks along a linear and a radial grain, 4 for
/// dimples and 5 for pebbles; the
/// grain's angle and centre are per primitive and ride on the instance. On a
/// radial grain `stretch` is already the whole number of cells around the
/// centre, which the shader would otherwise round per fragment.
type LayerEntry = [[f32; 4]; 3];

/// A texture as rows 1 and 2 of a [`LayerEntry`].
fn texture_rows(t: &Texture, grain: Grain, unit: f32) -> [[f32; 4]; 2] {
    let (kind, stretch) = match (t.pattern, grain) {
        (Pattern::None, _) => return [[0.0; 4]; 2],
        (Pattern::Noise, _) => (1.0, t.stretch),
        (Pattern::Streaks, Grain::Linear(_)) => (2.0, t.stretch),
        (Pattern::Streaks, Grain::Radial) => (3.0, texture::radial_cells(t.stretch)),
        (Pattern::Dimples, _) => (4.0, t.stretch),
        (Pattern::Pebbles, _) => (5.0, t.stretch),
    };
    [
        [kind, t.scale * unit, t.relief * unit, t.tone],
        // As a float, which is exact for the 24 bits a seed keeps.
        [t.gloss, stretch, t.detail, (t.seed & texture::SEED_MASK) as f32],
    ]
}

impl<'a> Layers<'a> {
    fn new(table: &'a MaterialTable, unit: f32) -> Self {
        Layers { table, unit, slots: Vec::new() }
    }

    fn get(&self, id: MaterialId) -> &'a Material {
        self.table.get(id)
    }

    /// A material's numbers, resolved here rather than in the shader, and its
    /// slot for what would not fit on the instance.
    ///
    /// The G-buffer used to carry the `MaterialId` and the shader looked it up.
    /// **An index cannot survive being blended**, and the G-buffer is
    /// alpha-blended like any other target, so a partly covered edge between two
    /// materials was shaded with whatever happened to sit at the id between them --
    /// a metal, in the case that made it visible, which turned the rim of a rubber
    /// dome near black. These three interpolate, so an edge is now a surface part
    /// way between its neighbours rather than a third, unrelated one.
    ///
    /// The 256-entry uniform it retired came back as these layers, keyed by
    /// the numbers rather than the id, for the reason given on the type.
    /// Nothing downstream of here reads a `MaterialId`.
    fn material(&mut self, id: MaterialId) -> (f32, f32, f32, f32) {
        let m = self.get(id);
        (m.roughness, m.metallic, m.specular, self.slot(m))
    }

    /// The slot for `m`'s layering, taking a new one if no material before it
    /// was layered alike. As an `f32`, which is how an instance carries it;
    /// every slot is an integer well inside its range.
    fn slot(&mut self, m: &Material) -> f32 {
        let [t1, t2] = texture_rows(&m.texture, m.grain, self.unit);
        let entry = [[m.clearcoat, m.clearcoat_roughness, m.sheen, m.sheen_roughness], t1, t2];
        let bits = |e: &LayerEntry| e.map(|row| row.map(f32::to_bits));
        let i = match self.slots.iter().position(|e| bits(e) == bits(&entry)) {
            Some(i) => i,
            None => {
                assert!(self.slots.len() < LAYER_SLOTS, "more layerings than materials");
                self.slots.push(entry);
                self.slots.len() - 1
            }
        };
        i as f32
    }
}


/// The split sum's table as a texture: scale and bias, `n_dot_v` across and
/// roughness down, as `fairlightui_core::lighting::dfg` lays it out, and the
/// sheen's albedo in the third channel over the same square, from
/// `sheen_table`.
fn dfg_texture(device: &wgpu::Device, queue: &wgpu::Queue) -> wgpu::TextureView {
    use fairlightui_core::lighting::{DFG_SIZE, dfg, sheen_table};
    let texels: Vec<[f32; 4]> =
        dfg().iter().zip(sheen_table()).map(|(d, &e)| [d[0], d[1], e, 0.0]).collect();
    let size = wgpu::Extent3d { width: DFG_SIZE as u32, height: DFG_SIZE as u32, depth_or_array_layers: 1 };
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("dfg"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba32Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        tex.as_image_copy(),
        bytemuck::cast_slice(&texels),
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(16 * DFG_SIZE as u32), rows_per_image: None },
        size,
    );
    tex.create_view(&Default::default())
}

/// A material's grain packed for the shader's `grain_vector`.
///
/// `(strength, angle, centre x, centre y)`, and **the sign of the strength
/// selects the mode**: positive is a fixed direction at `angle`, negative is
/// radial about the centre. One attribute rather than two, and the sign is the
/// one bit that distinguishes them, so nothing has to be packed into a channel
/// that also carries a magnitude.
///
/// The centre is in screen space and comes from the primitive's *own* rect, not
/// from whatever quad the instance happens to cover. That matters for strokes:
/// a stroked path is split into bands, and resolving a radial grain about each
/// band's quad would restart the pattern at every band boundary.
fn grain_of(m: &Material, centre: (f32, f32)) -> [f32; 4] {
    let strength = m.anisotropy.clamp(0.0, 1.0);
    match m.grain {
        Grain::Linear(angle) => [strength, angle, 0.0, 0.0],
        Grain::Radial => [-strength, 0.0, centre.0, centre.1],
    }
}

/// The centre of a rect, which is where a radial grain turns about.
fn centre_of(r: Rect) -> (f32, f32) {
    (r.x + r.w * 0.5, r.y + r.h * 0.5)
}

/// Turn a display list into rect instances, and what they index in the curve
/// texture, to be numbered from `col_base`: the columns of every series among
/// them as `[left, top, right, bottom]`, and the sides of every edge profile.
///
/// Clip regions are honoured by intersecting rectangles rather than by a
/// scissor stack: a rect is the only primitive here, so the cheap thing is
/// also the correct thing. Text and paths have builders of their own.
fn build_instances(
    list: &DisplayList,
    col_base: usize,
    layers: &mut Layers,
) -> (Vec<Instance>, Vec<[f32; 4]>) {
    let mut out = Vec::with_capacity(list.cmds.len());
    let mut columns = Vec::new();
    let mut clip: Vec<Rect> = Vec::new();
    let unbounded = Rect::new(f32::MIN / 4.0, f32::MIN / 4.0, f32::MAX / 2.0, f32::MAX / 2.0);

    for cmd in &list.cmds {
        match cmd {
            Cmd::PushClip(r) => {
                let next = clip.last().map_or(*r, |c| c.intersect(r));
                clip.push(next);
            }
            Cmd::PopClip => {
                clip.pop();
            }
            // The list is drawn where it is: a host that scrolls has moved it.
            Cmd::Scroll(_) | Cmd::EndScroll => {}
            Cmd::Rect { rect, radius, finish, border, physical, cuts, .. } => {
                let region = clip.last().copied().unwrap_or(unbounded);
                if region.intersect(rect).is_empty() {
                    continue;
                }
                let profile = profile_lanes(physical, *rect, &mut columns, col_base);
                let mut inst = rect_instance(*rect, *radius, finish, *border, physical, profile, region, layers);
                if !cuts.is_empty() {
                    // The series' two lanes, a rect being no series: a
                    // negative count is how many cuts there are.
                    inst.seed[2] = (col_base + columns.len()) as f32;
                    inst.seed[3] = -(cuts.len() as f32);
                    cut_lanes(cuts, physical, *rect, &mut columns);
                }
                out.push(inst);
            }
            Cmd::Columns { rect, values, finish, physical, .. } => {
                // Expanded here, not at flatten, because the count depends on
                // device pixels and the fit has already been applied. A zoomed
                // series therefore gains columns rather than widening them,
                // exactly as a zoomed path gains segments.
                //
                // One instance over the series' box, with the columns in the
                // curve texture for the fragment to find its own in. Drawn as
                // a rect per column, every term that is laid out over a box --
                // a gradient, a texture, a radial grain's centre, a profile --
                // started again in every column.
                let region = clip.last().copied().unwrap_or(unbounded);
                if region.intersect(rect).is_empty() {
                    continue;
                }
                let first = col_base + columns.len();
                columns.extend(column_rects(*rect, values).map(|r| [r.x, r.y, r.x + r.w, r.y + r.h]));
                let count = col_base + columns.len() - first;
                if count == 0 {
                    continue;
                }
                let profile = profile_lanes(physical, *rect, &mut columns, col_base);
                let mut inst = rect_instance(*rect, Corners::ZERO, finish, None, physical, profile, region, layers);
                // Exact as floats far past any texture the device would accept.
                inst.seed[2] = first as f32;
                inst.seed[3] = count as f32;
                out.push(inst);
            }
            Cmd::Text { .. } | Cmd::Path { .. } => {}
        }
    }
    (out, columns)
}

/// A brush as an instance carries it: the colour it starts from, the colour
/// it runs to, and the direction it runs in, zero for a solid.
///
/// The direction is CSS's, 0 pointing up and 90 right, and the colours span
/// the box of the command that paints with it, as a texture is anchored to.
fn brush_lanes(b: Brush) -> ([f32; 4], [f32; 4], [f32; 2]) {
    match b {
        Brush::Solid(c) => (rgba(c), rgba(c), [0.0, 0.0]),
        Brush::Linear { angle_deg, from, to } => {
            let a = angle_deg.to_radians();
            (rgba(from), rgba(to), [a.sin(), -a.cos()])
        }
    }
}

/// How many glyph curves open the curve texture, which is where a series'
/// columns and a path's segments are numbered from.
fn glyph_curves(frame: &Frame<'_>) -> usize {
    frame.glyphs.curves.len()
}

/// One rounded-rect instance. Shared so a column series produces exactly what
/// an ordinary rect does rather than a near-copy that can drift from it.
///
/// A bordered rect is *one* instance with two finishes: the band is resolved
/// per fragment from the same signed distance that antialiases the outline, so
/// splitting it into a second instance would mean drawing the shape twice and
/// blending the seam. That is why the border's three terms ride along here
/// rather than being another draw.
// The border's terms and the region ride along, as said above, rather than
// being another draw, which is what makes this many.
#[allow(clippy::too_many_arguments)]
fn rect_instance(
    rect: Rect,
    radius: Corners,
    finish: &Finish,
    border: Option<Border>,
    physical: &Physical,
    (kind, param): (f32, f32),
    region: Rect,
    layers: &mut Layers,
) -> Instance {
    let (roughness, metallic, specular, slot) = layers.material(finish.material);
    let grain = grain_of(layers.get(finish.material), centre_of(rect));
    let (color_a, color_b, grad_dir) = brush_lanes(finish.albedo);
    // The band's own surface, or the face's again where there is no band.
    let band = border.map(|b| b.finish).unwrap_or(*finish);
    // An angle rather than a direction, since one lane is what is left; the
    // vertex stage turns it into one.
    let (band_from, band_to, band_angle) = match band.albedo {
        Brush::Solid(c) => (rgba(c), rgba(c), 0.0),
        Brush::Linear { angle_deg, from, to } => (rgba(from), rgba(to), angle_deg.to_radians()),
    };
    let (b_roughness, b_metallic, b_specular, b_slot) = layers.material(band.material);
    let band_grain = grain_of(layers.get(band.material), centre_of(rect));
    Instance {
        rect: [rect.x, rect.y, rect.w, rect.h],
        radius: radius_array(radius),
        face: pack_unorm16(color_a, color_b),
        // `z` is the band's layers slot. It was a flag saying whether the fill
        // was a gradient, which the direction already says, and the instance
        // is at the varying limit with nowhere else to put it.
        grad: [grad_dir[0], grad_dir[1], b_slot, border.map_or(0.0, |b| b.width)],
        border_color: band_from,
        // `surface.z` carried a second copy of `dim`, which the rect shader has
        // never read -- it takes dim from `misc.y`. The profile's other height
        // goes there rather than growing the instance.
        surface: [physical.elevation, roughness, physical.plane, kind],
        misc: [param, physical.dim, metallic, specular],
        grain,
        clip: [region.x, region.y, region.w, region.h],
        emission: lit_slot(finish.emission, slot),
        border_emission: [band.emission.r, band.emission.g, band.emission.b, band_grain[1]],
        border_material: [b_roughness, b_metallic, b_specular, band_grain[0]],
        border_to: band_to,
        // Exact as a float: `SEED_BITS` is the mantissa's width.
        seed: [physical.seed as f32, band_angle, 0.0, 0.0],
    }
}

/// What every glyph of one text command shares: the clip, and the lanes of a
/// [`GlyphInst`] that describe its surface.
#[derive(Clone, Copy)]
struct TextPaint {
    region: Rect,
    color: [f32; 4],
    color_b: [f32; 4],
    grad: [f32; 4],
    surface: [f32; 4],
    material: [f32; 4],
    grain: [f32; 4],
    emission: [f32; 4],
}

/// Glyph instances, resolved against the clip in force for each text command.
fn build_glyphs(
    list: &DisplayList,
    atlas: &GlyphAtlas,
    layers: &mut Layers,
) -> Vec<GlyphInst> {
    // Clip and paint per text command, walked the same way as the rects.
    let mut per_cmd: Vec<Option<TextPaint>> = vec![None; list.cmds.len()];
    let mut clip: Vec<Rect> = Vec::new();
    let unbounded =
        Rect::new(f32::MIN / 4.0, f32::MIN / 4.0, f32::MAX / 2.0, f32::MAX / 2.0);
    for (i, cmd) in list.cmds.iter().enumerate() {
        match cmd {
            Cmd::PushClip(r) => {
                let next = clip.last().map_or(*r, |c| c.intersect(r));
                clip.push(next);
            }
            Cmd::PopClip => {
                clip.pop();
            }
            Cmd::Text { rect, finish, physical, .. } => {
                let region = clip.last().copied().unwrap_or(unbounded);
                let (roughness, metallic, specular, slot) = layers.material(finish.material);
                let (color, color_b, dir) = brush_lanes(finish.albedo);
                per_cmd[i] = Some(TextPaint {
                    region,
                    color,
                    color_b,
                    // A gradient spans the command's box, as the texture does,
                    // so a label is one surface rather than a gradient a glyph.
                    grad: [dir[0], dir[1], rect.w, rect.h],
                    // The two spare lanes carry the texture's anchor: the
                    // command's corner, so a label's glyphs share one
                    // pattern and it moves with them.
                    surface: [physical.elevation, roughness, physical.dim, rect.x],
                    material: [metallic, specular, slot, rect.y],
                    grain: grain_of(layers.get(finish.material), centre_of(*rect)),
                    emission: lit_slot(finish.emission, physical.seed as f32),
                });
            }
            _ => {}
        }
    }

    let mut out = Vec::with_capacity(atlas.placements.len());
    for g in &atlas.placements {
        let Some(Some(paint)) = per_cmd.get(g.cmd as usize).copied() else {
            continue;
        };
        let region = paint.region;
        if g.curve_count == 0 {
            continue;
        }
        // The glyph's em-space bounds, in screen pixels, padded by a pixel so
        // antialiasing at the outline has somewhere to fall off.
        let s = g.font_size;
        let pad = 1.0;
        let x0 = g.origin[0] + g.bounds[0] * s - pad;
        let x1 = g.origin[0] + g.bounds[2] * s + pad;
        // Font y grows up, screen y grows down.
        let y0 = g.origin[1] - g.bounds[3] * s - pad;
        let y1 = g.origin[1] - g.bounds[1] * s + pad;
        let rect = Rect::new(x0, y0, x1 - x0, y1 - y0);
        if region.intersect(&rect).is_empty() {
            continue;
        }
        // A layer's own alpha is coverage within the picture, and the text's
        // alpha still fades the whole of it. A layer is painted in its own
        // colour, so the text's gradient does not reach it.
        let (color, color_b, grad) = match g.color {
            Some(c) => {
                let c = [c.r, c.g, c.b, c.a * paint.color[3]];
                (c, c, [0.0, 0.0, paint.grad[2], paint.grad[3]])
            }
            None => (paint.color, paint.color_b, paint.grad),
        };
        out.push(GlyphInst {
            rect: [rect.x, rect.y, rect.w, rect.h],
            origin: [g.origin[0], g.origin[1], s, 0.0],
            range: [g.first_curve as f32, g.curve_count as f32, 0.0, 0.0],
            color,
            surface: paint.surface,
            clip: [region.x, region.y, region.w, region.h],
            material: paint.material,
            grain: paint.grain,
            emission: paint.emission,
            color_b,
            grad,
        });
    }
    out
}

/// Stroke instances, plus the flattened segments they index into.
///
/// Flattening happens here rather than in the display list because the
/// tolerance is in device pixels, and by this point the fit has been applied --
/// so a zoomed path is subdivided further instead of being magnified.
fn build_strokes(
    list: &DisplayList,
    seg_base: usize,
    layers: &mut Layers,
) -> (Vec<StrokeInst>, Vec<StrokeInst>, Vec<Seg>) {
    let mut out = Vec::new();
    let mut fills = Vec::new();
    let mut segs: Vec<Seg> = Vec::new();
    let mut bands: Vec<Band> = Vec::new();
    let mut clip: Vec<Rect> = Vec::new();
    let unbounded = Rect::new(f32::MIN / 4.0, f32::MIN / 4.0, f32::MAX / 2.0, f32::MAX / 2.0);

    for cmd in &list.cmds {
        match cmd {
            Cmd::PushClip(r) => {
                let next = clip.last().map_or(*r, |c| c.intersect(r));
                clip.push(next);
            }
            Cmd::PopClip => {
                clip.pop();
            }
            Cmd::Path { rect, cmds, fill, stroke, physical, .. } => {
                let region = clip.last().copied().unwrap_or(unbounded);
                let polys = path::flatten(cmds, *rect, path::TOLERANCE);
                // The interior and the outline are two surfaces and two
                // instances, so each reads its own finish and the pairing
                // costs nothing. The anchor is the path's corner, as a
                // label's is; see `build_glyphs`.
                // So is the box a gradient spans.
                let mut shading = |fin: &Finish, quad: Rect, range: [f32; 4]| {
                    let (roughness, metallic, specular, slot) = layers.material(fin.material);
                    let (color, color_b, dir) = brush_lanes(fin.albedo);
                    StrokeInst {
                        rect: [quad.x, quad.y, quad.w, quad.h],
                        range,
                        color,
                        surface: [physical.elevation, roughness, physical.dim, rect.x],
                        clip: [region.x, region.y, region.w, region.h],
                        material: [metallic, specular, slot, rect.y],
                        grain: grain_of(layers.get(fin.material), centre_of(*rect)),
                        emission: lit_slot(fin.emission, physical.seed as f32),
                        color_b,
                        grad: [dir[0], dir[1], rect.w, rect.h],
                    }
                };

                if let Some(fin) = fill {
                    // Filled first: a shape is filled and then stroked, and the
                    // stroke pass runs after this one.
                    let closed = path::fill_segments(&polys);
                    if let Some(quad) = segment_bounds(&closed, 1.0)
                        && !region.intersect(&quad).is_empty()
                    {
                        let range = [(seg_base + segs.len()) as f32, closed.len() as f32, 0.0, 0.0];
                        fills.push(shading(fin, quad, range));
                        segs.extend(closed.iter().map(|s| seg(*s, None, None)));
                    }
                }

                let Some(stroke) = stroke else { continue };
                let half = (stroke.width * 0.5).max(0.5);
                let these: Vec<Seg> = path::stroke_segments(&polys, stroke.cap, half)
                    .into_iter()
                    .map(|s| seg(s.line, s.start, s.end))
                    .collect();
                if these.is_empty() {
                    continue;
                }
                let pad = half + 1.0;
                let Some(quad) = segment_bounds(&these, pad) else { continue };
                if region.intersect(&quad).is_empty() {
                    continue;
                }
                band_stroke(&these, quad, pad, &mut segs, &mut bands);
                for &(band, first, count) in &bands {
                    if region.intersect(&band).is_empty() {
                        continue;
                    }
                    let cut = segs[first..first + count].iter().any(cuts);
                    let range = [(seg_base + first) as f32, count as f32, half, if cut { 1.0 } else { 0.0 }];
                    out.push(shading(&stroke.finish, band, range));
                }
            }
            _ => {}
        }
    }
    (out, fills, segs)
}

/// A segment as the shader reads it: the line, then the cap cuts at the
/// run's start and end, each as the angle of its outward normal and its
/// offset along that normal. Two texels in the curve texture.
type Seg = [f32; 8];

/// A cut that never cuts: a line at infinity.
const NO_CUT: [f32; 2] = [0.0, 1e30];

fn seg(line: [f32; 4], start: Option<path::Cut>, end: Option<path::Cut>) -> Seg {
    let cut = |c: Option<path::Cut>| {
        c.map_or(NO_CUT, |c| [c.out.y.atan2(c.out.x), c.at.x * c.out.x + c.at.y * c.out.y])
    };
    let (s, e) = (cut(start), cut(end));
    [line[0], line[1], line[2], line[3], s[0], s[1], e[0], e[1]]
}

/// Whether a segment carries either of its run's cuts.
fn cuts(s: &Seg) -> bool {
    s[5] != NO_CUT[1] || s[7] != NO_CUT[1]
}

/// The box a set of segments occupies, grown by `pad` for the antialiasing
/// falloff. `None` when there are no segments to bound.
///
/// Taken from the segments rather than the node's rect because a path need not
/// fill its viewbox, and a fat stroke can spill past it.
fn segment_bounds<const N: usize>(these: &[[f32; N]], pad: f32) -> Option<Rect> {
    if these.is_empty() {
        return None;
    }
    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
    for s in these {
        for (x, y) in [(s[0], s[1]), (s[2], s[3])] {
            b[0] = b[0].min(x);
            b[1] = b[1].min(y);
            b[2] = b[2].max(x);
            b[3] = b[3].max(y);
        }
    }
    Some(Rect::new(b[0] - pad, b[1] - pad, (b[2] - b[0]) + pad * 2.0, (b[3] - b[1]) + pad * 2.0))
}

/// Segments a band aims to hold.
///
/// Chosen on weak evidence: with banding, `stroke_cost` measures a stroke as
/// flat in segment count from 128 to 4096, and 8 was within noise of 32
/// either way. Finer bands duplicate every segment near a boundary into both
/// neighbours, and `band_stroke` never makes a band narrower than four pads.
const BAND_TARGET: usize = 32;

/// Below this a path is one band. A knob pointer is one segment, and the
/// bookkeeping would cost more than the loop it saves.
const BAND_MIN_SEGMENTS: usize = 64;

const MAX_BANDS: usize = 256;

/// A band: the quad to draw, and the slice of the segment buffer it loops.
type Band = (Rect, usize, usize);

/// Split a stroke into bands, each drawn as its own quad over its own segments.
///
/// `stroke_fs` knows nothing of bands: it loops the range it is given, which is
/// a slice of the path rather than all of it, over a quad that is a slice of
/// the bounding box rather than all of it. So the win is
/// on both terms of `area x segments` at once, and there is no band lookup in
/// the shader and no divergence — every fragment in a quad loops the same list.
///
/// **The cull is exact, not approximate.** A distance query is local: a segment
/// further than `pad` cannot affect coverage, so a band that holds every segment
/// within `pad` of it produces the same picture as one holding all of them.
/// That is what separates this from Slug's bands, which serve a winding query
/// whose ray runs to infinity and so must be perpendicular to it.
///
/// Bands tile the quad exactly, so no fragment is shaded twice and the
/// no-double-blend property that `a_join_does_not_darken_where_segments_meet`
/// pins is untouched.
///
/// A segment's first four lanes are its line; the rest travel with it.
fn band_stroke<const N: usize>(
    these: &[[f32; N]],
    quad: Rect,
    pad: f32,
    segs: &mut Vec<[f32; N]>,
    out: &mut Vec<Band>,
) {
    out.clear();

    // Band along the longer axis. A waveform, an EQ curve and an envelope are
    // all wide and short, and splitting the long axis is what separates their
    // segments; a shape monotone on neither axis measures near-isotropic, so a
    // shape heuristic is enough and trying both would cost more than it saves.
    let axis = usize::from(quad.h > quad.w);
    let (origin, span) = if axis == 0 { (quad.x, quad.w) } else { (quad.y, quad.h) };

    // A band narrower than a few stroke widths stops paying, because every
    // segment near a boundary lands in both neighbours.
    let by_width = (span / (4.0 * pad).max(1.0)) as usize;
    let n = (these.len() / BAND_TARGET).min(by_width).clamp(1, MAX_BANDS);

    if n == 1 || these.len() < BAND_MIN_SEGMENTS {
        let first = segs.len();
        segs.extend_from_slice(these);
        out.push((quad, first, these.len()));
        return;
    }

    // Edges computed from the fraction so the last one lands exactly on the far
    // side: bands that did not quite meet would leave unshaded seams.
    let edge = |k: usize| origin + span * (k as f32 / n as f32);
    let band_of = |v: f32| {
        (((v - origin) / span * n as f32).floor().max(0.0) as usize).min(n - 1)
    };
    let range_of = |s: &[f32; N]| {
        let (a, b) = (s[axis], s[axis + 2]);
        (band_of(a.min(b) - pad), band_of(a.max(b) + pad))
    };

    // Counting sort: one pass to size the bands, one to fill them. Visiting
    // every band for every segment would be O(bands x segments), which at 256
    // bands and 4096 segments is a million tests in the frame budget.
    let mut counts = vec![0usize; n + 1];
    for s in these {
        let (lo, hi) = range_of(s);
        for c in counts.iter_mut().take(hi + 1).skip(lo) {
            *c += 1;
        }
    }
    let base = segs.len();
    let mut offset = base;
    let mut starts = Vec::with_capacity(n + 1);
    for c in counts.iter().take(n) {
        starts.push(offset);
        offset += c;
    }
    starts.push(offset);
    segs.resize(offset, [0.0; N]);

    // Cross-axis extent per band, so a band's quad is only as tall as the part
    // of the stroke it holds. For a curve that is a function of x this is most
    // of the win: the covered area collapses to the ribbon itself.
    let mut lo_c = vec![f32::MAX; n];
    let mut hi_c = vec![f32::MIN; n];
    let mut cursor: Vec<usize> = starts[..n].to_vec();
    let cross = axis ^ 1;
    for s in these {
        let (lo, hi) = range_of(s);
        let (c0, c1) = (s[cross].min(s[cross + 2]), s[cross].max(s[cross + 2]));
        for b in lo..=hi {
            segs[cursor[b]] = *s;
            cursor[b] += 1;
            lo_c[b] = lo_c[b].min(c0);
            hi_c[b] = hi_c[b].max(c1);
        }
    }

    for b in 0..n {
        let count = starts[b + 1] - starts[b];
        if count == 0 {
            // A gap in the path costs nothing at all, which the single-quad
            // form could not express.
            continue;
        }
        let (a0, a1) = (edge(b), edge(b + 1));
        let (c0, c1) = (lo_c[b] - pad, hi_c[b] + pad);
        let rect = if axis == 0 {
            Rect::new(a0, c0, a1 - a0, c1 - c0)
        } else {
            Rect::new(c0, a0, c1 - c0, a1 - a0)
        };
        out.push((rect, starts[b], count));
    }
}

fn radius_array(c: Corners) -> [f32; 4] {
    [c.tl, c.tr, c.br, c.bl]
}

/// How long one wait for the GPU lasts before it is asked again; see
/// [`wait_for_gpu`].
const GPU_WAIT_SLICE: std::time::Duration = std::time::Duration::from_secs(1);

/// Wait until the GPU has finished `submission`, or everything submitted,
/// for as long as that takes.
///
/// In slices, each retried on a timeout, rather than as one wait with no
/// timeout: wgpu hands Vulkan "no timeout" as `UINT64_MAX` nanoseconds, and
/// a PowerVR DXT-48-1536's driver answered that with `VK_TIMEOUT`, about a
/// tenth of a second into a frame that, drawn without waiting for it, came
/// out. On a driver that gets the unbounded wait right this is the same
/// wait.
///
/// It panics on the web rather than spinning: a WebGL fence is signalled only
/// once the page yields, so the wait would never end, and the page would hang.
fn wait_for_gpu(device: &wgpu::Device, submission: Option<wgpu::SubmissionIndex>) {
    if cfg!(target_arch = "wasm32") {
        panic!("waiting for the GPU cannot finish on the web");
    }
    loop {
        let wait = wgpu::PollType::Wait { submission_index: submission.clone(), timeout: Some(GPU_WAIT_SLICE) };
        match device.poll(wait) {
            Ok(_) => return,
            Err(wgpu::PollError::Timeout) => continue,
            Err(e) => panic!("waiting for the GPU: {e}"),
        }
    }
}

/// Where a frame's time went on the way to the GPU, summed over every frame
/// rendered since it was last taken. See [`Renderer::measure`].
#[derive(Clone, Debug, Default)]
pub struct Timing {
    /// Frames rendered, counting a scene and a sidebar drawn over it as two.
    pub frames: u32,
    /// Building the rect instances and writing them and the globals.
    pub instances: std::time::Duration,
    /// Glyph, stroke, fill and column geometry, built and written.
    pub geometry: std::time::Duration,
    /// Recording the passes.
    pub encode: std::time::Duration,
    /// Submitting them, which is also when the frame's buffer and texture
    /// writes are staged and flushed.
    pub submit: std::time::Duration,
    /// From submitting to the GPU having finished, waited for.
    pub gpu: std::time::Duration,
    /// The GPU's own time in each kind of pass, from timestamps written at
    /// either end of it, by the pass's label: `height` and `bloom` are a
    /// chain of passes each, summed. Empty where the adapter has no
    /// timestamps.
    pub passes: Vec<(&'static str, std::time::Duration)>,
}

/// How many timestamps a frame can write: two a pass.
const STAMPS: u32 = 128;

/// The occluders' depth: a rect's index times 2^-24, exact in a 32-bit
/// float for every index below 2^24.
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;

/// Where measuring writes and reads back each pass's timestamps.
struct Stamps {
    set: wgpu::QuerySet,
    resolved: wgpu::Buffer,
    readback: wgpu::Buffer,
}

/// A GPU device plus the pipelines, reusable across frames and targets.
pub struct Renderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    /// Summed while measuring; see [`Renderer::measure`].
    timing: Option<Timing>,
    /// Made when measuring starts, if the device has timestamps.
    stamps: Option<Stamps>,
    globals: wgpu::Buffer,
    instances: wgpu::Buffer,
    instance_capacity: u64,
    globals_layout: wgpu::BindGroupLayout,
    tex_layout: wgpu::BindGroupLayout,
    /// The split sum's table, `fairlightui_core::lighting::dfg`, and the
    /// sheen's, `sheen_table`, uploaded once.
    dfg: wgpu::TextureView,
    /// The frame's [`Layers`], [`LAYER_SLOTS`] of them, rewritten every frame.
    layers: wgpu::Buffer,
    globals_bind: wgpu::BindGroup,
    sampler: wgpu::Sampler,
    /// Recent frames' attachments, most recent first, kept for reuse at the
    /// same size. At most [`TARGET_SIZES`].
    targets: Vec<Targets>,
    rect_pipeline: wgpu::RenderPipeline,
    /// The layers pass: the same instances, the same coverage, and two
    /// attachments, the grain and the coat and sheen.
    ///
    /// Four of them because a fragment shader's outputs are fixed by its return
    /// type, so a pass with a different attachment set needs its own entry
    /// points. The coverage each one needs is factored in the shader rather
    /// than copied -- see `rect_alpha` and friends.
    rect_grain_pipeline: wgpu::RenderPipeline,
    /// The rect pipeline writing no emission, for rects that make no light
    /// and lie over none; see [`emission_runs`]. `None` where the device
    /// cannot mask one target alone, as WebGL2 cannot.
    dark_rect_pipeline: Option<wgpu::RenderPipeline>,
    /// Writes each opaque rect's index over where it covers whole, so that
    /// the rect passes skip what a later rect hides. See `occluder_vs`.
    occluder_pipeline: wgpu::RenderPipeline,
    /// Whether the occluders are drawn; off, every fragment is shaded, as
    /// before they were. For tests: see [`Renderer::set_occlusion`].
    occlusion: bool,
    clear_rects_pipeline: wgpu::RenderPipeline,
    clear_grain_pipeline: wgpu::RenderPipeline,
    glyph_grain_pipeline: wgpu::RenderPipeline,
    stroke_grain_pipeline: wgpu::RenderPipeline,
    fill_grain_pipeline: wgpu::RenderPipeline,
    glyph_pipeline: wgpu::RenderPipeline,
    glyph_instances: wgpu::Buffer,
    glyph_capacity: u64,
    stroke_pipeline: wgpu::RenderPipeline,
    /// Same vertex stage and instance layout as the stroke pipeline; only the
    /// fragment stage differs, winding instead of distance.
    fill_pipeline: wgpu::RenderPipeline,
    stroke_instances: wgpu::Buffer,
    stroke_capacity: u64,
    curve_layout: wgpu::BindGroupLayout,
    /// The curve texture, its height in rows, and the bind group that reads
    /// it: kept and written into, and made again only when a frame needs more
    /// rows than it has. See `upload_geometry`.
    curves: Option<(wgpu::Texture, u32, wgpu::BindGroup)>,
    /// Group 2 for a frame that put nothing in the curve texture.
    curve_stub: wgpu::BindGroup,
    empty_bind: wgpu::BindGroup,
    deferred_pipeline: wgpu::RenderPipeline,
    /// Marches for the key's visibility at half resolution; see `shadow_fs`.
    shadow_pipeline: wgpu::RenderPipeline,
    /// Whether the key's visibility is marched at half resolution and
    /// upsampled, or for every pixel; `None` decides by the frame's scale.
    /// See [`Renderer::set_half_shadows`].
    half_shadows: Option<bool>,
    bloom_cut_pipeline: wgpu::RenderPipeline,
    bloom_down_pipeline: wgpu::RenderPipeline,
    /// The elevation field copied out of the G-buffer, to be halved.
    height_pipeline: wgpu::RenderPipeline,
    /// Each level of the elevation pyramid from the one below: averaged and
    /// highest. See `height_down_fs`.
    height_down_pipeline: wgpu::RenderPipeline,
    bloom_up_pipeline: wgpu::RenderPipeline,
    output_pipelines: Vec<(wgpu::TextureFormat, Compose, wgpu::RenderPipeline)>,
    shader: wgpu::ShaderModule,
    /// Pixel mode's pipeline and its 1:1 frame. See [`Renderer::render_magnified`].
    magnify: pixels::Cache,
}

/// Whether a render replaces what is in the target or composites over it.
///
/// [`Compose::Over`] exists so a host can draw a second scene on top of a
/// first -- a control surface over the scene it controls, which is what
/// `fairlightui-view`'s sidebar is. The two scenes are rendered
/// independently and meet only here, so the overlay has its own rig and stays
/// legible whatever the scene below it does to its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Compose {
    /// Clear the target, then write. What every caller wanted until there
    /// were two scenes.
    #[default]
    Replace,
    /// Source-over onto what is already there.
    Over,
}

/// How much this crate wants an adapter, lowest first.
///
/// Software last whatever API it speaks, then the API, then the device class.
/// **The class cannot be the first key**, which is the whole of the bug this
/// shape exists to prevent — see [`best_adapter`]. And the software check has
/// to come before the API or lavapipe, being Vulkan, would outrank a real GPU
/// reached over GL.
fn adapter_rank(backend: wgpu::Backend, kind: wgpu::DeviceType) -> (u8, u8, u8) {
    let software = u8::from(kind == wgpu::DeviceType::Cpu);
    let api = api_rank(backend);
    // wgpu's own order for a high-performance request. `Other` sits second
    // because that is where a wrapped driver lands: Mesa's d3d12 on WSL reaches
    // a real GPU but reports a vendor wgpu cannot classify. It is a tiebreak
    // within one API now, which is the only place it was ever meant to apply.
    let class = match kind {
        wgpu::DeviceType::DiscreteGpu => 0,
        wgpu::DeviceType::Other => 1,
        wgpu::DeviceType::IntegratedGpu => 2,
        wgpu::DeviceType::VirtualGpu => 3,
        wgpu::DeviceType::Cpu => 4,
    };
    (software, api, class)
}

/// The API's part of [`adapter_rank`].
fn api_rank(backend: wgpu::Backend) -> u8 {
    match backend {
        wgpu::Backend::Vulkan | wgpu::Backend::Metal | wgpu::Backend::Dx12 | wgpu::Backend::BrowserWebGpu => 0,
        // wgpu's compatibility backend, and the one that was crashing.
        wgpu::Backend::Gl => 1,
        // Renders nothing at all: it exists so resource handling can be tested
        // without a GPU, and is never what this should return.
        wgpu::Backend::Noop => 2,
    }
}

/// The order [`best_adapter`] asks the backends in: wgpu's own, so a tie goes
/// where it always went, with the browser's, which is never beside the
/// others, first. [`api_rank`] never falls along it, which is what lets the
/// asking stop early.
const ADAPTER_ORDER: [wgpu::Backend; 6] = [
    wgpu::Backend::BrowserWebGpu,
    wgpu::Backend::Vulkan,
    wgpu::Backend::Metal,
    wgpu::Backend::Dx12,
    wgpu::Backend::Gl,
    wgpu::Backend::Noop,
];

/// The best adapter for `surface`, preferring hardware to software.
///
/// A machine with no working driver still gets an adapter: Mesa offers
/// llvmpipe, and nothing about it fails, so the UI simply renders at a few
/// frames a second and says nothing about why. Both llvmpipe and lavapipe
/// report `DeviceType::Cpu`, which is enough to rank them last without this
/// knowing any driver's name.
///
/// The API is ranked ahead of the device class, which matters wherever one
/// GPU is reachable through more than one of them. **A device class alone
/// cannot separate them**: on a native Linux desktop Mesa offers the same
/// Radeon through RADV, which reports `IntegratedGpu`, and through radeonsi's
/// GL, which reports `Other` — so ranking `Other` above `IntegratedGpu` sent
/// the whole toolkit down the OpenGL path on the machine it is developed on.
/// That is the compatibility backend, and here it was also the unstable one:
/// creating a device per test crashed inside gallium in roughly a third of
/// runs, where the same suite on RADV did not fail in forty.
///
/// The backends are asked one at a time, and no further once none left could
/// offer anything better: DX12 took 200ms to list a Windows machine's
/// adapters when Vulkan had already found its discrete GPU, which it would
/// have won the tie with anyway.
///
/// `surface` is `None` when rendering to an image, where every adapter
/// qualifies.
pub async fn best_adapter(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface<'_>>,
) -> Option<wgpu::Adapter> {
    let best = ranked_best(instance, surface).await?;
    warn_if_software(&best);
    Some(best)
}

/// [`best_adapter`] without its warning, for a caller that may yet look
/// elsewhere.
async fn ranked_best(instance: &wgpu::Instance, surface: Option<&wgpu::Surface<'_>>) -> Option<wgpu::Adapter> {
    let rank = |a: &wgpu::Adapter| {
        let i = a.get_info();
        adapter_rank(i.backend, i.device_type)
    };
    let mut best: Option<wgpu::Adapter> = None;
    for backend in ADAPTER_ORDER {
        // The best this backend could offer: hardware, of the best class. A
        // tie keeps what was found first, as it always did.
        if best.as_ref().is_some_and(|b| rank(b) <= (0, api_rank(backend), 0)) {
            break;
        }
        for adapter in instance.enumerate_adapters(backend.into()).await {
            if surface.is_none_or(|s| adapter.is_surface_supported(s)) && best.as_ref().is_none_or(|b| rank(&adapter) < rank(b)) {
                best = Some(adapter);
            }
        }
    }
    pin_d3d12();
    best
}

/// Keep WSL's D3D12 runtime loaded for the rest of the process, if it was
/// loaded.
///
/// Mesa's d3d12 driver loads `libd3d12.so` when an instance brings up GL on
/// WSL, which loads `libd3d12core.so`, and unloads them when the last EGL
/// display goes. `libd3d12core.so` gives each thread that used it a
/// `pthread_key` destructor and does not delete the key before it is
/// unloaded, so a thread that drew, dropped its renderer and then ended
/// calls into unmapped memory and the process dies of SIGSEGV. Every test
/// that draws is such a thread; so is a plugin editor's, in a host that ends
/// its GUI thread after closing one. See `botdocs/wsl-gpu.md`.
///
/// Marking it never to be unloaded leaves the destructor where it was. With
/// `RTLD_NOLOAD` nothing is loaded, so where the runtime is not, which is
/// everywhere but WSL, this does nothing.
#[cfg(target_os = "linux")]
fn pin_d3d12() {
    // SAFETY: a constant C string, and flags that load nothing. The handle
    // is never closed, which is the point.
    unsafe {
        libc::dlopen(c"libd3d12core.so".as_ptr(), libc::RTLD_LAZY | libc::RTLD_NOLOAD | libc::RTLD_NODELETE);
    }
}

#[cfg(not(target_os = "linux"))]
fn pin_d3d12() {}

fn warn_if_software(adapter: &wgpu::Adapter) {
    if adapter.get_info().device_type == wgpu::DeviceType::Cpu {
        eprintln!("no hardware adapter: rendering in software on {}", adapter.get_info().name);
    }
}

/// An instance, the best adapter on it, and the surface to present to when
/// there is one: what every host starts with.
pub struct Connection {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    /// Present when [`connect_surface`] made it, on [`Connection::instance`].
    pub surface: Option<wgpu::Surface<'static>>,
}

/// [`best_adapter`] on an instance with `desc`'s backends, for rendering to
/// images.
///
/// GL is brought up only if nothing else has hardware; see
/// [`connect_surface`].
pub async fn connect(desc: wgpu::InstanceDescriptor) -> Option<Connection> {
    connect_with(desc, None).await
}

/// [`best_adapter`] on an instance with `desc`'s backends, for presenting to
/// the surface `make` creates on it.
///
/// **GL is brought up only if no other backend has hardware that can present
/// there.** An instance brings up every backend it is given whether or not
/// one is used, and GL is the expensive one to bring up: on Windows it costs
/// a hidden window and a context, 45ms of a startup in which Vulkan found the
/// GPU without it. It cannot simply be left out, since on WSL a real GPU is
/// reachable only through it, Vulkan offering nothing better than lavapipe.
/// So the instance is made without GL first, and again with it, ranked as
/// ever, only if that found nothing but software. `make` is called once per
/// instance, since a surface belongs to the instance that made it.
///
/// **`desc` must carry the window's display handle** for GL to present.
/// Without one, wgpu's GL backend opens EGL's surfaceless platform, which
/// renders but cannot present to any window, so on WSL the D3D12 adapter
/// is refused for the surface and lavapipe is all that is left.
pub async fn connect_surface(
    desc: wgpu::InstanceDescriptor,
    make: impl Fn(&wgpu::Instance) -> Result<wgpu::Surface<'static>, wgpu::CreateSurfaceError>,
) -> Option<Connection> {
    connect_with(desc, Some(&make)).await
}

type MakeSurface<'a> = &'a dyn Fn(&wgpu::Instance) -> Result<wgpu::Surface<'static>, wgpu::CreateSurfaceError>;

async fn connect_with(desc: wgpu::InstanceDescriptor, make: Option<MakeSurface<'_>>) -> Option<Connection> {
    // Made afresh for each instance, since a descriptor is not `Clone`: the
    // display handle it may own is shared between them instead.
    let display: Option<std::sync::Arc<dyn wgpu::wgt::WgpuHasDisplayHandle>> = desc.display.map(std::sync::Arc::from);
    let attempt = async |backends: wgpu::Backends| {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends,
            flags: desc.flags,
            memory_budget_thresholds: desc.memory_budget_thresholds,
            backend_options: desc.backend_options.clone(),
            display: display.clone().map(|d| Box::new(d) as Box<dyn wgpu::wgt::WgpuHasDisplayHandle>),
        });
        let surface = match make {
            Some(make) => Some(make(&instance).ok()?),
            None => None,
        };
        let adapter = ranked_best(&instance, surface.as_ref()).await?;
        Some(Connection { instance, adapter, surface })
    };
    let without_gl = desc.backends - wgpu::Backends::GL;
    let first = match without_gl.is_empty() {
        true => None,
        false => attempt(without_gl).await,
    };
    let hardware = |c: &Connection| c.adapter.get_info().device_type != wgpu::DeviceType::Cpu;
    let chosen = match first {
        Some(c) if hardware(&c) || !desc.backends.contains(wgpu::Backends::GL) => Some(c),
        first => attempt(desc.backends).await.or(first),
    };
    if let Some(c) = &chosen {
        warn_if_software(&c.adapter);
    }
    chosen
}

/// The format and colour space to present in, given what the surface offers.
///
/// Prefers scRGB on a float surface: linear values with 1.0 at the reference
/// white and room above it. That is the encoding this renderer already speaks.
/// It composites in `Rgba16Float` linear light and the output pass writes
/// linear — relying on an `*Srgb` surface to apply the transfer function on
/// write — so an extended-linear surface is a passthrough and the shader needs
/// no encode step at all. Failing that, the `*Srgb` path we have always used.
///
/// **HDR10 is deliberately not chosen**, though both Windows (on `Rgb10a2Unorm`)
/// and Mutter offer it and nothing else. PQ is an absolute encoding: it would
/// need a transfer function we have not written, and a decision about what
/// absolute luminance every value maps to, against a display ceiling that is
/// reported on Windows and not reported at all on Linux. See
/// `botdocs/hdr-primer.md` §4.
///
/// `wide` asks for the extended surface, and should be false when the display
/// has no headroom to show anything extra. Sixteen bits per channel is twice
/// the bandwidth of eight, and buys nothing on a display that cannot exceed its
/// own white — so an SDR panel, or one whose owner passed `--sdr`, keeps the
/// cheaper surface and the path this program has always taken.
///
/// A browser's canvas offers no `*Srgb` format at all, only the plain 8-bit
/// ones, which can be drawn through an `*Srgb` view of themselves. So where no
/// `*Srgb` format is offered, an 8-bit one with an `*Srgb` twin is chosen
/// instead, and whatever is chosen is drawn into through [`drawn_format`].
pub fn surface_choice(
    offered: &[wgpu::SurfaceFormatCapabilities],
    wide: bool,
) -> Option<(wgpu::TextureFormat, wgpu::SurfaceColorSpace)> {
    let extended = offered.iter().find(|c| {
        c.format == wgpu::TextureFormat::Rgba16Float
            && c.color_spaces.contains(wgpu::SurfaceColorSpaces::EXTENDED_SRGB_LINEAR)
    });
    if let Some(c) = extended.filter(|_| wide) {
        return Some((c.format, wgpu::SurfaceColorSpace::ExtendedSrgbLinear));
    }
    let srgb = |c: &&wgpu::SurfaceFormatCapabilities| c.color_spaces.contains(wgpu::SurfaceColorSpaces::SRGB);
    offered
        .iter()
        .filter(srgb)
        .find(|c| c.format.is_srgb())
        .or_else(|| offered.iter().filter(srgb).find(|c| c.format.add_srgb_suffix().is_srgb()))
        .map(|c| (c.format, wgpu::SurfaceColorSpace::Srgb))
}

/// The format to draw into a surface configured with `format`.
///
/// The `*Srgb` twin where there is one, which is every format
/// [`surface_choice`] returns in the sRGB colour space; otherwise `format`
/// itself. A surface whose format differs from this has to list it in its
/// `view_formats`, and its texture is viewed in it.
pub fn drawn_format(format: wgpu::TextureFormat) -> wgpu::TextureFormat {
    format.add_srgb_suffix()
}

/// How far the output pass dithers when drawing into `format`, as one step of
/// its encoding; 0 where it does not.
///
/// An 8-bit sRGB target rounds what the output pass writes to 256 levels, and
/// a slow ramp in the darks, the occlusion's halo on a dark backdrop being the
/// one that showed, comes out as flat bands a level apart with a hard line
/// between them, which crawls as the ramp moves. Noise of up to a level
/// either way, added in the encoded space where the rounding happens, trades
/// the lines for a grain too fine to see. A float target keeps the ramp as it
/// is and needs none.
///
/// [`Renderer::render`] and [`Renderer::render_over`] dither, being what a
/// host draws to the screen with; [`Renderer::render_to_image`] does not, so
/// that a test can compare pixels exactly.
pub fn dither_step(format: wgpu::TextureFormat) -> f32 {
    match format {
        wgpu::TextureFormat::Rgba8UnormSrgb | wgpu::TextureFormat::Bgra8UnormSrgb => 1.0 / 255.0,
        _ => 0.0,
    }
}

/// The `view_formats` a surface configured with `format` needs to be drawn
/// through [`drawn_format`].
pub fn surface_view_formats(format: wgpu::TextureFormat) -> Vec<wgpu::TextureFormat> {
    let drawn = drawn_format(format);
    if drawn == format { vec![] } else { vec![drawn] }
}

impl Renderer {
    /// Pick an adapter and build the pipelines.
    pub async fn new() -> Result<Self, wgpu::RequestDeviceError> {
        let connection = connect(wgpu::InstanceDescriptor::new_without_display_handle())
            .await
            .expect("no graphics adapter available");
        Self::with_adapter(&connection.adapter).await
    }

    pub async fn with_adapter(adapter: &wgpu::Adapter) -> Result<Self, wgpu::RequestDeviceError> {
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("fairlightui"),
                // Timestamps where the adapter has them, for `measure` to time
                // each pass on the GPU; nothing else asks for any feature.
                required_features: adapter.features() & wgpu::Features::TIMESTAMP_QUERY,
                // WebGL2's limits, the lowest wgpu has, but the adapter's real
                // resolution limits. Asked of every device and not only a
                // browser's, so that a pipeline or pass that would not fit in
                // WebGL2 fails the native tests rather than a web page.
                //
                // The baseline caps textures at 2048, which is not a feature
                // question but a size one: it would refuse to render a window
                // merely for being wider than 2048 px, and a maximised window
                // on any modern display is. `using_resolution` raises exactly
                // the dimension limits and leaves the rest at WebGL2's.
                required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                    .using_resolution(adapter.limits()),
                experimental_features: wgpu::ExperimentalFeatures::disabled(),
                memory_hints: wgpu::MemoryHints::default(),
                trace: wgpu::Trace::Off,
            })
            .await?;
        // Limits are not the only way a device falls short of WebGL2's:
        // its downlevel flags are the adapter's, and asking for WebGL2's
        // limits does not take any away, so a native test cannot see a
        // pipeline that needs one. The one pipeline that does is asked
        // about here.
        let independent_blend = adapter
            .get_downlevel_capabilities()
            .flags
            .contains(wgpu::DownlevelFlags::INDEPENDENT_BLEND);
        Ok(Self::build(device, queue, independent_blend))
    }

    fn build(device: wgpu::Device, queue: wgpu::Queue, independent_blend: bool) -> Self {
        let dfg = dfg_texture(&device, &queue);
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fairlightui"),
            source: wgpu::ShaderSource::Wgsl(shader_source().into()),
        });

        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("globals"),
            size: std::mem::size_of::<Globals>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layers = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("layers"),
            size: (LAYER_SLOTS * std::mem::size_of::<LayerEntry>()) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globals"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // The frame's layers, which the geometry passes look a slot
                // up in. A uniform rather than a storage buffer, which the
                // downlevel limits do not promise a fragment stage.
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let globals_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globals"),
            layout: &globals_layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: layers.as_entire_binding() },
            ],
        });

        let tex_entry = |binding: u32| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let tex_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("textures"),
            entries: &[
                tex_entry(0),
                tex_entry(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                tex_entry(3),
                tex_entry(4),
                tex_entry(5),
                tex_entry(6),
                tex_entry(8),
                // The bloom chain's top level, for the output pass to add.
                tex_entry(9),
                // The split sum's table, read texel by texel: it is `f32`,
                // which not every adapter can filter, and the preview reads
                // it with the same arithmetic.
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("linear-clamp"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            // Only the elevation pyramid has more than one level, and
            // occlusion asks it for every radius between them.
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        // Curves live in a texture rather than a storage buffer so the
        // downlevel limits stay reachable; fragment-stage storage buffers are
        // not available everywhere.
        let curve_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("curves"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        // Group 1 is empty on purpose. The glyph pass writes the albedo and
        // G-buffer targets, so it must not bind them, but the curve texture
        // sits at group 2 in the shared shader module and bind group layouts
        // have to be contiguous.
        let empty_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("empty"),
            entries: &[],
        });
        let empty_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("empty"),
            layout: &empty_layout,
            entries: &[],
        });
        let glyph_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("glyphs"),
            bind_group_layouts: &[Some(&globals_layout), Some(&empty_layout), Some(&curve_layout)],
            immediate_size: 0,
        });
        // The rect pass writes the albedo and G-buffer targets, so it must not
        // also bind them: a texture cannot be sampled and written in one pass.
        // It reads the curve texture, which is where a series' columns are, so
        // it shares the glyphs' layout.
        let rect_layout = &glyph_layout;
        // What group 2 holds in a frame with nothing in the curve texture,
        // since the rect pass binds it whether or not a series is drawn.
        let curve_stub = {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("curve stub"),
                size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("curve stub"),
                layout: &curve_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&tex.create_view(&Default::default())),
                }],
            })
        };
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("fullscreen"),
            bind_group_layouts: &[Some(&globals_layout), Some(&tex_layout)],
            immediate_size: 0,
        });

        // Instance layouts mirror the structs, a vec4 at a time, and are
        // counted from them so a lane added to one cannot be left unread.
        let vec4s = |size: usize| 0..(size / 16) as u32;
        let face = (std::mem::offset_of!(Instance, face) / 16) as u32;
        let attrs: Vec<wgpu::VertexAttribute> = vec4s(std::mem::size_of::<Instance>())
            .map(|i| wgpu::VertexAttribute {
                format: if i == face { wgpu::VertexFormat::Uint32x4 } else { wgpu::VertexFormat::Float32x4 },
                offset: (i * 16) as u64,
                shader_location: i,
            })
            .collect();

        let blend = Some(wgpu::BlendState::ALPHA_BLENDING);
        // The G-buffer passes carry a depth target for occlusion: a rect's
        // fragment is drawn only where no later opaque rect covers it (see
        // `occluder_vs`), and everything else in those passes ignores it.
        let depth_state = |write: bool, compare: wgpu::CompareFunction| {
            Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(write),
                depth_compare: Some(compare),
                stencil: Default::default(),
                bias: Default::default(),
            })
        };
        let culled = depth_state(false, wgpu::CompareFunction::GreaterEqual);
        let beside = depth_state(false, wgpu::CompareFunction::Always);
        // Two of them, the second writing no emission: see `emission_runs`.
        let rect_pipeline_writing = |label: &'static str, emission: wgpu::ColorWrites| device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(rect_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("rect_vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attrs,
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("rect_fs"),
                compilation_options: Default::default(),
                targets: &[
                    Some(wgpu::ColorTargetState {
                        format: ALBEDO_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: HDR_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: MATERIAL_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: HDR_FORMAT,
                        blend,
                        write_mask: emission,
                    }),
                ],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: culled.clone(),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let rect_pipeline = rect_pipeline_writing("rects", wgpu::ColorWrites::ALL);
        // A write mask on one target and not the others needs independent
        // blending, which WebGL2 does not have; there every rect writes.
        let dark_rect_pipeline =
            independent_blend.then(|| rect_pipeline_writing("dark rects", wgpu::ColorWrites::empty()));
        // Each opaque rect's index over where it covers whole: no colour, and
        // the greatest index wins. See `occluder_vs`.
        let occluder_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("occluders"),
            layout: Some(rect_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("occluder_vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &attrs,
                })],
            },
            fragment: None,
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: depth_state(true, wgpu::CompareFunction::Greater),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let deferred_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("deferred"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("fullscreen_vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("deferred_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        // The key's visibility at half resolution; see `shadow_fs`.
        let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shadow"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("fullscreen_vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("shadow_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let bloom_cut_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("bloom cut"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("fullscreen_vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("bloom_cut_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let bloom_down_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("bloom down"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("fullscreen_vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("bloom_down_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        // The top of the elevation pyramid; `height_down_pipeline` builds the rest.
        let height_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("height"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("fullscreen_vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("height_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HEIGHT_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let height_down_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("height down"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("fullscreen_vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("height_down_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HEIGHT_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let bloom_up_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("bloom up"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("fullscreen_vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("bloom_up_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: HDR_FORMAT,
                    blend: Some(wgpu::BlendState {
                            color: wgpu::BlendComponent {
                                src_factor: wgpu::BlendFactor::One,
                                dst_factor: wgpu::BlendFactor::One,
                                operation: wgpu::BlendOperation::Add,
                            },
                            alpha: wgpu::BlendComponent {
                                src_factor: wgpu::BlendFactor::Zero,
                                dst_factor: wgpu::BlendFactor::One,
                                operation: wgpu::BlendOperation::Add,
                            },
                        }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });



        let glyph_attrs: Vec<wgpu::VertexAttribute> = vec4s(std::mem::size_of::<GlyphInst>())
            .map(|i| wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: (i * 16) as u64,
                shader_location: i,
            })
            .collect();
        let stroke_attrs: Vec<wgpu::VertexAttribute> = vec4s(std::mem::size_of::<StrokeInst>())
            .map(|i| wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: (i * 16) as u64,
                shader_location: i,
            })
            .collect();
        let stroke_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("strokes"),
            // The same layout as glyphs: strokes read the shared geometry
            // texture at group 2 and must not bind the targets they write.
            layout: Some(&glyph_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("stroke_vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<StrokeInst>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &stroke_attrs,
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("stroke_fs"),
                compilation_options: Default::default(),
                targets: &[
                    Some(wgpu::ColorTargetState {
                        format: ALBEDO_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: HDR_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: MATERIAL_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: HDR_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                ],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: beside.clone(),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let fill_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("fills"),
            layout: Some(&glyph_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("stroke_vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<StrokeInst>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &stroke_attrs,
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fill_fs"),
                compilation_options: Default::default(),
                targets: &[
                    Some(wgpu::ColorTargetState {
                        format: ALBEDO_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: HDR_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: MATERIAL_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: HDR_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                ],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: beside.clone(),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let glyph_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("glyphs"),
            layout: Some(&glyph_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("glyph_vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<GlyphInst>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &glyph_attrs,
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("glyph_fs"),
                compilation_options: Default::default(),
                targets: &[
                    Some(wgpu::ColorTargetState {
                        format: ALBEDO_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: HDR_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: MATERIAL_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: HDR_FORMAT,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                ],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: beside.clone(),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        let stroke_capacity = 64;
        let stroke_instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("stroke instances"),
            size: stroke_capacity * std::mem::size_of::<StrokeInst>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let glyph_capacity = 256;
        let glyph_instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("glyph instances"),
            size: glyph_capacity * std::mem::size_of::<GlyphInst>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let instance_capacity = 256;
        let instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instances"),
            size: instance_capacity * std::mem::size_of::<Instance>() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // The grain pass: one attachment, so its own fragment entry points.
        // The coverage each needs is factored in the shader and shared with the
        // four G-buffer shaders rather than copied, which is what made a second
        // pass affordable -- four wrappers, not four copies of an algorithm.
        let layer_targets = [
            Some(wgpu::ColorTargetState { format: HDR_FORMAT, blend, write_mask: wgpu::ColorWrites::ALL }),
            Some(wgpu::ColorTargetState { format: HDR_FORMAT, blend, write_mask: wgpu::ColorWrites::ALL }),
        ];
        let grain_pipeline = |label: &'static str,
                              vs: &'static str,
                              fs: &'static str,
                              stride: u64,
                              attributes: &[wgpu::VertexAttribute],
                              layout: &wgpu::PipelineLayout,
                              depth: &Option<wgpu::DepthStencilState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(vs),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: stride,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes,
                    })],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &layer_targets,
                }),
                primitive: Default::default(),
                depth_stencil: depth.clone(),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let rect_grain_pipeline = grain_pipeline(
            "rect grain", "rect_vs", "rect_grain_fs",
            std::mem::size_of::<Instance>() as u64, &attrs, rect_layout, &culled);
        let glyph_grain_pipeline = grain_pipeline(
            "glyph grain", "glyph_vs", "glyph_grain_fs",
            std::mem::size_of::<GlyphInst>() as u64, &glyph_attrs, &glyph_layout, &beside);
        let stroke_grain_pipeline = grain_pipeline(
            "stroke grain", "stroke_vs", "stroke_grain_fs",
            std::mem::size_of::<StrokeInst>() as u64, &stroke_attrs, &glyph_layout, &beside);
        let fill_grain_pipeline = grain_pipeline(
            "fill grain", "stroke_vs", "fill_grain_fs",
            std::mem::size_of::<StrokeInst>() as u64, &stroke_attrs, &glyph_layout, &beside);

        // A retained frame's partial redraw clears its region by drawing the
        // clear values over it, unblended; see `clear_fs`.
        let bare_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("clear"),
            bind_group_layouts: &[],
            immediate_size: 0,
        });
        let clear_pipeline = |label: &'static str, fs: &'static str, formats: &[wgpu::TextureFormat]| {
            let targets: Vec<Option<wgpu::ColorTargetState>> = formats
                .iter()
                .map(|&format| Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL }))
                .collect();
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&bare_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("fullscreen_vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(fs),
                    compilation_options: Default::default(),
                    targets: &targets,
                }),
                primitive: Default::default(),
                depth_stencil: beside.clone(),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let clear_rects_pipeline =
            clear_pipeline("clear", "clear_fs", &[ALBEDO_FORMAT, HDR_FORMAT, MATERIAL_FORMAT, HDR_FORMAT]);
        let clear_grain_pipeline = clear_pipeline("clear grain", "clear_grain_fs", &[HDR_FORMAT, HDR_FORMAT]);

        Renderer {
            dark_rect_pipeline,
            occluder_pipeline,
            occlusion: true,
            clear_rects_pipeline,
            clear_grain_pipeline,
            timing: None,
            stamps: None,
            targets: Vec::new(),
            device,
            queue,
            globals,
            instances,
            instance_capacity,
            globals_layout,
            tex_layout,
            dfg,
            layers,
            globals_bind,
            sampler,
            rect_pipeline,
            rect_grain_pipeline,
            glyph_grain_pipeline,
            stroke_grain_pipeline,
            fill_grain_pipeline,
            glyph_pipeline,
            glyph_instances,
            glyph_capacity,
            stroke_pipeline,
            fill_pipeline,
            stroke_instances,
            stroke_capacity,
            curve_layout,
            curve_stub,
            curves: None,
            empty_bind,
            deferred_pipeline,
            shadow_pipeline,
            half_shadows: None,
            bloom_cut_pipeline,
            bloom_down_pipeline,
            height_pipeline,
            height_down_pipeline,
            bloom_up_pipeline,
            output_pipelines: Vec::new(),
            shader,
            magnify: pixels::Cache::default(),
        }
    }

    /// The output pass writes straight to the surface, whose format varies, so
    /// its pipeline is built per format and cached. Per [`Compose`] too, since
    /// blending is a property of the pipeline rather than of the pass.
    fn output_pipeline(
        &mut self,
        format: wgpu::TextureFormat,
        compose: Compose,
    ) -> &wgpu::RenderPipeline {
        if let Some(i) =
            self.output_pipelines.iter().position(|(f, c, _)| *f == format && *c == compose)
        {
            return &self.output_pipelines[i].2;
        }
        // **Premultiplied, and that is not a taste.** `deferred_fs` applies
        // coverage to the radiance once, at the end, and `output_fs` carries
        // that alpha through untouched -- so what arrives here is premultiplied
        // and `ALPHA_BLENDING` would multiply by coverage a second time,
        // drawing every antialiased edge of an overlay at a quarter strength
        // where it wanted a half.
        let blend = match compose {
            Compose::Replace => None,
            Compose::Over => Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        };
        let layout = self.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("output"),
            bind_group_layouts: &[Some(&self.globals_layout), Some(&self.tex_layout)],
            immediate_size: 0,
        });
        let p = self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("output"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &self.shader,
                entry_point: Some("fullscreen_vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &self.shader,
                entry_point: Some("output_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        self.output_pipelines.push((format, compose, p));
        &self.output_pipelines.last().unwrap().2
    }

    /// Upload the globals and the rect instances. Returns how many instances
    /// there are, and the columns they index, for [`Renderer::upload_geometry`]
    /// to put in the curve texture after the glyph curves.
    fn upload(
        &mut self,
        frame: &Frame<'_>,
        width: u32,
        height: u32,
        dither: f32,
        layers: &mut Layers,
    ) -> (Globals, Vec<Instance>, Vec<[f32; 4]>) {
        let g = Globals {
            viewport: [width as f32, height as f32],
            _pad0: [0.0; 2],
            key_dir: frame.lighting.key_direction(),
            key_intensity: frame.lighting.key_intensity,
            key_color: frame.lighting.key_tint(),
            ambient: frame.lighting.ambient,
            exposure: frame.lighting.exposure,
            output_mode: match frame.transform {
                OutputTransform::Sdr => 0,
                OutputTransform::Hdr { .. } => 1,
                OutputTransform::Linear => 2,
            },
            headroom: frame.transform.headroom(),
            white_scale: frame.white_scale,
            ootf_gamma: frame.gamma,
            ao_strength: frame.lighting.ao_strength,
            ao_radius: frame.lighting.ao_radius,
            key_softness: (frame.lighting.key_softness_deg.to_radians() / 2.0).tan(),
            shadow_strength: frame.lighting.shadow_strength,
            height_max: height_max(frame.display),
            height_levels: height_levels(width, height) as f32,
            bloom_strength: frame.lighting.bloom_strength,
            bloom_threshold: frame.lighting.bloom_threshold,
            bloom_radius: frame.lighting.bloom_radius,
            specular: frame.lighting.specular,
            relief: frame.lighting.relief,
            studio_sweep: frame.lighting.studio_sweep,
            studio_floor: frame.lighting.studio_floor,
            studio_card: frame.lighting.studio_card,
            studio_horizon: frame.lighting.studio_horizon_deg.to_radians().sin(),
            view: match frame.view {
                View::Lit => 0,
                View::Height => 1,
            },
            view_lo: height_min(frame.display) / frame.display.scale,
            view_hi: height_max(frame.display).max(height_min(frame.display) + 1e-3) / frame.display.scale,
            view_scale: frame.display.scale,
            dither,
            half_shadow: u32::from(
                self.half_shadows.unwrap_or(frame.display.scale >= 2.0)
                    && frame.lighting.shadow_strength > 0.0
                    && frame.view == View::Lit,
            ),
            _pad1: [0.0; 2],
        };
        self.queue.write_buffer(&self.globals, 0, bytemuck::bytes_of(&g));
        let (instances, columns) = build_instances(frame.display, glyph_curves(frame), layers);
        // The grant used to happen here. It does not any more: capping the
        // emission before it reaches the G-buffer destroys the difference
        // between a 6x indicator and a 12x alarm on an SDR panel -- both arrive
        // as 1.3 -- and destroys it *before* bloom, whose whole job is to spend
        // that refused light on area instead. `deferred_fs` grants it now, and
        // `bloom_cut_fs` gets what was refused.
        if instances.is_empty() {
            return (g, instances, columns);
        }
        let needed = instances.len() as u64;
        if needed > self.instance_capacity {
            self.instance_capacity = needed.next_power_of_two();
            self.instances = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("instances"),
                size: self.instance_capacity * std::mem::size_of::<Instance>() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        self.queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(&instances));
        (g, instances, columns)
    }

    /// Upload glyph curves, a series' columns and an edge profile's sides,
    /// and path segments, and the instances indexing them.
    ///
    /// The columns and the sides are one list, `columns`, in the order the
    /// rect instances were built in.
    ///
    /// One texture for all three, in that order. A glyph curve is three points
    /// and a path segment two, and a column is a box of two corners, but all
    /// fit in the same two-texel slot, so sharing the resource costs an unused
    /// texel per segment and saves a second upload path that would have
    /// drifted from this one.
    ///
    /// The bind group is `None` when there is nothing to put in it, and the
    /// passes bind [`Renderer::curve_stub`] instead.
    fn upload_geometry(
        &mut self,
        frame: &Frame<'_>,
        columns: &[[f32; 4]],
        layers: &mut Layers,
    ) -> Geometry {
        let glyphs = build_glyphs(frame.display, frame.glyphs, layers);
        let glyph_curves = glyph_curves(frame);
        // Columns are numbered from the end of the glyph curves, and segments
        // from the end of the columns, so one range scheme addresses all three.
        let (strokes, fills, segments) =
            build_strokes(frame.display, glyph_curves + columns.len(), layers);
        if glyph_curves == 0 && columns.is_empty() && strokes.is_empty() && fills.is_empty() {
            return Geometry { glyphs, fills, strokes, data: Vec::new(), bind: None };
        }

        // Two RGBA32F texels per entry: a curve is (p0, p1) then (p2, unused);
        // a column is (left, top, right, bottom) then unused, and so is an
        // edge's side (cove, round, meet, tangent); a segment is
        // (p0, p1) then its cuts, which only a stroke reads. See [`Seg`].
        const W: u32 = 1024;
        let entries = glyph_curves + columns.len() + segments.len();
        let texels = entries * 2;
        let rows = (texels as u32).div_ceil(W).max(1);
        let mut data = vec![0f32; (W * rows * 4) as usize];
        if glyph_curves > 0 {
            for (i, c) in frame.glyphs.curves.iter().enumerate() {
                let a = i * 8;
                data[a] = c[0];
                data[a + 1] = c[1];
                data[a + 2] = c[2];
                data[a + 3] = c[3];
                data[a + 4] = c[4];
                data[a + 5] = c[5];
            }
        }
        for (i, col) in columns.iter().enumerate() {
            let a = (glyph_curves + i) * 8;
            data[a..a + 4].copy_from_slice(col);
        }
        for (i, seg) in segments.iter().enumerate() {
            let a = (glyph_curves + columns.len() + i) * 8;
            data[a..a + 8].copy_from_slice(seg);
        }
        // Grown by doubling and never shrunk, so a frame with a little more
        // text than the last does not make a texture and a bind group.
        if self.curves.as_ref().is_none_or(|(_, have, _)| *have < rows) {
            let height = rows.next_power_of_two();
            let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("curves"),
                size: wgpu::Extent3d { width: W, height, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba32Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("curves"),
                layout: &self.curve_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&tex.create_view(&Default::default())),
                }],
            });
            self.curves = Some((tex, height, bind));
        }
        let (tex, _, bind) = self.curves.as_ref().expect("made above");
        // Only the rows this frame uses: what is past them is last frame's,
        // and nothing this frame indexes reaches it.
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(&data),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(W * 16),
                rows_per_image: Some(rows),
            },
            wgpu::Extent3d { width: W, height: rows, depth_or_array_layers: 1 },
        );
        let bind = bind.clone();

        // Fills first, then strokes, in one buffer: the vertex layout is the
        // same for both and only the fragment stage differs, so two draws over
        // two instance ranges is the whole difference between them.
        let both: Vec<StrokeInst> = fills.iter().chain(strokes.iter()).copied().collect();
        if !both.is_empty() {
            let needed = both.len() as u64;
            if needed > self.stroke_capacity {
                self.stroke_capacity = needed.next_power_of_two();
                self.stroke_instances = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("stroke instances"),
                    size: self.stroke_capacity * std::mem::size_of::<StrokeInst>() as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
            }
            self.queue.write_buffer(&self.stroke_instances, 0, bytemuck::cast_slice(&both));
        }

        let needed = glyphs.len().max(1) as u64;
        if needed > self.glyph_capacity {
            self.glyph_capacity = needed.next_power_of_two();
            self.glyph_instances = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("glyph instances"),
                size: self.glyph_capacity * std::mem::size_of::<GlyphInst>() as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
        }
        if !glyphs.is_empty() {
            self.queue.write_buffer(&self.glyph_instances, 0, bytemuck::cast_slice(&glyphs));
        }
        Geometry { glyphs, fills, strokes, data, bind: Some(bind) }
    }

    /// Run all three passes into `target`, replacing what was there.
    ///
    /// Dithered where `format` is 8-bit; see [`dither_step`].
    pub fn render(
        &mut self,
        frame: &Frame<'_>,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) {
        self.render_composed(frame, target, format, width, height, Compose::Replace, dither_step(format), None);
    }

    /// The same, composited over what is already in `target`.
    ///
    /// The pixels this frame did not cover are left exactly as they were:
    /// the renderer leaves alpha at zero where nothing was drawn, so a scene
    /// that simply omits an area is a hole through to whatever was rendered
    /// first. Nothing has to be clipped or masked to make one.
    ///
    /// The intermediate attachments are shared with the render below, and every
    /// pass clears its own, so the two frames meet only in `target`.
    pub fn render_over(
        &mut self,
        frame: &Frame<'_>,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) {
        // Nothing drawn leaves every pixel as it was, which is no pass at all.
        if !frame.display.cmds.iter().filter_map(|c| c.rect()).any(|r| !r.is_empty()) {
            return;
        }
        self.render_composed(frame, target, format, width, height, Compose::Over, dither_step(format), None);
    }

    /// Whether a rect's fragments hidden under a later opaque rect are
    /// skipped, as they are by default. Off shades every one, which draws the
    /// same frame more slowly: for tests to show that it is the same, and for
    /// measuring what skipping saves.
    #[doc(hidden)]
    pub fn set_occlusion(&mut self, on: bool) {
        self.occlusion = on;
    }

    /// Whether the key's shadow is marched at half resolution and upsampled
    /// by height, or for every pixel; `None`, the default, decides by scale.
    ///
    /// By default it is half where the frame is drawn at two target pixels
    /// to a logical one or more, so that a half-resolution texel is no wider
    /// than a logical pixel: there it takes about a third off the deferred
    /// pass on a scene of many steps and moves few pixels by more than a
    /// level or two. Below that a texel is wider than the shortest shadows a
    /// control casts, a step of a few pixels under a high key, and blending
    /// one with the lit texel beside it halves it; at 1x a frame is a
    /// quarter of the pixels anyway. See `shadow_fs`.
    #[doc(hidden)]
    pub fn set_half_shadows(&mut self, half: Option<bool>) {
        self.half_shadows = half;
    }

    /// Time every frame from now on, or stop.
    ///
    /// For finding where a frame goes, not for running: the GPU's share is
    /// measured by waiting for it after each submit, which stops the CPU from
    /// recording the next frame while the GPU draws this one. Every backend
    /// can do that, where timestamp queries are an optional feature.
    ///
    /// Where the device has timestamps, each pass is timed on the GPU as well,
    /// into [`Timing::passes`].
    ///
    /// Not on the web, where nothing can wait for the GPU: its work completes
    /// only when the page yields.
    pub fn measure(&mut self, on: bool) {
        self.timing = on.then(Timing::default);
        self.stamps = (on && self.device.features().contains(wgpu::Features::TIMESTAMP_QUERY)).then(|| {
            let bytes = u64::from(STAMPS) * 8;
            Stamps {
                set: self.device.create_query_set(&wgpu::QuerySetDescriptor {
                    label: Some("pass timestamps"),
                    ty: wgpu::QueryType::Timestamp,
                    count: STAMPS,
                }),
                resolved: self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("resolved timestamps"),
                    size: bytes,
                    usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                }),
                readback: self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("timestamps read back"),
                    size: bytes,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                }),
            }
        });
    }

    /// What has been measured since the last call, and start again.
    pub fn take_timing(&mut self) -> Option<Timing> {
        self.timing.as_mut().map(std::mem::take)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_composed(
        &mut self,
        frame: &Frame<'_>,
        target: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
        compose: Compose,
        dither: f32,
        mut retained: Option<&mut Retained>,
    ) {
        assert!(
            retained.is_none() || compose == Compose::Replace,
            "a retained frame replaces what it is drawn into"
        );
        let began = web_time::Instant::now();
        // Looked up before anything of the renderer's is borrowed, since it
        // may add a pipeline. Safe for the reason given where it is used.
        let output_pipeline = self.output_pipeline(format, compose) as *const wgpu::RenderPipeline;
        let mut layers = Layers::new(frame.materials, frame.display.scale);
        let (globals, rects, columns) = self.upload(frame, width, height, dither, &mut layers);
        let count = rects.len() as u32;
        let instanced = web_time::Instant::now();
        let geometry = self.upload_geometry(frame, &columns, &mut layers);
        let (glyph_count, stroke_count, fill_count) =
            (geometry.glyphs.len() as u32, geometry.strokes.len() as u32, geometry.fills.len() as u32);
        let curve_bind = geometry.bind.clone();
        let shaped = web_time::Instant::now();
        let rect_curves = curve_bind.as_ref().unwrap_or(&self.curve_stub);
        if !layers.slots.is_empty() {
            self.queue.write_buffer(&self.layers, 0, bytemuck::cast_slice(&layers.slots));
        }
        // Whether anything in this frame is brushed, coated or fuzzed decides
        // two things at once: whether the layers pass runs, and whether the
        // deferred pass reads its full-resolution output or a single zero
        // texel. Both are the same question, so it is asked once.
        //
        // A coat is in the question for its roughness, not its amount, which
        // the main pass writes: without the pass, a coated pixel would read a
        // roughness of zero.
        let layered = frame.display.cmds.iter().any(|c| {
            c.finishes().any(|f| {
                let m = frame.materials.get(f.material);
                m.anisotropy > 0.0 || m.clearcoat > 0.0 || m.sheen > 0.0
            })
        });

        // Everything the frame is drawn from, to compare with the next.
        let size = (width, height);
        let drawing = Drawing {
            size,
            format,
            globals,
            slots: layers.slots.clone(),
            layered,
            rects,
            fills: geometry.fills,
            strokes: geometry.strokes,
            glyphs: geometry.glyphs,
            data: geometry.data,
        };

        // Reuse last frame's attachments unless the size moved. See `Targets`
        // for what this is worth, which is most of the frame. A retained
        // frame has its own, which hold the last frame it drew.
        let mut pooled = None;
        match retained.as_deref_mut() {
            Some(r) => {
                if r.targets.as_ref().is_none_or(|t| t.size != size) {
                    r.targets = Some(Targets::build(&self.device, &self.queue, width, height));
                    r.last = None;
                }
            }
            None => {
                pooled = Some(match self.targets.iter().position(|t| t.size == size) {
                    Some(i) => self.targets.remove(i),
                    None => Targets::build(&self.device, &self.queue, width, height),
                });
            }
        }

        // What each pass runs over: for a retained frame whose last frame is
        // comparable, what changed since; for any other, everything drawn,
        // over targets cleared. See `damage`.
        let last = retained.as_deref().and_then(|r| r.last.as_ref());
        let plan = match last.and_then(|last| Some((drawing.changed_since(last)?, last.covered()))) {
            Some((changed, was)) => {
                let covered = was.union(drawing.covered());
                Plan::new(false, changed, covered, size, &globals, height_levels(width, height), bloom_levels(width, height))
            }
            None => {
                let covered = drawing.covered();
                Plan::new(true, covered, covered, size, &globals, height_levels(width, height), bloom_levels(width, height))
            }
        };
        if !plan.cleared && plan.is_empty() {
            // Nothing differs: what was drawn last is this frame already.
            if let Some(r) = retained {
                r.last = Some(drawing);
            }
            return;
        }

        let targets: &mut Targets = match retained.as_deref_mut() {
            Some(r) => r.targets.as_mut().expect("built above"),
            None => pooled.as_mut().expect("taken above"),
        };
        if targets.binds[usize::from(layered)].is_none() {
            let b = Binds::build(&self.device, &self.tex_layout, &self.sampler, &self.dfg, targets, layered);
            targets.binds[usize::from(layered)] = Some(b);
        }
        let targets = &*targets;
        let binds = targets.binds[usize::from(layered)].as_ref().expect("built above");
        let albedo = &targets.albedo;
        let gbuffer = &targets.gbuffer;
        let material = &targets.material;
        let emission = &targets.emission;
        let aniso = &targets.aniso;
        let layers_view = &targets.layers;
        let lit = &targets.lit;

        // Bloom is a mip chain: halve the frame five or so times, then walk
        // back up adding each level into the one above with a tent filter.
        //
        // The first version was one blur at a single width, which is what a
        // glow is *not*: convolving a lit shape with a finite kernel gives a
        // blurred box that stops dead where the kernel's support ends -- a
        // 16x16 emitter came out as a rounded square whose falloff went 217,
        // 108, 47 over four pixels and then nothing. Summing blurs at doubling
        // widths approximates the power law a real lens scatters by, and has no
        // edge to see.
        // Whether this frame blooms is a property of the rig, so it can change
        // between frames at one size; the chain is allocated either way and
        // this only decides whether the passes run over it.
        let bloom = (frame.lighting.bloom_strength > 0.0).then_some(targets.bloom.as_slice());
        let clip = |pass: &mut wgpu::RenderPass<'_>, region: Region| {
            let (x, y, w, h) = region.scissor();
            pass.set_scissor_rect(x, y, w, h);
        };
        // Cleared where the frame starts from nothing, and otherwise kept,
        // the part to be drawn again cleared by drawing the clear over it.
        let fresh = |clear: wgpu::Color| wgpu::Operations {
            load: if plan.cleared { wgpu::LoadOp::Clear(clear) } else { wgpu::LoadOp::Load },
            store: wgpu::StoreOp::Store,
        };

        let mut enc = self.device.create_command_encoder(&Default::default());
        // Each pass's label, in the order its timestamps were written.
        let mut stamped: Vec<&'static str> = Vec::new();
        let stamp_set = self.stamps.as_ref().filter(|_| self.timing.is_some()).map(|s| &s.set);
        let mut stamp = |label: &'static str| {
            let set = stamp_set?;
            let at = stamped.len() as u32 * 2;
            if at + 2 > STAMPS {
                return None;
            }
            stamped.push(label);
            Some(wgpu::RenderPassTimestampWrites {
                query_set: set,
                beginning_of_pass_write_index: Some(at),
                end_of_pass_write_index: Some(at + 1),
            })
        };

        // The occluders: each opaque rect's index over where it covers whole,
        // the greatest winning, so that the rect passes shade a fragment only
        // where no later rect hides it. Exact: a rect at full alpha replaces
        // what is under it in every target. See `occluder_vs`.
        let occluding = self.occlusion && count > 0;
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("occluders"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(0.0), store: wgpu::StoreOp::Store }),
                    stencil_ops: None,
                }),
                timestamp_writes: if occluding { stamp("occluders") } else { None },
                ..Default::default()
            });
            if occluding {
                if !plan.cleared {
                    clip(&mut pass, plan.gbuffer);
                }
                pass.set_pipeline(&self.occluder_pipeline);
                pass.set_bind_group(0, &self.globals_bind, &[]);
                pass.set_bind_group(1, &self.empty_bind, &[]);
                pass.set_bind_group(2, rect_curves, &[]);
                pass.set_vertex_buffer(0, self.instances.slice(..));
                // Two quads a rect, a cross clear of its corners: see `occluder_vs`.
                pass.draw(0..12, 0..count);
            }
        }
        let tested = || {
            Some(wgpu::RenderPassDepthStencilAttachment {
                view: &targets.depth,
                depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }),
                stencil_ops: None,
            })
        };

        {
            let clear = fresh(wgpu::Color::TRANSPARENT);
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("rects"),
                depth_stencil_attachment: tested(),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment {
                        view: albedo,
                        depth_slice: None,
                        resolve_target: None,
                        ops: clear,
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: gbuffer,
                        depth_slice: None,
                        resolve_target: None,
                        // Elevation and roughness clear to zero; `dim` clears
                        // to one, because a pixel nothing drew is undimmed
                        // rather than blacked out, and `unmix` reads this as
                        // the value to unmix toward.
                        ops: fresh(wgpu::Color { r: 0.0, g: 0.0, b: 1.0, a: 0.0 }),
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: material,
                        depth_slice: None,
                        resolve_target: None,
                        ops: clear,
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: emission,
                        depth_slice: None,
                        resolve_target: None,
                        // A pixel nothing drew makes no light. The lens factor
                        // that used to clear to one here is gone with the model
                        // that needed it.
                        ops: clear,
                    }),
                ],
                timestamp_writes: stamp("rects"),
                ..Default::default()
            });
            if !plan.cleared {
                clip(&mut pass, plan.gbuffer);
                pass.set_pipeline(&self.clear_rects_pipeline);
                pass.draw(0..3, 0..1);
            }
            if count > 0 {
                pass.set_bind_group(0, &self.globals_bind, &[]);
                pass.set_bind_group(1, &self.empty_bind, &[]);
                pass.set_bind_group(2, rect_curves, &[]);
                pass.set_vertex_buffer(0, self.instances.slice(..));
                match &self.dark_rect_pipeline {
                    Some(dark) => {
                        for (run, lit) in emission_runs(&drawing.rects) {
                            pass.set_pipeline(if lit { &self.rect_pipeline } else { dark });
                            pass.draw(0..6, run);
                        }
                    }
                    None => {
                        pass.set_pipeline(&self.rect_pipeline);
                        pass.draw(0..6, 0..count);
                    }
                }
            }
            // Fills after rects and before text: a filled shape sits on the
            // surface it decorates and under any label sharing the box.
            if fill_count > 0 && let Some(bind) = &curve_bind {
                pass.set_pipeline(&self.fill_pipeline);
                pass.set_bind_group(0, &self.globals_bind, &[]);
                pass.set_bind_group(1, &self.empty_bind, &[]);
                pass.set_bind_group(2, bind, &[]);
                pass.set_vertex_buffer(0, self.stroke_instances.slice(..));
                pass.draw(0..6, 0..fill_count);
            }

            // Glyphs after rects, so text sits on the surfaces beneath it.
            if let Some(curves) = curve_bind.as_ref()
                && glyph_count > 0
            {
                pass.set_pipeline(&self.glyph_pipeline);
                pass.set_bind_group(0, &self.globals_bind, &[]);
                pass.set_bind_group(1, &self.empty_bind, &[]);
                pass.set_bind_group(2, curves, &[]);
                pass.set_vertex_buffer(0, self.glyph_instances.slice(..));
                pass.draw(0..6, 0..glyph_count);
            }
            // Strokes last: an indicator line sits on top of the control it
            // points at, and of any label sharing the same box.
            if let Some(geometry) = curve_bind.as_ref()
                && stroke_count > 0
            {
                pass.set_pipeline(&self.stroke_pipeline);
                pass.set_bind_group(0, &self.globals_bind, &[]);
                pass.set_bind_group(1, &self.empty_bind, &[]);
                pass.set_bind_group(2, geometry, &[]);
                pass.set_vertex_buffer(0, self.stroke_instances.slice(..));
                pass.draw(0..6, fill_count..fill_count + stroke_count);
            }
        }

        // The layers pass. Same instances, same coverage, two attachments --
        // the grain, and the coat's roughness and the sheen -- and skipped
        // whole when nothing in the frame is brushed, coated or fuzzed.
        //
        // Skipping it is safe only because the deferred pass binds `grain_stub`
        // for both in that case and never reads what this left behind.
        // Clearing instead would also be correct and would still cost the
        // sixteen bytes a pixel that not reading them saves.
        if layered {
            let attach = |view| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: fresh(wgpu::Color::TRANSPARENT),
                })
            };
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("layers"),
                color_attachments: &[attach(aniso), attach(layers_view)],
                depth_stencil_attachment: tested(),
                timestamp_writes: stamp("layers"),
                ..Default::default()
            });
            if !plan.cleared {
                clip(&mut pass, plan.gbuffer);
                pass.set_pipeline(&self.clear_grain_pipeline);
                pass.draw(0..3, 0..1);
            }
            if count > 0 {
                pass.set_pipeline(&self.rect_grain_pipeline);
                pass.set_bind_group(0, &self.globals_bind, &[]);
                pass.set_bind_group(1, &self.empty_bind, &[]);
                pass.set_bind_group(2, rect_curves, &[]);
                pass.set_vertex_buffer(0, self.instances.slice(..));
                pass.draw(0..6, 0..count);
            }
            if fill_count > 0 && let Some(bind) = &curve_bind {
                pass.set_pipeline(&self.fill_grain_pipeline);
                pass.set_bind_group(0, &self.globals_bind, &[]);
                pass.set_bind_group(1, &self.empty_bind, &[]);
                pass.set_bind_group(2, bind, &[]);
                pass.set_vertex_buffer(0, self.stroke_instances.slice(..));
                pass.draw(0..6, 0..fill_count);
            }
            if glyph_count > 0
                && let Some(curves) = curve_bind.as_ref()
            {
                pass.set_pipeline(&self.glyph_grain_pipeline);
                pass.set_bind_group(0, &self.globals_bind, &[]);
                pass.set_bind_group(1, &self.empty_bind, &[]);
                pass.set_bind_group(2, curves, &[]);
                pass.set_vertex_buffer(0, self.glyph_instances.slice(..));
                pass.draw(0..6, 0..glyph_count);
            }
            if stroke_count > 0
                && let Some(geometry) = curve_bind.as_ref()
            {
                pass.set_pipeline(&self.stroke_grain_pipeline);
                pass.set_bind_group(0, &self.globals_bind, &[]);
                pass.set_bind_group(1, &self.empty_bind, &[]);
                pass.set_bind_group(2, geometry, &[]);
                pass.set_vertex_buffer(0, self.stroke_instances.slice(..));
                pass.draw(0..6, fill_count..fill_count + stroke_count);
            }
        }

        // The elevation pyramid, for occlusion. Skipped when nothing reads it:
        // the deferred pass branches on the same two strengths.
        let occluded = frame.lighting.ao_strength > 0.0 || frame.lighting.shadow_strength > 0.0;
        if occluded {
            let levels = &targets.height_levels;
            // The first reads the G-buffer and binds `albedo` in the source
            // slot, which it never samples.
            let mut steps = vec![(&self.height_pipeline, &levels[0])];
            for i in 0..levels.len() - 1 {
                steps.push((&self.height_down_pipeline, &levels[i + 1]));
            }
            for (&region, ((pipeline, target), group)) in plan.pyramid.iter().zip(steps.into_iter().zip(&binds.height)) {
                if !plan.cleared && region.is_empty() {
                    continue;
                }
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("height"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: fresh(wgpu::Color::TRANSPARENT),
                    })],
                    timestamp_writes: stamp("height"),
                    ..Default::default()
                });
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &self.globals_bind, &[]);
                pass.set_bind_group(1, group, &[]);
                clip(&mut pass, region);
                pass.draw(0..3, 0..1);
            }
        }

        // The key's visibility at half resolution, for the deferred pass to
        // upsample, over the blocks of what it lights and a texel more: a lit
        // pixel on the odd side of its block reads the texel past it, which
        // `halved` leaves out where the lit region ends on one.
        if globals.half_shadow == 1 {
            let half = (width.div_ceil(2), height.div_ceil(2));
            let region = damage::halved(plan.lit, half).grow(1, half);
            if plan.cleared || !region.is_empty() {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("shadow"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &targets.shadow,
                        depth_slice: None,
                        resolve_target: None,
                        ops: fresh(wgpu::Color::WHITE),
                    })],
                    timestamp_writes: stamp("shadow"),
                    ..Default::default()
                });
                pass.set_pipeline(&self.shadow_pipeline);
                pass.set_bind_group(0, &self.globals_bind, &[]);
                pass.set_bind_group(1, &binds.shadow, &[]);
                clip(&mut pass, region);
                pass.draw(0..3, 0..1);
            }
        }

        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("deferred"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: lit,
                    depth_slice: None,
                    resolve_target: None,
                    ops: fresh(wgpu::Color::TRANSPARENT),
                })],
                timestamp_writes: stamp("deferred"),
                ..Default::default()
            });
            pass.set_pipeline(&self.deferred_pipeline);
            pass.set_bind_group(0, &self.globals_bind, &[]);
            pass.set_bind_group(1, &binds.deferred, &[]);
            clip(&mut pass, plan.lit);
            pass.draw(0..3, 0..1);
        }

        if let Some(levels) = &bloom
            && !levels.is_empty()
        {
            // A pass is always "read one view, write another", so they are
            // built as a list and run identically. Only the last one loads
            // rather than clears, because it adds into what is already there.
            // What each reads is in `binds.bloom`, built in this same order.
            let mut steps: Vec<(&wgpu::RenderPipeline, &wgpu::TextureView, bool, Region)> =
                Vec::with_capacity(levels.len() * 2);
            steps.push((&self.bloom_cut_pipeline, &levels[0], false, plan.bloom[0]));
            for i in 0..levels.len() - 1 {
                steps.push((&self.bloom_down_pipeline, &levels[i + 1], false, plan.bloom[i + 1]));
            }
            // Back up, adding into the larger level each time.
            for i in (0..levels.len() - 1).rev() {
                steps.push((&self.bloom_up_pipeline, &levels[i], true, plan.bloom[i]));
            }

            for ((pipeline, target, additive, region), group) in steps.into_iter().zip(&binds.bloom) {
                if (additive || !plan.cleared) && region.is_empty() {
                    continue;
                }
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("bloom"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: if additive {
                            wgpu::Operations { load: wgpu::LoadOp::Load, store: wgpu::StoreOp::Store }
                        } else {
                            fresh(wgpu::Color::TRANSPARENT)
                        },
                    })],
                    timestamp_writes: stamp("bloom"),
                    ..Default::default()
                });
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, &self.globals_bind, &[]);
                pass.set_bind_group(1, group, &[]);
                clip(&mut pass, region);
                pass.draw(0..3, 0..1);
            }
        }

        {
            let pipeline = output_pipeline;
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("output"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: match compose {
                            Compose::Replace if plan.cleared => wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            _ => wgpu::LoadOp::Load,
                        },
                        store: wgpu::StoreOp::Store,
                    },
                })],
                timestamp_writes: stamp("output"),
                ..Default::default()
            });
            // Safe: `output_pipeline` only appends to a Vec, at the top of
            // this function, and nothing touches that Vec again before the
            // pass ends; the borrow checker cannot see that.
            pass.set_pipeline(unsafe { &*pipeline });
            pass.set_bind_group(0, &self.globals_bind, &[]);
            pass.set_bind_group(1, &binds.output, &[]);
            clip(&mut pass, plan.output);
            pass.draw(0..3, 0..1);
        }

        if let (false, Some(st)) = (stamped.is_empty(), &self.stamps) {
            let n = stamped.len() as u32 * 2;
            enc.resolve_query_set(&st.set, 0..n, &st.resolved, 0);
            enc.copy_buffer_to_buffer(&st.resolved, 0, &st.readback, 0, u64::from(n) * 8);
        }
        let recorded = web_time::Instant::now();
        let index = self.queue.submit(Some(enc.finish()));
        if let Some(t) = &mut self.timing {
            let submitted = web_time::Instant::now();
            wait_for_gpu(&self.device, Some(index));
            t.frames += 1;
            t.instances += instanced - began;
            t.geometry += shaped - instanced;
            t.encode += recorded - shaped;
            t.submit += submitted - recorded;
            t.gpu += submitted.elapsed();
            if let (false, Some(st)) = (stamped.is_empty(), &self.stamps) {
                let n = stamped.len() * 2;
                let slice = st.readback.slice(..(n as u64 * 8));
                slice.map_async(wgpu::MapMode::Read, |_| ());
                wait_for_gpu(&self.device, None);
                let ticks: Vec<u64> = bytemuck::cast_slice(&slice.get_mapped_range().expect("mapped")[..]).to_vec();
                st.readback.unmap();
                let period = f64::from(self.queue.get_timestamp_period());
                for (i, label) in stamped.iter().enumerate() {
                    let ns = ticks[2 * i + 1].saturating_sub(ticks[2 * i]) as f64 * period;
                    let d = std::time::Duration::from_nanos(ns as u64);
                    match t.passes.iter_mut().find(|(l, _)| l == label) {
                        Some((_, sum)) => *sum += d,
                        None => t.passes.push((label, d)),
                    }
                }
            }
        }
        match retained {
            Some(r) => r.last = Some(drawing),
            None => {
                self.targets.insert(0, pooled.expect("taken above"));
                self.targets.truncate(TARGET_SIZES);
            }
        }
    }

    /// Render to an offscreen texture and read it back as 8-bit sRGB.
    ///
    /// This is how the renderer is tested: no window, no display, and an
    /// assertion about a pixel rather than an opinion about a screenshot.
    /// Undithered, for the same reason; see [`dither_step`].
    ///
    /// Waits for the GPU, so not on the web; see [`measure`](Self::measure).
    pub fn render_to_image(&mut self, frame: &Frame<'_>, width: u32, height: u32) -> Image {
        self.render_layers_to_image(std::slice::from_ref(frame), width, height)
    }

    /// The same, for a stack of frames: the first replaces, the rest composite
    /// over it, exactly as a window host draws a scene and its chrome.
    ///
    /// An empty stack reads back transparent rather than panicking: the
    /// texture is fresh, and wgpu zero-initializes one. That is the same thing
    /// "nothing was drawn" means everywhere else here.
    pub fn render_layers_to_image(
        &mut self,
        frames: &[Frame<'_>],
        width: u32,
        height: u32,
    ) -> Image {
        let (texture, view) = self.readback_target(width, height);
        for (i, frame) in frames.iter().enumerate() {
            let compose = if i == 0 { Compose::Replace } else { Compose::Over };
            self.render_composed(frame, &view, READBACK_FORMAT, width, height, compose, 0.0, None);
        }
        self.read_back(&texture, width, height)
    }

    /// Render a frame and read back the elevation field it was lit from, in
    /// logical pixels, row by row from the top left.
    ///
    /// What [`View::Height`] draws, as numbers: the G-buffer's elevation
    /// channel, which is coverage-weighted against the backdrop's zero at an
    /// antialiased outline and carries a textured material's relief.
    ///
    /// Waits for the GPU, so not on the web; see [`measure`](Self::measure).
    pub fn heights(&mut self, frame: &Frame<'_>, width: u32, height: u32) -> Heights {
        let (_, view) = self.readback_target(width, height);
        self.render_composed(frame, &view, READBACK_FORMAT, width, height, Compose::Replace, 0.0, None);
        let gbuffer = self.targets[0].gbuffer.texture();
        // Four half floats a texel, rows 256-byte aligned.
        let unpadded = width * 8;
        let padded = unpadded.div_ceil(256) * 256;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("height readback"),
            size: u64::from(padded * height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            gbuffer.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.queue.submit(Some(enc.finish()));
        let slice = buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        wait_for_gpu(&self.device, None);
        rx.recv().expect("map").expect("map");
        let data = slice.get_mapped_range().expect("mapped range");
        let scale = frame.display.scale;
        let mut values = Vec::with_capacity((width * height) as usize);
        for row in 0..height {
            for x in 0..width {
                let at = (row * padded + x * 8) as usize;
                let bits = u16::from_le_bytes([data[at], data[at + 1]]);
                values.push(half_to_f32(bits) / scale);
            }
        }
        drop(data);
        buffer.unmap();
        Heights { width, height, values }
    }

    /// A texture to render into and then read back.
    fn readback_target(&self, width: u32, height: u32) -> (wgpu::Texture, wgpu::TextureView) {
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("readback"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: READBACK_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&Default::default());
        (texture, view)
    }

    /// Copy a [`READBACK_FORMAT`] texture into memory.
    fn read_back(&self, texture: &wgpu::Texture, width: u32, height: u32) -> Image {
        // Copy rows must be 256-byte aligned.
        let unpadded = width * 4;
        let padded = unpadded.div_ceil(256) * 256;
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: (padded * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        self.queue.submit(Some(enc.finish()));

        let slice = buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        // Everything queued above, for as long as it takes. A readback has
        // nothing to do meanwhile.
        wait_for_gpu(&self.device, None);
        rx.recv().expect("map").expect("map");

        let data = slice.get_mapped_range().expect("mapped range");
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for row in 0..height {
            let start = (row * padded) as usize;
            pixels.extend_from_slice(&data[start..start + unpadded as usize]);
        }
        drop(data);
        buffer.unmap();
        Image { width, height, pixels }
    }
}

/// An elevation field read back from the GPU by [`Renderer::heights`], in
/// logical pixels.
pub struct Heights {
    pub width: u32,
    pub height: u32,
    pub values: Vec<f32>,
}

impl Heights {
    /// The height at `(x, y)`.
    pub fn at(&self, x: u32, y: u32) -> f32 {
        self.values[(y * self.width + x) as usize]
    }
}

/// One half-precision float, widened.
fn half_to_f32(bits: u16) -> f32 {
    let sign = if bits & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = i32::from((bits >> 10) & 0x1f);
    let frac = f32::from(bits & 0x3ff);
    match exp {
        0 => sign * frac * 2f32.powi(-24),
        31 if frac == 0.0 => sign * f32::INFINITY,
        31 => f32::NAN,
        e => sign * (1.0 + frac / 1024.0) * 2f32.powi(e - 15),
    }
}

/// An 8-bit sRGB image read back from the GPU.
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl Image {
    /// The pixel at `(x, y)` as `[r, g, b, a]`.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [self.pixels[i], self.pixels[i + 1], self.pixels[i + 2], self.pixels[i + 3]]
    }

    pub fn hex(&self, x: u32, y: u32) -> String {
        let [r, g, b, _] = self.pixel(x, y);
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    /// Write a PPM, which needs no image crate and every viewer opens.
    pub fn write_ppm(&self, path: impl AsRef<std::path::Path>) -> std::io::Result<()> {
        let mut out = format!("P6\n{} {}\n255\n", self.width, self.height).into_bytes();
        for p in self.pixels.as_chunks::<4>().0 {
            out.extend_from_slice(&p[..3]);
        }
        std::fs::write(path, out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shader keeps a rect's cuts in an array of its own length.
    #[test]
    fn the_shader_keeps_as_many_cuts_as_a_rect_may_have() {
        let line = format!("const MAX_CUTS: u32 = {MAX_CUTS}u;");
        assert!(include_str!("shaders.wgsl").contains(&line), "the shader should say `{line}`");
    }

    /// The machine this is developed on, which is the case that was wrong.
    ///
    /// Mesa offers one Radeon 780M twice: RADV reports it as an
    /// `IntegratedGpu`, radeonsi's GL reports the same silicon as `Other`.
    /// Ranking the class first therefore chose OpenGL over Vulkan for the same
    /// GPU -- the compatibility backend, and the one whose gallium worker
    /// segfaulted in about a third of test runs.
    #[test]
    fn one_gpu_behind_two_apis_is_taken_through_the_better_one() {
        let radv = adapter_rank(wgpu::Backend::Vulkan, wgpu::DeviceType::IntegratedGpu);
        let radeonsi = adapter_rank(wgpu::Backend::Gl, wgpu::DeviceType::Other);
        assert!(radv < radeonsi, "picked GL over Vulkan: {radv:?} vs {radeonsi:?}");
    }

    /// The case the `Other` rank was added for, which must keep working.
    ///
    /// Mesa's d3d12 on WSL reaches a real GPU and reports a vendor wgpu cannot
    /// classify, so it lands in `Other`. It still has to beat the GL adapter
    /// sitting beside it.
    #[test]
    fn a_wrapped_driver_still_beats_gl() {
        let d3d12 = adapter_rank(wgpu::Backend::Dx12, wgpu::DeviceType::Other);
        let gl = adapter_rank(wgpu::Backend::Gl, wgpu::DeviceType::Other);
        assert!(d3d12 < gl, "{d3d12:?} vs {gl:?}");
    }

    /// Software is last however good its API looks.
    ///
    /// lavapipe is a Vulkan adapter and llvmpipe a GL one, so an API-first
    /// order without the software key ahead of it would rank lavapipe above
    /// every real GPU that is only reachable over GL.
    #[test]
    fn a_software_rasterizer_never_outranks_hardware() {
        let lavapipe = adapter_rank(wgpu::Backend::Vulkan, wgpu::DeviceType::Cpu);
        for hardware in [
            adapter_rank(wgpu::Backend::Gl, wgpu::DeviceType::Other),
            adapter_rank(wgpu::Backend::Gl, wgpu::DeviceType::IntegratedGpu),
            adapter_rank(wgpu::Backend::Vulkan, wgpu::DeviceType::DiscreteGpu),
        ] {
            assert!(hardware < lavapipe, "{hardware:?} lost to software {lavapipe:?}");
        }
    }

    /// The early stop in `best_adapter` relies on the order never ranking a
    /// later backend's API above an earlier one's.
    #[test]
    fn the_backends_are_asked_best_api_first() {
        let ranks = ADAPTER_ORDER.map(api_rank);
        assert!(ranks.is_sorted(), "{ADAPTER_ORDER:?} ranks {ranks:?}");
    }

    /// Within one API the class still decides, discrete first.
    #[test]
    fn a_discrete_gpu_wins_among_equals() {
        let discrete = adapter_rank(wgpu::Backend::Vulkan, wgpu::DeviceType::DiscreteGpu);
        let integrated = adapter_rank(wgpu::Backend::Vulkan, wgpu::DeviceType::IntegratedGpu);
        assert!(discrete < integrated, "{discrete:?} vs {integrated:?}");
    }

    fn offer(
        format: wgpu::TextureFormat,
        color_spaces: wgpu::SurfaceColorSpaces,
    ) -> wgpu::SurfaceFormatCapabilities {
        wgpu::SurfaceFormatCapabilities { format, color_spaces }
    }

    /// What dx12 advertises, where every colour space is offered on every
    /// format whatever the display is doing.
    #[test]
    fn windows_gets_the_float_surface() {
        let offered = [
            offer(wgpu::TextureFormat::Bgra8UnormSrgb, wgpu::SurfaceColorSpaces::SRGB),
            offer(
                wgpu::TextureFormat::Rgb10a2Unorm,
                wgpu::SurfaceColorSpaces::SRGB | wgpu::SurfaceColorSpaces::BT2100_PQ,
            ),
            offer(
                wgpu::TextureFormat::Rgba16Float,
                wgpu::SurfaceColorSpaces::SRGB | wgpu::SurfaceColorSpaces::EXTENDED_SRGB_LINEAR,
            ),
        ];
        assert_eq!(
            surface_choice(&offered, true),
            Some((wgpu::TextureFormat::Rgba16Float, wgpu::SurfaceColorSpace::ExtendedSrgbLinear))
        );
    }

    /// GNOME's Mutter, measured: PQ is reachable and scRGB is not, because
    /// Mutter never sends `extended_target_volume`. PQ is not a fallback --
    /// nothing here can encode it -- so this takes the sRGB path.
    #[test]
    fn pq_alone_is_not_taken() {
        let offered = [
            offer(wgpu::TextureFormat::Bgra8UnormSrgb, wgpu::SurfaceColorSpaces::SRGB),
            offer(
                wgpu::TextureFormat::Rgba16Float,
                wgpu::SurfaceColorSpaces::SRGB | wgpu::SurfaceColorSpaces::BT2100_PQ,
            ),
        ];
        assert_eq!(
            surface_choice(&offered, true),
            Some((wgpu::TextureFormat::Bgra8UnormSrgb, wgpu::SurfaceColorSpace::Srgb))
        );
    }

    /// A float format offered in sRGB only buys nothing and costs double the
    /// bandwidth, so it is not taken either.
    #[test]
    fn a_float_format_without_the_colour_space_is_not_enough() {
        let offered = [
            offer(wgpu::TextureFormat::Rgba16Float, wgpu::SurfaceColorSpaces::SRGB),
            offer(wgpu::TextureFormat::Rgba8UnormSrgb, wgpu::SurfaceColorSpaces::SRGB),
        ];
        assert_eq!(
            surface_choice(&offered, true),
            Some((wgpu::TextureFormat::Rgba8UnormSrgb, wgpu::SurfaceColorSpace::Srgb))
        );
    }

    /// Nothing presentable is a caller's problem, not a silently wrong gamma.
    /// A float surface in sRGB would show linear values unencoded, and has no
    /// `*Srgb` view to encode them through.
    #[test]
    fn a_surface_with_no_srgb_view_chooses_nothing() {
        let offered = [
            offer(wgpu::TextureFormat::Rgba16Float, wgpu::SurfaceColorSpaces::SRGB),
            offer(wgpu::TextureFormat::Rgb10a2Unorm, wgpu::SurfaceColorSpaces::SRGB),
        ];
        assert_eq!(surface_choice(&offered, true), None);
    }

    /// What wgpu's WebGPU backend advertises for a canvas, the preferred
    /// format first: no `*Srgb` format, and on a float canvas the *encoded*
    /// extended space, which is not the linear one this renderer writes.
    #[test]
    fn a_canvas_is_drawn_through_an_srgb_view() {
        let canvas = wgpu::SurfaceColorSpaces::SRGB | wgpu::SurfaceColorSpaces::DISPLAY_P3;
        let offered = [
            offer(wgpu::TextureFormat::Bgra8Unorm, canvas),
            offer(wgpu::TextureFormat::Rgba8Unorm, canvas),
            offer(wgpu::TextureFormat::Rgba16Float, canvas | wgpu::SurfaceColorSpaces::EXTENDED_SRGB),
        ];
        for wide in [false, true] {
            assert_eq!(
                surface_choice(&offered, wide),
                Some((wgpu::TextureFormat::Bgra8Unorm, wgpu::SurfaceColorSpace::Srgb))
            );
        }
        assert_eq!(drawn_format(wgpu::TextureFormat::Bgra8Unorm), wgpu::TextureFormat::Bgra8UnormSrgb);
        assert_eq!(surface_view_formats(wgpu::TextureFormat::Bgra8Unorm), [wgpu::TextureFormat::Bgra8UnormSrgb]);
    }

    /// Where an `*Srgb` format is offered it is taken as it always was, and
    /// needs no second view format.
    #[test]
    fn an_srgb_format_is_preferred_to_its_view() {
        let offered = [
            offer(wgpu::TextureFormat::Bgra8Unorm, wgpu::SurfaceColorSpaces::SRGB),
            offer(wgpu::TextureFormat::Bgra8UnormSrgb, wgpu::SurfaceColorSpaces::SRGB),
        ];
        assert_eq!(
            surface_choice(&offered, false),
            Some((wgpu::TextureFormat::Bgra8UnormSrgb, wgpu::SurfaceColorSpace::Srgb))
        );
        assert!(surface_view_formats(wgpu::TextureFormat::Bgra8UnormSrgb).is_empty());
        assert_eq!(drawn_format(wgpu::TextureFormat::Rgba16Float), wgpu::TextureFormat::Rgba16Float);
    }

    /// A display with no headroom, or `--sdr`, keeps the cheaper surface even
    /// where the extended one is on offer -- which on Windows is always.
    #[test]
    fn without_headroom_the_float_surface_is_not_worth_its_bandwidth() {
        let offered = [
            offer(wgpu::TextureFormat::Bgra8UnormSrgb, wgpu::SurfaceColorSpaces::SRGB),
            offer(
                wgpu::TextureFormat::Rgba16Float,
                wgpu::SurfaceColorSpaces::SRGB | wgpu::SurfaceColorSpaces::EXTENDED_SRGB_LINEAR,
            ),
        ];
        assert_eq!(
            surface_choice(&offered, false),
            Some((wgpu::TextureFormat::Bgra8UnormSrgb, wgpu::SurfaceColorSpace::Srgb))
        );
    }

    /// A dashed line: many short strokes, so the path has many *ends*. Band
    /// boundaries near an end are where the padding earns its keep, and a
    /// continuous path hides that because a neighbouring segment is always
    /// nearly as close.
    fn dashes(n: usize) -> Vec<[f32; 4]> {
        (0..n)
            .map(|i| {
                let x = 10.0 + i as f32 * 3.0;
                [x, 40.0, x + 1.7, 40.0]
            })
            .collect()
    }

    fn quad_of(these: &[[f32; 4]], pad: f32) -> Rect {
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for s in these {
            for (x, y) in [(s[0], s[1]), (s[2], s[3])] {
                b[0] = b[0].min(x);
                b[1] = b[1].min(y);
                b[2] = b[2].max(x);
                b[3] = b[3].max(y);
            }
        }
        Rect::new(b[0] - pad, b[1] - pad, (b[2] - b[0]) + pad * 2.0, (b[3] - b[1]) + pad * 2.0)
    }

    fn banded(these: &[[f32; 4]], pad: f32) -> (Vec<[f32; 4]>, Vec<Band>) {
        let (mut segs, mut bands) = (Vec::new(), Vec::new());
        band_stroke(these, quad_of(these, pad), pad, &mut segs, &mut bands);
        (segs, bands)
    }

    #[test]
    fn a_band_holds_every_segment_that_can_reach_it() {
        // The whole correctness claim. Culling by distance is exact only if a
        // band keeps everything within `pad` of its slab. Dropping that is
        // invisible on a dense path -- a neighbouring segment is always nearly
        // as close -- and clips the cap wherever a path ends near a boundary,
        // which is why the fixture is dashed rather than continuous.
        let pad = 2.0;
        let these = dashes(200);
        let (segs, bands) = banded(&these, pad);
        assert!(bands.len() > 4, "the fixture should band, got {}", bands.len());

        let mut checked = 0;
        for &(rect, first, count) in &bands {
            let held = &segs[first..first + count];
            for s in &these {
                let (x0, x1) = (s[0].min(s[2]), s[0].max(s[2]));
                // Outside the slab, but close enough to shade a fragment in it.
                if x1 + pad >= rect.x && x0 - pad <= rect.x + rect.w {
                    if x1 < rect.x || x0 > rect.x + rect.w {
                        checked += 1;
                    }
                    assert!(
                        held.contains(s),
                        "band at x={} lost a segment at {x0}..{x1} that reaches it",
                        rect.x
                    );
                }
            }
        }
        assert!(checked > 0, "no segment straddled a boundary, so nothing was proved");
    }

    #[test]
    fn bands_never_overlap() {
        // Two quads covering one fragment would blend the stroke over itself,
        // which is the artifact `a_join_does_not_darken_where_segments_meet`
        // exists to prevent.
        let (_, bands) = banded(&dashes(200), 2.0);
        for w in bands.windows(2) {
            let (a, b) = (w[0].0, w[1].0);
            assert!(a.x + a.w <= b.x + 1e-3, "bands overlap: {a:?} then {b:?}");
        }
    }

    #[test]
    fn every_segment_survives_banding() {
        let these = dashes(200);
        let (segs, _) = banded(&these, 2.0);
        for s in &these {
            assert!(segs.contains(s), "a segment was dropped entirely");
        }
    }

    #[test]
    fn a_short_path_is_drawn_as_one_band() {
        // A knob pointer is two segments; the bookkeeping would cost more than
        // the loop it saves.
        let these = dashes(4);
        let quad = quad_of(&these, 1.0);
        let (_, bands) = banded(&these, 1.0);
        assert_eq!(bands.len(), 1);
        assert_eq!(bands[0], (quad, 0, 4));
    }

    #[test]
    fn banding_shrinks_the_loop_a_fragment_runs() {
        // The point of the exercise, stated as a number rather than a hope.
        let these = dashes(400);
        let (_, bands) = banded(&these, 2.0);
        let worst = bands.iter().map(|&(_, _, n)| n).max().unwrap();
        assert!(worst * 4 < these.len(), "worst band holds {worst} of {}", these.len());
    }

    #[test]
    fn banding_appends_to_the_shared_buffer_rather_than_assuming_it_starts_empty() {
        // Segments are numbered across every path in the frame, so a second
        // path's bands must index past the first path's.
        let pad = 2.0;
        let these = dashes(200);
        let quad = quad_of(&these, pad);
        let (mut segs, mut bands) = (vec![[9.0; 4]; 7], Vec::new());
        band_stroke(&these, quad, pad, &mut segs, &mut bands);
        assert!(bands.iter().all(|&(_, first, _)| first >= 7), "a band indexed into another path");
        assert_eq!(&segs[..7], &[[9.0; 4]; 7], "the earlier path's segments moved");
    }

    fn one_rect(material: fairlightui_core::material::MaterialId) -> DisplayList {
        let mut list =
            DisplayList { viewport: fairlightui_core::geom::Size::new(64.0, 64.0), ..Default::default() };
        list.cmds.push(Cmd::Rect {
            rect: Rect::new(0.0, 0.0, 64.0, 64.0),
            radius: Corners::ZERO,
            finish: Finish::new(Color::linear(0.5, 0.5, 0.5, 1.0)).with_material(material),
            border: None,
            physical: Physical::default(),
            cuts: Default::default(),
            id: None,
            key: fairlightui_core::node::Key::ROOT,
            motion: fairlightui_core::motion::Motion::Still,
            entry: fairlightui_core::motion::Entry::None,
        });
        list
    }

    /// Shading follows a material's numbers, never its position in the table.
    ///
    /// This is the invariant that the id in the G-buffer could not hold. Two
    /// tables that describe the same material at different ids must produce
    /// byte-identical instances; if an id leaks back into the buffer, the two
    /// differ by exactly that id.
    #[test]
    fn an_instance_carries_a_materials_numbers_and_not_its_id() {
        use fairlightui_core::material::Material;
        use fairlightui_core::text::Str;
        use fairlightui_core::texture::{Pattern, Texture};
        let brushed = || Material {
            name: Str::Static("brushed"),
            roughness: 0.31,
            metallic: 1.0,
            specular: 0.7,
            anisotropy: 0.6,
            grain: Grain::Linear(0.4),
            clearcoat: 0.5,
            clearcoat_roughness: 0.2,
            sheen: 0.3,
            sheen_roughness: 0.6,
            texture: Texture {
                pattern: Pattern::Streaks,
                scale: 3.0,
                relief: 0.2,
                tone: 0.05,
                gloss: 0.1,
                stretch: 30.0,
                detail: 0.6,
                seed: 7,
            },
        };
        let filler = || Material { name: Str::Static("filler"), ..Default::default() };

        let mut early = MaterialTable::new();
        let id_early = early.push(brushed());

        let mut late = MaterialTable::new();
        for _ in 0..40 {
            late.push(filler());
        }
        let id_late = late.push(brushed());
        assert_ne!(id_early, id_late, "the two tables must disagree about the id");

        // Only what is drawn takes a slot in the frame's layers, so where a
        // material sits in its table cannot reach the instance that way
        // either.
        let (a, _) = build_instances(&one_rect(id_early), 0, &mut Layers::new(&early, 1.0));
        let (b, _) = build_instances(&one_rect(id_late), 0, &mut Layers::new(&late, 1.0));
        assert_eq!(
            bytemuck::cast_slice::<_, u8>(&a),
            bytemuck::cast_slice::<_, u8>(&b),
            "the instance changed when only the material's id did"
        );

        // `surface` is [elevation, roughness, dim, profile kind] since emission
        // took a target of its own and dim was folded into the paint.
        let m = brushed();
        assert_eq!(a[0].surface[1], m.roughness);
        assert_eq!(a[0].misc[2], m.metallic);
        assert_eq!(a[0].misc[3], m.specular, "specular carries the dim factor, 1.0 here");
    }
}

#[cfg(test)]
mod globals_tests {
    use super::*;

    #[test]
    fn the_uniform_is_declared_once_and_reaches_the_shader() {
        // The Rust struct is the declaration; this is the only other place the
        // field names exist, and it is generated from it. Spot-check that the
        // generation actually happened and that padding stayed behind.
        let wgsl = globals_wgsl();
        for f in ["viewport: vec2<f32>", "key_dir: vec3<f32>", "ootf_gamma: f32"] {
            assert!(wgsl.contains(f), "missing `{f}`:\n{wgsl}");
        }
        assert!(!wgsl.contains("_pad"), "padding is Rust's business:\n{wgsl}");
        assert!(shader_source().contains(&wgsl), "the shader did not get the struct");
    }

    #[test]
    fn every_shader_reference_to_globals_names_a_field_that_exists() {
        // A typo in `globals.foo` is a shader compile error rather than a
        // silent zero, but only on a machine with an adapter. This catches it
        // everywhere, and catches a field renamed in Rust without the shader
        // following.
        let wgsl = globals_wgsl();
        let declared: Vec<&str> =
            wgsl.lines().filter_map(|l| l.trim().split(':').next()).collect();
        let src = include_str!("shaders.wgsl");
        for (i, _) in src.match_indices("globals.") {
            let rest = &src[i + "globals.".len()..];
            let name: String =
                rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            assert!(declared.contains(&name.as_str()), "shader reads `globals.{name}`, which is not a field");
        }
    }
}
