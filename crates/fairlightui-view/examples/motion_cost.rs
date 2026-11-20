//! What a frame of a transition costs, stage by stage, on the GPU this
//! machine has, with no window.
//!
//!     cargo run --release -p fairlightui-view --example motion_cost [DOC] [W H]
//!
//! The viewer's `--timing` answers the same question for a live window, but a
//! window is the one thing a headless machine cannot give the GPU: Xvfb has no
//! DRI3, so Mesa presents from llvmpipe instead and the numbers are a CPU
//! pretending. This draws into an offscreen texture instead, which any adapter
//! can, and runs the frames the viewer would.
//!
//! The document is built twice, AUTO off and every switch the swatches have
//! flipped, and then three kinds of frame are timed:
//!
//! - **still**: the same scene again, nothing moving. What any frame costs.
//! - **moving**: compose-only frames while the animator springs between the
//!   two, flipped every 24 frames at a 60 Hz clock -- what a transition costs.
//! - **built**: the document built again every frame, as a document that
//!   reads `t` is, for comparison.
//!
//! The GPU is timed by waiting for it after every submit
//! (`Renderer::measure`), so each frame is drawn alone, as a frame stalled on
//! the GPU would be.
use std::time::{Duration, Instant};

use fairlightui_core::display::DisplayList;
use fairlightui_core::motion::Animator;
use fairlightui_core::output::{OOTF_UNITY, OutputTransform};
use fairlightui_gpu::{Frame, Renderer, Timing};
use fairlightui_lang::{Document, Value};
use fairlightui_view::text::Glyphs;

const FRAMES: u32 = 240;

#[derive(Default)]
struct Host {
    build: Duration,
    animate: Duration,
    fit: Duration,
    atlas: Duration,
    total: Duration,
}

