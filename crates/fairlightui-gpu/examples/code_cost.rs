//! What a screen of code costs to draw, through the renderer as it is.
//!
//!     cargo run --release -p fairlightui-gpu --example code_cost [W H]
//!
//! The first step of `botdocs/plan-code-editor.md`. A code editor fills the
//! window with monospace text, thousands of glyphs, where a control panel
//! draws a few dozen labels; and every glyph is Slug with no bands, each
//! fragment looping over all of its glyph's curves, drawn in more than one
//! pass and lit like any other surface. This says whether that holds up
//! before anything is built on it.
//!
//! Each line of a real source file is one text command in a row of its own,
//! as an editor that emits only the lines in view would draw them, filling
//! the window at each font size. Three ways of going from frame to frame:
//!
//! - **still**: the same lines every frame, every run already set.
//! - **scroll**: one line further down each frame, so one line is new.
//! - **page**: a page further down each frame, so every line is new and is
//!   shaped and its glyphs' outlines extracted, as when jumping through a
//!   file. Outlines are kept once extracted, so this is shaping, mostly.
//!
//! And **blank**, the same rows with no text, which is the floor.
//!
//! Times are medians, in milliseconds. The GPU columns are its own times from
//! timestamps, where the adapter has them; `cpu` is placing the glyphs
//! (shaping what is new) and the renderer's own work before submitting.

use std::time::{Duration, Instant};

use fairlightui_core::build::Builder;
use fairlightui_core::color::Color;
use fairlightui_core::display::{self, DisplayList};
use fairlightui_core::geom::Size;
use fairlightui_core::layout;
use fairlightui_core::lighting::Lighting;
use fairlightui_core::material::MaterialTable;
use fairlightui_core::node::{Node, Style};
use fairlightui_core::output::OutputTransform;
use fairlightui_core::text::{Face, FixedMetrics, Font, TextSpec};
use fairlightui_gpu::{Frame, GlyphAtlas, GlyphPlacement, Renderer, Timing};
use fairlightui_text::atlas::{Placement, TextCache};

/// Enough real code to page through at the smallest size without wrapping.
const SOURCE: [&str; 2] = [
    include_str!("../../fairlightui-core/src/display.rs"),
    include_str!("../../fairlightui-core/src/ui.rs"),
];

const FRAMES: usize = 120;
const SIZES: [f32; 4] = [10.0, 13.0, 16.0, 24.0];

fn dims() -> (u32, u32) {
    let mut a = std::env::args().skip(1);
    let w: u32 = a.next().and_then(|v| v.parse().ok()).unwrap_or(1800);
    let h: u32 = a.next().and_then(|v| v.parse().ok()).unwrap_or(1120);
    (w, h)
}

/// The rows that fit, from line `first`, each one text command.
fn scene(lines: &[&str], first: usize, size: f32, blank: bool, (w, h): (u32, u32)) -> DisplayList {
    let line_h = (size * 1.4).round();
    let rows = (h as f32 / line_h).ceil() as usize;
    let mut b = Builder::new();
    let tree = b.build(Node::fill(Style::column().fill(), Color::hex(0x1e1e24)), |b| {
        for i in 0..rows {
            let text = if blank { "" } else { lines[(first + i) % lines.len()] };
            b.leaf(Node::text(
                Style::row().w(w as f32).h(line_h),
                TextSpec::new(text.to_string(), Font { face: Face::Mono, size, ..Font::default() }),
                Color::hex(0xd8d8e0),
            ));
        }
    });
    let mut m = FixedMetrics::default();
    let l = layout::solve(tree, Size::new(w as f32, h as f32), &mut m);
    display::flatten(tree, &l)
}

/// What `fairlightui_host::text::Glyphs` does, which this crate cannot reach.
struct Glyphs {
    cache: TextCache,
    atlas: GlyphAtlas,
    placed: Vec<Placement>,
}

impl Glyphs {
    fn new() -> Self {
        Glyphs {
            cache: TextCache::new(fairlightui_text::bundled::shaper()),
            atlas: GlyphAtlas::default(),
            placed: Vec::new(),
        }
    }

    fn update(&mut self, list: &DisplayList) -> &GlyphAtlas {
        self.cache.place(list, &mut self.placed);
        let had = self.atlas.curves.len();
        self.atlas
            .curves
            .extend(self.cache.curves()[had..].iter().map(|q| [q.p0[0], q.p0[1], q.p1[0], q.p1[1], q.p2[0], q.p2[1]]));
        self.atlas.placements.clear();
        self.atlas.placements.extend(self.placed.iter().map(|p| GlyphPlacement {
            cmd: p.cmd,
            origin: p.origin,
            font_size: p.font_size,
            bounds: p.bounds,
            first_curve: p.first_curve,
            curve_count: p.curve_count,
            color: p.color,
        }));
        &self.atlas
    }
}

