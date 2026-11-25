//! What a many-segment path costs, and what the alternatives cost.
//!
//!     cargo run --release -p fairlightui-gpu --example stroke_cost
//!
//! Written to test `botdocs/report-gpu-stroking.md`'s prediction that a stroke
//! drawn as one quad over its path, every fragment looping every segment,
//! costs `area x segments`. It confirmed it, and strokes are banded now
//! (`band_stroke`), so the path column measures the banded stroke. Beside it:
//!
//! - **fill**: the same waveform closed and filled, which is not banded,
//!   because a winding ray runs to infinity.
//! - **columns**: the waveform as a `Paint::Columns` series, one rect instance
//!   with its columns in the curve texture, the form waveform data takes.
//! - **CPU**: build, layout and flatten for a path, for a column per node (the
//!   false start the report records) and for a series.
//! - **band occupancy**: the segments a band would hold along each axis, from
//!   the geometry alone. A stroke is priced by the better axis, a banded fill
//!   would be priced by the worse.

use std::sync::Arc;

use fairlightui_core::path;
use fairlightui_core::prelude::*;
use fairlightui_core::material::MaterialTable;
use fairlightui_gpu::{Frame, Renderer};

/// A waveform-sized viewport: the wavetable editor's display is about this.
const W: u32 = 800;
const H: u32 = 200;

/// Deterministic stand-in for a signal. Incommensurate partials, so the shape
/// has real zero crossings and real high-frequency detail rather than being a
/// smooth curve that flattens into far fewer segments than it should.
fn sample(i: usize, n: usize) -> f32 {
    let t = i as f32 / n as f32;
    let v = (t * 37.0).sin() * 0.5 + (t * 113.0).sin() * 0.3 + (t * 211.0).sin() * 0.2;
    0.5 + v * 0.45
}

fn solve(build: impl FnOnce(&mut Builder)) -> DisplayList {
    let mut b = Builder::new();
    let tree = b.build(Node::fill(Style::stack().fill(), Color::hex(0x27272d)), build);
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(W as f32, H as f32), &mut m);
    display::flatten(tree, &l)
}

/// The waveform as one stroked polyline of `n` points.
fn as_path(n: usize) -> DisplayList {
    solve(|b| {
        let mut cmds = Vec::with_capacity(n);
        cmds.push(PathCmd::MoveTo(0.0, sample(0, n)));
        for i in 1..n {
            cmds.push(PathCmd::LineTo(i as f32 / (n - 1) as f32, sample(i, n)));
        }
        b.leaf(Node::path(
            Style::inset_fill(0.0),
            Arc::from(cmds),
            Stroke::new(Color::WHITE, 1.5),
        ));
    })
}

/// The same waveform as `n` min/max columns, drawn by the rect pipeline.
///
/// Note what this is *not* evidence for. Positioning each column at an absolute
/// pixel offset is only possible because the benchmark knows its own viewport.
/// A real waveform view takes whatever rect layout gives it and cannot know its
/// width at build time, so a widget cannot write this. What the numbers below
/// price is the cost of one node per column, which is the same either way; see
/// the false start recorded in `botdocs/report-gpu-stroking.md`.
fn as_columns(n: usize) -> DisplayList {
    solve(|b| {
        let cw = W as f32 / n as f32;
        for i in 0..n {
            let a = sample(i, n);
            let (lo, hi) = (a.min(1.0 - a), a.max(1.0 - a));
            b.leaf(Node::fill(
                Style::stack()
                    .at(i as f32 * cw, lo * H as f32)
                    .size(cw, ((hi - lo) * H as f32).max(1.0)),
                Color::WHITE,
            ));
        }
    })
}

/// The waveform closed into a filled region. Fills are *not* banded: a winding
/// ray runs to infinity, so proximity culling is invalid and the band would
/// have to be perpendicular and full-length. This is what that costs.
fn as_fill(n: usize) -> DisplayList {
    solve(|b| {
        let mut cmds = Vec::with_capacity(n + 2);
        cmds.push(PathCmd::MoveTo(0.0, 0.5));
        for i in 0..n {
            cmds.push(PathCmd::LineTo(i as f32 / (n - 1) as f32, sample(i, n)));
        }
        cmds.push(PathCmd::LineTo(1.0, 0.5));
        b.leaf(Node::filled_path(Style::inset_fill(0.0), Arc::from(cmds), Color::WHITE));
    })
}

/// The same waveform as a `Paint::Columns` series: one node, expanded against
/// the resolved rect at flatten time. What `as_columns` costs without paying
/// taffy for boxes that are not laying anything out.
fn as_series(n: usize) -> DisplayList {
    solve(|b| {
        let values: Vec<Column> = (0..n)
            .map(|i| {
                let a = sample(i, n);
                Column::new(a.min(1.0 - a), a.max(1.0 - a))
            })
            .collect();
        b.leaf(Node::columns(Style::inset_fill(0.0), values, Color::WHITE));
    })
}

/// Just the backdrop: everything the frame costs that is not the waveform.
fn baseline() -> DisplayList {
    solve(|_| {})
}

