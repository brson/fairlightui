//! What a frame costs when only part of it changed, against drawing it whole.
//!
//!     cargo run --release -p fairlightui-view --example retained_cost [DOC] [W H]
//!
//! The viewer draws its scene through `render_magnified`, which keeps the
//! frame and draws again only what differs from the last; `render` draws it
//! whole. Three kinds of frame, each timed both ways on the GPU with nothing
//! else drawn (medians, ms):
//!
//! - **still**: the same scene again.
//! - **nudged**: one small control, the one nearest the middle, a pixel
//!   to one side and back, frame by frame: a hover or a value moving.
//! - **moving**: the animator springing between the document's two states,
//!   as `motion_cost` does, which changes much of the frame.
use std::time::Duration;

use fairlightui_core::display::{Cmd, DisplayList};
use fairlightui_core::motion::Animator;
use fairlightui_core::output::{OOTF_UNITY, OutputTransform};
use fairlightui_gpu::{Frame, Magnify, Renderer, Timing};
use fairlightui_lang::{Document, Value};
use fairlightui_view::text::Glyphs;

const FRAMES: u32 = 120;

fn main() {
    let mut a = std::env::args().skip(1);
    let path = a.next().unwrap_or_else(|| concat!(env!("CARGO_MANIFEST_DIR"), "/../../swatches/appear.fui").into());
    let w: u32 = a.next().and_then(|v| v.parse().ok()).unwrap_or(3840);
    let h: u32 = a.next().and_then(|v| v.parse().ok()).unwrap_or(2160);
    let mut doc = Document::open(&path).unwrap_or_else(|e| panic!("{e}"));
    let mut metrics = fairlightui_text::bundled::shaper();
    if doc.model.get("auto").is_some() {
        doc.model.set("auto", Value::Bool(false));
    }
    let off = doc.scene(0.0, &mut metrics).unwrap_or_else(|e| panic!("{e}"));
    for (slot, v) in [("flip", Value::Bool(true)), ("tab", Value::num(1.0)), ("count", Value::num(4.0)), ("open", Value::Bool(true))] {
        if doc.model.get(slot).is_some() {
            doc.model.set(slot, v);
        }
    }
    let on = doc.scene(0.0, &mut metrics).unwrap_or_else(|e| panic!("{e}"));
    let fit = fairlightui_core::fit::Fit::contain(off.display.viewport, fairlightui_core::window::DeviceSize::from_whole((w, h)));

    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(fairlightui_gpu::best_adapter(&instance, None)).expect("no graphics adapter");
    let mut r = pollster::block_on(Renderer::with_adapter(&adapter)).expect("no device");
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let view = r
        .device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("retained_cost"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default());
    println!("{path} at {w}x{h}, {} commands, on {}", on.display.cmds.len(), adapter.get_info().name);

    // The small control: the rect nearest the middle no larger than a
    // fiftieth of the frame.
    let fitted = off.display.fitted(fit);
    let (cx, cy) = (w as f32 / 2.0, h as f32 / 2.0);
    let small = fitted
        .cmds
        .iter()
        .enumerate()
        .filter_map(|(i, c)| match c {
            Cmd::Rect { rect, .. } if rect.w * rect.h < (w * h) as f32 / 50.0 && rect.w * rect.h > 100.0 => {
                Some((i, (rect.x + rect.w / 2.0 - cx).hypot(rect.y + rect.h / 2.0 - cy)))
            }
            _ => None,
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
        .expect("a small rect");
    let nudged = |list: &DisplayList, by: f32| {
        let mut l = list.clone();
        if let Cmd::Rect { rect, .. } = &mut l.cmds[small] {
            rect.x += by;
        }
        l
    };

    let mut glyphs = Glyphs::new();
    let mut draw = |r: &mut Renderer, display: &DisplayList, kept: bool| {
        let atlas = glyphs.update(display);
        let frame = Frame {
            display,
            materials: &on.materials,
            lighting: on.lighting.scaled(fit.scale),
            transform: OutputTransform::Sdr,
            white_scale: 1.0,
            gamma: OOTF_UNITY,
            glyphs: atlas,
            view: fairlightui_gpu::View::Lit,
        };
        if kept {
            r.render_magnified(&frame, (w, h), Magnify { scale: 1.0, origin: (0, 0) }, &view, format);
        } else {
            r.render(&frame, &view, format, w, h);
        }
        r.take_timing().unwrap_or_default()
    };

    let median = |mut v: Vec<Duration>| {
        v.sort_unstable();
        v[v.len() / 2].as_secs_f64() * 1e3
    };
    let row = |name: &str, frames: &[Timing]| {
        let gpu = median(frames.iter().map(|t| t.passes.iter().map(|(_, d)| *d).sum()).collect());
        let mut labels: Vec<&str> = Vec::new();
        for t in frames {
            for (l, _) in &t.passes {
                if !labels.contains(l) {
                    labels.push(l);
                }
            }
        }
        print!("{name:<16} {gpu:7.3} |");
        for l in labels {
            let d = median(frames.iter().map(|t| t.passes.iter().find(|(p, _)| *p == l).map_or(Duration::ZERO, |(_, d)| *d)).collect());
            print!(" {l} {d:.2}");
        }
        println!();
    };

    println!("{:<16} {:>7}   (GPU passes, medians, ms)", "", "gpu");
    for kept in [false, true] {
        let how = if kept { "kept" } else { "whole" };
        for _ in 0..10 {
            draw(&mut r, &fitted, kept);
        }
        r.measure(true);
        let still: Vec<Timing> = (0..FRAMES).map(|_| draw(&mut r, &fitted, kept)).collect();
        row(&format!("still, {how}"), &still);
        let nudge: Vec<Timing> = (0..FRAMES).map(|i| draw(&mut r, &nudged(&fitted, (i % 2) as f32), kept)).collect();
        row(&format!("nudged, {how}"), &nudge);
        let mut animator = Animator::new();
        animator.present(&on.display, 0.0);
        let moving: Vec<Timing> = (0..FRAMES)
            .map(|i| {
                let target = if (i / 24) % 2 == 0 { &off.display } else { &on.display };
                let shown = animator.present(target, 1.0 + f64::from(i) / 60.0);
                draw(&mut r, &shown.fitted(fit), kept)
            })
            .collect();
        row(&format!("moving, {how}"), &moving);
        r.measure(false);
    }
}
