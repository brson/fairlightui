//! Render offscreen and assert on pixels.
//!
//! This is what makes the renderer verifiable without anyone looking at it. If
//! no adapter is available the tests skip rather than fail, so the suite still
//! runs on a machine with no GPU at all.

use fairlightui_core::prelude::*;
use fairlightui_core::output::{ootf, OOTF_UNITY};
use fairlightui_core::material::{Grain, Material, MaterialId, MaterialTable};
use fairlightui_core::texture::{Pattern, Texture};
use fairlightui_gpu::{Frame, GlyphAtlas, Image, Renderer, View};

const W: u32 = 64;
const H: u32 = 64;

/// The rig these tests were measured under, written out.
///
/// Not `Lighting::STUDIO`, which is the house look and is retuned when that
/// changes. These tests measure the renderer, and several lean on this rig's
/// particulars: a key high enough that the grain's direction shows on a flat
/// surface, one hard enough that a shadow from the side is gone, and a bloom
/// wide and strong enough to measure a halo eight pixels out.
const RIG: Lighting = Lighting {
    key_azimuth_deg: -25.0,
    key_elevation_deg: 55.0,
    key_intensity: 1.0509038,
    key_color: Color::WHITE,
    key_softness_deg: 4.0,
    shadow_strength: 0.7,
    ambient: 0.14,
    exposure: 1.0,
    specular: 1.0,
    relief: 1.0,
    ao_strength: 0.7,
    ao_radius: 2.3,
    bloom_strength: 0.11,
    bloom_threshold: 1.0,
    bloom_radius: 16.0,
    studio_sweep: 3.0,
    studio_floor: 0.2,
    studio_card: 1.0,
    studio_horizon_deg: 12.0,
};

fn renderer() -> Option<Renderer> {
    pollster::block_on(async {
        let instance = wgpu::Instance::default();
        let adapter = fairlightui_gpu::best_adapter(&instance, None).await?;
        let flags = adapter.get_downlevel_capabilities().flags;
        VIEW_FORMATS.set(flags.contains(wgpu::DownlevelFlags::VIEW_FORMATS)).expect("one renderer");
        Renderer::with_adapter(&adapter).await.ok()
    })
}

/// Whether the shared renderer's adapter can view a texture in a format other
/// than its own, which drawing as a surface without an sRGB format does.
///
/// Not every one can: OpenGL through Mesa's d3d12 on WSL, for one.
static VIEW_FORMATS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();

/// Skip the rest of a test, saying so, where the adapter has no view formats.
macro_rules! needs_view_formats {
    () => {
        if !VIEW_FORMATS.get().copied().expect("the renderer is made first") {
            eprintln!("no view formats on this adapter; skipping");
            return;
        }
    };
}

/// One device for the whole suite, built on first use.
///
/// A device per test is 68 of them, and drivers are least well tested where
/// several exist at once in one process: a test run used to segfault inside
/// Mesa's gallium threads about a third of the time. `best_adapter` picking
/// Vulkan over GL is what fixed that, and this is the other half -- there is no
/// reason to ask a driver for the thing that provoked it.
///
/// Sharing is safe because a `Renderer` carries no per-frame state between
/// calls that changes what it draws: `render` allocates its own targets, the
/// instance buffers are overwritten every frame, and what accumulates is a
/// pipeline cache keyed by output format and pixel mode's last frame, which
/// it draws again only where the next differs.
fn shared() -> Option<&'static std::sync::Mutex<Renderer>> {
    static SHARED: std::sync::OnceLock<Option<std::sync::Mutex<Renderer>>> =
        std::sync::OnceLock::new();
    SHARED.get_or_init(|| renderer().map(std::sync::Mutex::new)).as_ref()
}

macro_rules! gpu_test {
    ($r:ident, $body:block) => {
        let Some(shared) = shared() else {
            eprintln!("no graphics adapter; skipping");
            return;
        };
        // Poisoning is ignored on purpose. A failed assertion in one test says
        // nothing about the device, and honouring the poison would replace
        // every later test's real failure with a report about this one.
        let mut $r = shared.lock().unwrap_or_else(|e| e.into_inner());
        $body
    };
}

/// A scene with a single full-viewport rect of the given colour and surface.
fn one_rect(finish: impl Into<Finish>, surface: Relief) -> DisplayList {
    let mut b = Builder::new();
    let tree = b.build(Node::new(Style::stack().fill()), |b| {
        b.leaf(Node::fill(Style::inset_fill(0.0), finish).relief(surface));
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
    display::flatten(tree, &l)
}

/// Ids 2, 3 and 4 are the same brushed metal at three grain angles.
const BRUSHED: [MaterialId; 3] = [MaterialId(2), MaterialId(3), MaterialId(4)];
/// The same metal turned about the centre instead.
const TURNED: MaterialId = MaterialId(5);
/// Isotropic surfaces at either end of glossy, metal and not, for the studio
/// term: a lacquer, a polished metal and a satin one.
const LACQUER: MaterialId = MaterialId(6);
const CHROME: MaterialId = MaterialId(7);
const SATIN: MaterialId = MaterialId(8);
/// A matte paint and a satin metal, each under a full clearcoat.
const COATED_PAINT: MaterialId = MaterialId(9);
const COATED_METAL: MaterialId = MaterialId(10);
/// The matte paint again, under a satin coat rather than a polished one.
const FROSTED_COAT: MaterialId = MaterialId(11);
/// A dark cloth with a full sheen, and the same cloth without it.
const VELVET: MaterialId = MaterialId(12);
const CLOTH: MaterialId = MaterialId(13);
/// Textures with no relief, which the CPU preview can predict pixel by pixel:
/// a noise, a brushing at 30 degrees and a turning, each varying the tone and
/// the gloss.
const NOISY: MaterialId = MaterialId(14);
const STREAKED: MaterialId = MaterialId(15);
const RINGED: MaterialId = MaterialId(16);
/// Relief alone, at a scale it shows at and at one too fine to.
const HAMMERED: MaterialId = MaterialId(17);
const TOO_FINE: MaterialId = MaterialId(18);
/// The noise at half its cell, for drawing at twice the fit.
const NOISY_HALF: MaterialId = MaterialId(19);
/// The two cell patterns, toned like the noise.
const DIMPLED: MaterialId = MaterialId(20);
const PEBBLED: MaterialId = MaterialId(21);

fn materials() -> MaterialTable {
    let mut t = MaterialTable::new();
    t.push(Material { name: "lens".into(), roughness: 0.15, ..Default::default() });
    for (id, angle) in BRUSHED.iter().zip([0.0, std::f32::consts::FRAC_PI_4, std::f32::consts::FRAC_PI_2])
    {
        assert_eq!(
            t.push(Material {
                name: "brushed".into(),
                roughness: 0.3,
                metallic: 1.0,
                specular: 0.5,
                anisotropy: 0.85,
                grain: Grain::Linear(angle),
                ..Default::default()
            }),
            *id
        );
    }
    assert_eq!(t.push(Material { grain: Grain::Radial, ..t.get(BRUSHED[0]).clone() }), TURNED);
    assert_eq!(t.push(Material { name: "lacquer".into(), roughness: 0.08, specular: 0.85, ..Default::default() }), LACQUER);
    assert_eq!(t.push(Material { name: "chrome".into(), roughness: 0.05, metallic: 1.0, ..Default::default() }), CHROME);
    assert_eq!(t.push(Material { name: "satin".into(), roughness: 0.6, metallic: 1.0, ..Default::default() }), SATIN);
    assert_eq!(t.push(Material { name: "coated paint".into(), roughness: 0.75, clearcoat: 1.0, ..Default::default() }), COATED_PAINT);
    assert_eq!(
        t.push(Material { name: "coated metal".into(), roughness: 0.6, metallic: 1.0, clearcoat: 1.0, ..Default::default() }),
        COATED_METAL
    );
    assert_eq!(
        t.push(Material { name: "frosted coat".into(), clearcoat_roughness: 0.4, ..t.get(COATED_PAINT).clone() }),
        FROSTED_COAT
    );
    assert_eq!(
        t.push(Material { name: "velvet".into(), roughness: 0.9, sheen: 1.0, sheen_roughness: 0.3, ..Default::default() }),
        VELVET
    );
    assert_eq!(t.push(Material { name: "cloth".into(), sheen: 0.0, ..t.get(VELVET).clone() }), CLOTH);
    let toned = |pattern, scale, grain| Material {
        name: "toned".into(),
        roughness: 0.4,
        grain,
        texture: Texture { pattern, scale, tone: 0.3, gloss: 0.3, stretch: 10.0, ..Default::default() },
        ..Default::default()
    };
    assert_eq!(t.push(toned(Pattern::Noise, 6.0, Grain::Linear(0.0))), NOISY);
    assert_eq!(t.push(toned(Pattern::Streaks, 3.0, Grain::Linear(0.52))), STREAKED);
    assert_eq!(t.push(toned(Pattern::Streaks, 3.0, Grain::Radial)), RINGED);
    // A glossy metal, whose flat face shows a change of roughness; a
    // dielectric's barely does.
    let raised = |scale| Material {
        name: "raised".into(),
        roughness: 0.2,
        metallic: 1.0,
        texture: Texture { pattern: Pattern::Noise, scale, relief: 0.6, ..Default::default() },
        ..Default::default()
    };
    assert_eq!(t.push(raised(6.0)), HAMMERED);
    assert_eq!(t.push(raised(fairlightui_core::texture::RELIEF_FINEST)), TOO_FINE);
    assert_eq!(t.push(toned(Pattern::Noise, 3.0, Grain::Linear(0.0))), NOISY_HALF);
    assert_eq!(t.push(toned(Pattern::Dimples, 10.0, Grain::Linear(0.0))), DIMPLED);
    assert_eq!(t.push(toned(Pattern::Pebbles, 10.0, Grain::Linear(0.0))), PEBBLED);
    t
}

fn shot(r: &mut Renderer, list: &DisplayList, transform: OutputTransform) -> Image {
    shot_with_gamma(r, list, transform, OOTF_UNITY)
}

fn shot_with_gamma(
    r: &mut Renderer,
    list: &DisplayList,
    transform: OutputTransform,
    gamma: f32,
) -> Image {
    let mats = materials();
    let empty = Default::default();
    let frame = Frame {
        display: list,
        materials: &mats,
        lighting: RIG,
        transform,
        white_scale: 1.0,
        gamma,
        glyphs: &empty,
        view: fairlightui_gpu::View::Lit,
    };
    r.render_to_image(&frame, W, H)
}

/// How far apart two 8-bit channels are.
fn diff(a: [u8; 4], b: [u8; 4]) -> i32 {
    (0..3).map(|i| (a[i] as i32 - b[i] as i32).abs()).max().unwrap()
}

/// One half-precision float, widened.
///
/// Half bias is 15 and single's is 127, hence the 112: the mantissa moves up
/// thirteen bits and the exponent gets the difference. Subnormals are the
/// branch that cannot be done by shifting.
fn f16_to_f32(bits: u16) -> f32 {
    let sign = u32::from(bits >> 15) << 31;
    let exp = u32::from((bits >> 10) & 0x1f);
    let frac = u32::from(bits & 0x3ff);
    let mag = match exp {
        0 if frac == 0 => 0.0,
        0 => frac as f32 * 2f32.powi(-24),
        _ => f32::from_bits(((exp + 112) << 23) | (frac << 13)),
    };
    f32::from_bits(sign | mag.to_bits())
}

/// The centre pixel, rendered to a float surface and read back as linear light.
///
/// `render_to_image` is fixed to `Rgba8UnormSrgb`, where the hardware applies
/// the transfer function on write. This is the same trip through an
/// `Rgba16Float` target, where nothing does — which is what makes it a check on
/// what the output pass actually emits.
fn centre_linear(r: &mut Renderer, list: &DisplayList, white_scale: f32) -> [f32; 4] {
    centre_linear_as(r, list, white_scale, RIG, OutputTransform::Sdr)
}

/// The same, reading the float target so a value above diffuse white survives.
///
/// Eight bits cannot hold what an HDR transform exists to produce, so a test
/// about the headroom has to look here rather than at a quantized screenshot.
fn centre_linear_as(
    r: &mut Renderer,
    list: &DisplayList,
    white_scale: f32,
    lighting: Lighting,
    transform: OutputTransform,
) -> [f32; 4] {
    let mats = materials();
    let empty = Default::default();
    let frame = Frame {
        display: list,
        materials: &mats,
        lighting,
        transform,
        white_scale,
        gamma: OOTF_UNITY,
        glyphs: &empty,
        view: fairlightui_gpu::View::Lit,
    };
    let format = wgpu::TextureFormat::Rgba16Float;
    let texture = r.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("float readback"),
        size: wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    r.render(&frame, &view, format, W, H);

    let unpadded = W * 8;
    let padded = unpadded.div_ceil(256) * 256;
    let buffer = r.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("float readback"),
        size: u64::from(padded * H),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = r.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded),
                rows_per_image: Some(H),
            },
        },
        wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
    );
    r.queue.submit(Some(enc.finish()));

    let slice = buffer.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |v| {
        let _ = tx.send(v);
    });
    r.device
        .poll(wgpu::PollType::Wait { submission_index: None, timeout: None })
        .expect("poll");
    rx.recv().expect("map").expect("map");

    let data = slice.get_mapped_range().expect("mapped range");
    let at = (H / 2 * padded + W / 2 * 8) as usize;
    let mut out = [0.0; 4];
    for (i, c) in out.iter_mut().enumerate() {
        *c = f16_to_f32(u16::from_le_bytes([data[at + i * 2], data[at + i * 2 + 1]]));
    }
    drop(data);
    buffer.unmap();
    out
}

/// A float surface shows the same picture as the sRGB one.
///
/// This is the claim `surface_choice` rests on, and the reason the scRGB path
/// needs no shader change: the output pass writes linear light and lets the
/// `*Srgb` surface encode it, so a linear surface receives exactly the same
/// numbers and the encode is simply not applied. If anything in the output
/// pass ever encoded, clamped, or premultiplied on the way out, the two
/// surfaces would disagree and this is where it would show.
#[test]
fn a_float_surface_carries_the_same_picture_as_an_srgb_one() {
    gpu_test!(r, {
        for hex in [0x4fc3f7u32, 0x101014, 0xc0c0c0] {
            let scene = one_rect(Color::hex(hex), Relief::FLAT);
            let srgb = shot(&mut r, &scene, OutputTransform::Sdr).pixel(W / 2, H / 2);
            let linear = centre_linear(&mut r, &scene, 1.0);
            let encoded =
                Color { r: linear[0], g: linear[1], b: linear[2], a: linear[3] }.to_srgb8();
            assert!(
                diff(srgb, encoded) <= 1,
                "{hex:#08x}: srgb surface {srgb:?}, float surface encodes to {encoded:?}"
            );
        }
    });
}

/// A canvas is drawn through an `*Srgb` view of an 8-bit format, and shows
/// the same picture as an `*Srgb` surface.
///
/// A browser offers no `*Srgb` canvas, so the web draws into `Bgra8Unorm` or
/// `Rgba8Unorm` through a view that encodes on write. If the encode were lost
/// on the way -- the view's format ignored, or the plain format drawn into --
/// the picture would come out linear and visibly dark.
#[test]
fn a_canvas_drawn_through_an_srgb_view_matches_an_srgb_surface() {
    gpu_test!(r, {
        needs_view_formats!();
        for hex in [0x4fc3f7u32, 0x101014, 0xc0c0c0] {
            let scene = one_rect(Color::hex(hex), Relief::FLAT);
            let srgb = shot(&mut r, &scene, OutputTransform::Sdr).pixel(W / 2, H / 2);
            let canvas = centre_through_view(&mut r, &scene, wgpu::TextureFormat::Bgra8Unorm);
            let canvas = [canvas[2], canvas[1], canvas[0], canvas[3]];
            assert!(diff(srgb, canvas) <= 1, "{hex:#08x}: srgb surface {srgb:?}, canvas {canvas:?}");
        }
    });
}

/// The centre pixel's bytes, drawn into `format` as a surface would be.
fn centre_through_view(r: &mut Renderer, list: &DisplayList, format: wgpu::TextureFormat) -> [u8; 4] {
    through_view(r, list, format)[(H / 2 * W + W / 2) as usize]
}

/// Every pixel's bytes, row by row, drawn into `format` as a surface would be:
/// through `fairlightui_gpu::drawn_format`, listed in the texture's view
/// formats.
fn through_view(r: &mut Renderer, list: &DisplayList, format: wgpu::TextureFormat) -> Vec<[u8; 4]> {
    let mats = materials();
    let empty = Default::default();
    let frame = Frame {
        display: list,
        materials: &mats,
        lighting: RIG,
        transform: OutputTransform::Sdr,
        white_scale: 1.0,
        gamma: OOTF_UNITY,
        glyphs: &empty,
        view: fairlightui_gpu::View::Lit,
    };
    let drawn = fairlightui_gpu::drawn_format(format);
    let view_formats = fairlightui_gpu::surface_view_formats(format);
    let texture = r.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("canvas stand-in"),
        size: wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &view_formats,
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor { format: Some(drawn), ..Default::default() });
    r.render(&frame, &view, drawn, W, H);

    let padded = (W * 4).div_ceil(256) * 256;
    let buffer = r.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("canvas readback"),
        size: u64::from(padded * H),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut enc = r.device.create_command_encoder(&Default::default());
    enc.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(H) },
        },
        wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
    );
    r.queue.submit(Some(enc.finish()));

    let slice = buffer.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |v| {
        let _ = tx.send(v);
    });
    r.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("poll");
    rx.recv().expect("map").expect("map");

    let data = slice.get_mapped_range().expect("mapped range");
    let mut out = Vec::new();
    for y in 0..H {
        for x in 0..W {
            let at = (y * padded + x * 4) as usize;
            out.push([data[at], data[at + 1], data[at + 2], data[at + 3]]);
        }
    }
    drop(data);
    buffer.unmap();
    out
}

/// A screen's 8-bit target is dithered, and an image read back is not.
///
/// A flat field whose true level falls between two of the target's: read back,
/// every pixel rounds to the nearer; on a screen, the pixels are spread over
/// the levels either side, never more than one from the nearer, so that
/// their mean is the true level rather than the rounded one. That mean is
/// what keeps a slow ramp a ramp instead of flat bands with a line between.
#[test]
fn an_eight_bit_screen_is_dithered_and_an_image_is_not() {
    gpu_test!(r, {
        needs_view_formats!();
        let encode = |l: f32| {
            let e = if l <= 0.0031308 { l * 12.92 } else { 1.055 * l.powf(1.0 / 2.4) - 0.055 };
            e * 255.0
        };
        for hex in [0x2f2f34u32, 0x101014, 0x4fc3f7, 0xc0c0c0] {
            let scene = one_rect(Color::hex(hex), Relief::FLAT);
            let linear = centre_linear(&mut r, &scene, 1.0);
            let image = shot(&mut r, &scene, OutputTransform::Sdr);
            let screen = through_view(&mut r, &scene, wgpu::TextureFormat::Rgba8Unorm);
            for c in 0..3 {
                let truth = encode(linear[c]);
                // The hardware's encode and this one can round a level apart.
                let nearer = image.pixel(0, 0)[c] as i32;
                assert!((nearer as f32 - truth).abs() <= 1.0, "{hex:#08x} channel {c}: read back {nearer}, true {truth}");
                for y in 0..H {
                    for x in 0..W {
                        assert_eq!(image.pixel(x, y)[c] as i32, nearer, "{hex:#08x} channel {c}: read back");
                    }
                }
                assert!(
                    screen.iter().all(|p| (p[c] as i32 - nearer).abs() <= 1),
                    "{hex:#08x} channel {c}: a screen pixel strays past the levels either side of {truth}"
                );
                // The target's own encode is the hardware's, which the graphics
                // APIs let stray over half a level from the formula above. Mesa's
                // and Metal's run a tenth to a sixth of a level high in the darks,
                // so the mean is held to a fifth: loose enough for them, and the
                // dither's presence is pinned by the checks either side.
                let mean = screen.iter().map(|p| f32::from(p[c])).sum::<f32>() / screen.len() as f32;
                assert!(
                    (mean - truth).abs() < 0.2,
                    "{hex:#08x} channel {c}: the screen averages {mean}, the true level is {truth}"
                );
                let between = (truth - truth.floor() - 0.5).abs() < 0.4;
                let levels = screen.iter().map(|p| p[c]).collect::<std::collections::BTreeSet<_>>();
                assert!(!between || levels.len() > 1, "{hex:#08x} channel {c}: no dither at {truth}");
            }
        }
    });
}

/// The anchor is a plain multiply on the way out, and nothing else moves.
///
/// This is what lifts diffuse white to the user's paper white on Windows,
/// where scRGB puts 1.0 at 80 nits. The property worth pinning is that it
/// happens *after* the tone curve: the curve keeps working in multiples of
/// diffuse white on every platform, and the anchor only restates the answer in
/// the surface's units. If it ever moved ahead of the curve, the shoulder
/// would compress a different set of values and this would stop being a clean
/// ratio.
#[test]
fn the_white_anchor_scales_the_output_and_leaves_the_curve_alone() {
    gpu_test!(r, {
        let scene = one_rect(Color::hex(0x4fc3f7), Relief::FLAT);
        let plain = centre_linear(&mut r, &scene, 1.0);
        let lifted = centre_linear(&mut r, &scene, 2.5);
        for c in 0..3 {
            assert!(
                (lifted[c] - plain[c] * 2.5).abs() < 1e-2,
                "channel {c}: {} at 1x became {} at 2.5x",
                plain[c],
                lifted[c]
            );
        }
        // Coverage is not light and must not be scaled with it.
        assert!((lifted[3] - plain[3]).abs() < 1e-3, "alpha moved: {plain:?} -> {lifted:?}");
    });
}

#[test]
fn the_cpu_preview_predicts_the_gpu() {
    // The invariant that actually matters. The swatch sheet is generated on the
    // CPU with `shade_flat`; if it disagreed with the renderer it would be a
    // preview that lies, which is worse than having none.
    gpu_test!(r, {
        let mats = materials();
        for hex in [0x27272du32, 0x343434, 0x3f3f3f, 0x424648, 0x9898a8, 0xc0c0c0] {
            let a = Color::hex(hex);
            let cpu = OutputTransform::Sdr
                .apply(shade_flat(a, mats.get(MaterialId::DEFAULT), Color::BLACK, &RIG))
                .to_srgb8();
            let img = shot(&mut r, &one_rect(a, Relief::FLAT), OutputTransform::Sdr);
            let gpu = img.pixel(W / 2, H / 2);
            assert!(
                diff(cpu, gpu) <= 1,
                "#{hex:06x}: preview says #{:02x}{:02x}{:02x}, renderer says {}",
                cpu[0],
                cpu[1],
                cpu[2],
                img.hex(W / 2, H / 2)
            );
        }
    });
}

#[test]
fn the_cpu_preview_predicts_the_gpu_under_a_tinted_key() {
    // The key's colour multiplies its share of every term, diffuse,
    // specular, coat and sheen, and none of the ambient's. A metal takes it
    // through its specular alone, and a coat through its own lobe.
    gpu_test!(r, {
        let mats = materials();
        let mut sheened = mats.clone();
        let velvet = sheened.push(Material { name: "velvet".into(), sheen: 1.0, sheen_roughness: 0.4, ..Default::default() });
        for key in [0xffc890u32, 0x80b0ff] {
            let rig = Lighting { key_color: Color::hex(key), bloom_strength: 0.0, ..RIG };
            for (id, table) in [(MaterialId::DEFAULT, &mats), (SATIN, &mats), (COATED_PAINT, &mats), (velvet, &sheened)] {
                let a = Color::hex(0x8a7a6a);
                let cpu = OutputTransform::Sdr.apply(shade_flat(a, table.get(id), Color::BLACK, &rig)).to_srgb8();
                let empty = Default::default();
                let img = r.render_to_image(
                    &Frame {
                        display: &one_rect(Finish::new(a).with_material(id), Relief::FLAT),
                        materials: table,
                        lighting: rig,
                        transform: OutputTransform::Sdr,
                        white_scale: 1.0,
                        gamma: 1.0,
                        glyphs: &empty,
                        view: fairlightui_gpu::View::Lit,
                    },
                    W,
                    H,
                );
                let gpu = img.pixel(W / 2, H / 2);
                assert!(
                    diff(cpu, gpu) <= 1,
                    "key #{key:06x}, {id:?}: preview says {cpu:?}, renderer says {gpu:?}"
                );
            }
            let plain = OutputTransform::Sdr
                .apply(shade_flat(Color::hex(0x8a7a6a), mats.get(MaterialId::DEFAULT), Color::BLACK, &RIG))
                .to_srgb8();
            let tinted = shot_lit(&mut r, &one_rect(Color::hex(0x8a7a6a), Relief::FLAT), rig).pixel(W / 2, H / 2);
            assert!(diff(plain, tinted) > 4, "key #{key:06x} changed nothing: {plain:?} {tinted:?}");
        }
    });
}

#[test]
fn the_default_gamma_renders_bit_for_bit_what_no_gamma_did() {
    // The knob nobody turned. `pow(x, 1.0)` is `exp2(1.0 * log2(x))` on some
    // drivers and is not the identity there, so the shader branches on unity;
    // this is what says the branch is really taken.
    gpu_test!(r, {
        for hex in [0x000000u32, 0x020202, 0x343434, 0x9898a8, 0xe0e0e0] {
            let a = Color::hex(hex);
            let list = one_rect(a, Relief::FLAT);
            let base = shot(&mut r, &list, OutputTransform::Sdr);
            let same = shot_with_gamma(&mut r, &list, OutputTransform::Sdr, 1.0);
            assert_eq!(
                base.pixel(W / 2, H / 2),
                same.pixel(W / 2, H / 2),
                "#{hex:06x} moved under an exponent of one"
            );
        }
    });
}

#[test]
fn a_frame_drawn_after_others_is_drawn_as_it_was_before_them() {
    // Bind groups are kept with the targets and the curve texture is kept and
    // written over, so a frame drawn after others -- layered and not, with
    // more text and with less -- must come out byte for byte as it did before
    // them. The suite's one shared renderer, not a fresh one beside it: two
    // devices alive at once is what `shared` exists to avoid, and a second
    // one here segfaulted the run.
    let Some((long, long_glyphs)) = text_scene("A great deal more text than the frame after it", 18.0) else { return };
    let Some((short, short_glyphs)) = text_scene("Hi", 30.0) else { return };
    let mats = materials();
    let draw = |r: &mut Renderer, list: &DisplayList, glyphs: &fairlightui_gpu::GlyphAtlas| {
        let frame = Frame {
            display: list,
            materials: &mats,
            lighting: RIG,
            transform: OutputTransform::Sdr,
            white_scale: 1.0,
            gamma: OOTF_UNITY,
            glyphs,
            view: fairlightui_gpu::View::Lit,
        };
        r.render_to_image(&frame, W, H)
    };
    gpu_test!(r, {
        let before = draw(&mut r, &short, &short_glyphs);
        let brushed = one_rect(Finish::new(Color::hex(0xb8b8b8)).with_material(BRUSHED[0]), Relief::FLAT);
        let _ = draw(&mut r, &brushed, &Default::default());
        let _ = draw(&mut r, &long, &long_glyphs);
        let after = draw(&mut r, &short, &short_glyphs);
        assert!(before.pixels == after.pixels, "a frame drawn after others differs from the same frame drawn before them");
    });
}

