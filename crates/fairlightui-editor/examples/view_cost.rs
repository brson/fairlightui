//! What a frame of a view of a million lines costs before the renderer.
//!
//!     cargo run --release -p fairlightui-editor --example view_cost
//!
//! Building the view's nodes, laying them out with the bundled shaper's
//! metrics, and flattening them to a display list, at 1800x1120 in 13 px
//! mono: still, a line further each frame, and a page further, plain and
//! with every word coloured. What the renderer then costs for a screen of
//! code is `fairlightui-gpu`'s `code_cost`.

use std::hint::black_box;
use std::time::Instant;

use fairlightui_buffer::{Buffer, Rope};
use fairlightui_core::prelude::*;
use fairlightui_editor::{Colours, Look, View};

const SOURCE: &str = include_str!("../../fairlightui-core/src/ui.rs");
const LINES: usize = 1_000_000;
const FRAMES: usize = 400;

fn frame(view: &View, size: Size, metrics: &mut dyn TextMeasure) -> DisplayList {
    let mut b = Builder::new();
    let tree = b.build(Node::new(Style::stack().fill()), |b| view.build(b));
    let layout = layout::solve(tree, size, metrics);
    display::flatten(tree, &layout)
}

/// Every word, in one of two colours by its length: denser than a
/// language's colours, which leave the spaces and most punctuation plain.
fn words(text: &Rope) -> Vec<(std::ops::Range<usize>, Color)> {
    let mut out = Vec::new();
    let (mut at, mut start) = (0, None);
    for chunk in text.chunks().chain([" "]) {
        for (i, c) in chunk.char_indices() {
            match (c.is_alphanumeric() || c == '_', start) {
                (true, None) => start = Some(at + i),
                (false, Some(s)) => {
                    let color = if (at + i - s) % 2 == 0 { Color::hex(0x78b4f0) } else { Color::hex(0xc896e0) };
                    out.push((s..at + i, color));
                    start = None;
                }
                _ => {}
            }
        }
        at += chunk.len();
    }
    out
}

fn main() {
    let lines: Vec<&str> = SOURCE.lines().collect();
    let text: String = (0..LINES).map(|i| format!("{}\n", lines[i % lines.len()])).collect();
    let t = Instant::now();
    let buffer = Buffer::new(&text);
    println!("a buffer of {} MB, {LINES} lines, in {:.0} ms", text.len() >> 20, t.elapsed().as_secs_f64() * 1e3);

    let mut metrics = fairlightui_text::bundled::shaper();
    let size = Size::new(1800.0, 1120.0);
    let look = Look::new(Font::new(13.0).face(Face::Mono), &mut metrics);
    let page = f64::from(size.h);
    let t = Instant::now();
    let colours = Colours::of(&words, &buffer);
    println!("coloured every word in {:.0} ms", t.elapsed().as_secs_f64() * 1e3);
    let mut view = View::new(buffer, look, Id::new("code"));
    view.resize(size);
    view.scroll_by(page * 1000.0);

    println!("{:<28} {:>10} {:>10}", "us per frame", "median", "worst");
    let line = f64::from(view.look().line);
    for coloured in [false, true] {
        if coloured {
            view.set_colours(colours.clone());
        }
        for (name, step) in [("still", 0.0), ("a line a frame", line), ("a page a frame", page)] {
            let mut times: Vec<f64> = (0..FRAMES)
                .map(|_| {
                    let t = Instant::now();
                    view.scroll_by(step);
                    black_box(frame(&view, size, &mut metrics));
                    t.elapsed().as_secs_f64() * 1e6
                })
                .collect();
            times.sort_by(f64::total_cmp);
            let name = if coloured { format!("{name}, coloured") } else { name.to_string() };
            println!("{name:<28} {:>10.0} {:>10.0}", times[FRAMES / 2], times[FRAMES - 1]);
        }
    }

    // Scrolling alone, anywhere in the text.
    const JUMPS: usize = 100_000;
    let t = Instant::now();
    for i in 0..JUMPS {
        view.scroll_by(if i % 2 == 0 { 1e6 } else { -7e5 });
    }
    println!("{:<28} {:>10.2}", "us a scroll_by, far", t.elapsed().as_secs_f64() * 1e6 / JUMPS as f64);
}