/// Absolute milliseconds mean nothing without saying what ran them, so the
/// adapter is part of the result.
fn renderer() -> Option<(Renderer, String)> {
    pollster::block_on(async {
        let instance = wgpu::Instance::default();
        let adapter = fairlightui_gpu::best_adapter(&instance, None).await?;
        let info = adapter.get_info();
        let name = format!("{} ({:?}, {:?})", info.name, info.device_type, info.backend);
        Renderer::with_adapter(&adapter).await.ok().map(|r| (r, name))
    })
}

/// Milliseconds per frame, rendering offscreen with no readback.
///
/// `render` submits, so waiting on the queue is what makes this a GPU
/// measurement rather than a measurement of how fast we can enqueue.
fn time_ms(r: &mut Renderer, list: &DisplayList, iters: usize) -> f64 {
    let mats = MaterialTable::new();
    let empty = Default::default();
    let frame = Frame {
        display: list,
        materials: &mats,
        lighting: Lighting::STUDIO,
        transform: OutputTransform::Sdr,
        white_scale: 1.0,
        gamma: 1.0,
        glyphs: &empty,
        view: fairlightui_gpu::View::Lit,
    };

    let target = r
        .device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("bench target"),
            size: wgpu::Extent3d { width: W, height: H, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default());

    for _ in 0..3 {
        r.render(&frame, &target, wgpu::TextureFormat::Rgba8UnormSrgb, W, H);
    }
    r.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("poll");

    let t0 = std::time::Instant::now();
    for _ in 0..iters {
        r.render(&frame, &target, wgpu::TextureFormat::Rgba8UnormSrgb, W, H);
        r.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).expect("poll");
    }
    t0.elapsed().as_secs_f64() * 1e3 / iters as f64
}

fn flattened(list: &DisplayList) -> (Rect, Vec<path::Polyline>) {
    let Some(Cmd::Path { rect, cmds, .. }) = list.cmds.iter().find(|c| matches!(c, Cmd::Path { .. }))
    else {
        panic!("no path in the list");
    };
    (*rect, path::flatten(cmds, *rect, path::TOLERANCE))
}

fn segments_of(list: &DisplayList) -> usize {
    flattened(list).1.iter().map(|p| p.segments()).sum()
}

/// Segments per band, which is what a banded shader would loop over per
/// fragment. Both axes are reported, because which one matters depends on the
/// query:
///
/// - **A distance query** — what `stroke_fs` already does — is *local*. A
///   segment further away than `half_width + 0.5` cannot affect coverage, so
///   culling by either axis alone is exact rather than approximate, and the
///   better axis is the one that counts.
/// - **A winding query** — what a Slug-style fill does — casts a ray to
///   infinity, so its bands must be perpendicular to the ray (Appendix A.4).
///   The shader casts along both axes and averages, which `fairlightui-text`
///   learnt the hard way when one axis dropped the bottom bar of an L, so a
///   fill is priced by the *worse* of the two columns.
///
/// A band holds every segment whose extent overlaps it, so a segment spanning
/// several bands is counted in each. That is the work the shader does.
fn band_occupancy(list: &DisplayList, bands: usize, horizontal: bool) -> (f64, usize) {
    let (rect, polys) = flattened(list);

    let mut counts = vec![0usize; bands];
    let span = if horizontal { rect.h } else { rect.w };
    let origin = if horizontal { rect.y } else { rect.x };
    let bw = span / bands as f32;
    for p in &polys {
        for w in p.points.windows(2) {
            let (a, b) = if horizontal {
                (w[0].y - origin, w[1].y - origin)
            } else {
                (w[0].x - origin, w[1].x - origin)
            };
            let lo = ((a.min(b) / bw).floor().max(0.0) as usize).min(bands - 1);
            let hi = ((a.max(b) / bw).floor().max(0.0) as usize).min(bands - 1);
            for c in counts.iter_mut().take(hi + 1).skip(lo) {
                *c += 1;
            }
        }
    }
    let total: usize = counts.iter().sum();
    (total as f64 / bands as f64, counts.into_iter().max().unwrap_or(0))
}

/// A control shape that is not x-monotone: a Lissajous figure doubles back on
/// both axes, so neither band direction can be flattered by the geometry.
/// An EQ curve is monotone like a waveform; a knob arc and any closed outline
/// are not.
fn as_lissajous(n: usize) -> DisplayList {
    solve(|b| {
        let mut cmds = Vec::with_capacity(n);
        for i in 0..n {
            let t = i as f32 / (n - 1) as f32 * std::f32::consts::TAU;
            let (x, y) = (0.5 + 0.45 * (3.0 * t).sin(), 0.5 + 0.45 * (2.0 * t).cos());
            cmds.push(if i == 0 { PathCmd::MoveTo(x, y) } else { PathCmd::LineTo(x, y) });
        }
        b.leaf(Node::path(Style::inset_fill(0.0), Arc::from(cmds), Stroke::new(Color::WHITE, 1.5)));
    })
}