#[test]
fn a_pooled_target_carries_nothing_from_the_frame_before() {
    // Attachments are reused between frames of the same size, so anything a
    // pass does not clear is last frame's. The grain buffer is the one that
    // nearly got it: its pass used to be skipped whole when no material had a
    // grain, which was safe only while the texture was freshly allocated.
    //
    // Rendered twice into the same `Renderer` -- which is what `shared()` gives
    // every test here -- a brushed frame followed by a plain one must look
    // exactly like the plain one on its own.
    gpu_test!(r, {
        let mats = materials();
        let brushed = BRUSHED[0];
        let colour = Color::hex(0xb8b8b8);
        let plain = one_rect(colour, Relief::FLAT);

        // The plain frame with nothing before it, from a renderer that has
        // only ever drawn plain frames.
        let alone = shot(&mut r, &plain, OutputTransform::Sdr).pixel(W / 2, H / 2);

        // Now dirty the grain buffer, then draw the plain frame again.
        let _ = shot(&mut r, &one_rect(Finish::new(colour).with_material(brushed), Relief::FLAT), OutputTransform::Sdr);
        let after = shot(&mut r, &plain, OutputTransform::Sdr).pixel(W / 2, H / 2);

        assert_eq!(alone, after, "a plain frame inherited the grain of the one before it");
        let _ = mats;
    });
}

#[test]
fn the_two_hdr_rolloffs_agree() {
    // The last of the twinned output functions to have no agreement check.
    // `the_cpu_preview_predicts_the_gpu_for_emitters_too` walks `Linear` and
    // `Sdr`, so the shoulder above diffuse white was checked in one spelling
    // and the headroom shoulder in neither.
    gpu_test!(r, {
        let mats = materials();
        let rig = Lighting { bloom_strength: 0.0, ..RIG };
        for headroom in [1.0f32, 2.0, 4.0] {
            let t = OutputTransform::Hdr { headroom };
            // Below white, at white, and well past it: the rolloff is the
            // identity in the first case and asymptotic in the last, and only
            // an emitter reaches the part that does any work.
            for strength in [0.0f32, 1.0, 6.0] {
                let a = Color::hex(0x4fc3f7);
                let granted = t.grant_emission_color(a.scale(strength));
                let cpu = t.apply(shade_flat(a, mats.get(MaterialId::DEFAULT), granted, &rig));
                // An HDR target is float, so compare there: quantizing to
                // eight bits would hide exactly the range this exists for.
                let gpu = centre_linear_as(
                    &mut r,
                    &one_rect(Finish::new(a).with_emission(a.scale(strength)), Relief::FLAT),
                    1.0,
                    rig,
                    t,
                );
                for i in 0..3 {
                    let (c, g) = ([cpu.r, cpu.g, cpu.b][i], gpu[i]);
                    assert!(
                        (c - g).abs() <= 0.02 * headroom,
                        "headroom {headroom}, {strength}x, channel {i}: cpu {c}, gpu {g}"
                    );
                }
            }
        }
    });
}

#[test]
fn the_two_ootfs_agree() {
    // The transform is spelled twice, once in Rust and once in WGSL, and
    // nothing but this holds them equal. The same duty
    // `the_cpu_preview_predicts_the_gpu` does for the shading model.
    gpu_test!(r, {
        let mats = materials();
        for gamma in [0.8f32, 1.2, 1.5] {
            for hex in [0x1a1a1au32, 0x343434, 0x9898a8] {
                let a = Color::hex(hex);
                let lit = shade_flat(a, mats.get(MaterialId::DEFAULT), Color::BLACK, &RIG);
                let scened = ootf([lit.r, lit.g, lit.b], gamma);
                let cpu = OutputTransform::Sdr
                    .apply(Color::linear(scened[0], scened[1], scened[2], lit.a))
                    .to_srgb8();
                let img = shot_with_gamma(
                    &mut r,
                    &one_rect(a, Relief::FLAT),
                    OutputTransform::Sdr,
                    gamma,
                );
                assert!(
                    diff(cpu, img.pixel(W / 2, H / 2)) <= 1,
                    "gamma {gamma}, #{hex:06x}: cpu says #{:02x}{:02x}{:02x}, gpu says {}",
                    cpu[0],
                    cpu[1],
                    cpu[2],
                    img.hex(W / 2, H / 2)
                );
            }
        }
    });
}

#[test]
fn gamma_darkens_a_midtone_and_holds_black() {
    // The behaviour a viewer is reaching for, through the whole pipeline
    // rather than in the arithmetic: raise it and the midtones come down,
    // lower it and they lift, and black is a fixed point either way.
    gpu_test!(r, {
        let mid = one_rect(Color::hex(0x808080), Relief::FLAT);
        let at = |r: &mut Renderer, g: f32| {
            shot_with_gamma(r, &mid, OutputTransform::Sdr, g).pixel(W / 2, H / 2)[0]
        };
        let (lifted, unity, deepened) = (at(&mut r, 0.8), at(&mut r, 1.0), at(&mut r, 1.2));
        assert!(deepened < unity, "1.2 did not darken: {deepened} vs {unity}");
        assert!(lifted > unity, "0.8 did not lift: {lifted} vs {unity}");

        let black = one_rect(Color::BLACK, Relief::FLAT);
        // Black has a specular sheen on the default material, so the fixed
        // point to check is the value, not zero: whatever it is, gamma must
        // not be what moves it.
        let dark_unity = shot_with_gamma(&mut r, &black, OutputTransform::Sdr, 1.0);
        let dark_deep = shot_with_gamma(&mut r, &black, OutputTransform::Sdr, 1.2);
        assert!(
            dark_deep.pixel(W / 2, H / 2)[0] <= dark_unity.pixel(W / 2, H / 2)[0],
            "gamma lifted a black surface"
        );
    });
}

#[test]
fn the_cpu_preview_predicts_the_gpu_for_what_reflects_the_studio() {
    // The studio is reflected by every material, through the split sum, and a
    // flat face reflects the card behind the camera. Glossy and rough, metal
    // and not, coated and bare, the preview has to agree, or a term is in one
    // model only.
    gpu_test!(r, {
        let mats = materials();
        let mut seen = Vec::new();
        for (id, hex) in [
            (LACQUER, 0x1c1c20u32),
            (LACQUER, 0x9898a8),
            (CHROME, 0xc8c8cc),
            (SATIN, 0xc8c8cc),
            (COATED_PAINT, 0x1c1c20),
            (COATED_PAINT, 0x9898a8),
            (COATED_METAL, 0xc8c8cc),
            (FROSTED_COAT, 0x1c1c20),
            (VELVET, 0x1c1c20),
            (VELVET, 0x6a2030),
        ] {
            let colour = Color::hex(hex);
            let m = mats.get(id);
            let cpu =
                OutputTransform::Sdr.apply(shade_flat(colour, m, Color::BLACK, &RIG)).to_srgb8();
            let img = shot(
                &mut r,
                &one_rect(Finish::new(colour).with_material(id), Relief::FLAT),
                OutputTransform::Sdr,
            );
            let gpu = img.pixel(W / 2, H / 2);
            assert!(
                diff(cpu, gpu) <= 1,
                "{} #{hex:06x}: preview says #{:02x}{:02x}{:02x}, renderer says {}",
                m.name,
                cpu[0],
                cpu[1],
                cpu[2],
                img.hex(W / 2, H / 2)
            );
            seen.push(gpu[0]);
        }
        // A polished metal and a satin one of the same colour are different
        // surfaces on a flat face, or the studio is not doing its job.
        assert!(seen[2].abs_diff(seen[3]) > 4, "chrome and satin agree: {seen:?}");
        // And a coat is visible on a flat face too: what it gives back of the
        // card behind the camera, where the paint under it is dark, and what
        // it takes, where the metal under it is bright.
        assert!(seen[4] != seen[0] && seen[6] < seen[3], "the coat changed nothing: {seen:?}");
        // A satin coat is not a polished one.
        assert!(seen[7] != seen[4], "the coat's roughness changed nothing: {seen:?}");
        // A sheen head on is all but nothing, which is right and is why
        // `a_sheen_rims_a_dome_and_leaves_its_face_alone` looks at a dome.
    });
}

#[test]
fn the_cpu_preview_predicts_the_gpu_for_a_grained_surface_too() {
    // A flat rect is where the two models are directly comparable: every
    // fragment shares one normal, so the renderer is solving exactly the
    // problem `flat_specular` states. That makes this the one place the double
    // angle round trip can be checked end to end -- the grain angle goes to the
    // GPU as an angle, is written to the buffer doubled, and is halved again in
    // the deferred pass, and a sign lost anywhere in that would land here.
    gpu_test!(r, {
        let mats = materials();
        let colour = Color::hex(0xb8b8b8);
        let mut seen = Vec::new();
        for id in BRUSHED {
            let m = mats.get(id);
            let cpu =
                OutputTransform::Sdr.apply(shade_flat(colour, m, Color::BLACK, &RIG)).to_srgb8();
            let img = shot(
                &mut r,
                &one_rect(Finish::new(colour).with_material(id), Relief::FLAT),
                OutputTransform::Sdr,
            );
            let gpu = img.pixel(W / 2, H / 2);
            assert!(
                diff(cpu, gpu) <= 1,
                "{:?}: preview says #{:02x}{:02x}{:02x}, renderer says {}",
                m.grain,
                cpu[0],
                cpu[1],
                cpu[2],
                img.hex(W / 2, H / 2)
            );
            seen.push(gpu[0]);
        }
        // And the agreement has to be on something that moved. Three angles of
        // the same brushing must not render alike, or the test above would pass
        // just as well with the grain thrown away on both sides.
        let (lo, hi) = (*seen.iter().min().unwrap(), *seen.iter().max().unwrap());
        assert!(hi - lo > 8, "the grain angle changed nothing: {seen:?}");
    });
}

#[test]
fn a_grain_shapes_the_studio_it_reflects_and_not_only_the_key() {
    // With the key off, all a metal shows is the studio. Until the studio's
    // reflection was taken about a normal bent by the grain, a brushed dome
    // drew the same at every grain angle with the key off, because only the
    // key's highlight knew about the grain.
    gpu_test!(r, {
        let mats = materials();
        let studio_only = Lighting { key_intensity: 0.0, ..RIG };
        let mut at = |id| {
            let list = one_rect(Finish::new(Color::hex(0xc8c8cc)).with_material(id), Relief::dome(8.0));
            let empty = Default::default();
            let frame = Frame {
                display: &list,
                materials: &mats,
                lighting: studio_only,
                transform: OutputTransform::Sdr,
                white_scale: 1.0,
                gamma: OOTF_UNITY,
                glyphs: &empty,
                view: fairlightui_gpu::View::Lit,
            };
            r.render_to_image(&frame, W, H)
        };
        let (along_x, along_y) = (at(BRUSHED[0]), at(BRUSHED[2]));
        let mut moved = 0;
        for y in 0..H {
            for x in 0..W {
                if diff(along_x.pixel(x, y), along_y.pixel(x, y)) > 4 {
                    moved += 1;
                }
            }
        }
        assert!(moved > (W * H) as usize / 20, "a quarter turn of the grain moved {moved} pixels of the studio");
        // A flat face is untouched -- seen head on, the bent normal is the
        // surface's -- which `the_cpu_preview_predicts_the_gpu_for_a_grained_surface_too`
        // holds, since the preview has no term for the bend at all.
    });
}

#[test]
fn a_sheen_rims_a_dome_and_leaves_its_face_alone() {
    // Fibres are lit along their length at grazing, so a sheen is a pale rim
    // where a dome turns away and next to nothing where it faces the viewer.
    // That is the whole look of velvet, and the opposite of what a rough GGX
    // lobe does.
    gpu_test!(r, {
        let mats = materials();
        let mut at = |id| {
            let list = one_rect(Finish::new(Color::hex(0x4a2030)).with_material(id), Relief::dome(8.0));
            let empty = Default::default();
            let frame = Frame {
                display: &list,
                materials: &mats,
                lighting: RIG,
                transform: OutputTransform::Sdr,
                white_scale: 1.0,
                gamma: OOTF_UNITY,
                glyphs: &empty,
                view: fairlightui_gpu::View::Lit,
            };
            r.render_to_image(&frame, W, H)
        };
        let (velvet, cloth) = (at(VELVET), at(CLOTH));
        // The lift, averaged over each ring of pixels at a distance in from
        // the edge. A rect's dome slopes in its outer few pixels and is
        // nearly flat inside them.
        let mut rings = vec![(0i32, 0i32); (W.min(H) / 2) as usize];
        for y in 0..H {
            for x in 0..W {
                let d = velvet.pixel(x, y)[0] as i32 - cloth.pixel(x, y)[0] as i32;
                let e = x.min(y).min(W - 1 - x).min(H - 1 - y) as usize;
                rings[e].0 += d;
                rings[e].1 += 1;
            }
        }
        let lift = |e: usize| rings[e].0 as f32 / rings[e].1 as f32;
        let inside = (8..rings.len()).map(lift).fold(0.0f32, f32::max);
        // Measured: 5.2 levels a pixel in, where the dome turns away, and no
        // ring from eight pixels in above 0.3.
        assert!(lift(1) > 3.0, "the rim was lifted by {} levels", lift(1));
        assert!(inside < 1.0, "the face was lifted by up to {inside} levels");
    });
}

#[test]
fn a_turned_grain_is_the_same_surface_either_side_of_its_centre() {
    // A grain is an orientation, not a heading, so a lathe's grain at a point
    // and at the point opposite it are the *same* grain -- and on a flat rect
    // nothing else varies, so the two pixels have to come out identical. That
    // is the property the double angle exists to give: at plain angle the two
    // are half a turn apart and would shade differently.
    //
    // The second half is what stops it passing trivially. A quarter turn away
    // the grain really is perpendicular, so those pixels must differ, or a
    // renderer ignoring the grain entirely would satisfy the first assertion.
    gpu_test!(r, {
        let list = one_rect(Finish::new(Color::hex(0xb8b8b8)).with_material(TURNED), Relief::FLAT);
        let img = shot(&mut r, &list, OutputTransform::Sdr);
        // A pixel's centre sits at a half integer, so the one diametrically
        // opposite `(x, y)` in a full-bleed rect is `(W - 1 - x, H - 1 - y)`.
        // Mirroring about `W / 2` instead leaves the pair a pixel apart, which
        // on this surface is a few degrees of grain and seventeen levels of
        // grey -- a real asymmetry, and not the one under test.
        let opposite = |x: u32, y: u32| img.pixel(W - 1 - x, H - 1 - y);
        let d = W.min(H) / 4;
        for (x, y) in [(W / 2 + d, H / 2), (W / 2, H / 2 + d), (W / 2 + d, H / 2 + d)] {
            assert_eq!(
                img.pixel(x, y),
                opposite(x, y),
                "the grain differed across the centre at ({x}, {y})"
            );
        }
        let (along, across) = (img.pixel(W / 2 + d, H / 2), img.pixel(W / 2, H / 2 + d));
        assert!(
            diff(along, across) > 8,
            "a quarter turn of the grain changed nothing: {along:?} vs {across:?}"
        );

        // And it runs *around* the centre rather than out from it. Directly
        // right of centre a turned grain points straight up the screen, so that
        // pixel has to match the same metal brushed at a right angle and not
        // the one brushed along x. Without the half turn the two swap, which
        // turns a knob cap's ring into a starburst and nothing else notices.
        let mut at = |id| {
            let list = one_rect(Finish::new(Color::hex(0xb8b8b8)).with_material(id), Relief::FLAT);
            shot(&mut r, &list, OutputTransform::Sdr).pixel(W / 2 + d, H / 2)
        };
        let (perpendicular, parallel) = (at(BRUSHED[2]), at(BRUSHED[0]));
        //
        // Compared as *which of the two it is nearer*, not against a tolerance:
        // the pixel's centre sits half a pixel off the axis, so the grain there
        // is a degree or two past the right angle, and on this surface a degree
        // is worth several levels of grey.
        //
        // Three times nearer: it was 2 levels against 12 until the energy
        // compensation lifted this metal by six, and is 3 against 11 now.
        let turned = img.pixel(W / 2 + d, H / 2);
        let (near, far) = (diff(turned, perpendicular), diff(turned, parallel));
        assert!(
            near * 3 < far,
            "a turned grain read as {turned:?}: {near} from the perpendicular \
             brushing {perpendicular:?} but {far} from the parallel one {parallel:?}"
        );
    });
}

#[test]
fn an_albedo_arrives_close_to_itself_lifted_by_the_sheen() {
    // Not exactly itself: a dielectric reflects a few percent specularly
    // whatever it is made of -- of the key, and of the studio's card behind
    // the camera -- and that lift is additive, so it is a level or two on a
    // light colour and up to twelve on the darkest in the theme.
    gpu_test!(r, {
        for (hex, tolerance) in [(0x27272du32, 13), (0x3f3f3f, 8), (0x9898a8, 3), (0xc0c0c0, 3)] {
            let img = shot(&mut r, &one_rect(Color::hex(hex), Relief::FLAT), OutputTransform::Sdr);
            let got = img.pixel(W / 2, H / 2);
            let want = [
                ((hex >> 16) & 0xff) as u8,
                ((hex >> 8) & 0xff) as u8,
                (hex & 0xff) as u8,
                0xff,
            ];
            assert!(
                diff(got, want) <= tolerance,
                "#{hex:06x} arrived as {}, further than {tolerance} levels",
                img.hex(W / 2, H / 2)
            );
        }
    });
}

#[test]
fn an_emissive_surface_is_brighter_than_the_same_colour_unlit() {
    gpu_test!(r, {
        let c = Color::hex(0x9898a8);
        let plain = shot(&mut r, &one_rect(c, Relief::FLAT), OutputTransform::Sdr);
        let lit = shot(
            &mut r,
            &one_rect(Finish::new(c).with_material(MaterialId(1)).with_emission(Color::WHITE.scale(6.0)), Relief::FLAT),
            OutputTransform::Sdr,
        );
        let a = plain.pixel(W / 2, H / 2);
        let b = lit.pixel(W / 2, H / 2);
        let lum = |p: [u8; 4]| p[0] as i32 + p[1] as i32 + p[2] as i32;
        assert!(
            lum(b) > lum(a),
            "driving the emitter did nothing: {} then {}",
            plain.hex(W / 2, H / 2),
            lit.hex(W / 2, H / 2)
        );
    });
}

#[test]
fn a_surface_fades_as_one_paint_light_and_relief_together() {
    // What a fading transition draws: the same raised, glowing surface at
    // decreasing alpha over a backdrop. Alpha is coverage, so the paint, the
    // light it makes and the height it stands at all have to go together --
    // half way out is half way to the backdrop, and all the way out is the
    // backdrop alone, with no ghost of the glow or of the shadow it cast.
    gpu_test!(r, {
        let backdrop = Color::hex(0x202020);
        let mut at = |a: f32| {
            let mut b = Builder::new();
            let tree = b.build(Node::fill(Style::stack().fill(), backdrop), |b| {
                let face = Finish::new(Color::hex(0xc0c0c0).with_alpha(a)).with_emission(Color::WHITE.scale(0.5));
                b.leaf(Node::fill(Style::inset_fill(8.0), face).relief(Relief::raised(4.0)));
            });
            let mut m = FixedMetrics::default();
            let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
            shot(&mut r, &display::flatten(tree, &l), OutputTransform::Sdr).pixel(W / 2, H / 2)
        };
        let lum = |p: [u8; 4]| p[0] as i32 + p[1] as i32 + p[2] as i32;
        let (full, half, gone) = (lum(at(1.0)), lum(at(0.5)), lum(at(0.0)));
        let bare = {
            let mut b = Builder::new();
            let tree = b.build(Node::fill(Style::stack().fill(), backdrop), |_| {});
            let mut m = FixedMetrics::default();
            let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
            lum(shot(&mut r, &display::flatten(tree, &l), OutputTransform::Sdr).pixel(W / 2, H / 2))
        };
        assert!(full > half && half > gone, "{full} {half} {gone}");
        assert!((gone - bare).abs() <= 3, "a surface at no alpha left something behind: {gone} against {bare}");
    });
}

#[test]
fn headroom_buys_a_brighter_emitter() {
    // The same scene on two displays. The one with headroom must show more.
    gpu_test!(r, {
        let list = one_rect(
            Finish::new(Color::hex(0x9898a8))
                .with_material(MaterialId(1))
                .with_emission(Color::WHITE.scale(6.0)),
            Relief::FLAT,
        );
        let sdr = shot(&mut r, &list, OutputTransform::Sdr);
        let hdr = shot(&mut r, &list, OutputTransform::Hdr { headroom: 4.0 });
        let lum = |p: [u8; 4]| p[0] as i32 + p[1] as i32 + p[2] as i32;
        assert!(
            lum(hdr.pixel(W / 2, H / 2)) > lum(sdr.pixel(W / 2, H / 2)),
            "sdr {} hdr {}",
            sdr.hex(W / 2, H / 2),
            hdr.hex(W / 2, H / 2)
        );
    });
}

#[test]
fn a_dome_catches_the_light_unevenly() {
    // The headline claim, made measurable: one circle with a dome profile
    // produces shading across its face, which is what replaced six nested
    // gradient rings. A flat disc of the same colour does not.
    gpu_test!(r, {
        let disc = |profile| {
            let mut b = Builder::new();
            let tree = b.build(Node::new(Style::stack().fill()), |b| {
                b.leaf(
                    Node::rounded(Style::stack().at(8.0, 8.0).size(48.0, 48.0), Color::hex(0x424648), 24.0)
                        .relief(Relief { elevation: 6.0, profile, ..Relief::FLAT }),
                );
            });
            let mut m = FixedMetrics::default();
            let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
            display::flatten(tree, &l)
        };

        let domed = shot(&mut r, &disc(Profile::Dome(None)), OutputTransform::Sdr);
        let flat = shot(&mut r, &disc(Profile::Flat), OutputTransform::Sdr);

        // Sample near the top and bottom of the disc, along the key's axis.
        let lum = |img: &Image, y: u32| {
            let p = img.pixel(W / 2, y);
            p[0] as i32 + p[1] as i32 + p[2] as i32
        };
        let dome_spread = (lum(&domed, 14) - lum(&domed, 50)).abs();
        let flat_spread = (lum(&flat, 14) - lum(&flat, 50)).abs();
        assert!(
            dome_spread > flat_spread + 6,
            "a dome should shade across its face: dome spread {dome_spread}, flat {flat_spread}"
        );
    });
}

/// A dome shades the same way whatever it is sitting on.
///
/// The profile used to be scaled from zero rather than from the surface under
/// it, so a raised parent was multiplied by the shape along with the child:
/// a dome whose own relief was `-10` inside a parent at `+10` came out with an
/// amplitude of *nothing* and rendered dead flat, and the same dome on the
/// backdrop dished correctly. The two are the same shape and the pictures have
/// to agree.
#[test]
fn a_dome_is_shaped_from_the_surface_it_sits_on() {
    gpu_test!(r, {
        // `own` is the dome's own relief; `under` is the plane beneath it.
        let dish = |under: f32, own: f32| {
            let mut b = Builder::new();
            let tree = b.build(Node::new(Style::stack().fill()), |b| {
                b.child(
                    Node::fill(Style::inset_fill(0.0), Color::hex(0x707070))
                        .relief(Relief { elevation: under, ..Relief::FLAT }),
                    |b| {
                        b.leaf(
                            Node::rounded(
                                Style::stack().at(8.0, 8.0).size(48.0, 48.0),
                                Color::hex(0x707070),
                                24.0,
                            )
                            .relief(Relief { elevation: own, profile: Profile::Dome(None), ..Relief::FLAT }),
                        );
                    },
                );
            });
            let mut m = FixedMetrics::default();
            let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
            display::flatten(tree, &l)
        };

        let lum = |img: &Image, x: u32, y: u32| {
            let p = img.pixel(x, y);
            p[0] as i32 + p[1] as i32 + p[2] as i32
        };
        // Across the key's axis: the key is above and slightly left, so a dish
        // is dark at the top and bright at the bottom, and a dome is the other
        // way round. The sign of the difference is the shape.
        let mut slope = |list| {
            let img = shot(&mut r, &list, OutputTransform::Sdr);
            lum(&img, 32, 46) - lum(&img, 32, 18)
        };

        let on_backdrop = slope(dish(0.0, -10.0));
        let on_a_plinth = slope(dish(10.0, -10.0));
        let raised = slope(dish(10.0, 10.0));

        assert!(on_backdrop > 20, "a dish on the backdrop should be a dish: {on_backdrop}");
        assert!(
            (on_a_plinth - on_backdrop).abs() < on_backdrop / 4,
            "the same dish on a raised parent should shade the same: \
             {on_a_plinth} against {on_backdrop}"
        );
        assert!(
            raised < -20,
            "and the sign is the shape: a dome on the same plinth should be {raised} < 0"
        );
    });
}

/// A dome's rim angle is the one it was given.
///
/// Plain `dome` is a half-ellipsoid, whose tangent at the rim is vertical
/// whatever its height -- fine on a shallow one, where the wall is a pixel and
/// reads as an edge, and a hard dark band on a tall one that no elevation
/// softens. `dome(angle)` is the curve `1 - (r/R)^n` with `n` solved for the
/// tangent asked for, so the rim is a choice rather than a consequence.
#[test]
fn a_domes_rim_angle_is_the_one_it_was_given() {
    gpu_test!(r, {
        let disc = |profile| {
            let mut b = Builder::new();
            let tree = b.build(Node::new(Style::stack().fill()), |b| {
                b.leaf(
                    Node::rounded(Style::stack().at(8.0, 8.0).size(48.0, 48.0), Color::hex(0x707070), 24.0)
                        .relief(Relief { elevation: 5.0, profile, ..Relief::FLAT }),
                );
            });
            let mut m = FixedMetrics::default();
            let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
            display::flatten(tree, &l)
        };
        // Near the rim on the side turned away from the key, which is where a
        // profile's tangent decides everything.
        let mut rim = |profile| {
            let img = shot(&mut r, &disc(profile), OutputTransform::Sdr);
            let p = img.pixel(40, 53);
            p[0] as i32 + p[1] as i32 + p[2] as i32
        };

        let plain = rim(Profile::Dome(None));
        let soft = rim(Profile::Dome(Some(15f32.to_radians())));
        let steep = rim(Profile::Dome(Some(70f32.to_radians())));

        assert!(
            soft > plain,
            "a shallow rim should catch more light than the ellipsoid's wall: \
             soft {soft}, plain {plain}"
        );
        assert!(
            steep < soft,
            "and a steep one less: steep {steep}, soft {soft}"
        );
    });
}

/// A cylinder in a square-cornered box is a cylinder: the same all along its
/// axis and shaded across it.
#[test]
fn a_square_cylinder_shades_across_its_axis_and_not_along_it() {
    gpu_test!(r, {
        let bar = |profile| {
            let mut b = Builder::new();
            let tree = b.build(Node::new(Style::stack().fill()), |b| {
                b.leaf(
                    Node::fill(Style::stack().at(8.0, 8.0).size(48.0, 48.0), Color::hex(0x707070))
                        .relief(Relief { elevation: 6.0, profile, ..Relief::FLAT }),
                );
            });
            let mut m = FixedMetrics::default();
            let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
            display::flatten(tree, &l)
        };
        let lum = |img: &Image, x: u32, y: u32| {
            let p = img.pixel(x, y);
            p[0] as i32 + p[1] as i32 + p[2] as i32
        };

        let across = shot(&mut r, &bar(Profile::Cylinder(Axis::Horizontal, None)), OutputTransform::Sdr);
        for y in [14, 22, 32, 42, 50] {
            let row: Vec<i32> = (14..50).step_by(6).map(|x| lum(&across, x, y)).collect();
            let spread = row.iter().max().unwrap() - row.iter().min().unwrap();
            assert!(spread <= 3, "a horizontal cylinder should not vary along x at y={y}: {row:?}");
        }
        let slope = lum(&across, 32, 50) - lum(&across, 32, 14);
        assert!(slope < -20, "the key is above, so the top should be the bright side: {slope}");

        let down = shot(&mut r, &bar(Profile::Cylinder(Axis::Vertical, None)), OutputTransform::Sdr);
        for x in [14, 22, 32, 42, 50] {
            let column: Vec<i32> = (14..50).step_by(6).map(|y| lum(&down, x, y)).collect();
            let spread = column.iter().max().unwrap() - column.iter().min().unwrap();
            assert!(spread <= 3, "a vertical cylinder should not vary along y at x={x}: {column:?}");
        }
        let flat = shot(&mut r, &bar(Profile::Flat), OutputTransform::Sdr);
        let side = (lum(&down, 14, 32) - lum(&flat, 14, 32)).abs()
            + (lum(&down, 50, 32) - lum(&flat, 50, 32)).abs();
        assert!(side > 20, "a vertical cylinder's sides should turn away from flat: {side}");
    });
}