struct Sample {
    place: Duration,
    timing: Timing,
    glyphs: usize,
    curves: usize,
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(|a, b| a.total_cmp(b));
    v[v.len() / 2]
}

fn main() {
    let (w, h) = dims();
    let lines: Vec<&str> = SOURCE.iter().flat_map(|s| s.lines()).collect();
    let connection = pollster::block_on(fairlightui_gpu::connect(wgpu::InstanceDescriptor::new_without_display_handle()))
        .expect("no graphics adapter available");
    let adapter = connection.adapter.get_info();
    let mut r = pollster::block_on(Renderer::with_adapter(&connection.adapter)).expect("no gpu");
    let format = wgpu::TextureFormat::Rgba8UnormSrgb;
    let target = r
        .device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some("t"),
            size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
        .create_view(&Default::default());
    let mats = MaterialTable::new();

    let draw = |r: &mut Renderer, glyphs: &mut Glyphs, list: &DisplayList| -> Sample {
        let t0 = Instant::now();
        let atlas = glyphs.update(list);
        let place = t0.elapsed();
        let frame = Frame {
            display: list,
            materials: &mats,
            lighting: Lighting::STUDIO,
            transform: OutputTransform::Sdr,
            white_scale: 1.0,
            gamma: 1.0,
            glyphs: atlas,
            view: fairlightui_gpu::View::Lit,
        };
        r.render(&frame, &target, format, w, h);
        let curves = atlas.placements.iter().map(|p| p.curve_count as usize).sum();
        Sample { place, timing: r.take_timing().unwrap_or_default(), glyphs: atlas.placements.len(), curves }
    };

    println!("{w}x{h}, {} lines of Rust, {FRAMES} frames a row, medians in ms\n", lines.len());

    let mut labels: Vec<&'static str> = Vec::new();
    let mut table: Vec<(String, Vec<Sample>)> = Vec::new();
    for size in SIZES {
        let rows = (h as f32 / (size * 1.4).round()).ceil() as usize;
        // Every list is built before timing: building and laying out a scene
        // is the document's cost, and is measured elsewhere.
        let modes: [(&str, Box<dyn Fn(usize) -> DisplayList>); 4] = [
            ("blank", Box::new(|_| scene(&lines, 0, size, true, (w, h)))),
            ("still", Box::new(|_| scene(&lines, 0, size, false, (w, h)))),
            ("scroll", Box::new(|i| scene(&lines, i, size, false, (w, h)))),
            ("page", Box::new(|i| scene(&lines, i * rows, size, false, (w, h)))),
        ];
        for (name, make) in &modes {
            let lists: Vec<DisplayList> = (0..FRAMES).map(make).collect();
            let mut glyphs = Glyphs::new();
            // Warm up the pipelines and targets on a list this row will not
            // draw, so `page` still meets every line for the first time.
            let warm = scene(&lines, lines.len() / 2, size, *name == "blank", (w, h));
            r.measure(false);
            for _ in 0..10 {
                draw(&mut r, &mut Glyphs::new(), &warm);
            }
            if *name == "still" || *name == "blank" {
                draw(&mut r, &mut glyphs, &lists[0]);
            }
            r.measure(true);
            let samples: Vec<Sample> = lists.iter().map(|l| draw(&mut r, &mut glyphs, l)).collect();
            for (l, _) in &samples[0].timing.passes {
                if !labels.contains(l) {
                    labels.push(l);
                }
            }
            table.push((format!("{size:>4}px {name}"), samples));
        }
    }

    let ms = |d: Duration| d.as_secs_f64() * 1e3;
    print!("{:<14} {:>6} {:>7}", "", "glyphs", "curves");
    for l in &labels {
        print!(" {l:>8}");
    }
    println!(" {:>8} {:>8} {:>8} {:>8}", "gpu sum", "waited", "place", "cpu");
    for (name, samples) in &table {
        let col = |f: &dyn Fn(&Sample) -> f64| median(&mut samples.iter().map(f).collect::<Vec<_>>());
        let glyphs = col(&|s| s.glyphs as f64);
        let curves = col(&|s| s.curves as f64 / s.glyphs.max(1) as f64);
        print!("{name:<14} {glyphs:>6.0} {curves:>7.1}");
        for l in &labels {
            let v = col(&|s| s.timing.passes.iter().filter(|(p, _)| p == l).map(|(_, d)| ms(*d)).sum());
            print!(" {v:>8.3}");
        }
        let sum = col(&|s| s.timing.passes.iter().map(|(_, d)| ms(*d)).sum());
        let waited = col(&|s| ms(s.timing.gpu));
        let place = col(&|s| ms(s.place));
        let cpu = col(&|s| ms(s.place + s.timing.instances + s.timing.geometry + s.timing.encode + s.timing.submit));
        println!(" {sum:>8.3} {waited:>8.3} {place:>8.3} {cpu:>8.3}");
    }
    println!("\nadapter: {} ({:?}, {:?})", adapter.name, adapter.device_type, adapter.backend);
}
