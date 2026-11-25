//! Where a frame's fixed cost goes, by switching stages off one at a time.
//!
//!     cargo run --release -p fairlightui-gpu --example stage_cost [W H]
//!
//! `target_cost` answers "what does drawing more cost", and since the targets
//! were pooled the answer is: very little. What is left is a floor that a frame
//! pays before it draws anything, and this is what it is made of.
//!
//! Every row is the same one-primitive scene with one stage disabled, so the
//! difference from the baseline is that stage's price. They are rig parameters
//! rather than compile-time switches, which is the point -- each of these is
//! something a document can already turn off.
use fairlightui_core::build::Builder;
use fairlightui_core::color::Color;
use fairlightui_core::display::{self, DisplayList};
use fairlightui_core::geom::Size;
use fairlightui_core::layout;
use fairlightui_core::lighting::Lighting;
use fairlightui_core::node::{Node, Style};
use fairlightui_core::output::OutputTransform;
use fairlightui_core::material::{MaterialTable};
use fairlightui_core::relief::{Profile, Relief};
use fairlightui_core::text::FixedMetrics;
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
                    .relief(Relief::dome(4.0).with_profile(Profile::Dome(None))),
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
    let list = scene(1, (w, h));

    let studio = Lighting::STUDIO;
    let rigs: [(&str, Lighting); 6] = [
        ("baseline (studio)", studio),
        ("no ambient occlusion", Lighting { ao_strength: 0.0, ..studio }),
        ("no bloom", Lighting { bloom_strength: 0.0, ..studio }),
        ("no relief", Lighting { relief: 0.0, ..studio }),
        ("no specular", Lighting { specular: 0.0, ..studio }),
        (
            "none of them",
            Lighting { ao_strength: 0.0, bloom_strength: 0.0, relief: 0.0, specular: 0.0, ..studio },
        ),
    ];

    let mut baseline = 0.0;
    println!("{w}x{h}, one primitive\n");
    for (i, (name, lighting)) in rigs.iter().enumerate() {
        let frame = Frame {
            display: &list,
            materials: &mats,
            lighting: *lighting,
            transform: OutputTransform::Sdr,
            white_scale: 1.0,
            gamma: 1.0,
            glyphs: &empty,
            view: fairlightui_gpu::View::Lit,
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
        let ms = t0.elapsed().as_secs_f64() * 1e3 / ITERS as f64;
        if i == 0 {
            baseline = ms;
            println!("  {name:<22} {ms:6.2} ms");
        } else {
            println!("  {name:<22} {ms:6.2} ms   {:+6.2}", ms - baseline);
        }
    }
}