/// A pill-shaped cylinder is a capsule, and its caps are hemispheres: the same
/// heights, so the same shading, as a dome of the same circle.
#[test]
fn a_pill_cylinders_caps_are_domes() {
    gpu_test!(r, {
        let shape = |w: f32, profile| {
            let mut b = Builder::new();
            let tree = b.build(Node::new(Style::stack().fill()), |b| {
                b.leaf(
                    Node::rounded(Style::stack().at(8.0, 20.0).size(w, 24.0), Color::hex(0x707070), 12.0)
                        .relief(Relief { elevation: 6.0, profile, ..Relief::FLAT }),
                );
            });
            let mut m = FixedMetrics::default();
            let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
            display::flatten(tree, &l)
        };
        let pill = shot(&mut r, &shape(48.0, Profile::Cylinder(Axis::Horizontal, None)), OutputTransform::Sdr);
        let disc = shot(&mut r, &shape(24.0, Profile::Dome(None)), OutputTransform::Sdr);
        let lum = |img: &Image, x: u32, y: u32| {
            let p = img.pixel(x, y);
            p[0] as i32 + p[1] as i32 + p[2] as i32
        };
        // The left cap, short of where it meets the pill's straight run.
        for (x, y) in [(12, 32), (14, 26), (14, 38), (17, 24), (17, 40)] {
            let (a, b) = (lum(&pill, x, y), lum(&disc, x, y));
            assert!((a - b).abs() <= 6, "the cap at ({x}, {y}) should shade as the dome does: {a} against {b}");
        }
    });
}

/// A cylinder's rim angle is the one it was given, as a dome's is, and a
/// capped cylinder is still the same all along its axis.
#[test]
fn a_cylinders_rim_angle_is_the_one_it_was_given() {
    gpu_test!(r, {
        let bar = |rim| {
            let mut b = Builder::new();
            let tree = b.build(Node::new(Style::stack().fill()), |b| {
                b.leaf(
                    Node::fill(Style::stack().at(8.0, 8.0).size(48.0, 48.0), Color::hex(0x707070))
                        .relief(Relief { elevation: 5.0, profile: Profile::Cylinder(Axis::Horizontal, rim), ..Relief::FLAT }),
                );
            });
            let mut m = FixedMetrics::default();
            let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
            display::flatten(tree, &l)
        };
        let lum = |img: &Image, x: u32, y: u32| {
            let p = img.pixel(x, y);
            p[0] as i32 + p[1] as i32 + p[2] as i32
        };

        let plain = shot(&mut r, &bar(None), OutputTransform::Sdr);
        let soft = shot(&mut r, &bar(Some(15f32.to_radians())), OutputTransform::Sdr);
        let steep = shot(&mut r, &bar(Some(70f32.to_radians())), OutputTransform::Sdr);

        // Near the edge turned away from the key, where the tangent decides.
        let (p, s, t) = (lum(&plain, 32, 53), lum(&soft, 32, 53), lum(&steep, 32, 53));
        assert!(s > p, "a shallow rim should catch more light than the cylinder's wall: soft {s}, plain {p}");
        assert!(t < s, "and a steep one less: steep {t}, soft {s}");

        for y in [14, 32, 50] {
            let row: Vec<i32> = (14..50).step_by(6).map(|x| lum(&soft, x, y)).collect();
            let spread = row.iter().max().unwrap() - row.iter().min().unwrap();
            assert!(spread <= 3, "a capped cylinder should not vary along its axis at y={y}: {row:?}");
        }
    });
}

/// A 48px square at (8, 8) with the given corner radius and profile, rising
/// `elevation`.
fn shaped(radius: f32, elevation: f32, profile: Profile) -> DisplayList {
    let mut b = Builder::new();
    let tree = b.build(Node::new(Style::stack().fill()), |b| {
        b.leaf(
            Node::rounded(Style::stack().at(8.0, 8.0).size(48.0, 48.0), Color::hex(0x707070), radius)
                .relief(Relief { elevation, profile, ..Relief::FLAT }),
        );
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
    display::flatten(tree, &l)
}

/// The largest difference of any channel of any pixel between two images.
fn worst(a: &Image, b: &Image) -> i32 {
    let mut most = 0;
    for y in 0..H {
        for x in 0..W {
            most = most.max(diff(a.pixel(x, y), b.pixel(x, y)));
        }
    }
    most
}

fn edge(cove: Measure, round: Measure, meet: Measure, angle: Option<f32>) -> Option<Edge> {
    Some(Edge { cove, round, meet, angle, plateau_radius: 0.0 })
}

/// An edge profile with no cove and a round to the centre is the dome, with or
/// without a rim angle, and one whose two halves are one straight line is the
/// bevel: the same heights, so the same picture.
#[test]
fn an_edge_profile_draws_the_dome_and_the_bevel_it_generalises() {
    gpu_test!(r, {
        let mut same = |radius: f32, old: Profile, new: Option<Edge>, what: &str| {
            let a = shot(&mut r, &shaped(radius, 5.0, old), OutputTransform::Sdr);
            let b = shot(&mut r, &shaped(radius, 5.0, Profile::Edge([new; 4])), OutputTransform::Sdr);
            let d = worst(&a, &b);
            assert!(d <= 1, "{what} at radius {radius}: {d} apart");
        };
        let dome = edge(Measure::Px(0.0), Measure::Pct(1.0), Measure::Pct(0.0), None);
        // Not a radius between: there the edge is deeper than the corner, and
        // the dome pinches where the edge does not.
        for radius in [24.0, 0.0] {
            same(radius, Profile::Dome(None), dome, "the dome");
        }
        let a = 30f32.to_radians();
        let capped = edge(Measure::Px(0.0), Measure::Pct(1.0), Measure::Pct(0.0), Some(a));
        same(24.0, Profile::Dome(Some(a)), capped, "the capped dome");
        // An angle shallower than the line is met with the line.
        let ramp = edge(Measure::Px(3.0), Measure::Px(3.0), Measure::Pct(0.5), Some(1f32.to_radians()));
        for radius in [8.0, 0.0] {
            same(radius, Profile::Bevel(6.0), ramp, "the bevel");
        }
    });
}

/// An edge deeper than its corner's radius sweeps round the corner rather
/// than mitring in it, as a dome there does.
///
/// Measured across the corner's diagonal under a low key from straight above,
/// which lights a slope facing up and one facing left as differently as it
/// can: a mitre is a step between the two, and a sweep a ramp.
#[test]
fn an_edge_deeper_than_its_corner_does_not_mitre() {
    gpu_test!(r, {
        let rig = Lighting {
            key_azimuth_deg: 0.0,
            key_elevation_deg: 35.0,
            ambient: 0.05,
            shadow_strength: 0.0,
            ao_strength: 0.0,
            bloom_strength: 0.0,
            ..RIG
        };
        // The step across the diagonal, at two depths past the radius.
        let mut step = |profile| {
            let img = shot_lit(&mut r, &shaped(6.0, 6.0, profile), rig);
            [16i32, 20].map(|c| {
                let lum: Vec<i32> = (-5i32..=5)
                    .map(|t| {
                        let q = img.pixel((c + t) as u32, (c - t) as u32);
                        q[0] as i32 + q[1] as i32 + q[2] as i32
                    })
                    .collect();
                lum.windows(2).map(|w| (w[1] - w[0]).abs()).max().unwrap()
            })
        };
        let dome = edge(Measure::Px(0.0), Measure::Pct(1.0), Measure::Pct(0.0), None);
        let mitred = step(Profile::Dome(None));
        let swept = step(Profile::Edge([dome; 4]));
        for (m, s) in mitred.iter().zip(swept) {
            assert!(s * 3 <= m * 2, "the edge should step less across the diagonal than the dome: {swept:?} against {mitred:?}");
        }
    });
}

/// Two edges of different depths meeting at a rounded corner turn into each
/// other round it, rather than meeting in a crease where the shallower one
/// stops being the lower.
///
/// A 6px edge on the top and a 24px one on the left, under a low key from
/// straight above, which lights the top edge's slope and leaves the left's as
/// dark as the plateau. The rows through the top edge cross where the crease
/// was, a step of 40 or more between neighbouring pixels.
#[test]
fn different_edges_turn_into_each_other_round_a_corner() {
    gpu_test!(r, {
        let rig = Lighting {
            key_azimuth_deg: 0.0,
            key_elevation_deg: 35.0,
            ambient: 0.05,
            shadow_strength: 0.0,
            ao_strength: 0.0,
            bloom_strength: 0.0,
            ..RIG
        };
        let narrow = edge(Measure::Px(2.0), Measure::Px(4.0), Measure::Pct(0.5), Some(45f32.to_radians()));
        let wide = edge(Measure::Px(10.0), Measure::Px(14.0), Measure::Pct(0.5), Some(45f32.to_radians()));
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(
                Node::rounded(Style::stack().at(8.0, 8.0).size(112.0, 112.0), Color::hex(0x707070), 8.0)
                    .relief(Relief { elevation: 8.0, profile: Profile::Edge([narrow, wide, wide, wide]), ..Relief::FLAT }),
            );
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(128.0, 128.0), &mut m);
        let img = shot_at(&mut r, &display::flatten(tree, &l), 128, rig);
        let lum = |x: u32, y: u32| {
            let p = img.pixel(x, y);
            p[0] as i32 + p[1] as i32 + p[2] as i32
        };
        // From just inside the outline to well past where the left edge ends.
        for y in [10, 11, 12] {
            let row: Vec<i32> = (12..40).map(|x| lum(x, y)).collect();
            let step = row.windows(2).map(|w| (w[1] - w[0]).abs()).max().unwrap();
            assert!(step <= 20, "the top edge should turn into the left one without a crease at y={y}: {row:?}");
            assert!(row.iter().max().unwrap() - row.iter().min().unwrap() > 40, "and the row should cross the corner's shading, not miss it: {row:?}");
        }
    });
}

/// A frame of `list` as the tests draw it, in the given view.
fn framed<'a>(list: &'a DisplayList, mats: &'a MaterialTable, glyphs: &'a GlyphAtlas, view: View) -> Frame<'a> {
    Frame {
        display: list,
        materials: mats,
        lighting: RIG,
        transform: OutputTransform::Sdr,
        white_scale: 1.0,
        gamma: OOTF_UNITY,
        glyphs,
        view,
    }
}

/// The heights read back are the elevations laid out, in logical pixels
/// whatever the fit: a plateau at its elevation, the backdrop at zero, and a
/// well below it.
#[test]
fn heights_read_back_in_logical_pixels() {
    gpu_test!(r, {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(
                Node::fill(Style::stack().at(4.0, 4.0).size(24.0, 24.0), Color::hex(0x707070))
                    .relief(Relief { elevation: 6.0, profile: Profile::Bevel(4.0), ..Relief::FLAT }),
            );
            b.leaf(
                Node::fill(Style::stack().at(36.0, 4.0).size(24.0, 24.0), Color::hex(0x707070))
                    .relief(Relief { elevation: -3.0, ..Relief::FLAT }),
            );
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
        let list = display::flatten(tree, &l);
        let mats = materials();
        let empty = Default::default();

        let h = r.heights(&framed(&list, &mats, &empty, View::Lit), W, H);
        assert_eq!(h.at(16, 16), 6.0, "the plateau");
        assert_eq!(h.at(48, 16), -3.0, "the well");
        assert_eq!(h.at(32, 48), 0.0, "the backdrop");
        // A pixel's centre two and a half pixels into a 4px bevel.
        assert!((h.at(6, 16) - 3.75).abs() < 0.01, "{}", h.at(6, 16));

        // Twice the size, fitted: the same heights, at twice the pixels.
        let fitted = list.fitted(Fit::contain(Size::new(W as f32, H as f32), fairlightui_core::window::DeviceSize::new(2.0 * W as f32, 2.0 * H as f32)));
        let h2 = r.heights(&framed(&fitted, &mats, &empty, View::Lit), 2 * W, 2 * H);
        assert_eq!(h2.at(32, 32), 6.0);
        assert_eq!(h2.at(96, 32), -3.0);
    });
}

/// The height view is a ramp, lighter the higher, with contour lines where a
/// slope crosses a contour's height and none on a flat.
#[test]
fn the_height_view_is_lighter_higher_with_contours_on_slopes() {
    gpu_test!(r, {
        let lum = |img: &Image, x: u32, y: u32| {
            let p = img.pixel(x, y);
            p[0] as i32 + p[1] as i32 + p[2] as i32
        };
        let list = shaped(0.0, 6.0, Profile::Bevel(12.0));
        let mats = materials();
        let empty = Default::default();
        let img = r.render_to_image(&framed(&list, &mats, &empty, View::Height), W, H);

        let (floor, top) = (lum(&img, 2, 2), lum(&img, 32, 32));
        assert!(top > floor + 200, "the plateau should be lighter than the floor: {top} against {floor}");

        // The bevel rises 6px over 12, so a faint contour crosses nearly
        // every pixel of a row across it and a strong one every fourth: dark
        // pixels among lighter ones.
        let row: Vec<i32> = (8..21).map(|x| lum(&img, x, 32)).collect();
        let dips = row.windows(3).filter(|w| w[1] < w[0] && w[1] < w[2]).count();
        assert!(dips >= 3, "a slope should be crossed by strong contours: {row:?}");
        // On the plateau and the floor, none.
        let flat: Vec<i32> = (24..40).map(|x| lum(&img, x, 32)).collect();
        assert!(flat.iter().all(|v| *v == flat[0]), "a plateau should have no contours: {flat:?}");

        // And the lit picture is not this.
        let lit = r.render_to_image(&framed(&list, &mats, &empty, View::Lit), W, H);
        assert_ne!(lit.pixel(32, 32), img.pixel(32, 32));
    });
}

/// An edge's shape, measured: the cove leaves the plane flat, the halves meet
/// at the height asked for where the cove ends, and the plateau begins where
/// the round does.
#[test]
fn an_edges_heights_are_the_shape_it_was_given() {
    gpu_test!(r, {
        // Wide enough to read at the test's size: 8px of cove, 8px of round,
        // meeting at half of 8px, on the 48px square at (8, 8).
        let e = edge(Measure::Px(8.0), Measure::Px(8.0), Measure::Pct(0.5), Some(45f32.to_radians()));
        let list = shaped(0.0, 8.0, Profile::Edge([e; 4]));
        let mats = materials();
        let empty = Default::default();
        let h = r.heights(&framed(&list, &mats, &empty, View::Lit), W, H);
        // Along the row through the middle, from the left edge in. A pixel's
        // centre is half a pixel in.
        let at = |s: u32| h.at(8 + s, 32);
        assert!(at(0) < 0.05, "the cove's foot should be on the plane: {}", at(0));
        assert!(at(1) - at(0) < at(7) - at(6), "and flatter there than where it meets the round");
        let meet = (at(7) + at(8)) / 2.0;
        assert!((meet - 4.0).abs() < 0.3, "the halves meet at half the rise: {meet}");
        assert!(at(16) == 8.0 && at(15) < 8.0, "the plateau begins 16px in: {} {}", at(15), at(16));
    });
}

/// A plateau radius rounds the plateau's corners, square-cornered box or not,
/// where without one the plateau's corner is a point; and one too big for the
/// plateau is cut to fit it.
#[test]
fn a_plateau_radius_rounds_the_plateau() {
    gpu_test!(r, {
        let mats = materials();
        let empty = Default::default();
        let mut heights = |radius: f32, plateau_radius: f32| {
            let e = Edge { plateau_radius, ..edge(Measure::Px(4.0), Measure::Px(4.0), Measure::Pct(0.5), None).unwrap() };
            let list = shaped(radius, 8.0, Profile::Edge([Some(e); 4]));
            r.heights(&framed(&list, &mats, &empty, View::Lit), W, H)
        };
        // The 48px square is at (8, 8) and its edge 8px deep, so the plateau
        // starts at 16; with a 6px radius its corner arc is centred at (22, 22).
        for radius in [0.0, 4.0] {
            let pointed = heights(radius, 0.0);
            let rounded = heights(radius, 6.0);
            // Just inside the plateau's square corner, outside its arc.
            assert_eq!(pointed.at(16, 16), 8.0, "at radius {radius}, no plateau radius leaves the corner square");
            assert!(rounded.at(16, 16) < 8.0, "at radius {radius}, a plateau radius should cut the corner: {}", rounded.at(16, 16));
            // Inside the arc, and along the sides, the plateau is untouched.
            assert_eq!(rounded.at(19, 19), 8.0);
            assert_eq!(rounded.at(32, 16), 8.0);
            assert_eq!(rounded.at(16, 32), 8.0);
        }
        // Far too big: cut to half the plateau, which still has a summit.
        let huge = heights(0.0, 100.0);
        assert_eq!(huge.at(32, 32), 8.0);
        assert!(huge.at(18, 18) < 8.0);
    });
}

/// A square with a circle cut out of its corner, `gap` clear of it: the
/// square is 48px at (8, 8), the circle 24px across centred on (52, 52), so
/// the cut is a circle of `12 + gap` about that point. The circle is drawn,
/// flat on the backdrop.
fn carved(profile: Profile, gap: f32, edge: Option<Edge>) -> DisplayList {
    carved_by(profile, Carve { by: Id::new("knob"), gap, edge, fillet: 0.0 })
}

/// The largest angle the downhill direction turns through between two
/// neighbouring pixels on the slopes of a region, `from` to `to` exclusive:
/// a crease is where it turns sharply, and a smooth surface turns a little
/// a pixel.
fn sharpest_turn(h: &fairlightui_gpu::Heights, from: (u32, u32), to: (u32, u32)) -> f32 {
    let grad = |x: u32, y: u32| {
        let g = (h.at(x + 1, y) - h.at(x - 1, y), h.at(x, y + 1) - h.at(x, y - 1));
        let on_slope = (1.0..7.0).contains(&h.at(x, y)) && (g.0 * g.0 + g.1 * g.1).sqrt() > 0.5;
        on_slope.then(|| g.1.atan2(g.0))
    };
    let mut most = 0f32;
    for y in from.1..to.1 {
        for x in from.0..to.0 {
            let Some(a) = grad(x, y) else { continue };
            for (nx, ny) in [(x + 1, y), (x, y + 1)] {
                if let Some(b) = grad(nx, ny) {
                    let mut d = (a - b).abs();
                    if d > std::f32::consts::PI {
                        d = 2.0 * std::f32::consts::PI - d;
                    }
                    most = most.max(d.to_degrees());
                }
            }
        }
    }
    most
}

