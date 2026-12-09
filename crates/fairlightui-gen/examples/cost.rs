//! What a generated document costs to load and to draw, by its size.
//!
//!     cargo run --release -p fairlightui-gen --example cost [NODES...]
//!
//! A load is parsing, the check pass and evaluating the model; a frame is
//! evaluating the scene, building, laying out with the bundled fonts and
//! flattening to a display list, which is the CPU's whole share of a frame.
//! Three frames are timed: `cold`, a document's first, with nothing of it
//! kept; `still`, one drawn again with nothing changed; and `drag`, one drawn
//! after a control was moved, as each frame of a drag is. `DEPTH` sets how
//! deep containers nest, 8 by default, and `REUSE` whether a frame copies
//! what the last built rather than building it again: `on`, as a document
//! does by default, `count`, or `off`.
//!
//! Each size is several seeds, since one document can be all text or all
//! rows; a seed's frame is the fastest of its repetitions, and what is
//! printed is the median over the seeds.

use std::time::Instant;

use fairlightui_core::semantics::Actions;
use fairlightui_core::ui::Action;
use fairlightui_gen::{Config, generate};
use fairlightui_lang::{Document, Reuse};

const SEEDS: u64 = 5;

fn median(mut xs: Vec<f64>) -> f64 {
    xs.sort_by(f64::total_cmp);
    xs[xs.len() / 2]
}

fn us(t0: Instant) -> f64 {
    t0.elapsed().as_secs_f64() * 1e6
}

fn main() {
    let mut metrics = fairlightui_text::bundled::shaper();
    println!(
        "{:>6}  {:>9}  {:>9}  {:>10}  {:>10}  {:>10}  {:>10}",
        "nodes", "bytes", "commands", "load us", "cold us", "still us", "drag us"
    );
    let sizes: Vec<usize> = std::env::args().skip(1).map(|a| a.parse().expect("a size is a count")).collect();
    let sizes = if sizes.is_empty() { vec![50, 200, 1000, 4000] } else { sizes };
    let depth = std::env::var("DEPTH").map_or(8, |d| d.parse().expect("DEPTH is a count"));
    let reuse = match std::env::var("REUSE").as_deref() {
        Err(_) => Reuse::default(),
        Ok("off") => Reuse::Off,
        Ok("count") => Reuse::Count,
        Ok("on") => Reuse::On,
        Ok(other) => panic!("REUSE is off, count or on, not {other}"),
    };
    for nodes in sizes {
        let config = Config { nodes, depth, wild: 0.0, frame: false };
        let (mut loads, mut colds, mut stills, mut drags, mut bytes, mut cmds) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new(), 0, 0);
        let reps = if nodes >= 1000 { 10 } else { 50 };
        for seed in 0..SEEDS {
            let src = generate(seed, &config);
            bytes += src.len();
            // A first load warms the text cache and the allocator, as a
            // running host has them, so the second is a reload's cost.
            let warm = Document::parse("gen.fui", src.as_str()).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
            std::hint::black_box(warm.scene(0.0, &mut metrics).unwrap_or_else(|e| panic!("{e}")));
            let t0 = Instant::now();
            let mut doc = Document::parse("gen.fui", src.as_str()).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
            doc.set_reuse(reuse);
            loads.push(us(t0));
            let t0 = Instant::now();
            let first = doc.scene(0.0, &mut metrics).unwrap_or_else(|e| panic!("{e}"));
            colds.push(us(t0));

            // The fastest of the repetitions, which on a shared machine is
            // the frame with the least of anything else in it.
            let mut best = f64::INFINITY;
            for _ in 0..reps {
                let t0 = Instant::now();
                let s = doc.scene(0.0, &mut metrics).unwrap_or_else(|e| panic!("{e}"));
                best = best.min(us(t0));
                cmds = s.display.len();
                std::hint::black_box(s);
            }
            stills.push(best);

            // One control moved back and forth, a dragged one if there is
            // one and a pressed one if not.
            let dragged = first.display.semantics.iter().find(|e| e.id.is_some() && e.semantics.actions.contains(Actions::SET_VALUE));
            let pressed = first.display.semantics.iter().find(|e| e.id.is_some() && e.semantics.actions.contains(Actions::ACTIVATE));
            let Some((entry, drag)) = dragged.map(|e| (e, true)).or(pressed.map(|e| (e, false))) else { continue };
            let id = entry.id.expect("found by its id");
            let mut best = f64::INFINITY;
            for rep in 0..reps {
                match drag {
                    true => doc.apply(Action::SetValue { id, normalized: if rep % 2 == 0 { 0.9 } else { 0.1 } }),
                    false => doc.apply(Action::Activate { id }),
                }
                let t0 = Instant::now();
                std::hint::black_box(doc.scene(0.0, &mut metrics).unwrap_or_else(|e| panic!("{e}")));
                best = best.min(us(t0));
            }
            drags.push(best);
        }
        let drag = if drags.is_empty() { f64::NAN } else { median(drags) };
        println!(
            "{nodes:>6}  {:>9}  {cmds:>9}  {:>10.0}  {:>10.0}  {:>10.0}  {drag:>10.0}",
            bytes / SEEDS as usize,
            median(loads),
            median(colds),
            median(stills),
        );
    }
}
