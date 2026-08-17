//! Render offscreen and assert on pixels.
//!
//! This is what makes the renderer verifiable without anyone looking at it. If
//! no adapter is available the tests skip rather than fail, so the suite still
//! runs on a machine with no GPU at all.

use fairlightui_core::prelude::*;
use fairlightui_core::surface::{Material, MaterialTable};
use fairlightui_gpu::{Frame, Image, Renderer};

const W: u32 = 64;
const H: u32 = 64;

fn renderer() -> Option<Renderer> {
    pollster::block_on(async {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor::default());
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                force_fallback_adapter: false,
                compatible_surface: None,
            })
            .await?;
        Renderer::with_adapter(&adapter).await.ok()
    })
}

macro_rules! gpu_test {
    ($r:ident, $body:block) => {
        let Some(mut $r) = renderer() else {
            eprintln!("no graphics adapter; skipping");
            return;
        };
        $body
    };
}

/// A scene with a single full-viewport rect of the given colour and surface.
fn one_rect(color: Color, surface: Surface) -> DisplayList {
    let mut b = Builder::new();
    let tree = b.build(Node::new(Style::stack().fill()), |b| {
        b.leaf(Node::fill(Style::inset_fill(0.0), color).surface(surface));
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
    display::flatten(tree, &l)
}

fn materials() -> MaterialTable {
    let mut t = MaterialTable::new();
    t.push(Material { name: "lens".into(), roughness: 0.15, ..Default::default() });
    t
}

fn shot(r: &mut Renderer, list: &DisplayList, transform: OutputTransform) -> Image {
    let mats = materials();
    let frame = Frame { display: list, materials: &mats, lighting: Lighting::STUDIO, transform };
    r.render_to_image(&frame, W, H)
}

/// How far apart two 8-bit channels are.
fn diff(a: [u8; 4], b: [u8; 4]) -> i32 {
    (0..3).map(|i| (a[i] as i32 - b[i] as i32).abs()).max().unwrap()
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
                .apply(shade_flat(a, mats.get(MaterialId::DEFAULT), 0.0, &Lighting::STUDIO))
                .to_srgb8();
            let img = shot(&mut r, &one_rect(a, Surface::FLAT), OutputTransform::Sdr);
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
fn an_albedo_arrives_close_to_itself_lifted_by_the_sheen() {
    // Not exactly itself: a dielectric reflects a few percent specularly
    // whatever it is made of, and that lift is additive, so it is a level or
    // two on a light colour and up to eight on the darkest in the theme.
    gpu_test!(r, {
        for (hex, tolerance) in [(0x27272du32, 10), (0x3f3f3f, 6), (0x9898a8, 3), (0xc0c0c0, 3)] {
            let img = shot(&mut r, &one_rect(Color::hex(hex), Surface::FLAT), OutputTransform::Sdr);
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
        let c = Color::hex(0x4fc3f7);
        let plain = shot(&mut r, &one_rect(c, Surface::FLAT), OutputTransform::Sdr);
        let lit = shot(
            &mut r,
            &one_rect(c, Surface::FLAT.with_material(MaterialId(1)).with_emissive(6.0)),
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
fn headroom_buys_a_brighter_emitter() {
    // The same scene on two displays. The one with headroom must show more.
    gpu_test!(r, {
        let list = one_rect(
            Color::hex(0x4fc3f7),
            Surface::FLAT.with_material(MaterialId(1)).with_emissive(6.0),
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
                        .surface(Surface { elevation: 6.0, profile, ..Surface::FLAT }),
                );
            });
            let mut m = FixedMetrics::default();
            let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
            display::flatten(tree, &l)
        };

        let domed = shot(&mut r, &disc(Profile::Dome), OutputTransform::Sdr);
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