/// The same, with the carve given whole; it is to name `knob`. The cut
/// crosses the square's right side at about (56, 38.6) and its bottom at
/// (38.6, 56), with a gap of 2.
fn carved_by(profile: Profile, carve: Carve) -> DisplayList {
    let knob = Id::new("knob");
    let mut b = Builder::new();
    let tree = b.build(Node::new(Style::stack().fill()), |b| {
        b.leaf(
            Node::rounded(Style::stack().at(8.0, 8.0).size(48.0, 48.0), Color::hex(0x707070), 0.0)
                .relief(Relief { elevation: 8.0, profile, ..Relief::FLAT })
                .carve([carve]),
        );
        b.leaf(Node::rounded(Style::stack().at(40.0, 40.0).size(24.0, 24.0), Color::hex(0x404040), 12.0).id(knob));
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
    display::flatten(tree, &l)
}

/// A carve takes another node's outline, and a gap round it, out of a rect:
/// nothing is drawn inside it, a profile shaped on the distance slopes into
/// it, an edge profile meets it as a cliff, and the carve's own edge is laid
/// along it.
#[test]
fn a_carve_cuts_the_outline_and_lays_its_edge_along_the_cut() {
    gpu_test!(r, {
        let mats = materials();
        let empty = Default::default();
        let mut heights = |profile: Profile, edge: Option<Edge>| {
            r.heights(&framed(&carved(profile, 2.0, edge), &mats, &empty, View::Lit), W, H)
        };
        // (41, 41) is 14.85px from the circle's centre, under a pixel outside
        // the cut; (42, 42) is 13.4px from it, in the gap, and (36, 36) is 9px
        // clear of the cut.
        let flat = heights(Profile::Flat, None);
        assert_eq!(flat.at(42, 42), 0.0, "the gap is the backdrop");
        assert_eq!(flat.at(41, 41), 8.0);
        assert_eq!(flat.at(36, 36), 8.0);
        assert_eq!(flat.at(52, 20), 8.0, "the rest of the square is untouched");

        let bevel = heights(Profile::Bevel(4.0), None);
        let h = bevel.at(41, 41);
        assert!(h > 0.0 && h < 4.0, "a bevel should ramp up out of the cut: {h}");
        assert_eq!(bevel.at(36, 36), 8.0);

        let side = edge(Measure::Px(4.0), Measure::Px(4.0), Measure::Pct(0.5), None);
        let cliff = heights(Profile::Edge([side; 4]), None);
        assert_eq!(cliff.at(41, 41), 8.0, "an edge profile meets a cut with no edge of its own as a cliff");
        assert_eq!(cliff.at(42, 42), 0.0);

        let round = edge(Measure::Px(0.0), Measure::Px(6.0), Measure::Pct(0.0), None);
        let along = heights(Profile::Edge([side; 4]), round);
        let h = along.at(41, 41);
        assert!(h > 0.0 && h < 8.0, "the cut's edge should round it off: {h}");
        assert_eq!(along.at(36, 36), 8.0, "past the cut's edge is the plateau");
        // The square's own edge is still there, away from the cut.
        assert!(along.at(9, 32) < 8.0);
    });
}

/// A fillet rounds the outline where a cut crosses a side, where without one
/// it comes to a point; and with a plateau radius as well, the cut's edge and
/// the side's turn into each other round it rather than creasing.
#[test]
fn a_fillet_turns_a_cuts_edge_into_a_sides() {
    gpu_test!(r, {
        let mats = materials();
        let empty = Default::default();
        let knob = Id::new("knob");
        let mut heights = |profile: Profile, edge: Option<Edge>, fillet: f32| {
            let list = carved_by(profile, Carve { by: knob, gap: 2.0, edge, fillet });
            r.heights(&framed(&list, &mats, &empty, View::Lit), W, H)
        };
        // (54, 37) is a pixel and a half in from the right side and under one
        // outside the cut, in the point where the two cross.
        assert_eq!(heights(Profile::Flat, None, 0.0).at(54, 37), 8.0);
        let h = heights(Profile::Flat, None, 4.0).at(54, 37);
        assert!(h < 8.0, "a fillet should round the point off: {h}");

        let a = Some(60f32.to_radians());
        let side = edge(Measure::Px(4.0), Measure::Px(4.0), Measure::Pct(0.5), a);
        let cut = |plateau_radius| Some(Edge { plateau_radius, ..edge(Measure::Px(3.0), Measure::Px(3.0), Measure::Pct(0.5), a).unwrap() });
        let crease = sharpest_turn(&heights(Profile::Edge([side; 4]), cut(0.0), 0.0), (44, 26), (56, 46));
        let swept = sharpest_turn(&heights(Profile::Edge([side; 4]), cut(6.0), 6.0), (44, 26), (56, 46));
        assert!(crease > 40.0, "without a fillet the two edges should crease: {crease} degrees");
        assert!(swept < 15.0, "round a fillet the two edges should turn smoothly: {swept} degrees");
    });
}

/// A cut leaves an edge profile as it was wherever the cut is out of reach.
#[test]
fn an_edge_profile_is_unchanged_out_of_a_cuts_reach() {
    gpu_test!(r, {
        let mats = materials();
        let empty = Default::default();
        let side = edge(Measure::Px(4.0), Measure::Px(4.0), Measure::Pct(0.5), None);
        let cut = edge(Measure::Px(3.0), Measure::Px(3.0), Measure::Pct(0.5), None);
        let carve = Carve { by: Id::new("knob"), gap: 2.0, edge: cut, fillet: 4.0 };
        let cut = r.heights(&framed(&carved_by(Profile::Edge([side; 4]), carve), &mats, &empty, View::Lit), W, H);
        let whole = r.heights(&framed(&shaped(0.0, 8.0, Profile::Edge([side; 4])), &mats, &empty, View::Lit), W, H);
        for y in 0..30 {
            for x in 0..64 {
                assert_eq!(cut.at(x, y), whole.at(x, y), "at ({x}, {y})");
            }
        }
    });
}

/// A cove leaves the plane flat, where a round with no cove leaves it with
/// a wall: on the side turned from the key, the foot of a coved edge is lit
/// much as the plateau is, and a pillow's is dark.
#[test]
fn a_cove_leaves_the_plane_flat() {
    gpu_test!(r, {
        let lum = |img: &Image, x: u32, y: u32| {
            let p = img.pixel(x, y);
            p[0] as i32 + p[1] as i32 + p[2] as i32
        };
        let coved = edge(Measure::Px(8.0), Measure::Px(4.0), Measure::Pct(0.5), None);
        let pillow = edge(Measure::Px(0.0), Measure::Px(12.0), Measure::Pct(0.0), None);
        let coved = shot(&mut r, &shaped(0.0, 6.0, Profile::Edge([coved; 4])), OutputTransform::Sdr);
        let pillow = shot(&mut r, &shaped(0.0, 6.0, Profile::Edge([pillow; 4])), OutputTransform::Sdr);
        let top = lum(&coved, 32, 32);
        let (foot, wall) = (lum(&coved, 32, 54), lum(&pillow, 32, 54));
        assert!(foot > wall + 30, "a cove's foot should catch more light than a wall: cove {foot}, pillow {wall}");
        assert!((foot - top).abs() < (wall - top).abs() / 2, "and be nearer the plateau's: cove {foot}, pillow {wall}, top {top}");
    });
}

/// A side with no edge is the plateau run straight to it, so an edge on the
/// top and the bottom only, in a square-cornered box, is the same all along x.
#[test]
fn an_edge_on_two_sides_only_is_the_same_along_the_other_axis() {
    gpu_test!(r, {
        let lum = |img: &Image, x: u32, y: u32| {
            let p = img.pixel(x, y);
            p[0] as i32 + p[1] as i32 + p[2] as i32
        };
        let e = edge(Measure::Px(4.0), Measure::Px(6.0), Measure::Pct(0.4), Some(50f32.to_radians()));
        let img = shot(&mut r, &shaped(0.0, 6.0, Profile::Edge([e, None, e, None])), OutputTransform::Sdr);
        for y in [9, 11, 14, 32, 50, 53, 55] {
            let row: Vec<i32> = (12..52).step_by(4).map(|x| lum(&img, x, y)).collect();
            let spread = row.iter().max().unwrap() - row.iter().min().unwrap();
            assert!(spread <= 3, "a two-sided edge should not vary along x at y={y}: {row:?}");
        }
        let slope = lum(&img, 32, 54) - lum(&img, 32, 10);
        assert!(slope < -20, "the key is above, so the top edge should be the bright one: {slope}");
    });
}

/// Two surfaces at the same height are one surface, whatever their profiles.
///
/// A bevel whose own relief is zero is not a bevel at all, and used to ramp
/// from the backdrop to its parent's height -- a trench around something that
/// was supposed to be flush.
#[test]
fn a_shape_with_no_relief_of_its_own_is_flush_with_its_parent() {
    gpu_test!(r, {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.child(
                Node::fill(Style::inset_fill(0.0), Color::hex(0x707070))
                    .relief(Relief { elevation: 10.0, ..Relief::FLAT }),
                |b| {
                    b.leaf(
                        Node::fill(Style::stack().at(16.0, 16.0).size(32.0, 32.0), Color::hex(0x707070))
                            .relief(Relief { elevation: 0.0, profile: Profile::Bevel(3.0), ..Relief::FLAT }),
                    );
                },
            );
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
        let img = shot(&mut r, &display::flatten(tree, &l), OutputTransform::Sdr);

        // A horizontal run crossing the inner rect's left edge at x=16.
        let lum = |x: u32| {
            let p = img.pixel(x, 32);
            p[0] as i32 + p[1] as i32 + p[2] as i32
        };
        let outside = lum(10);
        let worst = (12..24).map(lum).min().expect("a run");
        assert!(
            outside - worst < 20,
            "a flush bevel should not cut a trench: {outside} outside against {worst} at the seam"
        );
    });
}

#[test]
fn a_rounded_corner_is_actually_round() {
    gpu_test!(r, {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(Node::rounded(Style::inset_fill(0.0), Color::hex(0x9898a8), 24.0));
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
        let img = shot(&mut r, &display::flatten(tree, &l), OutputTransform::Sdr);

        // The very corner is outside the shape; the centre is inside.
        assert_eq!(img.pixel(1, 1)[3], 0, "corner should be cut away: {}", img.hex(1, 1));
        assert!(img.pixel(W / 2, H / 2)[3] > 250, "centre should be opaque");
    });
}

#[test]
fn a_clip_removes_what_falls_outside_it() {
    gpu_test!(r, {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.child(Node::new(Style::stack().at(0.0, 0.0).size(32.0, 64.0).clip()), |b| {
                b.leaf(Node::fill(Style::stack().at(0.0, 0.0).size(64.0, 64.0), Color::hex(0x9898a8)));
            });
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
        let img = shot(&mut r, &display::flatten(tree, &l), OutputTransform::Sdr);

        assert!(img.pixel(8, 32)[3] > 250, "inside the clip should be drawn");
        assert_eq!(img.pixel(56, 32)[3], 0, "outside the clip should not: {}", img.hex(56, 32));
    });
}

#[test]
fn a_vertical_gradient_runs_the_right_way() {
    gpu_test!(r, {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(Node::new(Style::inset_fill(0.0)).paint_fill(Brush::Linear {
                angle_deg: 180.0,
                from: Color::hex(0x202020),
                to: Color::hex(0xc0c0c0),
            }));
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
        let img = shot(&mut r, &display::flatten(tree, &l), OutputTransform::Sdr);

        let top = img.pixel(W / 2, 4)[0] as i32;
        let bottom = img.pixel(W / 2, H - 5)[0] as i32;
        assert!(
            bottom > top + 30,
            "180deg should run dark at the top to light at the bottom: {} then {}",
            img.hex(W / 2, 4),
            img.hex(W / 2, H - 5)
        );
    });
}

#[test]
fn an_empty_scene_renders_nothing_without_crashing() {
    gpu_test!(r, {
        let list = DisplayList { viewport: Size::new(W as f32, H as f32), ..Default::default() };
        let img = shot(&mut r, &list, OutputTransform::Sdr);
        assert_eq!(img.pixel(W / 2, H / 2)[3], 0);
    });
}

// ---------------------------------------------------------------------------
// Text, by the Slug algorithm: outlines evaluated in the fragment shader.
// ---------------------------------------------------------------------------

const FONTS: &[&str] = &[
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
];

/// A display list with one line of text, and the glyph atlas for it.
fn text_scene(s: &str, size: f32) -> Option<(DisplayList, fairlightui_gpu::GlyphAtlas)> {
    text_scene_in(s, size, Color::hex(0xf0f0f0).into())
}

/// [`text_scene`], with the text in `finish`.
fn text_scene_in(
    s: &str,
    size: f32,
    finish: Finish,
) -> Option<(DisplayList, fairlightui_gpu::GlyphAtlas)> {
    let font = fairlightui_text::Font::find_any(FONTS)?;
    let shaper = fairlightui_text::Shaper::new(font, fairlightui_text::bundled::mono());
    let mut b = Builder::new();
    let owned = s.to_string();
    let tree = b.build(Node::new(Style::stack().fill()), |b| {
        b.leaf(Node::text(
            Style::inset_fill(0.0),
            TextSpec {
                text: owned.into(),
                font: Font::new(size),
                align: TextAlign::Center,
                valign: TextValign::Center,
                ..Default::default()
            },
            finish,
        ));
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
    let list = display::flatten(tree, &l);
    let atlas = fairlightui_text::atlas::build(&list, &shaper);
    Some((
        list,
        fairlightui_gpu::GlyphAtlas {
            curves: atlas.curves,
            placements: atlas
                .placements
                .iter()
                .map(|p| fairlightui_gpu::GlyphPlacement {
                    cmd: p.cmd,
                    origin: p.origin,
                    font_size: p.font_size,
                    bounds: p.bounds,
                    first_curve: p.first_curve,
                    curve_count: p.curve_count,
                    color: p.color,
                })
                .collect(),
        },
    ))
}

fn shoot_text(r: &mut Renderer, s: &str, size: f32) -> Option<Image> {
    shoot_text_in(r, s, size, Color::hex(0xf0f0f0).into())
}

fn shoot_text_in(r: &mut Renderer, s: &str, size: f32, finish: Finish) -> Option<Image> {
    let (list, atlas) = text_scene_in(s, size, finish)?;
    let mats = materials();
    let frame = Frame {
        display: &list,
        materials: &mats,
        lighting: RIG,
        transform: OutputTransform::Sdr,
        white_scale: 1.0,
        gamma: 1.0,
        glyphs: &atlas,
        view: fairlightui_gpu::View::Lit,
    };
    Some(r.render_to_image(&frame, W, H))
}

/// Fraction of pixels with any coverage.
fn ink(img: &Image) -> f32 {
    let n = (img.width * img.height) as f32;
    let mut c = 0.0;
    for y in 0..img.height {
        for x in 0..img.width {
            if img.pixel(x, y)[3] > 8 {
                c += 1.0;
            }
        }
    }
    c / n
}

#[test]
fn a_glyph_actually_rasterizes() {
    gpu_test!(r, {
        let Some(img) = shoot_text(&mut r, "H", 48.0) else {
            eprintln!("no font; skipping");
            return;
        };
        let covered = ink(&img);
        assert!(covered > 0.02, "an H at 48px covered only {covered:.4} of the frame");
        assert!(covered < 0.6, "coverage of {covered:.4} suggests fill leaked past the outline");
    });
}

#[test]
fn a_counter_stays_hollow() {
    // The winding rule doing its job: the hole in an O must not be filled, and
    // an unclosed contour or a sign error shows up here first.
    gpu_test!(r, {
        let Some(img) = shoot_text(&mut r, "O", 56.0) else { return };
        let cx = W / 2;
        let cy = H / 2;
        assert_eq!(img.pixel(cx, cy)[3], 0, "the counter of an O was filled in");
        // ...while the stroke either side of it is not empty.
        let left = (0..cx).filter(|x| img.pixel(*x, cy)[3] > 8).count();
        assert!(left > 0, "no ink on the left stroke of the O");
    });
}

#[test]
fn more_text_puts_down_more_ink() {
    gpu_test!(r, {
        let Some(a) = shoot_text(&mut r, "I", 40.0) else { return };
        let b = shoot_text(&mut r, "MMM", 40.0).unwrap();
        assert!(ink(&b) > ink(&a) * 2.0, "{} vs {}", ink(&a), ink(&b));
    });
}

#[test]
fn glyphs_scale_without_an_atlas() {
    // The property that motivated Slug: arbitrary fractional sizes, no cache,
    // no resampling. Coverage should grow roughly with the square of the size.
    gpu_test!(r, {
        let Some(small) = shoot_text(&mut r, "B", 12.0) else { return };
        let mid = shoot_text(&mut r, "B", 23.7).unwrap();
        let big = shoot_text(&mut r, "B", 47.3).unwrap();
        assert!(ink(&small) > 0.0, "12px produced nothing");
        assert!(ink(&mid) > ink(&small) * 2.0, "{} {}", ink(&small), ink(&mid));
        assert!(ink(&big) > ink(&mid) * 2.0, "{} {}", ink(&mid), ink(&big));
    });
}

#[test]
fn a_glyph_is_antialiased_rather_than_hard_edged() {
    gpu_test!(r, {
        let Some(img) = shoot_text(&mut r, "O", 52.0) else { return };
        let partial = (0..img.height)
            .flat_map(|y| (0..img.width).map(move |x| (x, y)))
            .filter(|(x, y)| {
                let a = img.pixel(*x, *y)[3];
                a > 8 && a < 247
            })
            .count();
        assert!(partial > 40, "only {partial} partially covered pixels; edges look hard");
    });
}

#[test]
fn text_with_no_glyph_atlas_renders_nothing_and_does_not_crash() {
    gpu_test!(r, {
        let Some((list, _)) = text_scene("HELLO", 32.0) else { return };
        let mats = materials();
        let empty = fairlightui_gpu::GlyphAtlas::default();
        let frame = Frame {
            display: &list,
            materials: &mats,
            lighting: RIG,
            transform: OutputTransform::Sdr,
            white_scale: 1.0,
            gamma: 1.0,
            glyphs: &empty,
            view: fairlightui_gpu::View::Lit,
        };
        let img = r.render_to_image(&frame, W, H);
        assert_eq!(ink(&img), 0.0);
    });
}

// ---------------------------------------------------------------------------
// Stroked paths
// ---------------------------------------------------------------------------

/// A scene with one round-capped stroked path filling the viewport's viewbox.
fn one_path(cmds: &[PathCmd], width: f32, color: Color) -> DisplayList {
    one_path_capped(cmds, width, color, LineCap::Round)
}

fn one_path_capped(cmds: &[PathCmd], width: f32, color: Color, cap: LineCap) -> DisplayList {
    let owned: std::sync::Arc<[PathCmd]> = std::sync::Arc::from(cmds);
    let mut b = Builder::new();
    let tree = b.build(Node::new(Style::stack().fill()), |b| {
        b.leaf(Node::path(Style::inset_fill(0.0), owned.clone(), Stroke::new(color, width).cap(cap)));
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
    display::flatten(tree, &l)
}

fn pixel(img: &Image, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * img.width + x) * 4) as usize;
    [img.pixels[i], img.pixels[i + 1], img.pixels[i + 2], img.pixels[i + 3]]
}

/// Count of pixels with any coverage, as distinct from the `ink` fraction
/// above; strokes cover so little of the frame that a fraction rounds away.
fn covered_px(img: &Image) -> usize {
    img.pixels.as_chunks::<4>().0.iter().filter(|p| p[3] > 0).count()
}

#[test]
fn a_path_actually_strokes() {
    gpu_test!(r, {
        let empty = shot(&mut r, &one_path(&[], 2.0, Color::WHITE), OutputTransform::Sdr);
        let drawn = shot(
            &mut r,
            &one_path(
                &[PathCmd::MoveTo(0.1, 0.5), PathCmd::LineTo(0.9, 0.5)],
                2.0,
                Color::WHITE,
            ),
            OutputTransform::Sdr,
        );
        assert_eq!(covered_px(&empty), 0, "an empty path drew something");
        assert!(covered_px(&drawn) > 40, "the stroke put down {} pixels", covered_px(&drawn));
        // On the line, and clear of it.
        assert!(pixel(&drawn, 32, 32)[3] > 200, "nothing on the line");
        assert_eq!(pixel(&drawn, 32, 8)[3], 0, "ink far from the line");
    });
}

#[test]
fn a_thicker_stroke_covers_more() {
    gpu_test!(r, {
        let thin = covered_px(&shot(
            &mut r,
            &one_path(&[PathCmd::MoveTo(0.1, 0.5), PathCmd::LineTo(0.9, 0.5)], 1.0, Color::WHITE),
            OutputTransform::Sdr,
        ));
        let fat = covered_px(&shot(
            &mut r,
            &one_path(&[PathCmd::MoveTo(0.1, 0.5), PathCmd::LineTo(0.9, 0.5)], 6.0, Color::WHITE),
            OutputTransform::Sdr,
        ));
        assert!(fat > thin * 2, "thin {thin} fat {fat}");
    });
}

#[test]
fn a_stroke_is_antialiased_rather_than_hard_edged() {
    // A diagonal, so the edge cannot land on the pixel grid.
    gpu_test!(r, {
        let img = shot(
            &mut r,
            &one_path(&[PathCmd::MoveTo(0.1, 0.1), PathCmd::LineTo(0.9, 0.9)], 3.0, Color::WHITE),
            OutputTransform::Sdr,
        );
        let partial =
            img.pixels.as_chunks::<4>().0.iter().filter(|p| p[3] > 16 && p[3] < 239).count();
        assert!(partial > 20, "only {partial} partially covered pixels; the edge is hard");
    });
}

#[test]
fn a_join_does_not_darken_where_segments_meet() {
    // The reason strokes take a minimum distance over all segments rather than
    // drawing each as its own quad: overlapping quads blend twice and leave a
    // visible knot at every join.
    gpu_test!(r, {
        let img = shot(
            &mut r,
            &one_path(
                &[PathCmd::MoveTo(0.2, 0.5), PathCmd::LineTo(0.5, 0.5), PathCmd::LineTo(0.8, 0.5)],
                6.0,
                Color { r: 0.5, g: 0.5, b: 0.5, a: 0.5 },
            ),
            OutputTransform::Sdr,
        );
        // Sample along the middle of the stroke, across the join at x = 32.
        let mid: Vec<[u8; 4]> = (20..45).map(|x| pixel(&img, x, 32)).collect();
        let lo = mid.iter().map(|p| p[0]).min().unwrap();
        let hi = mid.iter().map(|p| p[0]).max().unwrap();
        assert!(hi - lo <= 2, "the stroke varies from {lo} to {hi} across the join");
    });
}

/// The alpha just past the right end of a horizontal 8 px line ending at
/// x = 51.2, on its centre line and at its corner.
fn past_the_end(r: &mut Renderer, cmds: &[PathCmd], cap: LineCap) -> (u8, u8, u8) {
    let img = shot(r, &one_path_capped(cmds, 8.0, Color::WHITE, cap), OutputTransform::Sdr);
    (pixel(&img, 50, 32)[3], pixel(&img, 53, 32)[3], pixel(&img, 54, 35)[3])
}

#[test]
fn each_cap_ends_a_line_its_own_way() {
    let line = [PathCmd::MoveTo(0.2, 0.5), PathCmd::LineTo(0.8, 0.5)];
    gpu_test!(r, {
        let (inside, centre, corner) = past_the_end(&mut r, &line, LineCap::Butt);
        assert!(inside > 240, "a butt cap ate into the line: {inside}");
        assert_eq!((centre, corner), (0, 0), "a butt cap drew past the end");

        let (_, centre, corner) = past_the_end(&mut r, &line, LineCap::Round);
        assert!(centre > 240, "a round cap stopped at the end: {centre}");
        assert!(corner < 30, "a round cap filled its corner: {corner}");

        let (_, centre, corner) = past_the_end(&mut r, &line, LineCap::Square);
        assert!(centre > 240 && corner > 240, "a square cap is short: {centre}, {corner}");
    });
}

#[test]
fn a_butt_cap_holds_where_the_last_pieces_are_shorter_than_the_stroke_is_wide() {
    // What a curve flattened finer than its width looks like at its end. The
    // joins a piece or two back are within the half width of the end, and
    // would round it off if the cut reached only the last piece.
    let cmds = [
        PathCmd::MoveTo(0.2, 0.5),
        PathCmd::LineTo(0.75, 0.5),
        PathCmd::LineTo(0.77, 0.5),
        PathCmd::LineTo(0.8, 0.5),
    ];
    gpu_test!(r, {
        let (inside, centre, corner) = past_the_end(&mut r, &cmds, LineCap::Butt);
        assert!(inside > 240, "the line stopped short: {inside}");
        assert_eq!((centre, corner), (0, 0), "a join showed past the butt end");
    });
}

#[test]
fn a_cap_leaves_the_joins_alone() {
    // The same join `a_join_does_not_darken_where_segments_meet` measures, with
    // butt caps: only the open ends are cut.
    gpu_test!(r, {
        let img = shot(
            &mut r,
            &one_path_capped(
                &[PathCmd::MoveTo(0.2, 0.2), PathCmd::LineTo(0.5, 0.5), PathCmd::LineTo(0.8, 0.2)],
                6.0,
                Color::WHITE,
                LineCap::Butt,
            ),
            OutputTransform::Sdr,
        );
        // Below the vertex at (32, 32), where only the round join reaches.
        assert!(pixel(&img, 32, 34)[3] > 240, "the join lost its rounding");
    });
}

#[test]
fn a_curve_strokes_smoothly() {
    gpu_test!(r, {
        let img = shot(
            &mut r,
            &one_path(
                &[PathCmd::MoveTo(0.1, 0.8), PathCmd::QuadTo(0.5, 0.0, 0.9, 0.8)],
                3.0,
                Color::WHITE,
            ),
            OutputTransform::Sdr,
        );
        assert!(covered_px(&img) > 100, "the curve barely drew: {}", covered_px(&img));
        // The apex of this quadratic sits at y = 0.4 of the box.
        let col: Vec<u8> = (0..H).map(|y| pixel(&img, 32, y)[3]).collect();
        let top = col.iter().position(|a| *a > 128).expect("nothing in the middle column");
        assert!((20..32).contains(&(top as u32)), "apex at row {top}");
    });
}

#[test]
fn a_stroke_outside_its_clip_is_not_drawn() {
    gpu_test!(r, {
        let cmds: std::sync::Arc<[PathCmd]> =
            std::sync::Arc::from([PathCmd::MoveTo(0.1, 0.5), PathCmd::LineTo(0.9, 0.5)].as_slice());
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            // A clipping box occupying the left half only.
            b.child(Node::new(Style::stack().at(0.0, 0.0).size(20.0, H as f32).clip()), |b| {
                b.leaf(Node::path(
                    Style::stack().at(0.0, 0.0).size(W as f32, H as f32),
                    cmds.clone(),
                    Stroke::new(Color::WHITE, 3.0).cap(LineCap::Round),
                ));
            });
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
        let img = shot(&mut r, &display::flatten(tree, &l), OutputTransform::Sdr);
        assert!(pixel(&img, 10, 32)[3] > 100, "nothing drawn inside the clip");
        assert_eq!(pixel(&img, 50, 32)[3], 0, "the stroke escaped its clip");
    });
}

#[test]
fn strokes_and_glyphs_share_the_geometry_texture_without_colliding() {
    // Both index the same texture, and segments are numbered from the end of
    // the glyph curves. Get that base wrong and the stroke reads glyph data as
    // if it were segments. The glyphs here must actually render, or the base is
    // zero and the test proves nothing -- which is exactly how a first version
    // of it passed with the offset deliberately broken.
    gpu_test!(r, {
        let alone = shot(
            &mut r,
            &one_path(&[PathCmd::MoveTo(0.1, 0.5), PathCmd::LineTo(0.9, 0.5)], 2.0, Color::WHITE),
            OutputTransform::Sdr,
        );

        let cmds: std::sync::Arc<[PathCmd]> =
            std::sync::Arc::from([PathCmd::MoveTo(0.1, 0.5), PathCmd::LineTo(0.9, 0.5)].as_slice());
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(Node::text(
                Style::stack().at(0.0, 0.0).size(W as f32, 12.0),
                TextSpec::new("A", fairlightui_core::text::Font::new(10.0)),
                Color::WHITE,
            ));
            b.leaf(Node::path(
                Style::stack().at(0.0, 0.0).size(W as f32, H as f32),
                cmds.clone(),
                Stroke::new(Color::WHITE, 2.0).cap(LineCap::Round),
            ));
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
        let list = display::flatten(tree, &l);
        let text_cmd = list
            .cmds
            .iter()
            .position(|c| matches!(c, Cmd::Text { .. }))
            .expect("the sample has text") as u32;

        // A closed square in em space, as four straight quadratics. Enough to
        // rasterize, and enough to make the segment base non-zero.
        let line = |a: [f32; 2], b: [f32; 2]| {
            [a[0], a[1], (a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, b[0], b[1]]
        };
        let atlas = fairlightui_gpu::GlyphAtlas {
            curves: vec![
                line([0.1, 0.1], [0.6, 0.1]),
                line([0.6, 0.1], [0.6, 0.6]),
                line([0.6, 0.6], [0.1, 0.6]),
                line([0.1, 0.6], [0.1, 0.1]),
            ],
            placements: vec![fairlightui_gpu::GlyphPlacement {
                cmd: text_cmd,
                origin: [4.0, 12.0],
                font_size: 14.0,
                bounds: [0.1, 0.1, 0.6, 0.6],
                first_curve: 0,
                curve_count: 4,
                color: None,
            }],
        };
        let mats = materials();
        let img = r.render_to_image(
            &Frame {
                display: &list,
                materials: &mats,
                lighting: RIG,
                transform: OutputTransform::Sdr,
                white_scale: 1.0,
                gamma: 1.0,
                glyphs: &atlas,
                view: fairlightui_gpu::View::Lit,
            },
            W,
            H,
        );
        // The glyph really drew, so the base really is non-zero.
        assert!(pixel(&img, 8, 6)[3] > 100, "the stand-in glyph did not rasterize");
        // And the stroke is where it was without it.
        for x in [16u32, 32, 48] {
            assert_eq!(
                pixel(&img, x, 32)[3] > 100,
                pixel(&alone, x, 32)[3] > 100,
                "the stroke moved at x={x} once glyph curves shared the texture"
            );
        }
    });
}

// ---------------------------------------------------------------------------
// Sub-pixel features, which is why rays are cast along both axes
// ---------------------------------------------------------------------------

/// A closed rectangle in em space, as four straight quadratics.
///
/// Stands in for the bottom bar of an L without needing a font. Wound
/// counter-clockwise in font space, where y grows upward.
fn bar_glyph(y0: f32, y1: f32) -> Vec<[f32; 6]> {
    let seg = |a: [f32; 2], b: [f32; 2]| {
        [a[0], a[1], (a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, b[0], b[1]]
    };
    vec![
        seg([0.1, y0], [0.9, y0]),
        seg([0.9, y0], [0.9, y1]),
        seg([0.9, y1], [0.1, y1]),
        seg([0.1, y1], [0.1, y0]),
    ]
}

/// Render one glyph of `curves` at `size`, with its origin at `origin`.
fn shoot_glyph(r: &mut Renderer, curves: Vec<[f32; 6]>, bounds: [f32; 4], size: f32, origin: [f32; 2]) -> Image {
    shoot_glyph_in(r, curves, bounds, size, origin, None)
}

/// The same, with the glyph's own colour, as one layer of an emoji has.
fn shoot_glyph_in(
    r: &mut Renderer,
    curves: Vec<[f32; 6]>,
    bounds: [f32; 4],
    size: f32,
    origin: [f32; 2],
    color: Option<Color>,
) -> Image {
    let mut b = Builder::new();
    let tree = b.build(Node::new(Style::stack().fill()), |b| {
        b.leaf(Node::text(
            Style::inset_fill(0.0),
            TextSpec::new("x", fairlightui_core::text::Font::new(size)),
            Color::WHITE,
        ));
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
    let list = display::flatten(tree, &l);
    let cmd = list.cmds.iter().position(|c| matches!(c, Cmd::Text { .. })).unwrap() as u32;
    let count = curves.len() as u32;
    let atlas = fairlightui_gpu::GlyphAtlas {
        curves,
        placements: vec![fairlightui_gpu::GlyphPlacement {
            cmd,
            origin,
            font_size: size,
            bounds,
            first_curve: 0,
            curve_count: count,
            color,
        }],
    };
    let mats = materials();
    r.render_to_image(
        &Frame {
            display: &list,
            materials: &mats,
            lighting: RIG,
            transform: OutputTransform::Sdr,
            white_scale: 1.0,
            gamma: 1.0,
            glyphs: &atlas,
            view: fairlightui_gpu::View::Lit,
        },
        W,
        H,
    )
}

#[test]
fn a_glyph_with_its_own_colour_is_drawn_in_it_and_not_the_texts() {
    // An emoji layer: the text command says white, the placement says red.
    gpu_test!(r, {
        let bar = || bar_glyph(0.1, 0.9);
        let bounds = [0.1, 0.1, 0.9, 0.9];
        let plain = shoot_glyph(&mut r, bar(), bounds, 40.0, [10.0, 50.0]);
        let red = shoot_glyph_in(&mut r, bar(), bounds, 40.0, [10.0, 50.0], Some(Color::hex(0xff0000)));
        let (p, q) = (pixel(&plain, 30, 30), pixel(&red, 30, 30));
        assert!(p[3] > 200 && q[3] > 200, "the bar did not draw: {p:?} {q:?}");
        assert!(p[0].abs_diff(p[1]) < 10, "the text's own colour is white: {p:?}");
        // Lit, so the sheen lifts green and blue off zero; the ratio is the test.
        assert!(q[0] > 100 && q[0] > q[1] * 4 && q[0] > q[2] * 4, "the layer's red did not reach the pixel: {q:?}");
    });
}

/// Total coverage, as a stand-in for how much of the shape survived.
fn total_alpha(img: &Image) -> f32 {
    img.pixels.as_chunks::<4>().0.iter().map(|p| p[3] as f32 / 255.0).sum()
}

#[test]
fn a_bar_thinner_than_a_pixel_still_draws() {
    // Horizontal rays alone cannot see this: the ray either lands inside the
    // bar and reports full coverage or misses entirely. At 10px this bar is
    // half a pixel tall, and with one axis it vanished for most sub-pixel
    // positions -- which is why "SLOW" rendered as "SI OW".
    gpu_test!(r, {
        let img = shoot_glyph(&mut r, bar_glyph(0.10, 0.15), [0.1, 0.10, 0.9, 0.15], 10.0, [10.0, 40.0]);
        let a = total_alpha(&img);
        assert!(a > 1.0, "a half-pixel bar produced {a} coverage; it dropped out");
    });
}

#[test]
fn a_sub_pixel_bar_never_disappears_whatever_its_position() {
    // The defect was not only that the bar vanished at one offset but that it
    // came and went with sub-pixel placement.
    //
    // Averaging two axes damps that; it does not remove it, and the numbers
    // say why. The bar is 8 px wide and half a pixel tall, so the honest
    // answer is 4.0. A horizontal ray antialiases *along* itself, not across,
    // so for a horizontal edge it is binary: 0 or 8. The vertical pass sees
    // the bar properly and returns 4. Averaged, that is 2 or 6 -- measured
    // exactly, 2.01 to 5.99.
    //
    // So this asserts the property that matters, which is that the floor is
    // well clear of zero. Going back to one axis puts it at zero.
    gpu_test!(r, {
        let mut seen = Vec::new();
        for i in 0..8 {
            let dy = i as f32 / 8.0;
            let img = shoot_glyph(
                &mut r,
                bar_glyph(0.10, 0.15),
                [0.1, 0.10, 0.9, 0.15],
                10.0,
                [10.0, 40.0 + dy],
            );
            seen.push(total_alpha(&img));
        }
        let lo = seen.iter().copied().fold(f32::MAX, f32::min);
        let hi = seen.iter().copied().fold(0.0f32, f32::max);
        assert!(lo > 1.5, "the bar disappeared at some offset: {seen:?}");
        assert!(hi / lo < 3.5, "coverage swings {lo} to {hi}; worse than two-axis averaging");
    });
}

#[test]
fn a_thick_bar_is_unaffected_by_the_second_axis() {
    // Averaging two axes must not thin down shapes that were already fine.
    // A bar several pixels tall should come out essentially solid.
    gpu_test!(r, {
        let img = shoot_glyph(&mut r, bar_glyph(0.1, 0.6), [0.1, 0.1, 0.9, 0.6], 40.0, [8.0, 50.0]);
        // 0.8 x 0.5 em at 40px is 32 x 20 px, so about 640 covered pixels.
        let a = total_alpha(&img);
        assert!(a > 500.0, "a solid bar only reached {a} coverage");
        // And its interior is fully opaque, not half-covered by the averaging.
        assert_eq!(pixel(&img, 24, 32)[3], 255, "the interior is not solid");
    });
}

/// A scene with one column series filling the viewport.
fn one_series(values: &[Column]) -> DisplayList {
    series_on(values, Relief::FLAT, Color::WHITE)
}

fn series_on(values: &[Column], surface: Relief, colour: Color) -> DisplayList {
    let owned: Vec<Column> = values.to_vec();
    let mut b = Builder::new();
    let tree = b.build(Node::new(Style::stack().fill()), |b| {
        b.leaf(Node::columns(Style::inset_fill(0.0), owned, colour).relief(surface));
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
    display::flatten(tree, &l)
}

#[test]
fn a_column_series_emits_and_blooms_like_a_rect() {
    // A series is not a primitive of its own once it reaches the GPU: it
    // expands into one rect instance per column, each carrying the series'
    // `Physical`. So emission, and everything else a surface has, comes along
    // by construction -- but "by construction" is what the material index and
    // the lens factor both looked like too.
    //
    // The series sits in the lower half of a panel, so the upper half is
    // backdrop for it to glow onto. `series_on` fills the viewport over
    // nothing, and bloom onto nothing is not visible in the composite.
    gpu_test!(r, {
        let values: Vec<Column> = (0..40).map(|_| Column::new(0.5, 1.0)).collect();
        let lamp = |strength: f32| {
            let owned = values.clone();
            let mut b = Builder::new();
            let tree = b.build(Node::fill(Style::stack().fill(), Color::hex(0x27272d)), |b| {
                b.leaf(
                    Node::columns(
                        Style::stack().at(0.0, (H / 2) as f32).size(W as f32, (H / 2) as f32),
                        owned,
                        Color::hex(0x8ad8ff),
                    )
                    .emission(Color::hex(0x8ad8ff).scale(strength)),
                );
            });
            let mut m = FixedMetrics::default();
            let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
            display::flatten(tree, &l)
        };
        let plain = shot_lit(&mut r, &lamp(0.0), RIG);
        let lit = shot_lit(&mut r, &lamp(8.0), RIG);
        // On the columns themselves.
        assert!(
            lum(&lit, W / 2, 56) > lum(&plain, W / 2, 56) + 30,
            "the series did not emit: {} then {}",
            lum(&plain, W / 2, 56),
            lum(&lit, W / 2, 56)
        );
        // And onto the backdrop above them, which is bloom rather than emission.
        // Eight pixels clear of the columns, the same distance the rect lamp is
        // measured at. The halo reaches about eighteen: a series is a comb
        // rather than a solid block, so it carries less light into the broad
        // mip levels than a filled lamp of the same extent would.
        let dark =
            shot_lit(&mut r, &lamp(8.0), Lighting { bloom_strength: 0.0, ..RIG });
        let top = H / 2 + H / 4;
        assert!(
            lum(&lit, W / 2, top - 8) > lum(&dark, W / 2, top - 8) + 8,
            "no halo above the series: {} then {}",
            lum(&dark, W / 2, top - 8),
            lum(&lit, W / 2, top - 8)
        );
        assert_eq!(lum(&lit, 2, 2), lum(&dark, 2, 2), "the glow reached the whole frame");
    });
}

#[test]
fn a_solid_series_has_no_seams_between_its_columns() {
    // Every column is antialiased, which is exactly the problem: two columns
    // sharing an edge each cover part of the pixel it falls in, and
    // compositing two half-covered edges gives three quarters. So the *inside*
    // of a solid block came out full of holes -- 191 of 255 between columns
    // 2.5px wide, a comb at 1.6px, and a slow fade from 253 to 191 across a
    // series whose columns were a hair under a pixel.
    //
    // Column tops are a different matter and are genuinely antialiased; it is
    // only the shared boundaries that had to be snapped.
    gpu_test!(r, {
        for (label, count, width) in [
            ("exactly a pixel each", 64usize, 64.0f32),
            ("a hair under a pixel", 64, 63.4),
            ("wider than a pixel", 40, 64.0),
            ("wider still, fractional", 25, 62.5),
            ("fractional box origin", 40, 61.7),
        ] {
            let values: Vec<Column> = (0..count).map(|_| Column::new(0.0, 1.0)).collect();
            let mut b = Builder::new();
            let tree = b.build(Node::new(Style::stack().fill()), |b| {
                b.leaf(Node::columns(
                    Style::stack().at(0.0, 0.0).size(width, H as f32),
                    values,
                    Color::WHITE,
                ));
            });
            let mut m = FixedMetrics::default();
            let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
            let img = shot(&mut r, &display::flatten(tree, &l), OutputTransform::Sdr);
            // Everything but the last pixel column, which holds the box's own
            // antialiased outer edge and is meant to be partly covered.
            let interior: Vec<u8> =
                (0..width.floor() as u32 - 1).map(|x| pixel(&img, x, 32)[3]).collect();
            let worst = *interior.iter().min().unwrap();
            assert_eq!(worst, 255, "{label}: a seam at alpha {worst} in {interior:?}");
        }
    });
}

#[test]
fn every_surface_paints_a_gradient() {
    // A gradient used to reach a rect's face and nothing else: a border, a
    // label, a filled path and a stroke each drew its first colour alone. Each
    // here runs red to blue from left to right, and the ink nearest either
    // side of a middle row must show it.
    let across = Finish::new(Brush::Linear {
        angle_deg: 90.0,
        from: Color::hex(0xc03030),
        to: Color::hex(0x3050c0),
    });
    let ends = |img: &Image, y: u32| {
        let inked: Vec<u32> = (0..W).filter(|&x| pixel(img, x, y)[3] == 255).collect();
        let (first, last) = (*inked.first().expect("no ink"), *inked.last().expect("no ink"));
        (pixel(img, first, y), pixel(img, last, y))
    };
    let solve = |tree| {
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
        display::flatten(tree, &l)
    };
    let square: std::sync::Arc<[PathCmd]> = std::sync::Arc::from(
        [
            PathCmd::MoveTo(0.1, 0.1),
            PathCmd::LineTo(0.9, 0.1),
            PathCmd::LineTo(0.9, 0.9),
            PathCmd::LineTo(0.1, 0.9),
            PathCmd::Close,
        ]
        .as_slice(),
    );
    gpu_test!(r, {
        let mut b = Builder::new();
        let border = solve(b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(Node::fill(Style::inset_fill(0.0), Finish::NONE).border(12.0, across));
        }));
        let mut b = Builder::new();
        let fill = solve(b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(Node::filled_path(Style::inset_fill(0.0), square.clone(), across));
        }));
        let mut b = Builder::new();
        let stroke = solve(b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(Node::path(Style::inset_fill(0.0), square.clone(), Stroke::new(across, 6.0)));
        }));
        let mut shots = vec![
            ("border", shot(&mut r, &border, OutputTransform::Sdr)),
            ("fill", shot(&mut r, &fill, OutputTransform::Sdr)),
            ("stroke", shot(&mut r, &stroke, OutputTransform::Sdr)),
        ];
        if let Some(img) = shoot_text_in(&mut r, "HH", 30.0, across) {
            shots.push(("text", img));
        }
        for (what, img) in &shots {
            let (left, right) = ends(img, H / 2);
            assert!(left[0] > right[0] + 40, "{what}: red should fall across it: {left:?} {right:?}");
            assert!(right[2] > left[2] + 40, "{what}: blue should rise across it: {left:?} {right:?}");
        }
    });
}

#[test]
fn a_series_is_one_surface_rather_than_a_row_of_them() {
    // Every term laid out over a box -- a gradient, a texture, a radial grain,
    // a profile -- used to be laid over each column, because each column was a
    // rect of its own. A gradient across the series is the plainest witness:
    // it ran across each column instead, so the middle of every column was the
    // same colour and the series had no left or right.
    gpu_test!(r, {
        let values: Vec<Column> = (0..8).map(|_| Column::new(0.0, 1.0)).collect();
        let brush = Brush::Linear {
            angle_deg: 90.0,
            from: Color::hex(0xc03030),
            to: Color::hex(0x3050c0),
        };
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(Node::columns(Style::inset_fill(0.0), values, Finish::new(brush)));
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
        let img = shot(&mut r, &display::flatten(tree, &l), OutputTransform::Sdr);
        // The middles of the first and last columns, eight pixels wide each.
        let (left, right) = (pixel(&img, 4, 32), pixel(&img, W - 4, 32));
        assert!(left[0] > right[0] + 60, "red should fall across the series: {left:?} {right:?}");
        assert!(right[2] > left[2] + 60, "blue should rise across the series: {left:?} {right:?}");
    });
}

#[test]
fn a_column_series_actually_draws() {
    gpu_test!(r, {
        // A band across the middle third, so what is drawn and what is not are
        // both checkable by position rather than by total coverage alone.
        let v: Vec<Column> = (0..W as usize).map(|_| Column::new(0.33, 0.66)).collect();
        let img = shot(&mut r, &one_series(&v), OutputTransform::Sdr);
        assert!(pixel(&img, 32, 32)[3] > 200, "nothing in the band");
        assert_eq!(pixel(&img, 32, 4)[3], 0, "ink above the band");
        assert_eq!(pixel(&img, 32, 60)[3], 0, "ink below the band");
        // A third of a 64x64 frame, give or take the edges.
        let covered = covered_px(&img);
        assert!((1000..1600).contains(&covered), "covered {covered} px");
    });
}

#[test]
fn a_series_resolves_detail_the_display_can_show_but_the_layout_could_not() {
    // The whole reason the series stays a command. Twice as many samples as
    // logical pixels: at 1x each column merges a pair and the alternation is
    // lost, at 2x each column is one sample and the alternation appears. Had
    // the count been fixed at flatten time, 2x would only have widened the
    // merged columns and the detail would have been gone for good.
    gpu_test!(r, {
        let v: Vec<Column> = (0..W as usize * 2)
            .map(|i| if i % 2 == 0 { Column::new(0.0, 1.0) } else { Column::new(0.5, 0.5) })
            .collect();
        let natural = Size::new(W as f32, H as f32);
        let list = one_series(&v);

        let at_1x = shot(&mut r, &list, OutputTransform::Sdr);
        assert!(pixel(&at_1x, 2, 8)[3] > 200, "1x should be solid");
        assert!(pixel(&at_1x, 3, 8)[3] > 200, "1x merges the pairs, so no gaps");

        let big = list.fitted(Fit::contain(natural, fairlightui_core::window::DeviceSize::new(W as f32 * 2.0, H as f32 * 2.0)));
        let mats = materials();
        let empty = Default::default();
        let at_2x = r.render_to_image(
            &Frame {
                display: &big,
                materials: &mats,
                lighting: RIG,
                transform: OutputTransform::Sdr,
                white_scale: 1.0,
                gamma: 1.0,
                glyphs: &empty,
                view: fairlightui_gpu::View::Lit,
            },
            W * 2,
            H * 2,
        );
        assert!(pixel(&at_2x, 2, 8)[3] > 200, "a full column went missing at 2x");
        assert_eq!(pixel(&at_2x, 3, 8)[3], 0, "2x did not resolve the alternation");
    });
}

/// The same straight line, drawn as `n` collinear points.
///
/// Below the banding threshold this is one quad over every segment; above it,
/// many quads over slices. The picture must not be able to tell.
fn line_of(n: usize) -> DisplayList {
    let mut cmds = vec![PathCmd::MoveTo(0.06, 0.5)];
    for i in 1..n {
        let t = i as f32 / (n - 1) as f32;
        cmds.push(PathCmd::LineTo(0.06 + t * 0.88, 0.5));
    }
    one_path(&cmds, 2.0, Color::WHITE)
}

#[test]
fn banding_does_not_change_the_picture() {
    // The correctness claim for bands, made falsifiable. Culling by distance is
    // exact -- a segment further than half the width plus the falloff cannot
    // affect a fragment -- so slicing the path into per-band draws must be
    // invisible. Any seam, gap or double-blend at a boundary shows up here.
    gpu_test!(r, {
        let plain = shot(&mut r, &line_of(2), OutputTransform::Sdr);
        let banded = shot(&mut r, &line_of(400), OutputTransform::Sdr);
        let worst = (0..W * H)
            .map(|i| {
                let (x, y) = (i % W, i / W);
                diff(pixel(&plain, x, y), pixel(&banded, x, y))
            })
            .max()
            .unwrap();
        assert!(worst <= 1, "banded render differs by {worst} levels");
    });
}

#[test]
fn a_banded_stroke_has_no_seams() {
    // Read along the line rather than comparing frames, so a defect that
    // happened to affect both renders equally still fails.
    gpu_test!(r, {
        let img = shot(&mut r, &line_of(400), OutputTransform::Sdr);
        let alphas: Vec<u8> = (6..W - 6).map(|x| pixel(&img, x, H / 2)[3]).collect();
        let lo = *alphas.iter().min().unwrap();
        let hi = *alphas.iter().max().unwrap();
        assert!(lo > 200, "a column of the line is missing or thin: {lo}");
        assert_eq!(lo, hi, "coverage varies along a straight line: {lo}..{hi}");
    });
}

/// A scene with one filled path over the whole viewbox.
fn one_fill(cmds: &[PathCmd], color: Color) -> DisplayList {
    let owned: std::sync::Arc<[PathCmd]> = std::sync::Arc::from(cmds);
    let mut b = Builder::new();
    let tree = b.build(Node::new(Style::stack().fill()), |b| {
        b.leaf(Node::filled_path(Style::inset_fill(0.0), owned.clone(), color));
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
    display::flatten(tree, &l)
}

/// A square occupying the middle half of the viewbox, wound either way.
fn square(clockwise: bool) -> Vec<PathCmd> {
    let (a, b) = (0.25f32, 0.75f32);
    let pts = if clockwise {
        [(a, a), (b, a), (b, b), (a, b)]
    } else {
        [(a, a), (a, b), (b, b), (b, a)]
    };
    let mut cmds = vec![PathCmd::MoveTo(pts[0].0, pts[0].1)];
    for p in &pts[1..] {
        cmds.push(PathCmd::LineTo(p.0, p.1));
    }
    cmds.push(PathCmd::Close);
    cmds
}

#[test]
fn a_fill_is_solid_inside_and_empty_outside() {
    gpu_test!(r, {
        let img = shot(&mut r, &one_fill(&square(false), Color::WHITE), OutputTransform::Sdr);
        // Middle of the square, and each corner of the frame.
        assert!(pixel(&img, 32, 32)[3] > 250, "the interior did not fill");
        for (x, y) in [(4u32, 4u32), (60, 4), (4, 60), (60, 60), (32, 4), (4, 32)] {
            assert_eq!(pixel(&img, x, y)[3], 0, "ink outside the shape at ({x}, {y})");
        }
    });
}

#[test]
fn a_fill_does_not_depend_on_which_way_the_contour_was_wound() {
    // Authoring a shape backwards is easy and the result should not be an
    // invisible element.
    gpu_test!(r, {
        let ccw = shot(&mut r, &one_fill(&square(false), Color::WHITE), OutputTransform::Sdr);
        let cw = shot(&mut r, &one_fill(&square(true), Color::WHITE), OutputTransform::Sdr);
        let worst = (0..W * H)
            .map(|i| diff(pixel(&ccw, i % W, i / W), pixel(&cw, i % W, i / W)))
            .max()
            .unwrap();
        assert!(worst <= 1, "winding direction changed the fill by {worst} levels");
    });
}

#[test]
fn an_unclosed_contour_still_fills() {
    // A fill has no open contours: SVG closes one implicitly, and the waveform
    // thumbnails in `sample_list.slint` put a single `Z` at the very end.
    gpu_test!(r, {
        let mut open = square(false);
        open.pop();
        assert!(!matches!(open.last(), Some(PathCmd::Close)));
        let img = shot(&mut r, &one_fill(&open, Color::WHITE), OutputTransform::Sdr);
        assert!(pixel(&img, 32, 32)[3] > 250, "an unclosed contour leaked");
        assert_eq!(pixel(&img, 4, 32)[3], 0);
    });
}

#[test]
fn a_fill_is_antialiased_at_an_angle() {
    // A diagonal edge is the case a winding count without fractional coverage
    // gets wrong: it would come out as a staircase of fully on or fully off.
    gpu_test!(r, {
        let tri = [
            PathCmd::MoveTo(0.1, 0.1),
            PathCmd::LineTo(0.9, 0.5),
            PathCmd::LineTo(0.1, 0.9),
            PathCmd::Close,
        ];
        let img = shot(&mut r, &one_fill(&tri, Color::WHITE), OutputTransform::Sdr);
        let partial =
            (0..W * H).filter(|i| (1..=254).contains(&pixel(&img, i % W, i / W)[3])).count();
        assert!(partial > 20, "only {partial} partly covered pixels; the edge is hard");
    });
}

#[test]
fn a_fill_and_a_stroke_can_share_one_path() {
    gpu_test!(r, {
        let owned: std::sync::Arc<[PathCmd]> = std::sync::Arc::from(square(false).as_slice());
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(
                Node::filled_path(Style::inset_fill(0.0), owned.clone(), Color::hex(0x3f3f3f))
                    .stroked(Stroke::new(Color::WHITE, 3.0)),
            );
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
        let img = shot(&mut r, &display::flatten(tree, &l), OutputTransform::Sdr);

        let lum = |x, y| {
            let p = pixel(&img, x, y);
            p[0] as i32 + p[1] as i32 + p[2] as i32
        };
        // The border is the stroke, the middle is the fill, and the stroke is
        // the brighter of the two.
        assert!(lum(32, 16) > lum(32, 32), "the stroke is not on top of the fill");
        assert!(pixel(&img, 32, 32)[3] > 250, "the fill is missing");
        assert_eq!(pixel(&img, 4, 4)[3], 0);
    });
}

#[test]
fn a_sub_pixel_filled_bar_never_disappears_whatever_its_position() {
    // Why a fill casts along both axes, and the same trap `fairlightui-text`
    // fell into: a horizontal ray crossing a thin *horizontal* bar only ever
    // meets its two short vertical edges, so whether the bar is hit at all is
    // decided by the binary straddle test and the answer flickers with the
    // sub-pixel offset. The vertical ray crosses the long edges and measures
    // the thickness properly. A filled waveform thumbnail is fourteen pixels
    // tall, so this is the regime the browser actually draws in.
    gpu_test!(r, {
        let thickness = 0.4f32 / H as f32;
        let mut worst = f32::MAX;
        for step in 0..8 {
            let top = 0.5 + step as f32 / 8.0 / H as f32;
            let cmds = [
                PathCmd::MoveTo(0.1, top),
                PathCmd::LineTo(0.9, top),
                PathCmd::LineTo(0.9, top + thickness),
                PathCmd::LineTo(0.1, top + thickness),
                PathCmd::Close,
            ];
            let img = shot(&mut r, &one_fill(&cmds, Color::WHITE), OutputTransform::Sdr);
            worst = worst.min(total_alpha(&img));
        }
        // An 0.8-of-the-width bar 0.4px thick is about 20 pixels' worth of ink.
        // Half of that is a generous floor; zero is the failure being guarded.
        assert!(worst > 5.0, "the bar vanished at some offset: {worst} ink at worst");
    });
}

/// A backdrop, then a rect of the *same colour* over it at the given alpha.
///
/// Over an opaque backdrop rather than the cleared target, because that is the
/// real case and because blending against nothing hides what blending does. The
/// two colours match so that the blended albedo is the same whatever the alpha,
/// which leaves the G-buffer as the only thing the alpha can change.
fn over_backdrop(alpha: f32, fin: Finish) -> DisplayList {
    let mut b = Builder::new();
    let tree = b.build(Node::fill(Style::stack().fill(), Color::hex(0x9898a8)), |b| {
        let mut c = Color::hex(0x9898a8);
        c.a = alpha;
        b.leaf(Node::fill(Style::inset_fill(0.0), fin.with_albedo(c)));
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
    display::flatten(tree, &l)
}

/// The same shape over the *cleared* target, with nothing behind it.
///
/// The companion to `over_backdrop`, and the case that one cannot see. Holding
/// the albedo still by matching the backdrop colour means coverage there is
/// always 1, which is exactly the condition under which the G-buffer needs no
/// unmixing -- so a bug that only appears below full coverage passes it.
fn over_clear(alpha: f32, fin: Finish) -> DisplayList {
    let mut b = Builder::new();
    let tree = b.build(Node::new(Style::stack().fill()), |b| {
        let mut c = Color::hex(0x9898a8);
        c.a = alpha;
        b.leaf(Node::fill(Style::inset_fill(0.0), fin.with_albedo(c)));
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
    display::flatten(tree, &l)
}

/// Linear light from the centre pixel. The target is `Rgba8UnormSrgb`, so the
/// hardware encodes on write and a ratio taken over the raw bytes is not a
/// ratio of light.
fn centre_light(r: &mut Renderer, list: &DisplayList) -> f32 {
    let decode = |v: u8| {
        let c = v as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let p = pixel(&shot(r, list, OutputTransform::Linear), W / 2, H / 2);
    decode(p[0]) + decode(p[1]) + decode(p[2])
}

/// An emissive primitive at half alpha must emit half as much as at full.
///
/// Returns the ratio, which is 0.50 when the G-buffer is written straight and
/// 0.25 when it is premultiplied and then blended again.
fn emission_ratio(
    r: &mut Renderer,
    scene: impl Fn(f32, Finish) -> DisplayList,
) -> f32 {
    // Emission of 1.0, not the 6.0 an indicator uses: at 6x an 8-bit target
    // clamps and the ratio being measured stops being a ratio.
    // The unlit reference is a *barely* lit lens, not plain paint. An emitter's
    // lens returns only 15% of what falls on it, so swapping emission in also
    // swaps the diffuse term, and a difference against a non-emissive surface
    // would measure both. Both members of each pair are lenses now.
    let lit = Finish::NONE.with_emission(Color::WHITE.scale(0.25));
    let off = Finish::NONE.with_emission(Color::WHITE.scale(0.01));
    let full = centre_light(r, &scene(1.0, lit)) - centre_light(r, &scene(1.0, off));
    let half = centre_light(r, &scene(0.5, lit)) - centre_light(r, &scene(0.5, off));
    assert!(full > 0.5, "the emitter did nothing: {full}");
    half / full
}

/// The same backdrop colour under a filled path and under a fat stroke, so the
/// blended albedo does not move with the alpha and only the G-buffer can.
fn emissive_shape(alpha: f32, fin: Finish, stroked: bool) -> DisplayList {
    let mut c = Color::hex(0x9898a8);
    c.a = alpha;
    let fin = fin.with_albedo(c);
    let mut b = Builder::new();
    let tree = b.build(Node::fill(Style::stack().fill(), Color::hex(0x9898a8)), |b| {
        if stroked {
            b.leaf(Node::path(
                Style::inset_fill(0.0),
                [PathCmd::MoveTo(0.0, 0.5), PathCmd::LineTo(1.0, 0.5)].as_slice(),
                Stroke::new(fin, 30.0),
            ));
        } else {
            b.leaf(Node::filled_path(
                Style::inset_fill(0.0),
                [
                    PathCmd::MoveTo(0.1, 0.1),
                    PathCmd::LineTo(0.9, 0.1),
                    PathCmd::LineTo(0.9, 0.9),
                    PathCmd::LineTo(0.1, 0.9),
                    PathCmd::Close,
                ]
                .as_slice(),
                fin,
            ));
        }
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
    display::flatten(tree, &l)
}

#[test]
fn a_shape_over_nothing_keeps_its_colour_as_coverage_falls() {
    // What the fourth target is *cleared* to, which no scene with a full-bleed
    // backdrop can notice, because the clear never survives to be blended with.
    // A shape meeting the uncovered background is where it shows -- under
    // letterboxing, or any root that does not fill the viewport.
    //
    // The lens channel has to clear to 1: a surface nothing drew returns all of
    // what falls on it. Clearing it to 0 instead multiplies a partly covered
    // edge by its own coverage a second time, which is the same dark rim the
    // channel exists to prevent, moved to the outside of every shape.
    //
    // The output is premultiplied, so dividing the colour back out by alpha
    // should give the same colour at every coverage. Decoded first: the target
    // is `Rgba8UnormSrgb` and the hardware encodes on write whichever transform
    // ran, so the bytes are not the light.
    gpu_test!(r, {
        let decode = |v: u8| {
            let c = v as f32 / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        let mut unpremultiplied = Vec::new();
        for alpha in [1.0f32, 0.5, 0.25] {
            let mut c = Color::hex(0x9898a8);
            c.a = alpha;
            let mut b = Builder::new();
            let tree = b.build(Node::new(Style::stack().fill()), |b| {
                b.leaf(Node::fill(Style::inset_fill(0.0), c));
            });
            let mut m = FixedMetrics::default();
            let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
            let img = shot(&mut r, &display::flatten(tree, &l), OutputTransform::Linear);
            let p = img.pixel(W / 2, H / 2);
            unpremultiplied.push(decode(p[1]) / alpha);
        }
        let (lo, hi) = unpremultiplied.iter().fold((f32::MAX, f32::MIN), |(l, h), &v| {
            (l.min(v), h.max(v))
        });
        assert!(
            hi - lo < 0.02,
            "the colour moved with coverage over an empty background: {unpremultiplied:?}"
        );
    });
}

#[test]
fn an_emitter_does_not_darken_the_pixels_it_only_partly_covers() {
    // The lens factor is what an emitter's window gives back of the light
    // falling on it -- 15%, which is what keeps an idle indicator from reading
    // as a sticker. It used to be *decided* in the deferred pass from the
    // blended emission channel, and `g.g > 0.0` is true of any pixel an emitter
    // so much as clips. So a fragment one fifth covered had the whole of its
    // diffuse crushed, four fifths of which belonged to the panel behind it,
    // and every emitter wore a dark rim: measured on the showcase's waveform at
    // 34 against a background of 66.
    //
    // Coverage stands in for an antialiased edge here, which is the same thing
    // to the blender and lets the fraction be dialled exactly. Brightness must
    // rise with it: the emitter is the brighter of the two surfaces, so there
    // is no coverage at which mixing in more of it makes the pixel darker.
    gpu_test!(r, {
        let panel = Color::hex(0x9898a8);
        let mut light = Vec::new();
        for cover in [0.0, 0.2, 0.4, 0.6, 0.8, 1.0] {
            let mut c = Color::hex(0x8ad8ff);
            c.a = cover;
            let mut b = Builder::new();
            let tree = b.build(Node::fill(Style::stack().fill(), panel), |b| {
                b.leaf(
                    Node::fill(Style::inset_fill(0.0), c)
                        .emission(Color::WHITE.scale(0.25)),
                );
            });
            let mut m = FixedMetrics::default();
            let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
            light.push(centre_light(&mut r, &display::flatten(tree, &l)));
        }
        assert!(
            light.windows(2).all(|w| w[1] >= w[0] - 1e-3),
            "an emitter darkened what it partly covered: {light:?}"
        );
        // And it is the lens factor being measured, not a flat scene: a fully
        // covered emitter has to be brighter than bare panel by a wide margin,
        // or the monotonicity above would hold trivially.
        assert!(light[5] > light[0] * 1.5, "the emitter barely registered: {light:?}");
    });
}

#[test]
fn an_emitter_over_the_background_emits_in_proportion_to_its_coverage() {
    // In proportion, not to its square. Over an opaque backdrop the coverage
    // reaches 1 and the G-buffer holds a genuine weighted average of the
    // surfaces that covered the pixel. Over nothing it does not: the blender
    // has mixed the surface with the *clear* value, so every channel comes out
    // scaled by coverage, and `albedo * emissive` then carries it twice.
    //
    // A half-covered emitter emitted a quarter. The sibling test above cannot
    // reach this, by construction -- it matches the backdrop colour to hold the
    // albedo still, which pins coverage at 1 and leaves nothing to unmix. See
    // `unmix` in the shader.
    gpu_test!(r, {
        let ratio = emission_ratio(&mut r, over_clear);
        assert!(
            (0.45..0.55).contains(&ratio),
            "half coverage emitted {ratio:.3} of full, not half"
        );
    });
}

#[test]
fn every_primitive_writes_the_gbuffer_straight_not_premultiplied() {
    // Four shaders share this line and all four had it wrong. A test that only
    // covered rects would have left three latent.
    gpu_test!(r, {
        for (what, stroked) in [("a filled path", false), ("a stroke", true)] {
            let ratio = emission_ratio(&mut r, |a, s| emissive_shape(a, s, stroked));
            assert!(
                (0.45..0.55).contains(&ratio),
                "{what} at half alpha emitted {ratio:.3} of full, not half"
            );
        }
    });
}

/// A square filled and outlined by one path node, so the interior and the
/// outline are the same node's two surfaces.
///
/// The outline is a stroke on the square's own contour: it straddles the
/// boundary, so a pixel just outside it is stroke and nothing else.
fn ringed_square(interior: Color, ring: Option<Color>) -> DisplayList {
    let mut stroke = Stroke::new(Color::hex(0x9898a8), 10.0);
    if let Some(light) = ring {
        stroke = stroke.with_emission(light);
    }
    let mut b = Builder::new();
    let tree = b.build(Node::fill(Style::stack().fill(), Color::hex(0x101010)), |b| {
        b.leaf(
            Node::filled_path(
                Style::inset_fill(0.0),
                [
                    PathCmd::MoveTo(0.25, 0.25),
                    PathCmd::LineTo(0.75, 0.25),
                    PathCmd::LineTo(0.75, 0.75),
                    PathCmd::LineTo(0.25, 0.75),
                    PathCmd::Close,
                ]
                .as_slice(),
                Color::hex(0x9898a8),
            )
            // `.emission` writes every surface the node draws, so the
            // stroke goes on after it: the last word about the outline is the
            // outline's own.
            .emission(interior)
            .stroked(stroke),
        );
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
    display::flatten(tree, &l)
}

/// The same pairing on a rect: a panel inset from the frame, with a border
/// band inside its own edge.
fn ringed_panel(interior: Color, ring: Option<Color>) -> DisplayList {
    let mut border = Border::new(6.0, Color::hex(0x9898a8));
    if let Some(light) = ring {
        border = border.with_emission(light);
    }
    let mut b = Builder::new();
    let tree = b.build(Node::fill(Style::stack().fill(), Color::hex(0x101010)), |b| {
        b.leaf(
            Node::fill(Style::inset_fill(8.0), Color::hex(0x9898a8))
                .emission(interior)
                .bordered(border),
        );
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
    display::flatten(tree, &l)
}

/// Bloom off, so a glow measured at one point is that point's own light and
/// not its neighbour's spread over it.
fn unspread() -> Lighting {
    Lighting { bloom_strength: 0.0, ..RIG }
}

#[test]
fn an_outline_and_the_surface_it_rings_emit_separately() {
    // A node has one emission and draws two surfaces, so until a border and a
    // stroke could state their own there was no lit ring around an unlit panel
    // -- and no matte pointer over a lit dial either. Both directions are
    // measured, because a change that lit everything would pass the first.
    //
    // `ringed_square` strokes a square 16 px in from each edge of a 64 px
    // frame: y=11 is outside the fill and inside the 10 px stroke, y=32 is deep
    // in the interior. `ringed_panel` borders a panel inset by 8: y=11 is in
    // the 6 px band, y=32 again the interior.
    gpu_test!(r, {
        let lit = Color::WHITE.scale(6.0);
        for (what, scene) in [
            ("a stroke", &ringed_square as &dyn Fn(Color, Option<Color>) -> DisplayList),
            ("a border", &ringed_panel),
        ] {
            let matte = shot_lit(&mut r, &scene(Color::BLACK, None), unspread());
            let ring = shot_lit(&mut r, &scene(Color::BLACK, Some(lit)), unspread());
            let inside = shot_lit(&mut r, &scene(lit, Some(Color::BLACK)), unspread());

            assert!(
                lum(&ring, 32, 11) > lum(&matte, 32, 11) + 30,
                "{what} that stated a light did not glow: {} then {}",
                lum(&matte, 32, 11),
                lum(&ring, 32, 11)
            );
            assert_eq!(
                lum(&ring, 32, 32),
                lum(&matte, 32, 32),
                "{what}'s light reached the surface it rings"
            );

            assert!(
                lum(&inside, 32, 32) > lum(&matte, 32, 32) + 30,
                "the surface {what} rings did not glow"
            );
            assert_eq!(
                lum(&inside, 32, 11),
                lum(&matte, 32, 11),
                "{what} that stated darkness glowed with its node anyway"
            );
        }
    });
}

#[test]
fn a_lamp_lit_all_over_glows_on_both_its_surfaces() {
    // The common case, and the one the node's single emission used to serve:
    // every surface says the same thing. `Node::emission` writes them both, so
    // this is one call at the authoring end and two finishes at this one.
    gpu_test!(r, {
        let lit = Color::WHITE.scale(6.0);
        for (what, scene) in [
            ("a stroke", &ringed_square as &dyn Fn(Color, Option<Color>) -> DisplayList),
            ("a border", &ringed_panel),
        ] {
            let matte = shot_lit(&mut r, &scene(Color::BLACK, None), unspread());
            let all = shot_lit(&mut r, &scene(lit, Some(lit)), unspread());
            for y in [11, 32] {
                assert!(
                    lum(&all, 32, y) > lum(&matte, 32, y) + 30,
                    "{what}: row {y} stayed dark on a lamp that is lit all over"
                );
            }
        }
    });
}

#[test]
fn a_partly_transparent_emitter_emits_in_proportion_to_its_alpha() {
    // The G-buffer carries *quantities* -- an elevation in pixels, an emission
    // strength, a material index -- not colours. Alpha-blending them is a
    // coverage-weighted average, so they must be written straight and let the
    // blender do the weighting. Writing them premultiplied makes the blender
    // apply the alpha a second time, and emission is where that shows first
    // because it is the term with the range to notice.
    gpu_test!(r, {
        // Well under diffuse white, because an 8-bit target clamps and a
        // clamped ratio is not a ratio. It used to be 1.0, which was safe only
        // while an emitter's diffuse was crushed to 15% by the lens factor --
        // that is gone, so the reflected term is now the full albedo and the
        // headroom above it is much smaller.
        let emitter = Finish::NONE.with_emission(Color::WHITE.scale(0.25));
        let idle = Finish::NONE.with_emission(Color::WHITE.scale(0.01));
        // Linear output transform *and* an sRGB decode on readback: the target
        // is `Rgba8UnormSrgb`, so the hardware encodes on write and a ratio
        // taken over the raw bytes is not a ratio of light.
        let decode = |v: u8| {
            let c = v as f32 / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        let lum = |a: f32, s: Finish, r: &mut Renderer| {
            let p = pixel(&shot(r, &over_backdrop(a, s), OutputTransform::Linear), W / 2, H / 2);
            decode(p[0]) + decode(p[1]) + decode(p[2])
        };
        // Emitter against no emitter at the *same* alpha, so the albedo is
        // identical within each pair and the difference is emission alone.
        let full_gain = lum(1.0, emitter, &mut r) - lum(1.0, idle, &mut r);
        let half_gain = lum(0.5, emitter, &mut r) - lum(0.5, idle, &mut r);
        assert!(full_gain > 0.5, "the emitter did nothing: {full_gain}");
        let ratio = half_gain / full_gain;
        // Straight: 0.50. Premultiplied and blended again: 0.25.
        assert!(
            (0.45..0.55).contains(&ratio),
            "half alpha emitted {ratio:.3} of full, not half"
        );
    });
}

/// A backdrop with a panel over it, the panel dimmed by `d`, and a child of the
/// panel that asks for no dimming of its own.
fn dimmed_panel(d: f32, child_dim: f32) -> DisplayList {
    let mut b = Builder::new();
    let tree = b.build(Node::fill(Style::stack().fill(), Color::hex(0x27272d)), |b| {
        b.child(
            Node::fill(Style::stack().at(8.0, 8.0).size(48.0, 48.0), Color::hex(0x9898a8))
                .relief(Relief::FLAT.dimmed(d)),
            |b| {
                b.leaf(
                    Node::fill(Style::stack().at(8.0, 8.0).size(16.0, 16.0), Color::hex(0x9898a8))
                        .relief(Relief::FLAT.dimmed(child_dim)),
                );
            },
        );
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
    display::flatten(tree, &l)
}

#[test]
fn dimming_scales_the_light_a_surface_returns() {
    gpu_test!(r, {
        let at = |d: f32, x: u32, y: u32, r: &mut Renderer| {
            let decode = |v: u8| {
                let c = v as f32 / 255.0;
                if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
            };
            let p = pixel(&shot(r, &dimmed_panel(d, 1.0), OutputTransform::Linear), x, y);
            decode(p[0]) + decode(p[1]) + decode(p[2])
        };
        // Away from the child, on the panel itself.
        let full = at(1.0, 44, 44, &mut r);
        for d in [0.25f32, 0.5, 0.75] {
            let got = at(d, 44, 44, &mut r);
            let ratio = got / full;
            assert!(
                (ratio - d).abs() < 0.03,
                "dim {d} gave {ratio:.3} of full brightness"
            );
        }
    });
}

#[test]
fn dimming_reaches_the_whole_subtree() {
    // The point of the feature: a row is dimmed, not each control in it.
    gpu_test!(r, {
        let lum = |img: &Image, x: u32, y: u32| {
            let p = pixel(img, x, y);
            p[0] as i32 + p[1] as i32 + p[2] as i32
        };
        let plain = shot(&mut r, &dimmed_panel(1.0, 1.0), OutputTransform::Sdr);
        let dimmed = shot(&mut r, &dimmed_panel(0.4, 1.0), OutputTransform::Sdr);
        // (20, 20) is inside the child, which never asked to be dimmed.
        assert!(
            lum(&dimmed, 20, 20) < lum(&plain, 20, 20) - 30,
            "the child ignored its parent's dimming"
        );
        // And the backdrop outside the panel is untouched.
        assert_eq!(lum(&dimmed, 2, 2), lum(&plain, 2, 2), "dimming leaked outside the subtree");
    });
}

#[test]
fn nested_dimming_multiplies() {
    gpu_test!(r, {
        let lum = |d: f32, cd: f32, r: &mut Renderer| {
            let p = pixel(&shot(r, &dimmed_panel(d, cd), OutputTransform::Linear), 20, 20);
            let decode = |v: u8| {
                let c = v as f32 / 255.0;
                if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
            };
            decode(p[0]) + decode(p[1]) + decode(p[2])
        };
        let full = lum(1.0, 1.0, &mut r);
        let both = lum(0.5, 0.5, &mut r);
        let ratio = both / full;
        assert!((ratio - 0.25).abs() < 0.03, "0.5 inside 0.5 gave {ratio:.3}, not 0.25");
    });
}

fn shot_lit(r: &mut Renderer, list: &DisplayList, lighting: Lighting) -> Image {
    shot_lit_as(r, list, lighting, OutputTransform::Sdr)
}

fn shot_lit_as(
    r: &mut Renderer,
    list: &DisplayList,
    lighting: Lighting,
    transform: OutputTransform,
) -> Image {
    let mats = materials();
    let empty = Default::default();
    r.render_to_image(
        &Frame { display: list, materials: &mats, lighting, transform, white_scale: 1.0, gamma: 1.0, glyphs: &empty, view: fairlightui_gpu::View::Lit },
        W,
        H,
    )
}

/// A flat backdrop with a raised slab across its middle.
fn raised_slab() -> DisplayList {
    let mut b = Builder::new();
    let tree = b.build(Node::fill(Style::stack().fill(), Color::hex(0x343434)), |b| {
        b.leaf(
            Node::fill(Style::stack().at(0.0, 24.0).size(64.0, 16.0), Color::hex(0x343434))
                .relief(Relief::raised(5.0)),
        );
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
    display::flatten(tree, &l)
}

fn lum(img: &Image, x: u32, y: u32) -> i32 {
    let p = pixel(img, x, y);
    p[0] as i32 + p[1] as i32 + p[2] as i32
}

/// Light, not bytes. The target is `Rgba8UnormSrgb`, so a difference taken over
/// the raw values is steeper at the dark end -- which turns "the same increment
/// of emission" into two different numbers depending on how lit the surface
/// under it was.
fn lin_lum(img: &Image, x: u32, y: u32) -> f32 {
    let d = |v: u8| {
        let c = v as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let p = pixel(img, x, y);
    d(p[0]) + d(p[1]) + d(p[2])
}

#[test]
fn ambient_occlusion_leaves_a_flat_surface_exactly_alone() {
    // The invariant the whole palette rests on: the rig is normalized so a
    // flat front-facing surface returns its albedo, and occlusion must not
    // move that. A flat elevation field has no horizon, so this holds by
    // construction -- and it is worth an assertion, because an AO that leaked
    // a constant would shift every colour in the theme.
    gpu_test!(r, {
        let flat = one_rect(Color::hex(0x9898a8), Relief::raised(3.0));
        let off = shot_lit(&mut r, &flat, Lighting { ao_strength: 0.0, ..RIG });
        let on = shot_lit(&mut r, &flat, RIG);
        const { assert!(RIG.ao_strength > 0.0, "the rig has AO off, so this proves nothing") };
        for (x, y) in [(8u32, 8u32), (32, 32), (56, 56)] {
            assert_eq!(
                pixel(&off, x, y),
                pixel(&on, x, y),
                "occlusion changed a flat surface at ({x}, {y})"
            );
        }
    });
}

#[test]
fn ambient_occlusion_darkens_the_foot_of_a_step() {
    // Under ambient light alone, which is all it darkens.
    gpu_test!(r, {
        let slab = raised_slab();
        let rig = Lighting { key_intensity: 0.0, ..RIG };
        let off = shot_lit(&mut r, &slab, Lighting { ao_strength: 0.0, ..rig });
        let on = shot_lit(&mut r, &slab, rig);
        // Just below the slab's lower edge, on the backdrop.
        let (x, y) = (32, 42);
        assert!(
            lum(&on, x, y) < lum(&off, x, y) - 8,
            "no occlusion at the foot of the step: {} then {}",
            lum(&off, x, y),
            lum(&on, x, y)
        );
        // Far from it, the backdrop is less touched. Not untouched: 20px off,
        // a 5px step still stands 14 degrees above the horizon and hides a few
        // percent of the sky, and reaching further from a taller step is the
        // point. Only half, and not the fifth that sky would give, because
        // this frame is 64px: the widest averages run off its edge and stop
        // falling, which in a frame of any size they would not.
        let dark = |y: u32| 1.0 - lin_lum(&on, 32, y) / lin_lum(&off, 32, y);
        let (near, far) = (dark(y), dark(60));
        assert!(far * 2.0 <= near, "occlusion reached too far: {far:.3} at 20px against {near:.3} at the foot");
    });
}

#[test]
fn the_shadow_falls_on_the_side_away_from_the_key() {
    // Occlusion is found by marching *toward* the light, so the darkened side
    // is the one the slab stands between and the key. The rig lights from just
    // off the top, so that is the underside.
    gpu_test!(r, {
        let on = shot_lit(&mut r, &raised_slab(), RIG);
        let above = lum(&on, 32, 21);
        let below = lum(&on, 32, 42);
        assert!(
            below < above - 8,
            "shadow on the wrong side: above {above}, below {below}"
        );
    });
}

#[test]
fn the_key_term_is_occluded_and_not_only_the_ambient() {
    // The mirror of the test below, isolated by killing the ambient instead.
    // Without both, half the shading could stop being occluded and the
    // remaining half would still darken the crease enough to look right.
    gpu_test!(r, {
        let key_only = Lighting { ambient: 0.0, ..RIG };
        let slab = raised_slab();
        let off = shot_lit(&mut r, &slab, Lighting { shadow_strength: 0.0, ..key_only });
        let on = shot_lit(&mut r, &slab, Lighting { shadow_strength: 1.0, ..key_only });
        // A ratio, not a threshold: with the ambient killed, the key is nearly
        // all the light, so occluding it has to remove most of the pixel. A
        // margin of a few levels would also pass on the residual specular
        // sheen alone, which is how a version with no key shadowing at all
        // slipped through.
        let (x, y) = (32, 42);
        assert!(
            (lum(&on, x, y) as f32) < lum(&off, x, y) as f32 * 0.7,
            "the key term was not shadowed: {} then {}",
            lum(&off, x, y),
            lum(&on, x, y)
        );
    });
}

#[test]
fn the_two_strengths_scale_their_darkening() {
    // The parameters' contract. Without this, ignoring either entirely still
    // passes every other test here, because they all ask only whether a crease
    // got darker. Each is checked under the half of the rig it darkens, with
    // the other off, so neither can hide behind the other.
    gpu_test!(r, {
        let slab = raised_slab();
        let key_only = Lighting { ambient: 0.0, ao_strength: 0.0, ..RIG };
        let ambient_only = Lighting { key_intensity: 0.0, shadow_strength: 0.0, ..RIG };
        for label in ["shadow_strength", "ao_strength"] {
            let at = |k: f32, r: &mut Renderer| {
                let rig = match label {
                    "shadow_strength" => Lighting { shadow_strength: k, ..key_only },
                    _ => Lighting { ao_strength: k, ..ambient_only },
                };
                // One pixel off the step, where both reach.
                lum(&shot_lit(r, &slab, rig), 32, 41)
            };
            let off = at(0.0, &mut r) as f32;
            let half = off - at(0.35, &mut r) as f32;
            let full = off - at(0.7, &mut r) as f32;
            assert!(full > 4.0, "{label}: no darkening to scale: {full}");
            let ratio = half / full;
            assert!(
                (0.35..0.65).contains(&ratio),
                "{label}: half strength darkened {ratio:.2} as much"
            );
        }
    });
}

/// A flat backdrop with a slab `height` pixels proud across its top half, so
/// a key from straight above casts its shadow down the bottom half.
fn slab_of(height: f32) -> DisplayList {
    let mut b = Builder::new();
    let tree = b.build(Node::fill(Style::stack().fill(), Color::hex(0x343434)), |b| {
        b.leaf(
            Node::fill(Style::stack().at(0.0, 0.0).size(64.0, 16.0), Color::hex(0x343434))
                .relief(Relief::raised(height)),
        );
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
    display::flatten(tree, &l)
}

/// How shadowed each pixel down the middle column below `slab_of`'s slab is,
/// 0 to 1, under a key from straight above at `elevation` and `softness`.
fn shadow_profile(r: &mut Renderer, height: f32, elevation: f32, softness: f32) -> Vec<f32> {
    let rig = Lighting {
        key_azimuth_deg: 0.0,
        key_elevation_deg: elevation,
        key_softness_deg: softness,
        ambient: 0.0,
        ao_strength: 0.0,
        shadow_strength: 1.0,
        bloom_strength: 0.0,
        ..RIG
    };
    let list = slab_of(height);
    let on = shot_lit_as(r, &list, rig, OutputTransform::Linear);
    let off = shot_lit_as(r, &list, Lighting { shadow_strength: 0.0, ..rig }, OutputTransform::Linear);
    (17..H).map(|y| 1.0 - lin_lum(&on, 32, y) / lin_lum(&off, 32, y)).collect()
}

/// Where a profile from `shadow_profile` first falls below `level`, in pixels
/// from the slab's edge.
fn reaches(profile: &[f32], level: f32) -> f32 {
    profile.iter().position(|v| *v < level).map_or(profile.len() as f32, |i| i as f32 + 1.0)
}

#[test]
fn a_shadow_is_as_long_as_its_step_is_tall() {
    // A step h high under a key at elevation e throws a shadow h / tan(e)
    // long, half-shadowed at its end. The march used to stop at four fixed
    // samples, so every step's shadow was the same length and only its
    // darkness followed the height.
    gpu_test!(r, {
        for (height, elevation) in [(4.0f32, 30.0f32), (8.0, 30.0), (8.0, 45.0)] {
            let profile = shadow_profile(&mut r, height, elevation, 1.0);
            let want = height / elevation.to_radians().tan();
            let got = reaches(&profile, 0.5);
            assert!(
                (got - want).abs() <= 1.5,
                "a {height}px step at {elevation} degrees: half-shadow at {got}px, wanted {want:.1}"
            );
            assert!(profile[0] > 0.9, "not dark at the foot: {profile:?}");
        }
    });
}

#[test]
fn a_softer_key_widens_the_shadow_edge_and_a_taller_step_more() {
    // The soft edge is the key's angular size times the distance from what
    // casts it, so it grows with both. Measured as the run from 90% to 10%
    // shadowed.
    gpu_test!(r, {
        let edge = |height: f32, softness: f32, r: &mut Renderer| {
            let p = shadow_profile(r, height, 30.0, softness);
            reaches(&p, 0.1) - reaches(&p, 0.9)
        };
        let hard = edge(8.0, 1.0, &mut r);
        let soft = edge(8.0, 20.0, &mut r);
        let short = edge(4.0, 20.0, &mut r);
        assert!(hard <= 2.0, "a nearly point key gave a {hard}px edge");
        assert!(soft > hard + 3.0, "a 20-degree key gave a {soft}px edge, a 1-degree one {hard}px");
        assert!(soft > short * 1.5, "an 8px step's edge is {soft}px, a 4px step's {short}px");
    });
}

#[test]
fn a_shadow_brightens_smoothly() {
    // No bands: down the shadow, each pixel is at least as lit as the one
    // before. A march whose samples skip past the casting step leaves steps in
    // this, and the old one, four fixed samples deep, was nothing but them.
    gpu_test!(r, {
        for softness in [1.0f32, 8.0, 20.0] {
            let p = shadow_profile(&mut r, 8.0, 30.0, softness);
            for w in p.windows(2) {
                assert!(w[1] <= w[0] + 0.02, "the shadow darkened going out at {softness}: {p:?}");
            }
        }
    });
}

#[test]
fn the_ambient_term_is_occluded_and_not_only_the_key() {
    // Isolated by killing the key: with ambient light alone, any darkening has
    // to come from the omnidirectional half. The sample sits *above* the slab,
    // where marching toward the key finds nothing and only the perpendicular
    // marches reach it.
    gpu_test!(r, {
        let ambient_only = Lighting { key_intensity: 0.0, ..RIG };
        let slab = raised_slab();
        let off = shot_lit(&mut r, &slab, Lighting { ao_strength: 0.0, ..ambient_only });
        let on = shot_lit(&mut r, &slab, ambient_only);
        // One pixel clear of the slab on each side: the ambient marches reach
        // only 0.4 of the radius, so a probe three pixels away finds nothing.
        //
        // *Both* sides matter. The underside is the one the key direction
        // points along, and an ambient set of base+90/180/270 has a blind spot
        // exactly there -- so a version that skipped it would still darken the
        // top of the step and look fine.
        for (label, y) in [("above", 23u32), ("below", 41)] {
            assert!(
                lum(&on, 32, y) < lum(&off, 32, y) - 2,
                "the ambient term was not occluded {label} the step: {} then {}",
                lum(&off, 32, y),
                lum(&on, 32, y)
            );
        }
    });
}

#[test]
fn occlusion_does_not_put_out_an_emitter_in_a_recess() {
    // Emission is light the surface makes, so it is not occluded. The Slint
    // pipeline this replaces multiplied the finished pixel and dimmed its own
    // indicators wherever they sat in a recess.
    //
    // Comparing the same emitter in the recess and in the open, rather than
    // just checking it is visible: an occluded emitter is still bright, so
    // "visible" passes whether or not the bug is there. Linear out and a modest
    // strength, because at 6x both readings clamp and the difference vanishes.
    gpu_test!(r, {
        let scene = |strength: f32, y: f32| {
            let mut b = Builder::new();
            let tree = b.build(Node::fill(Style::stack().fill(), Color::hex(0x343434)), |b| {
                b.leaf(
                    Node::fill(Style::stack().at(0.0, 24.0).size(64.0, 16.0), Color::hex(0x343434))
                        .relief(Relief::raised(5.0)),
                );
                b.leaf(
                    Node::fill(Style::stack().at(24.0, y).size(16.0, 5.0), Color::hex(0x9898a8))
                        .emission(Color::hex(0x9898a8).scale(strength)),
                );
            });
            let mut m = FixedMetrics::default();
            let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
            display::flatten(tree, &l)
        };
        let gain = |y: f32, py: u32, r: &mut Renderer| {
            let at = |s: f32, r: &mut Renderer| {
                let img = shot_lit_as(r, &scene(s, y), RIG, OutputTransform::Linear);
                lin_lum(&img, 32, py)
            };
            // 0.01 rather than 0: both readings are then lenses, and the
            // difference is emission alone.
            at(0.6, r) - at(0.01, r)
        };
        // Hard against the step, so both the key march and the much shorter
        // ambient marches reach it, and well clear of it.
        let recess = gain(40.0, 41, &mut r);
        let open = gain(56.0, 58, &mut r);
        assert!(open > 0.1, "the emitter did nothing in the open: {open}");
        assert!(
            (recess - open).abs() <= open * 0.1,
            "the emitter dimmed in the recess: {recess:.4} against {open:.4} in the open"
        );
    });
}

/// The rig with both kinds of occlusion off: the ambient's and the key's
/// shadows.
fn unoccluded(rig: Lighting) -> Lighting {
    Lighting { ao_strength: 0.0, shadow_strength: 0.0, ..rig }
}

/// How much occlusion darkens a probe under `rig`, isolated by rendering the
/// same scene with it off. Changing the rig moves the absolute brightness, so
/// only the difference is comparable between rigs.
fn darkening(r: &mut Renderer, list: &DisplayList, rig: Lighting, x: u32, y: u32) -> i32 {
    let off = shot_lit(r, list, unoccluded(rig));
    let on = shot_lit(r, list, rig);
    lum(&off, x, y) - lum(&on, x, y)
}

#[test]
fn a_higher_key_casts_a_shorter_shadow() {
    // The sun's altitude decides how far a step throws its shadow: a point is
    // shadowed when the horizon rises above the light. Measured against a
    // constant instead -- which is what this did first -- and the elevation
    // slider moves the shading on a surface but never its shadows.
    gpu_test!(r, {
        let slab = raised_slab();
        let at = |el: f32, r: &mut Renderer| {
            let rig = Lighting { key_elevation_deg: el, ..RIG };
            darkening(r, &slab, rig, 32, 45)
        };
        let low = at(20.0, &mut r);
        let high = at(75.0, &mut r);
        assert!(low > 4, "a low sun cast no shadow at all: {low}");
        assert!(
            high * 2 < low,
            "raising the key from 20 to 75 degrees barely shortened the shadow: {low} then {high}"
        );
    });
}

/// A step running top to bottom, so occlusion depends on the *x* component of
/// a march direction — which is what tells a fixed axis set apart from one that
/// rotates with the key.
fn upright_step() -> DisplayList {
    let mut b = Builder::new();
    let tree = b.build(Node::fill(Style::stack().fill(), Color::hex(0x343434)), |b| {
        b.leaf(
            Node::fill(Style::stack().at(32.0, 0.0).size(32.0, 64.0), Color::hex(0x343434))
                .relief(Relief::raised(5.0)),
        );
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
    display::flatten(tree, &l)
}

#[test]
fn the_crease_darkening_does_not_move_with_the_key() {
    // Ambient occlusion is the sky being blocked, not the sun. With the key
    // killed the frame must be identical whatever azimuth it is nominally at;
    // deriving the sample directions from the key rotated the whole set with
    // it.
    gpu_test!(r, {
        // Three things this test has to get right, each of which made an
        // earlier version pass against a version that *did* rotate:
        //
        // - Azimuths not 90 degrees apart. Four directions at 90-degree spacing
        //   are invariant under a quarter turn, so 7 and 97 agree either way.
        // - A step running the other way, so the x component of a direction
        //   decides whether it reaches. A full-width horizontal step is found
        //   by anything with a y component at all.
        // - A reach that lands the probe *between* what an aligned axis can see
        //   and what one at 45 degrees can. Saturated occlusion clamps to 1
        //   whichever direction found it, and then nothing can differ.
        let step = upright_step();
        let ambient_only = |az: f32| Lighting {
            key_intensity: 0.0,
            key_azimuth_deg: az,
            ao_radius: 4.0,
            ..RIG
        };
        let first = shot_lit(&mut r, &step, ambient_only(7.0));
        for az in [22.0f32, 37.0, 52.0] {
            let other = shot_lit(&mut r, &step, ambient_only(az));
            for (x, y) in [(29u32, 32u32), (30, 10), (35, 50)] {
                assert_eq!(
                    pixel(&first, x, y),
                    pixel(&other, x, y),
                    "the crease darkening moved with the key: azimuth {az} at ({x}, {y})"
                );
            }
        }
    });
}

#[test]
fn a_shadow_needs_the_key_to_point_along_it() {
    // A step running left to right hides nothing from a light coming from the
    // side. The azimuths here are set explicitly rather than taken from the
    // rig, because a default anywhere near straight down the screen cannot tell
    // the real direction from a hardcoded "upwards".
    gpu_test!(r, {
        let slab = raised_slab();
        let from = |az: f32, r: &mut Renderer| {
            let rig = Lighting { key_azimuth_deg: az, ..RIG };
            darkening(r, &slab, rig, 32, 42)
        };
        let above = from(0.0, &mut r);
        let side = from(90.0, &mut r);
        assert!(above > 8, "a key from directly above cast no shadow: {above}");
        assert!(
            side < above / 4,
            "a key from the side still shadowed a left-to-right step: {side} against {above}"
        );
    });
}

#[test]
fn a_head_on_key_still_darkens_a_crease() {
    // At 90 degrees the key has no direction to cast along, so there is no
    // shadow -- but the sky is still blocked in a crease. Guarding both halves
    // on the same condition turned ambient occlusion off entirely.
    // The key is turned off and left pointing head-on, since it is its
    // direction that the guard reads, and lit it swamps the ambient.
    gpu_test!(r, {
        let rig = Lighting { key_elevation_deg: 90.0, key_intensity: 0.0, ..RIG };
        let d = darkening(&mut r, &raised_slab(), rig, 32, 41);
        assert!(d > 4, "a head-on key left the crease undarkened: {d}");
    });
}

#[test]
fn the_cpu_preview_predicts_the_gpu_for_emitters_too() {
    // `the_cpu_preview_predicts_the_gpu` walks ordinary surfaces only, and the
    // two disagreed on emissive ones for as long as that was the whole test.
    //
    // An emitter's albedo and its emission are separate terms now, so what
    // this checks is that the renderer adds them the way `shade_flat` does.
    // It used to check a lens factor instead -- a constant the shading applied
    // to every emitter to invent a dark albedo for it, because emission was a
    // strength on the node's one colour and there was no albedo to read.
    gpu_test!(r, {
        let mats = materials();
        // Both transforms. `Sdr` additionally exercises the tone curve's
        // compression branch, whose two constants are the other half of what
        // the shader preamble links; everything the sibling test walks sits
        // below the knee, so that branch had no agreement check at all.
        for t in [OutputTransform::Linear, OutputTransform::Sdr] {
            for strength in [0.2f32, 0.5, 1.0, 2.0, 6.0] {
                let a = Color::hex(0x4fc3f7);
                // Granted first, as the renderer does: emission strength is a
                // request and the display decides what it pays, so comparing a
                // raw 6.0 against a granted one measures the grant rather than
                // the shading.
                let granted = t.grant_emission_color(a.scale(strength));
                // Bloom off on both sides. `shade_flat` is a reference for the
                // *shading*, and bloom is a neighbourhood operation that a
                // per-colour function cannot represent at all -- on a large
                // emitter it lifts the interior as well as haloing the edge,
                // which is the whole mechanism by which it distinguishes a 6x
                // indicator from a 12x one on a panel that flattens both.
                let rig = Lighting { bloom_strength: 0.0, ..RIG };
                let cpu =
                    t.apply(shade_flat(a, mats.get(MaterialId::DEFAULT), granted, &rig)).to_srgb8();
                let img = shot_lit_as(
                    &mut r,
                    &one_rect(Finish::new(a).with_emission(a.scale(strength)), Relief::FLAT),
                    rig,
                    t,
                );
                let gpu = img.pixel(W / 2, H / 2);
                assert!(
                    diff(cpu, gpu) <= 2,
                    "{t:?} at {strength}x: preview #{:02x}{:02x}{:02x}, renderer {}",
                    cpu[0],
                    cpu[1],
                    cpu[2],
                    img.hex(W / 2, H / 2)
                );
            }
        }
    });
}

/// A small hot bar on a dark ground, with room around it to look for a halo.
fn lamp(strength: f32) -> DisplayList {
    let mut b = Builder::new();
    let tree = b.build(Node::fill(Style::stack().fill(), Color::hex(0x27272d)), |b| {
        b.leaf(
            Node::fill(Style::stack().at(24.0, 28.0).size(16.0, 8.0), Color::hex(0x4fc3f7))
                .material(MaterialId(1)).emission(Color::WHITE.scale(strength)),
        );
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
    display::flatten(tree, &l)
}

#[test]
fn bloom_spreads_an_emitter_onto_what_is_around_it() {
    // The thing the earlier measurement found missing: an emitter used to
    // change the pixel beside it by exactly zero, however hard it was driven.
    gpu_test!(r, {
        let dark = Lighting { bloom_strength: 0.0, ..RIG };
        let off = shot_lit(&mut r, &lamp(8.0), dark);
        let on = shot_lit(&mut r, &lamp(8.0), RIG);
        // Eight pixels clear of the lamp, on the backdrop.
        let (x, y) = (32u32, 46u32);
        assert!(
            lum(&on, x, y) > lum(&off, x, y) + 8,
            "no halo beside the lamp: {} then {}",
            lum(&off, x, y),
            lum(&on, x, y)
        );
        // And the far corner is untouched, so it is a halo and not a haze.
        assert_eq!(lum(&on, 2, 2), lum(&off, 2, 2), "the glow reached the whole frame");
    });
}

#[test]
fn a_stroked_path_blooms_like_any_other_emitter() {
    // Every bloom test above drives a rect, and the showcase's waveform is a
    // stroke. Nothing in the chain is primitive-aware -- a stroke writes
    // emission to the channel a rect does, and bloom reads the lit result,
    // which has no idea what drew it -- but "nothing should differ" is worth
    // one test rather than an argument.
    //
    // `emissive_shape` lays a 30px stroke across the middle of a 64px canvas,
    // so row 58 is clear of it and of its antialiasing.
    gpu_test!(r, {
        let list = emissive_shape(1.0, Finish::NONE.with_emission(Color::WHITE.scale(8.0)), true);
        let off = shot_lit(&mut r, &list, Lighting { bloom_strength: 0.0, ..RIG });
        let on = shot_lit(&mut r, &list, RIG);
        let (x, y) = (W / 2, 58);
        assert!(
            lum(&on, x, y) > lum(&off, x, y) + 8,
            "no halo beside the stroke: {} then {}",
            lum(&off, x, y),
            lum(&on, x, y)
        );
    });
}

#[test]
fn only_what_is_brighter_than_diffuse_white_blooms() {
    // The threshold is 1.0 because `Albedo` cannot exceed 0.9, so no ordinary
    // surface reaches it. A pale panel must not glow.
    gpu_test!(r, {
        let mut b = Builder::new();
        let tree = b.build(Node::fill(Style::stack().fill(), Color::hex(0x27272d)), |b| {
            // The brightest albedo the type system allows, and not an emitter.
            b.leaf(Node::fill(
                Style::stack().at(24.0, 28.0).size(16.0, 8.0),
                Color::hex(0xe5e5e5),
            ));
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
        let list = display::flatten(tree, &l);

        let off = shot_lit(&mut r, &list, Lighting { bloom_strength: 0.0, ..RIG });
        let on = shot_lit(&mut r, &list, RIG);
        assert_eq!(
            lum(&on, 32, 46),
            lum(&off, 32, 46),
            "a surface below diffuse white glowed"
        );
    });
}

#[test]
fn bloom_separates_two_emitters_an_sdr_panel_cannot() {
    // The argument for having it at all. Emission is unbounded and the SDR
    // curve flattens everything past 1.0, so 6x and 12x arrive at the same
    // pixel value; spreading the excess over area is how the display still
    // says which is brighter.
    gpu_test!(r, {
        let centre = |s: f32, rig: Lighting, r: &mut Renderer| {
            lum(&shot_lit(r, &lamp(s), rig), 32, 32)
        };
        let dark = Lighting { bloom_strength: 0.0, ..RIG };
        let flat = centre(12.0, dark, &mut r) - centre(6.0, dark, &mut r);
        let bloomed = centre(12.0, RIG, &mut r) - centre(6.0, RIG, &mut r);
        assert!(flat <= 2, "the premise is wrong: SDR already separates them by {flat}");
        assert!(bloomed > flat + 4, "bloom did not separate them: {flat} then {bloomed}");
    });
}

#[test]
fn a_glow_falls_off_smoothly_and_has_no_edge() {
    // What a single blur at one width gets wrong. Convolving a lit shape with a
    // finite kernel gives a blurred *box*: it stops dead where the kernel's
    // support ends, which on a tall meter reads as a vertical streak with a
    // hard side. Measured on the version this replaced, a 16px emitter fell
    // 217 -> 108 -> 47 (background) across four pixels and then nothing.
    //
    // Summing blurs at doubling widths has no such edge, and that is the whole
    // reason for the mip chain.
    //
    // Rendered at 256 rather than the 64 the other tests use, because the chain
    // stops halving at 8 px: a 64 px frame gets three levels and a tail too
    // short to say anything about. The reach *is* proportional to the frame,
    // which is the same property that keeps it steady under zoom.
    gpu_test!(r, {
        const S: u32 = 256;
        let mut b = Builder::new();
        let tree = b.build(Node::fill(Style::stack().fill(), Color::hex(0x27272d)), |b| {
            b.leaf(
                Node::fill(Style::stack().at(120.0, 120.0).size(16.0, 16.0), Color::hex(0x9898a8))
                    .emission(Color::hex(0x9898a8).scale(30.0)),
            );
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(S as f32, S as f32), &mut m);
        let list = display::flatten(tree, &l);

        let mats = materials();
        let empty = Default::default();
        let img = r.render_to_image(
            &Frame {
                display: &list,
                materials: &mats,
                lighting: Lighting { bloom_strength: 2.0, ..RIG },
                transform: OutputTransform::Sdr,
                white_scale: 1.0,
                gamma: 1.0,
                glyphs: &empty,
                view: fairlightui_gpu::View::Lit,
            },
            S,
            S,
        );
        let bg = lum(&img, 4, 4);

        // Along a row out from the emitter's edge, in steps of eight pixels.
        let excess: Vec<i32> = (0..8).map(|i| lum(&img, 136 + i * 8, 128) - bg).collect();
        assert!(excess[0] > 60, "no glow at all beside the emitter: {excess:?}");

        // Monotone, and never losing more than half of what is left in one
        // step. A hard-edged kernel drops the whole remainder at its support.
        for w in excess.windows(2) {
            assert!(w[1] <= w[0], "the falloff is not monotone: {excess:?}");
            assert!(
                w[1] * 2 >= w[0],
                "the glow lost more than half its remaining brightness in eight pixels: {excess:?}"
            );
        }
        // And it still reaches, well past where one blur's support would end.
        assert!(*excess.last().unwrap() > 8, "the glow has a visible edge: {excess:?}");
        // But it is still a glow and not a wash: the near field has to be much
        // brighter than the far one. Summing the chain is what gives that --
        // the shallow levels carry the tight core. Clearing each level instead
        // of adding into it leaves only the deepest, which is smooth, wide, and
        // uniformly dim.
        assert!(
            excess[0] > excess.last().unwrap() * 3,
            "the glow is flat rather than peaked: {excess:?}"
        );
    });
}

/// Total ink in the frame, as a rough measure of how much glow there is.
fn total_light(img: &Image) -> i64 {
    img.pixels.as_chunks::<4>().0.iter().map(|p| p[0] as i64 + p[1] as i64 + p[2] as i64).sum()
}

/// A comb of one-pixel emissive lines, offset by `phase` pixels.
fn comb(size: u32, phase: f32) -> DisplayList {
    let mut b = Builder::new();
    let tree = b.build(Node::fill(Style::stack().fill(), Color::hex(0x27272d)), |b| {
        let mut x = 40.0 + phase;
        while x < size as f32 - 40.0 {
            b.leaf(
                Node::fill(Style::stack().at(x, 40.0).size(1.0, size as f32 - 80.0), Color::hex(0x9898a8))
                    .emission(Color::WHITE.scale(30.0)),
            );
            x += 4.0;
        }
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(size as f32, size as f32), &mut m);
    display::flatten(tree, &l)
}

fn shot_at(r: &mut Renderer, list: &DisplayList, size: u32, rig: Lighting) -> Image {
    let mats = materials();
    let empty = Default::default();
    r.render_to_image(
        &Frame {
            display: list,
            materials: &mats,
            lighting: rig,
            transform: OutputTransform::Sdr,
            white_scale: 1.0,
            gamma: 1.0,
            glyphs: &empty,
            view: fairlightui_gpu::View::Lit,
        },
        size,
        size,
    )
}

#[test]
fn thin_features_do_not_alias_into_the_glow() {
    // A comb of one-pixel lines must glow the same wherever the lines fall. If
    // any stage of the chain sampled without averaging what it skipped, the
    // answer would depend on the phase and a thin bright feature would flicker
    // in and out as it moved.
    //
    // It passes, and passed even against a deliberately naive downsample --
    // which is how the four-tap box that used to be in `bloom_down_fs` was
    // found to be doing nothing. A halving is exactly a bilinear tap's
    // footprint.
    gpu_test!(r, {
        const S: u32 = 256;
        let rig = Lighting { bloom_strength: 2.0, ..RIG };
        let a = total_light(&shot_at(&mut r, &comb(S, 0.0), S, rig));
        let b = total_light(&shot_at(&mut r, &comb(S, 2.0), S, rig));
        let spread = (a - b).abs() as f64 / a.max(b) as f64;
        assert!(a > 0 && b > 0);
        assert!(
            spread < 0.02,
            "moving the comb two pixels changed the glow by {:.1}%: {a} then {b}",
            spread * 100.0
        );
    });
}

#[test]
fn a_larger_window_does_not_glow_harder() {
    // The chain gets a level for every halving, so a 256px window gets five and
    // a 128px one four, and the glow must not depend on how many the frame
    // happened to afford.
    //
    // This test was written to justify dividing the strength by the level
    // count, and measuring said the opposite: unnormalised comes out at 1.006
    // across the two sizes and dividing takes it to 0.911. The deepest levels
    // are blurred far enough that they add almost nothing to the total, so
    // there was nothing to normalise and the division was over-correcting. The
    // test stayed; the division did not.
    gpu_test!(r, {
        let rig = Lighting { bloom_strength: 2.0, ..RIG };
        // The same scene at two sizes: an emitter a quarter of the way in,
        // an eighth of the frame across.
        let scene = |s: u32| {
            let mut b = Builder::new();
            let tree = b.build(Node::fill(Style::stack().fill(), Color::hex(0x27272d)), |b| {
                let e = s as f32 / 8.0;
                b.leaf(
                    Node::fill(
                        Style::stack().at(s as f32 / 2.0 - e / 2.0, s as f32 / 2.0 - e / 2.0).size(e, e),
                        Color::hex(0x9898a8),
                    )
                    .emission(Color::WHITE.scale(30.0)),
                );
            });
            let mut m = FixedMetrics::default();
            let l = layout::solve(tree, Size::new(s as f32, s as f32), &mut m);
            display::flatten(tree, &l)
        };
        // Sampled at the same *fraction* of the frame, a quarter out from the
        // centre, so the falloff is at the same point on its curve.
        let at = |s: u32, r: &mut Renderer| {
            let img = shot_at(r, &scene(s), s, rig);
            let bg = lum(&img, 4, 4) as i64;
            // Total glow, not a point sample: energy is what dividing by the
            // level count preserves.
            (total_light(&img) - bg * (s * s) as i64) as f64 / (s * s) as f64
        };
        let small = at(128, &mut r);
        let large = at(256, &mut r);
        assert!(small > 8.0, "no glow to compare at 128px: {small}");
        let ratio = large / small;
        assert!(
            (0.85..1.18).contains(&ratio),
            "the larger window glowed {ratio:.2}x as hard: {small} then {large}"
        );
    });
}

#[test]
fn a_wider_radius_spreads_the_glow_further() {
    // `bloom_radius` sets the tent's reach at every level. Note what it is
    // *not*: the thing that keeps the glow steady under zoom. The chain gains a
    // level whenever the frame doubles, and that alone very nearly does it --
    // measured, ignoring the radius entirely still passed the zoom test. What
    // the radius buys is control over the spread, and smoothing over the steps
    // between one level count and the next.
    gpu_test!(r, {
        const S: u32 = 256;
        let mut b = Builder::new();
        let tree = b.build(Node::fill(Style::stack().fill(), Color::hex(0x27272d)), |b| {
            b.leaf(
                Node::fill(Style::stack().at(120.0, 120.0).size(16.0, 16.0), Color::hex(0x9898a8))
                    .emission(Color::hex(0x9898a8).scale(30.0)),
            );
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(S as f32, S as f32), &mut m);
        let list = display::flatten(tree, &l);

        let far = |radius: f32, r: &mut Renderer| {
            let rig = Lighting { bloom_strength: 2.0, bloom_radius: radius, ..RIG };
            let img = shot_at(r, &list, S, rig);
            lum(&img, 210, 128) - lum(&img, 4, 4)
        };
        let tight = far(8.0, &mut r);
        let wide = far(32.0, &mut r);
        assert!(wide > tight + 6, "a wider radius did not reach further: {tight} then {wide}");
    });
}

// ---------------------------------------------------------------------------
// Compositing two scenes into one target
//
// What a host does when it draws a control surface over the scene it controls:
// two renders, two rigs, one surface. The alpha the renderer already writes is
// what makes the second one able to leave a hole.
// ---------------------------------------------------------------------------

/// Several scenes drawn into one image, the first replacing and the rest
/// composited over it.
fn shot_layers(r: &mut Renderer, lists: &[&DisplayList]) -> Image {
    let mats = materials();
    let empty = Default::default();
    let frames: Vec<Frame<'_>> = lists
        .iter()
        .map(|list| Frame {
            display: list,
            materials: &mats,
            lighting: RIG,
            transform: OutputTransform::Sdr,
            white_scale: 1.0,
            gamma: OOTF_UNITY,
            glyphs: &empty,
            view: fairlightui_gpu::View::Lit,
        })
        .collect();
    r.render_layers_to_image(&frames, W, H)
}

/// A rect over the top-left corner only, leaving the rest of the viewport
/// uncovered -- which is the shape of a sidebar beside a canvas.
fn corner_rect(finish: impl Into<Finish>, w: f32, h: f32) -> DisplayList {
    let mut b = Builder::new();
    let tree = b.build(Node::new(Style::stack().fill()), |b| {
        b.leaf(Node::fill(Style::stack().at(0.0, 0.0).size(w, h), finish));
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
    display::flatten(tree, &l)
}

#[test]
fn a_scene_composited_over_another_keeps_what_it_did_not_cover() {
    gpu_test!(r, {
        let under = one_rect(Color::hex(0x803030), Relief::FLAT);
        let over = corner_rect(Color::hex(0x3050a0), 16.0, 16.0);

        let alone = shot(&mut r, &under, OutputTransform::Sdr);
        let over_alone = shot(&mut r, &over, OutputTransform::Sdr);
        let both = shot_layers(&mut r, &[&under, &over]);

        // Covered: the overlay, unchanged by what it landed on.
        assert!(
            diff(both.pixel(8, 8), over_alone.pixel(8, 8)) <= 1,
            "the overlay changed over a backdrop: {} then {}",
            over_alone.hex(8, 8),
            both.hex(8, 8)
        );
        // Uncovered: the scene below, untouched. Exactly, not nearly -- an
        // uncovered pixel is not composited at all.
        assert_eq!(both.pixel(W - 8, H - 8), alone.pixel(W - 8, H - 8));
        assert_eq!(both.pixel(W / 2, H / 2), alone.pixel(W / 2, H / 2));
    });
}

#[test]
fn an_overlay_that_draws_nothing_leaves_the_scene_exactly_as_it_was() {
    // The property the sidebar's canvas rests on: a hole is the absence of
    // geometry, so nothing has to be clipped or masked to make one.
    gpu_test!(r, {
        let under = one_rect(Color::hex(0x803030), Relief::dome(4.0));
        let nothing = DisplayList { viewport: Size::new(W as f32, H as f32), ..Default::default() };
        let alone = shot(&mut r, &under, OutputTransform::Sdr);
        let both = shot_layers(&mut r, &[&under, &nothing]);
        for (y, x) in [(4, 4), (H / 2, W / 2), (H - 4, W - 4), (8, W - 8)] {
            assert_eq!(both.pixel(x, y), alone.pixel(x, y), "at {x},{y}");
        }
    });
}

#[test]
fn an_overlay_edge_is_not_attenuated_twice() {
    // `deferred_fs` applies coverage to the radiance once and `output_fs`
    // carries that alpha through, so what reaches the blender is
    // premultiplied. Compositing premultiplied over nothing is the identity --
    // so the overlay's own pixels must be bit for bit what it drew alone,
    // edges included. Straight `ALPHA_BLENDING` multiplies by coverage a
    // second time and halves every edge, which is what this catches.
    //
    // Over *nothing* rather than over black: an albedo of zero still returns
    // the sheen every dielectric has, so a black rect is a dark grey and lifts
    // the comparison by a couple of levels. An empty list is the only backdrop
    // that contributes exactly zero.
    gpu_test!(r, {
        let black =
            DisplayList { viewport: Size::new(W as f32, H as f32), ..Default::default() };
        // An odd radius against a 64px viewport, to be sure of partial
        // coverage rather than a shape that happens to land on pixel edges.
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(Node::rounded(
                Style::stack().at(9.5, 9.5).size(31.0, 31.0),
                Color::hex(0xc0c0c0),
                7.0,
            ));
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
        let over = display::flatten(tree, &l);

        let alone = shot(&mut r, &over, OutputTransform::Sdr);
        let both = shot_layers(&mut r, &[&black, &over]);

        let mut edges = 0;
        for y in 0..H {
            for x in 0..W {
                let a = alone.pixel(x, y);
                if a[3] > 0 && a[3] < 255 {
                    edges += 1;
                    assert!(
                        diff(both.pixel(x, y), a) <= 1,
                        "a {}/255 covered pixel at {x},{y} came out {} alone and {} composited",
                        a[3],
                        alone.hex(x, y),
                        both.hex(x, y)
                    );
                }
            }
        }
        // Otherwise the loop above proved nothing at all.
        assert!(edges > 32, "only {edges} partly covered pixels to check");
    });
}

#[test]
fn pixel_mode_gives_each_pixel_the_one_to_one_texel_under_its_centre() {
    // Every target pixel is the frame pixel its centre falls in, and the ones
    // the enlarged frame does not reach are uncovered. A dome, so neighbouring
    // pixels differ and a pixel given the wrong texel would show. A whole
    // scale and a fractional one, which is what a 1.5x display makes of 1:1.
    gpu_test!(r, {
        let list = one_rect(Color::hex(0x8a8f9a), Relief::dome(6.0));
        let mats = materials();
        let empty = Default::default();
        let frame = Frame {
            display: &list,
            materials: &mats,
            lighting: RIG,
            transform: OutputTransform::Sdr,
            white_scale: 1.0,
            gamma: OOTF_UNITY,
            glyphs: &empty,
            view: fairlightui_gpu::View::Lit,
        };
        let one = r.render_to_image(&frame, W, H);
        let (tw, th) = (200, 200);
        for scale in [3.0f32, 1.5] {
            let magnify = fairlightui_gpu::Magnify { scale, origin: (5, -7) };
            let big = r.render_magnified_to_image(&frame, (W, H), magnify, tw, th);
            for y in 0..th {
                for x in 0..tw {
                    let fx = (x as f32 + 0.5 - 5.0) / scale;
                    let fy = (y as f32 + 0.5 + 7.0) / scale;
                    // A centre exactly on a block boundary is nearest to two
                    // texels, and either is right.
                    let tie = |v: f32| (v - v.round()).abs() < 1e-3;
                    if tie(fx) || tie(fy) {
                        continue;
                    }
                    let (sx, sy) = (fx.floor() as i32, fy.floor() as i32);
                    let want = if (0..W as i32).contains(&sx) && (0..H as i32).contains(&sy) {
                        one.pixel(sx as u32, sy as u32)
                    } else {
                        [0, 0, 0, 0]
                    };
                    assert_eq!(big.pixel(x, y), want, "at ({x}, {y}), scale {scale}");
                }
            }
        }
    });
}

#[test]
fn the_cpu_preview_predicts_a_textured_surface() {
    // On a flat face every pixel is the flat case with its own albedo and
    // roughness, so the preview can say what each one is from the texture's
    // field at its centre. That holds the shader's noise to the core's --
    // the hash, the lattice, the octaves, the fade and the grain's frame --
    // which a picture that merely varied would not.
    //
    // `TOO_FINE` is relief and nothing else, all of it too fine to draw, so
    // its face is flat and what the preview predicts is the roughness the
    // relief was folded into.
    gpu_test!(r, {
        let mats = materials();
        let colour = Color::hex(0x8a7a6a);
        for id in [NOISY, STREAKED, RINGED, DIMPLED, PEBBLED, TOO_FINE] {
            let m = mats.get(id);
            let img = shot(&mut r, &one_rect(Finish::new(colour).with_material(id), Relief::FLAT), OutputTransform::Sdr);
            let (mut worst, mut off, mut lo, mut hi) = (0, 0, 255u8, 0u8);
            for y in 0..H {
                for x in 0..W {
                    let p = [x as f32 + 0.5, y as f32 + 0.5];
                    let f = m.texture.field(m.grain, p, [W as f32 * 0.5, H as f32 * 0.5], 1.0);
                    let n = f[0];
                    let k = (1.0 + m.texture.tone * n).max(0.0);
                    let albedo = Color { r: colour.r * k, g: colour.g * k, b: colour.b * k, ..colour };
                    let rough = (m.roughness + m.texture.gloss * n).clamp(0.0, 1.0);
                    let rough = m.texture.fold(rough, f[2], 1.0, RIG.relief);
                    let at = Material { roughness: rough, ..m.clone() };
                    let cpu = OutputTransform::Sdr.apply(shade_flat(albedo, &at, Color::BLACK, &RIG)).to_srgb8();
                    let gpu = img.pixel(x, y);
                    worst = worst.max(diff(cpu, gpu));
                    off += usize::from(diff(cpu, gpu) > 1);
                    lo = lo.min(gpu[0]);
                    hi = hi.max(gpu[0]);
                }
            }
            assert!(worst <= 2 && off < (W * H) as usize / 100, "{id:?}: {off} pixels off by more than one, the worst by {worst}");
            if id == TOO_FINE {
                let plain = Material { roughness: m.roughness, ..Default::default() };
                let smooth = OutputTransform::Sdr.apply(shade_flat(colour, &plain, Color::BLACK, &RIG)).to_srgb8();
                assert!(diff(smooth, img.pixel(W / 2, H / 2)) > 2, "the folded relief changed nothing: {smooth:?} {:?}", img.pixel(W / 2, H / 2));
            } else {
                assert!(hi - lo > 10, "{id:?} hardly varied: {lo} to {hi}");
            }
        }
    });
}

#[test]
fn a_texture_is_measured_in_logical_pixels() {
    // A cell of 3 at twice the fit is a cell of 6 at none, so the two are
    // the same picture: the renderer has scaled the texture by the fit, as
    // it scales every other length.
    gpu_test!(r, {
        let colour = Color::hex(0x8a7a6a);
        let whole = shot(&mut r, &one_rect(Finish::new(colour).with_material(NOISY), Relief::FLAT), OutputTransform::Sdr);
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(Node::fill(Style::inset_fill(0.0), Finish::new(colour).with_material(NOISY_HALF)));
        });
        let mut m = FixedMetrics::default();
        let half = Size::new(W as f32 / 2.0, H as f32 / 2.0);
        let l = layout::solve(tree, half, &mut m);
        let fitted = display::flatten(tree, &l).fitted(Fit { scale: 2.0, dx: 0.0, dy: 0.0 });
        let doubled = shot(&mut r, &fitted, OutputTransform::Sdr);
        for y in 0..H {
            for x in 0..W {
                let d = diff(whole.pixel(x, y), doubled.pixel(x, y));
                assert!(d <= 1, "({x}, {y}) differs by {d}");
            }
        }
    });
}

#[test]
fn a_path_wears_the_texture_a_rect_does() {
    // A fill is anchored at its command's corner, which for a path filling
    // the viewport is the full-viewport rect's corner too, so inside the
    // square the two are the same pixels. Holds the anchor that rides in the
    // spare lanes of a path's instance.
    gpu_test!(r, {
        let colour = Color::hex(0x8a7a6a);
        let rect = shot(&mut r, &one_rect(Finish::new(colour).with_material(NOISY), Relief::FLAT), OutputTransform::Sdr);
        let mut list = one_fill(&square(true), colour);
        for cmd in &mut list.cmds {
            if let Cmd::Path { fill: Some(f), .. } = cmd {
                f.material = NOISY;
            }
        }
        let fill = shot(&mut r, &list, OutputTransform::Sdr);
        for y in H / 4 + 1..H * 3 / 4 - 1 {
            for x in W / 4 + 1..W * 3 / 4 - 1 {
                let d = diff(rect.pixel(x, y), fill.pixel(x, y));
                assert!(d <= 1, "({x}, {y}) differs by {d}");
            }
        }
    });
}

#[test]
fn relief_is_lit_and_relief_too_fine_to_show_is_not_drawn() {
    // Relief is height, so on a flat face it is the only thing that varies:
    // the tone and gloss are zero. And a pattern no coarser than the relief's
    // cut-off has no octave left to draw: its face is uniform, and only
    // rougher, which `the_cpu_preview_predicts_a_textured_surface` holds.
    gpu_test!(r, {
        let colour = Color::hex(0x8a7a6a);
        let at = |r: &mut Renderer, id| shot(r, &one_rect(Finish::new(colour).with_material(id), Relief::FLAT), OutputTransform::Sdr);
        let (hammered, fine) = (at(&mut r, HAMMERED), at(&mut r, TOO_FINE));
        // Away from the edges, where the relief's neighbours are off the rect.
        let inner = |img: &Image| {
            let mut v: Vec<u8> = Vec::new();
            for y in 2..H - 2 {
                for x in 2..W - 2 {
                    v.push(img.pixel(x, y)[0]);
                }
            }
            v
        };
        let h = inner(&hammered);
        let (lo, hi) = (h.iter().min().unwrap(), h.iter().max().unwrap());
        assert!(hi - lo > 10, "relief of 0.6px moved the face by {lo} to {hi}");
        let f = inner(&fine);
        let (lo, hi) = (f.iter().min().unwrap(), f.iter().max().unwrap());
        assert!(hi == lo, "relief too fine to show moved the face by {lo} to {hi}");
    });
}

#[test]
fn text_wears_the_texture_a_rect_does() {
    // A label is anchored at its command's corner, which for text filling
    // the viewport is the full-viewport rect's corner too, so wherever a
    // glyph covers a pixel wholly the two are the same pixel. Holds the
    // anchor that rides in the spare lanes of a glyph's instance.
    gpu_test!(r, {
        let Some((mut list, atlas)) = text_scene("HM", 44.0) else {
            eprintln!("no font; skipping");
            return;
        };
        let colour = Color::hex(0xf0f0f0);
        for cmd in &mut list.cmds {
            if let Cmd::Text { finish, .. } = cmd {
                finish.material = NOISY;
            }
        }
        let mats = materials();
        let frame = Frame {
            display: &list,
            materials: &mats,
            lighting: RIG,
            transform: OutputTransform::Sdr,
            white_scale: 1.0,
            gamma: 1.0,
            glyphs: &atlas,
            view: fairlightui_gpu::View::Lit,
        };
        let text = r.render_to_image(&frame, W, H);
        let rect = shot(&mut r, &one_rect(Finish::new(colour).with_material(NOISY), Relief::FLAT), OutputTransform::Sdr);
        // Wholly covered, and so are its neighbours, so the normal there is
        // the face's and not an outline's.
        let solid = |x: u32, y: u32| (x - 1..=x + 1).all(|i| (y - 1..=y + 1).all(|j| text.pixel(i, j)[3] == 255));
        let mut compared = 0;
        let mut seen = std::collections::BTreeSet::new();
        for y in 1..H - 1 {
            for x in 1..W - 1 {
                if solid(x, y) {
                    let d = diff(text.pixel(x, y), rect.pixel(x, y));
                    assert!(d <= 1, "({x}, {y}) differs by {d}");
                    seen.insert(text.pixel(x, y)[0]);
                    compared += 1;
                }
            }
        }
        assert!(compared > 50, "only {compared} pixels were inside the glyphs");
        assert!(seen.len() > 5, "the text was not textured: {seen:?}");
    });
}

/// [`one_rect`], flat, with the node's texture seed given.
fn seeded_rect(finish: impl Into<Finish>, seed: u32) -> DisplayList {
    let mut b = Builder::new();
    let tree = b.build(Node::new(Style::stack().fill()), |b| {
        b.leaf(Node::fill(Style::inset_fill(0.0), finish).seed(seed));
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
    display::flatten(tree, &l)
}

#[test]
fn a_seed_picks_another_variant_and_the_preview_knows_which() {
    // Two surfaces of one textured material differ by their seeds, on every
    // kind of primitive, and the variant drawn is the one the core says:
    // the rect's seed rides in an attribute of its own and a path's in its
    // emission's spare lane, and both are added to the material's.
    gpu_test!(r, {
        let mats = materials();
        let colour = Color::hex(0x8a7a6a);
        let seed = 0x00ab_cdef;
        let fin = Finish::new(colour).with_material(NOISY);
        let plain = shot(&mut r, &seeded_rect(fin, 0), OutputTransform::Sdr);
        let other = shot(&mut r, &seeded_rect(fin, seed), OutputTransform::Sdr);
        let moved = (0..H).flat_map(|y| (0..W).map(move |x| (x, y))).filter(|&(x, y)| diff(plain.pixel(x, y), other.pixel(x, y)) > 2).count();
        assert!(moved > (W * H) as usize / 4, "a new seed moved {moved} pixels");

        let m = mats.get(NOISY);
        let t = m.texture.seeded(seed);
        let mut worst = 0;
        for y in 0..H {
            for x in 0..W {
                let n = t.field(m.grain, [x as f32 + 0.5, y as f32 + 0.5], [0.0; 2], 1.0)[0];
                let k = (1.0 + t.tone * n).max(0.0);
                let albedo = Color { r: colour.r * k, g: colour.g * k, b: colour.b * k, ..colour };
                let at = Material { roughness: (m.roughness + t.gloss * n).clamp(0.0, 1.0), ..m.clone() };
                let cpu = OutputTransform::Sdr.apply(shade_flat(albedo, &at, Color::BLACK, &RIG)).to_srgb8();
                worst = worst.max(diff(cpu, other.pixel(x, y)));
            }
        }
        assert!(worst <= 2, "the seeded rect is off the preview by {worst}");

        // A fill with the same seed is the same picture inside the square, to
        // within two levels: the two compute the albedo by different routes,
        // and the G-buffer keeps it in eight bits, so the two can round to
        // neighbouring steps, which the lighting turns into as much as two.
        let mut list = one_fill(&square(true), colour);
        for cmd in &mut list.cmds {
            if let Cmd::Path { fill: Some(f), physical, .. } = cmd {
                f.material = NOISY;
                physical.seed = seed;
            }
        }
        let fill = shot(&mut r, &list, OutputTransform::Sdr);
        for y in H / 4 + 1..H * 3 / 4 - 1 {
            for x in W / 4 + 1..W * 3 / 4 - 1 {
                let d = diff(other.pixel(x, y), fill.pixel(x, y));
                assert!(d <= 2, "({x}, {y}) differs by {d}");
            }
        }
    });
}

/// One state of the scene `a_retained_frame_redrawn_in_part_is_the_frame_drawn_whole`
/// steps through.
#[derive(Clone)]
struct Panel {
    /// Where the moving dome sits.
    knob: (f32, f32),
    /// The plate's colour under the second row.
    plate: u32,
    /// How bright the lamp is.
    lamp: f32,
    /// The meter's level, 0 to 1.
    level: f32,
    /// The pointer's angle, radians.
    pointer: f32,
    /// Whether the last button is there.
    button: bool,
    /// Whether a new tile is added at the end.
    tile: bool,
}

fn panel(p: &Panel, (w, h): (u32, u32)) -> DisplayList {
    let mut b = Builder::new();
    let wide = edge(Measure::Px(4.0), Measure::Px(6.0), Measure::Pct(0.5), Some(45f32.to_radians()));
    let tree = b.build(Node::new(Style::stack().fill()), |b| {
        // A panel short of the frame, so some of it is never covered.
        b.leaf(Node::rounded(Style::stack().at(16.0, 16.0).size(w as f32 - 64.0, h as f32 - 48.0), Color::hex(0x3a3d44), 6.0));
        b.leaf(
            Node::rounded(Style::stack().at(40.0, 300.0).size(260.0, 90.0), Color::hex(p.plate), 10.0)
                .relief(Relief { elevation: 6.0, profile: Profile::Edge([wide; 4]), ..Relief::FLAT }),
        );
        b.leaf(
            Node::rounded(Style::stack().at(p.knob.0, p.knob.1).size(48.0, 48.0), Color::hex(0x8a8f9a), 24.0)
                .relief(Relief::dome(30.0)),
        );
        b.leaf(
            Node::rounded(
                Style::stack().at(520.0, 60.0).size(20.0, 20.0),
                Finish::new(Color::hex(0x401010)).with_emission(Color::hex(0xff3030).scale(p.lamp)),
                10.0,
            )
            .relief(Relief::dome(3.0)),
        );
        let n = 24;
        let values: Vec<Column> =
            (0..n).map(|i| Column::new(0.0, (p.level * (1.0 - i as f32 / n as f32 * 0.5)).clamp(0.0, 1.0))).collect();
        b.leaf(Node::columns(Style::stack().at(600.0, 200.0).size(80.0, 160.0), values, Color::hex(0x70c070)).relief(Relief::raised(2.0).with_profile(Profile::Bevel(1.0))));
        let (s, c) = p.pointer.sin_cos();
        let pointer = vec![PathCmd::MoveTo(30.0, 30.0), PathCmd::LineTo(30.0 + 26.0 * s, 30.0 - 26.0 * c)];
        b.leaf(
            Node::path(Style::stack().at(400.0, 380.0).size(60.0, 60.0), pointer, Stroke::new(Color::hex(0xe0e0e0), 3.0))
                .relief(Relief { elevation: 4.0, ..Relief::FLAT }),
        );
        if p.button {
            b.leaf(
                Node::rounded(Style::stack().at(160.0, 80.0).size(120.0, 40.0), Color::hex(0xb0b4bc), 8.0)
                    .relief(Relief::raised(4.0).with_profile(Profile::Bevel(3.0))),
            );
        }
        b.leaf(Node::rounded(Style::stack().at(700.0, 420.0).size(60.0, 30.0), Color::hex(0x5a6070), 4.0).relief(Relief::raised(3.0).with_profile(Profile::Bevel(2.0))));
        if p.tile {
            b.leaf(Node::rounded(Style::stack().at(60.0, 120.0).size(30.0, 30.0), Color::hex(0xa08060), 4.0).relief(Relief::dome(5.0)));
        }
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(w as f32, h as f32), &mut m);
    display::flatten(tree, &l)
}

#[test]
fn a_retained_frame_redrawn_in_part_is_the_frame_drawn_whole() {
    // Pixel mode at 1:1 keeps its frame and draws again only what changed;
    // each step changes one thing, or two far apart, or nothing, and every
    // frame must be the one drawn from scratch, to the bit. Large enough that
    // a change's reach is a part of the frame, under rigs with and without
    // each long-reaching term.
    gpu_test!(r, {
        // Odd sizes several levels down, where halving is not quite exact.
        let size = (810u32, 534u32);
        let mats = materials();
        let empty = Default::default();
        let base = Panel { knob: (120.0, 200.0), plate: 0x50555e, lamp: 8.0, level: 0.6, pointer: 0.3, button: true, tile: false };
        let steps: Vec<(&str, Panel)> = vec![
            ("start", base.clone()),
            ("same again", base.clone()),
            ("the knob moves", Panel { knob: (127.0, 203.5), ..base.clone() }),
            ("the plate's colour", Panel { knob: (127.0, 203.5), plate: 0x5e555e, ..base.clone() }),
            ("the lamp brightens", Panel { knob: (127.0, 203.5), plate: 0x5e555e, lamp: 20.0, ..base.clone() }),
            ("the meter falls", Panel { knob: (127.0, 203.5), plate: 0x5e555e, lamp: 20.0, level: 0.35, ..base.clone() }),
            ("the pointer turns", Panel { knob: (127.0, 203.5), plate: 0x5e555e, lamp: 20.0, level: 0.35, pointer: 1.1, ..base.clone() }),
            ("a button goes", Panel { knob: (127.0, 203.5), plate: 0x5e555e, lamp: 20.0, level: 0.35, pointer: 1.1, button: false, ..base.clone() }),
            ("a tile comes", Panel { knob: (127.0, 203.5), plate: 0x5e555e, lamp: 20.0, level: 0.35, pointer: 1.1, button: false, tile: true }),
            ("two at once, far apart", Panel { knob: (60.0, 380.0), plate: 0x5e555e, lamp: 2.0, level: 0.35, pointer: 1.1, button: false, tile: true }),
            ("back to the start", base.clone()),
        ];
        let rigs = [
            ("the test rig", RIG),
            ("a short reach", Lighting { ao_radius: 0.5, bloom_radius: 2.0, key_elevation_deg: 70.0, ..RIG }),
            ("no shadow or occlusion", Lighting { ao_strength: 0.0, shadow_strength: 0.0, ..RIG }),
            ("no bloom", Lighting { bloom_strength: 0.0, ..RIG }),
            // Occlusion as strong as the house rig's and wider, so its far
            // tail is large enough to show in eight bits.
            ("deep occlusion", Lighting { ao_strength: 1.4, ao_radius: 4.0, shadow_strength: 0.0, bloom_strength: 0.0, ..RIG }),
        ];
        let one = fairlightui_gpu::Magnify { scale: 1.0, origin: (0, 0) };
        // At 1x the shadow is marched for every pixel unless asked; asked,
        // it is marched at half resolution over the half of what changed.
        for (half, lighting_of) in [(None, "marched whole"), (Some(true), "marched at half resolution")] {
            r.set_half_shadows(half);
            for (rig, lighting) in rigs {
                for (what, state) in &steps {
                    let list = panel(state, size);
                    let frame = Frame {
                        display: &list,
                        materials: &mats,
                        lighting,
                        transform: OutputTransform::Sdr,
                        white_scale: 1.0,
                        gamma: OOTF_UNITY,
                        glyphs: &empty,
                        view: View::Lit,
                    };
                    let kept = r.render_magnified_to_image(&frame, size, one, size.0, size.1);
                    let whole = r.render_to_image(&frame, size.0, size.1);
                    let wrong = (0..size.1)
                        .flat_map(|y| (0..size.0).map(move |x| (x, y)))
                        .filter(|&(x, y)| kept.pixel(x, y) != whole.pixel(x, y))
                        .collect::<Vec<_>>();
                    assert!(
                        wrong.is_empty(),
                        "{rig}, {lighting_of}, {what}: {} pixels differ, the first at {:?}: {:?} kept, {:?} drawn whole",
                        wrong.len(),
                        wrong[0],
                        kept.pixel(wrong[0].0, wrong[0].1),
                        whole.pixel(wrong[0].0, wrong[0].1)
                    );
                }
            }
        }
        r.set_half_shadows(None);
    });
}

#[test]
fn an_emitter_under_an_opaque_rect_makes_no_light() {
    // The rect over it must write the emission target, though it makes none
    // itself: otherwise the light under it shows through and blooms. Drawn
    // beside the same scene without the emitter, which must be the same.
    gpu_test!(r, {
        let mats = materials();
        let empty = Default::default();
        let scene = |lamp: bool| {
            let mut b = Builder::new();
            let tree = b.build(Node::new(Style::stack().fill()), |b| {
                if lamp {
                    b.leaf(Node::rounded(
                        Style::stack().at(20.0, 20.0).size(24.0, 24.0),
                        Finish::new(Color::hex(0x401010)).with_emission(Color::hex(0xff3030).scale(20.0)),
                        12.0,
                    ));
                }
                b.leaf(Node::rounded(Style::stack().at(12.0, 12.0).size(40.0, 40.0), Color::hex(0x606670), 4.0));
            });
            let mut m = FixedMetrics::default();
            let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
            display::flatten(tree, &l)
        };
        let shot = |r: &mut Renderer, list: &DisplayList| {
            let frame = Frame {
                display: list,
                materials: &mats,
                lighting: RIG,
                transform: OutputTransform::Sdr,
                white_scale: 1.0,
                gamma: OOTF_UNITY,
                glyphs: &empty,
                view: View::Lit,
            };
            r.render_to_image(&frame, W, H)
        };
        let hidden = shot(&mut r, &scene(true));
        let alone = shot(&mut r, &scene(false));
        assert!(hidden.pixels == alone.pixels, "the hidden lamp changed the frame");
    });
}

/// Rects over rects, every way one can lie over another: a later rect hides
/// what is under it only where it covers whole, at full alpha on every
/// target, and the renderer skips shading what is hidden there. Skipping must
/// draw the same frame as shading everything, to the bit, whatever the cover:
/// opaque and translucent, a gradient opaque at both ends or at one, a band
/// opaque or not, clipped, carved, a column series, and over textures,
/// grains, coats and a light.
#[test]
fn what_a_later_rect_hides_is_not_shaded_and_the_frame_is_the_same() {
    gpu_test!(r, {
        let size = (517u32, 389u32);
        let mats = materials();
        let empty = Default::default();
        let gradient = |a: f32, b: f32| Brush::Linear {
            angle_deg: 60.0,
            from: Color::hex(0x6070a0).with_alpha(a),
            to: Color::hex(0xa07060).with_alpha(b),
        };
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            // A textured backdrop over all of it, under everything else.
            b.leaf(Node::rounded(Style::stack().fill(), Finish::new(Color::hex(0x505860)).with_material(NOISY), 0.0));
            let finishes = [
                Finish::new(Color::hex(0xb8bcc0)).with_material(BRUSHED[0]),
                Finish::new(Color::hex(0x8a2a24)).with_material(COATED_PAINT),
                Finish::new(Color::hex(0x2a3a6a)).with_material(VELVET),
                Finish::new(Color::hex(0x9098a0)).with_material(PEBBLED),
                Finish::new(Color::hex(0xc0c4c8)).with_material(TURNED),
            ];
            // Tiles in a grid, each with a smaller one on it and a lamp under
            // some of the covers, the radii running from none to round.
            for j in 0..4 {
                for i in 0..6 {
                    let k = i + 6 * j;
                    let (x, y) = (12.0 + 82.0 * i as f32, 12.0 + 92.0 * j as f32);
                    let radius = [0.0, 2.0, 7.5, 20.0, 37.0][k % 5];
                    let finish = finishes[k % 5];
                    let tile = Node::rounded(Style::stack().at(x, y).size(74.0, 84.0), finish, radius)
                        .relief(if k % 2 == 0 { Relief::raised(6.0).with_profile(Profile::Bevel(3.0)) } else { Relief::dome(4.0) });
                    b.leaf(if k % 3 == 0 { tile.border(3.0, Finish::new(Color::hex(0xd0d0d0).with_alpha(if k % 2 == 0 { 1.0 } else { 0.6 }))) } else { tile });
                    if k % 4 == 1 {
                        b.leaf(
                            Node::rounded(
                                Style::stack().at(x + 20.0, y + 20.0).size(20.0, 20.0),
                                Finish::new(Color::hex(0x401010)).with_emission(Color::hex(0xff3030).scale(6.0)),
                                10.0,
                            )
                            .relief(Relief::dome(3.0)),
                        );
                    }
                    let cover = match k % 6 {
                        0 => Finish::new(Color::hex(0x303438)).with_material(PEBBLED),
                        1 => Finish::new(Color::hex(0x303438).with_alpha(0.5)),
                        2 => Finish::new(gradient(1.0, 1.0)),
                        3 => Finish::new(gradient(1.0, 0.4)),
                        4 => Finish::new(Color::hex(0x202226)).with_material(LACQUER),
                        _ => Finish::new(Color::hex(0x202226).with_alpha(0.999)),
                    };
                    b.leaf(
                        Node::rounded(Style::stack().at(x + 9.5, y + 11.25).size(55.0, 52.5), cover, [0.0, 3.0, 12.0, 26.0][k % 4])
                            .relief(Relief { elevation: -3.0, ..Relief::FLAT }),
                    );
                }
            }
            // Clipped: a cover that runs out of the box clipping it.
            b.child(Node::new(Style::stack().at(300.0, 200.0).size(90.0, 70.0).clip()), |b| {
                b.leaf(Node::rounded(Style::stack().at(-30.0, 20.0).size(200.0, 100.0), Color::hex(0x606870), 4.0));
            });
            // Carved: a cover with a hole that shows what is under it.
            let hole = Id::new("hole");
            b.leaf(
                Node::rounded(Style::stack().at(100.0, 150.0).size(120.0, 90.0), Color::hex(0x707070), 6.0)
                    .relief(Relief::raised(5.0))
                    .carve([Carve { by: hole, gap: 2.0, edge: None, fillet: 0.0 }]),
            );
            b.leaf(Node::rounded(Style::stack().at(140.0, 175.0).size(30.0, 30.0), Color::hex(0x404040), 15.0).id(hole));
            // A column series over a tile: its box covers, its columns do not.
            let values: Vec<Column> = (0..16).map(|i| Column::new(0.0, 0.3 + 0.04 * i as f32)).collect();
            b.leaf(Node::columns(Style::stack().at(420.0, 120.0).size(70.0, 120.0), values, Color::hex(0x70c070)));
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(size.0 as f32, size.1 as f32), &mut m);
        let list = display::flatten(tree, &l);
        for (rig, lighting) in [("the test rig", RIG), ("no bloom", Lighting { bloom_strength: 0.0, ..RIG })] {
            let frame = Frame {
                display: &list,
                materials: &mats,
                lighting,
                transform: OutputTransform::Sdr,
                white_scale: 1.0,
                gamma: OOTF_UNITY,
                glyphs: &empty,
                view: View::Lit,
            };
            r.set_occlusion(false);
            let shaded = r.render_to_image(&frame, size.0, size.1);
            r.set_occlusion(true);
            let skipped = r.render_to_image(&frame, size.0, size.1);
            let wrong = (0..size.1)
                .flat_map(|y| (0..size.0).map(move |x| (x, y)))
                .filter(|&(x, y)| shaded.pixel(x, y) != skipped.pixel(x, y))
                .collect::<Vec<_>>();
            assert!(
                wrong.is_empty(),
                "{rig}: {} pixels differ, the first at {:?}: {:?} with every fragment shaded, {:?} with the hidden skipped",
                wrong.len(),
                wrong[0],
                shaded.pixel(wrong[0].0, wrong[0].1),
                skipped.pixel(wrong[0].0, wrong[0].1)
            );
        }
    });
}

/// How two images differ: the share of pixels with a channel more than 2
/// levels apart, and more than 8, and the largest difference.
fn differs(a: &Image, b: &Image, (w, h): (u32, u32)) -> (f32, f32, u8) {
    let (mut two, mut eight, mut most) = (0u32, 0u32, 0u8);
    for y in 0..h {
        for x in 0..w {
            let d = a.pixel(x, y).iter().zip(b.pixel(x, y)).map(|(p, q)| p.abs_diff(q)).max().unwrap_or(0);
            two += u32::from(d > 2);
            eight += u32::from(d > 8);
            most = most.max(d);
        }
    }
    let n = (w * h) as f32;
    (two as f32 / n, eight as f32 / n, most)
}

/// At two target pixels to a logical one, the key's shadow is marched at
/// half resolution and upsampled by height. It must be the shadow marched
/// for every pixel, nearly: few pixels a level or two out and almost none
/// further, and a step's short contact shadow, which half resolution would
/// blend away at 1x, still dark at its foot.
#[test]
fn a_shadow_marched_at_half_resolution_is_nearly_the_one_marched_whole() {
    gpu_test!(r, {
        let mats = materials();
        let empty = Default::default();
        let logical = (405u32, 267u32);
        let size = (logical.0 * 2, logical.1 * 2);
        let base = Panel { knob: (60.0, 100.0), plate: 0x50555e, lamp: 8.0, level: 0.6, pointer: 0.3, button: true, tile: true };
        let list = panel(&base, logical).fitted(Fit { scale: 2.0, dx: 0.0, dy: 0.0 });
        let frame = Frame {
            display: &list,
            materials: &mats,
            lighting: RIG,
            transform: OutputTransform::Sdr,
            white_scale: 1.0,
            gamma: OOTF_UNITY,
            glyphs: &empty,
            view: View::Lit,
        };
        r.set_half_shadows(Some(false));
        let whole = r.render_to_image(&frame, size.0, size.1);
        r.set_half_shadows(None);
        let half = r.render_to_image(&frame, size.0, size.1);
        let (two, eight, most) = differs(&whole, &half, size);
        // Measured at 0.11% and 0.06%, the most 47 levels, all of them on the
        // rim of the dome 30px tall, where the height changes fastest.
        let report = format!("{:.3}% off by more than 2 levels, {:.3}% by more than 8, at most {most}", two * 100.0, eight * 100.0);
        assert!(two > 0.0, "the half-resolution shadow was not drawn: the frame is the marched one");
        assert!(two < 0.004 && eight < 0.002, "half resolution moved too much of the panel: {report}");

        // The contact shadow `the_key_term_is_occluded_and_not_only_the_ambient`
        // finds at 1x, at 2x: two pixels long there, four here.
        let slab = raised_slab().fitted(Fit { scale: 2.0, dx: 0.0, dy: 0.0 });
        let key_only = Lighting { ambient: 0.0, ..RIG };
        let mut shot = |rig| {
            let frame = Frame { display: &slab, lighting: rig, ..frame };
            r.render_to_image(&frame, W * 2, H * 2)
        };
        let off = shot(Lighting { shadow_strength: 0.0, ..key_only });
        let on = shot(Lighting { shadow_strength: 1.0, ..key_only });
        for y in 82..85 {
            let (lit, shadowed) = (lum(&off, 64, y), lum(&on, 64, y));
            assert!(
                (shadowed as f32) < lit as f32 * 0.3,
                "the contact shadow at the slab's foot was blended away at 2x: row {y}, {lit} then {shadowed}"
            );
        }

        // A bar narrower than a texel of the half-resolution shadow, lit,
        // beside the floor in its shadow: averaged with the floor, its top
        // came out up to 10 levels dark along its whole length.
        let bars = thin_bars().fitted(Fit { scale: 2.0, dx: 0.0, dy: 0.0 });
        let frame = Frame { display: &bars, lighting: Lighting { key_azimuth_deg: 270.0, key_elevation_deg: 30.0, ..RIG }, ..frame };
        r.set_half_shadows(Some(false));
        let whole = r.render_to_image(&frame, W * 2, H * 2);
        r.set_half_shadows(None);
        let half = r.render_to_image(&frame, W * 2, H * 2);
        let (_, _, most) = differs(&whole, &half, (W * 2, H * 2));
        assert!(most <= 5, "the top of a bar narrower than a texel took the shadow beside it: {most} levels off");
    });
}

/// Thin raised bars on a textured floor.
fn thin_bars() -> DisplayList {
    let mut b = Builder::new();
    let tree = b.build(Node::new(Style::stack().fill()), |b| {
        b.leaf(Node::rounded(Style::stack().fill(), Finish::new(Color::hex(0x6a6e74)).with_material(HAMMERED), 0.0));
        for (i, w) in [1.5f32, 2.0, 3.0].into_iter().enumerate() {
            b.leaf(
                Node::fill(Style::stack().at(10.0 + 18.0 * i as f32, 10.0).size(w, 44.0), Color::hex(0xb0b4ba))
                    .relief(Relief::raised(3.0)),
            );
        }
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
    display::flatten(tree, &l)
}