fn main() {
    let Some((mut r, adapter)) = renderer() else {
        eprintln!("no graphics adapter; nothing to measure");
        return;
    };
    println!("adapter: {adapter}");
    println!("viewport {W}x{H}, one frame = offscreen render, queue drained\n");

    let iters = 40;
    let base = time_ms(&mut r, &baseline(), iters);
    println!("backdrop only: {base:.3} ms  (subtracted below as fixed frame cost)\n");

    println!("  points   segments   path ms   marginal   % frame   fill ms   marginal   columns marginal");
    println!("  ------   --------   -------   --------   -------   -------   --------   ----------------");
    for n in [2usize, 32, 128, 256, 512, 800, 1600, 2048, 4096] {
        let path_list = as_path(n);
        let segs = segments_of(&path_list);
        let p = time_ms(&mut r, &path_list, iters);
        // The series, not the node-per-column version: it is what would ship,
        // and past the viewport width it draws fewer rects for the same data.
        let c = time_ms(&mut r, &as_series(n), iters);
        let fl = time_ms(&mut r, &as_fill(n), iters);
        println!(
            "  {n:6}   {segs:8}   {p:7.3}   {:8.3}   {:6.1}%   {fl:7.3}   {:8.3}   {:16.3}",
            p - base,
            (p - base) / 16.7 * 100.0,
            fl - base,
            c - base
        );
    }

    // The GPU is only half the frame. A path of any length is one node; a
    // column chart is one node per column, and rebuild-per-frame prices every
    // one of them through the arena, taffy and flatten.
    println!("\nCPU: build + layout + flatten, per frame");
    println!("  points   as a path   columns as nodes   Paint::Columns   commands");
    println!("  ------   ---------   ----------------   --------------   --------");
    for n in [128usize, 512, 800, 2048, 4096] {
        let cpu = |f: &dyn Fn(usize) -> DisplayList| {
            for _ in 0..5 {
                std::hint::black_box(f(n));
            }
            let reps = 40;
            let t0 = std::time::Instant::now();
            for _ in 0..reps {
                std::hint::black_box(f(n));
            }
            t0.elapsed().as_secs_f64() * 1e6 / reps as f64
        };
        println!(
            "  {n:6}   {:7.0}us   {:14.0}us   {:12.0}us   {:8}",
            cpu(&as_path),
            cpu(&as_columns),
            cpu(&as_series),
            as_series(n).len()
        );
    }

    // Which stage a column chart's CPU cost lands in decides what a primitive
    // would have to replace: taffy solving a flexbox problem for boxes whose
    // positions are pure arithmetic, or flatten writing the commands.
    println!("\nwhere a 4096-column frame's CPU time goes");
    let stage = |f: &dyn Fn()| {
        for _ in 0..5 {
            f();
        }
        let t0 = std::time::Instant::now();
        for _ in 0..40 {
            f();
        }
        t0.elapsed().as_secs_f64() * 1e6 / 40.0
    };
    let cols = |b: &mut Builder| {
        let cw = W as f32 / 4096.0;
        for i in 0..4096usize {
            let a = sample(i, 4096);
            let (lo, hi) = (a.min(1.0 - a), a.max(1.0 - a));
            b.leaf(Node::fill(
                Style::stack()
                    .at(i as f32 * cw, lo * H as f32)
                    .size(cw, ((hi - lo) * H as f32).max(1.0)),
                Color::WHITE,
            ));
        }
    };
    let build_only = stage(&|| {
        let mut b = Builder::new();
        std::hint::black_box(b.build(Node::new(Style::stack().fill()), cols));
    });
    let with_layout = stage(&|| {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), cols);
        let mut m = FixedMetrics::default();
        std::hint::black_box(layout::solve(tree, Size::new(W as f32, H as f32), &mut m));
    });
    let all = stage(&|| {
        std::hint::black_box(as_columns(4096));
    });
    println!("    build            {build_only:7.0}us");
    println!("    + layout         {with_layout:7.0}us   (layout alone: {:.0}us)", with_layout - build_only);
    println!("    + flatten        {all:7.0}us   (flatten alone: {:.0}us)", all - with_layout);

    // Bands are perpendicular to the ray and the shader casts along both axes,
    // so what a banded fill would cost is set by the worse direction.
    for (name, list) in [
        ("800-point waveform", as_path(800)),
        ("4096-point waveform", as_path(4096)),
        ("Lissajous, not monotone", as_lissajous(800)),
    ] {
        println!("\nsegments a banded fill would loop over -- {name}:");
        println!("    bands   vert mean   vert worst   horiz mean   horiz worst");
        println!("    -----   ---------   ----------   ----------   -----------");
        for bands in [1usize, 16, 64, 128, 256] {
            let (vm, vw) = band_occupancy(&list, bands, false);
            let (hm, hw) = band_occupancy(&list, bands, true);
            println!("    {bands:5}   {vm:9.1}   {vw:10}   {hm:10.1}   {hw:11}");
        }
    }
}
