//! How rebuild-per-frame scales with node count.
//!
//!     cargo run --release -p fairlightui-view --example scale
//!
//! The design bets that rebuilding everything each frame beats retaining and
//! invalidating. That bet is only safe inside a range, and this measures where
//! the range ends. For scale, Spineless Traversal (PLDI 2025) measures Chrome
//! at 2.1ms to *incrementally* lay out 2301 nodes with 23 dirty -- so anything
//! we do in under 2.1ms at 2301 nodes is beating an incremental browser from a
//! cold start.

use fairlightui_core::prelude::*;
use fairlightui_widgets::{theme, ConfigSlider};

/// A grid of `n` sliders: the cheapest way to get a node count without
/// inventing a new widget, and representative of a dense control surface.
fn scene(n: usize, metrics: &mut dyn fairlightui_core::text::TextMeasure) -> DisplayList {
    let cols = 8;
    let rows = n.div_ceil(cols);
    let mut b = Builder::new();
    let tree = b.build(Node::fill(Style::stack().fill(), theme::BG), |b| {
        b.child(Node::new(Style::column().pin(0.0).gap(2.0)), |b| {
            for r in 0..rows {
                b.child(Node::new(Style::row().gap(2.0)), |b| {
                    for c in 0..cols {
                        let i = r * cols + c;
                        if i >= n {
                            break;
                        }
                        fairlightui_widgets::config_slider(
                            b,
                            ConfigSlider {
                                id: Id::new("s").indexed(i),
                                label: "ATK".into(),
                                unit: "ms".into(),
                                value: (i % 100) as f32,
                                min: 0.0,
                                max: 100.0,
                                scale: 1.0,
                            },
                        );
                    }
                });
            }
        });
    });
    let layout = layout::solve(tree, Size::new(2400.0, 1600.0), metrics);
    display::flatten(tree, &layout)
}

fn main() {
    let mut m = fairlightui_text::bundled::shaper();
    println!("{:>7}  {:>8}  {:>10}  {:>9}  {:>8}", "sliders", "commands", "us/frame", "us/cmd", "of 16.7ms");
    // Past 512 the grid overflows the 2400x1600 viewport and clipping culls
    // the lower rows, so `commands` stops tracking the work done. Layout still
    // pays for every node, which is why us/cmd climbs there -- read those rows
    // as an upper bound on cost per *visible* command, not as a regression.
    for n in [8usize, 32, 128, 512, 1024, 2048] {
        // Warm up so allocator growth is not in the measurement.
        for _ in 0..5 {
            std::hint::black_box(scene(n, &mut m));
        }
        let reps = if n > 512 { 40 } else { 200 };
        let t0 = std::time::Instant::now();
        let mut cmds = 0;
        for _ in 0..reps {
            let d = scene(n, &mut m);
            cmds = d.len();
            std::hint::black_box(&d);
        }
        let us = t0.elapsed().as_secs_f64() * 1e6 / reps as f64;
        println!(
            "{n:>7}  {cmds:>8}  {us:>10.0}  {:>9.2}  {:>7.1}%",
            us / cmds as f64,
            us / 16_700.0 * 100.0
        );
    }
}
