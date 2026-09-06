//! What a frame costs, split between what is drawn and how big it is.
//!
//!     cargo run --release -p fairlightui-gpu --example target_cost [W H]
//!
//! Written to price the fourth G-buffer target that anisotropy needed, and it
//! found something larger. At 1000 domes the fourth target cost 3.2 ms of a
//! 13 ms frame at 1800x1120, 0.9 ms of 2.7 ms at 900x560, and **nothing at all**
//! at 450x280 -- so the cost tracks area rather than primitives, and by a wide
//! margin: from 1 dome to 1000 is worth about 0.4 ms, while doubling each side
//! of the viewport is worth five times the whole frame.
//!
//! That is the per-frame render target allocation, not the shading. The
//! renderer creates every full-res `Rgba16Float` attachment from scratch on
//! each `render`, and there are five of them plus the bloom chain; measured
//! here each one is worth roughly 1.7 ms per megapixel per frame, which is far
//! more traffic than writing and reading it once can explain. Caching them
//! across frames, keyed by size, would pay for this several times over.
use fairlightui_core::color::Color;
use fairlightui_core::display::{self, DisplayList};
use fairlightui_core::geom::Size;
use fairlightui_core::lighting::Lighting;
use fairlightui_core::node::{Node, Style};
use fairlightui_core::output::OutputTransform;
use fairlightui_core::surface::{MaterialTable, Profile, Surface};
use fairlightui_core::text::FixedMetrics;
use fairlightui_core::layout;
use fairlightui_core::build::Builder;
use fairlightui_gpu::{Frame, Renderer};

fn dims() -> (u32, u32) {
    let mut a = std::env::args().skip(1);
    let w: u32 = a.next().and_then(|v| v.parse().ok()).unwrap_or(1800);
    let h: u32 = a.next().and_then(|v| v.parse().ok()).unwrap_or(1120);
    (w, h)
}

fn scene(n: usize, (w, h): (u32, u32)) -> DisplayList {
    let mut b = Builder::new();
    let tree = b.build(Node::new(Style::row().wrap().gap(4.0)), |b| {
        for _ in 0..n {
            b.leaf(
                Node::rounded(Style::stack().size(40.0, 40.0), Color::hex(0x9898a8), 20.0)
                    .surface(Surface::dome(4.0).with_profile(Profile::Dome)),
            );
        }
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(w as f32, h as f32), &mut m);
    display::flatten(tree, &l)
}

fn main() {
    let (w, h) = dims();
    let mut r = pollster::block_on(Renderer::new()).expect("no gpu");
    let target = r
        .device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("t"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default());
    let mats = MaterialTable::new();
    let empty = Default::default();
    for n in [1usize, 200, 1000] {
        let list = scene(n, (w, h));
        let frame = Frame {
            display: &list,
            materials: &mats,
            lighting: Lighting::STUDIO,
            transform: OutputTransform::Sdr,
            white_scale: 1.0,
            gamma: 1.0,
            glyphs: &empty,
        };
        for _ in 0..5 {
            r.render(&frame, &target, wgpu::TextureFormat::Rgba8UnormSrgb, w, h);
        }
        r.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("poll");
        let t0 = std::time::Instant::now();
        const ITERS: usize = 60;
        for _ in 0..ITERS {
            r.render(&frame, &target, wgpu::TextureFormat::Rgba8UnormSrgb, w, h);
            r.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("poll");
        }
        println!("{w}x{h} {n:5} primitives: {:.2} ms/frame", t0.elapsed().as_secs_f64() * 1e3 / ITERS as f64);
    }
}