fn main() {
    let mut a = std::env::args().skip(1);
    let path = a.next().unwrap_or_else(|| concat!(env!("CARGO_MANIFEST_DIR"), "/../../swatches/appear.fui").into());
    let mut doc = Document::open(&path).unwrap_or_else(|e| panic!("{e}"));
    let mut metrics = fairlightui_text::bundled::shaper();

    if doc.model.get("auto").is_some() {
        doc.model.set("auto", Value::Bool(false));
    }
    let off = doc.scene(0.0, &mut metrics).unwrap_or_else(|e| panic!("{e}"));
    for (slot, v) in [
        ("flip", Value::Bool(true)),
        ("tab", Value::num(1.0)),
        ("count", Value::num(4.0)),
        ("open", Value::Bool(true)),
        ("swapped", Value::Bool(true)),
        ("hot", Value::Bool(true)),
        ("dialog", Value::Bool(true)),
        ("loaded", Value::Bool(true)),
    ] {
        if doc.model.get(slot).is_some() {
            doc.model.set(slot, v);
        }
    }
    let on = doc.scene(0.0, &mut metrics).unwrap_or_else(|e| panic!("{e}"));

    let natural = off.display.viewport;
    let w: u32 = a.next().and_then(|v| v.parse().ok()).unwrap_or(natural.w as u32);
    let h: u32 = a.next().and_then(|v| v.parse().ok()).unwrap_or(natural.h as u32);
    let fit = fairlightui_core::fit::Fit::contain(natural, fairlightui_core::geom::Size::new(w as f32, h as f32));

    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(fairlightui_gpu::best_adapter(&instance, None)).expect("no graphics adapter");
    let mut r = pollster::block_on(Renderer::with_adapter(&adapter)).expect("no device");
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let texture = r.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("motion_cost"),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    println!("{} at {w}x{h}, {} commands, {FRAMES} frames each", path, on.display.cmds.len());
    println!("adapter: {}", adapter.get_info().name);

    // One frame as the viewer composes it, the build aside.
    let mut glyphs = Glyphs::new();
    let mut compose = |r: &mut Renderer, list: &DisplayList, host: &mut Host| {
        let fitting = Instant::now();
        let display = list.fitted(fit);
        let placing = Instant::now();
        let atlas = glyphs.update(&display);
        let rendering = Instant::now();
        host.fit += placing - fitting;
        host.atlas += rendering - placing;
        let frame = Frame {
            display: &display,
            materials: &on.materials,
            lighting: on.lighting.scaled(fit.scale),
            transform: OutputTransform::Sdr,
            white_scale: 1.0,
            gamma: OOTF_UNITY,
            glyphs: atlas,
        };
        r.render(&frame, &view, format, w, h);
    };

    // Warm up: pipelines, targets, the first atlas.
    for _ in 0..20 {
        compose(&mut r, &on.display, &mut Host::default());
    }
    r.measure(true);

    let mut rows: Vec<(&str, Host, Timing)> = Vec::new();

    let mut host = Host::default();
    for _ in 0..FRAMES {
        let began = Instant::now();
        compose(&mut r, &on.display, &mut host);
        host.total += began.elapsed();
    }
    rows.push(("still", host, r.take_timing().expect("measuring")));

    let mut host = Host::default();
    let mut animator = Animator::new();
    animator.present(&on.display, 0.0);
    let mut moving = 0;
    for i in 0..FRAMES {
        let began = Instant::now();
        let target = if (i / 24) % 2 == 0 { &off.display } else { &on.display };
        let animating = Instant::now();
        let shown = animator.present(target, 1.0 + f64::from(i) / 60.0);
        host.animate += animating.elapsed();
        moving += u32::from(animator.moving());
        compose(&mut r, &shown, &mut host);
        host.total += began.elapsed();
    }
    rows.push(("moving", host, r.take_timing().expect("measuring")));

    let mut host = Host::default();
    for i in 0..FRAMES {
        let began = Instant::now();
        doc.model.set("count", Value::num(4.0 + (i % 2) as f32));
        let building = Instant::now();
        let built = doc.scene(f64::from(i) / 60.0, &mut metrics).unwrap_or_else(|e| panic!("{e}"));
        host.build += building.elapsed();
        compose(&mut r, &built.display, &mut host);
        host.total += began.elapsed();
    }
    rows.push(("built", host, r.take_timing().expect("measuring")));

    let ms = |d: Duration| d.as_secs_f64() * 1000.0 / f64::from(FRAMES);
    println!("({moving} of the moving frames had something on its way)\n");
    // The GPU's own time in each kind of pass, from timestamps, where the
    // adapter has them.
    if rows.iter().any(|(_, _, g)| !g.passes.is_empty()) {
        let labels: Vec<&str> = rows[0].2.passes.iter().map(|(l, _)| *l).collect();
        print!("{:<8}", "gpu ms");
        for l in &labels {
            print!(" {l:>8}");
        }
        println!(" {:>8}", "sum");
        for (name, _, gpu) in &rows {
            print!("{name:<8}");
            let mut sum = Duration::ZERO;
            for l in &labels {
                let d = gpu.passes.iter().find(|(p, _)| p == l).map_or(Duration::ZERO, |(_, d)| *d);
                sum += d;
                print!(" {:>8.3}", ms(d));
            }
            println!(" {:>8.3}", ms(sum));
        }
        println!();
    }
    println!(
        "{:<8} {:>7} {:>7} {:>7} {:>7} {:>9} {:>8} {:>7} {:>7} {:>7} {:>7}",
        "ms/frame", "build", "animate", "fit", "atlas", "instances", "geometry", "encode", "submit", "gpu", "total"
    );
    for (name, host, gpu) in &rows {
        println!(
            "{name:<8} {:>7.3} {:>7.3} {:>7.3} {:>7.3} {:>9.3} {:>8.3} {:>7.3} {:>7.3} {:>7.3} {:>7.3}",
            ms(host.build),
            ms(host.animate),
            ms(host.fit),
            ms(host.atlas),
            ms(gpu.instances),
            ms(gpu.geometry),
            ms(gpu.encode),
            ms(gpu.submit),
            ms(gpu.gpu),
            ms(host.total),
        );
    }
}
