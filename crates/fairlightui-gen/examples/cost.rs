//! What a generated document costs to load and to draw, by its size.
//!
//!     cargo run --release -p fairlightui-gen --example cost [NODES...]
//!
//! A load is parsing, the check pass and evaluating the model; a frame is
//! evaluating the scene, building, laying out with the bundled fonts and
//! flattening to a display list, which is the CPU's whole share of a frame.
//! Each size is several seeds, since one document can be all text or all
//! rows; a seed's frame is the fastest of its repetitions, and what is
//! printed is the median over the seeds.

use std::time::Instant;

use fairlightui_gen::{Config, generate};
use fairlightui_lang::Document;

const SEEDS: u64 = 5;

fn median(mut xs: Vec<f64>) -> f64 {
    xs.sort_by(f64::total_cmp);
    xs[xs.len() / 2]
}

fn main() {
    let mut metrics = fairlightui_text::bundled::shaper();
    println!(
        "{:>6}  {:>9}  {:>9}  {:>10}  {:>10}  {:>9}",
        "nodes", "bytes", "commands", "load us", "frame us", "us/node"
    );
    let sizes: Vec<usize> = std::env::args().skip(1).map(|a| a.parse().expect("a size is a count")).collect();
    let sizes = if sizes.is_empty() { vec![50, 200, 1000, 4000] } else { sizes };
    for nodes in sizes {
        let depth = std::env::var("DEPTH").map_or(8, |d| d.parse().expect("DEPTH is a count"));
        let config = Config { nodes, depth, wild: 0.0 };
        let (mut loads, mut frames, mut bytes, mut cmds) = (Vec::new(), Vec::new(), 0, 0);
        for seed in 0..SEEDS {
            let src = generate(seed, &config);
            bytes += src.len();
            let t0 = Instant::now();
            let doc = Document::parse("gen.fui", src.as_str()).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
            loads.push(t0.elapsed().as_secs_f64() * 1e6);
            // Warm the text cache and the allocator, as a running host has.
            for _ in 0..3 {
                std::hint::black_box(doc.scene(0.0, &mut metrics).unwrap_or_else(|e| panic!("{e}")));
            }
            let reps = if nodes >= 1000 { 10 } else { 50 };
            // The fastest of the repetitions, which on a shared machine is
            // the frame with the least of anything else in it.
            let mut best = f64::INFINITY;
            for _ in 0..reps {
                let t0 = Instant::now();
                let s = doc.scene(0.0, &mut metrics).unwrap_or_else(|e| panic!("{e}"));
                best = best.min(t0.elapsed().as_secs_f64() * 1e6);
                cmds = s.display.len();
                std::hint::black_box(s);
            }
            frames.push(best);
        }
        let (load, frame) = (median(loads), median(frames));
        println!(
            "{nodes:>6}  {:>9}  {cmds:>9}  {load:>10.0}  {frame:>10.0}  {:>9.2}",
            bytes / SEEDS as usize,
            frame / nodes as f64
        );
    }
}
