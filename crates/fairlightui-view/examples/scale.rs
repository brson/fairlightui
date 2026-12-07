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

use fairlightui_lang::Document;

/// A grid of `n` sliders, eight to a row: the uilib slider, as a document
/// would use it, so what is measured is a frame of an authored control surface
/// -- evaluating the document as well as building, laying out and flattening
/// what it says.
///
/// It measured the Rust `config_slider` until the widgets were deleted, and
/// the numbers are higher for it: the document's own evaluation is in them
/// now, as it is in every frame of a `.fui`.
fn document(n: usize) -> Document {
    // Forward slashes, since a backslash in a `use` path's string escapes.
    let slider = concat!(env!("CARGO_MANIFEST_DIR"), "/../../uilib/slider.fui").replace('\\', "/");
    let src = format!(
        "use \"{slider}\" as lib_slider\n\
         model {{ x: [number] = fill(0.5, {n}) }}\n\
         scene {{ size = (2400px, 1600px); finish = theme.bg_panel\n\
           column {{ pin = 0px; gap = 2px\n\
             for r in 0 .. {rows} {{ row {{ gap = 2px\n\
               for c in 0 .. 8 {{ if r * 8 + c .< {n} {{\n\
                 lib_slider {{ id = (s, r * 8 + c); slot = model.x[r * 8 + c]; label = \"ATK\"; unit = \"ms\"; range = {{ lo = 0, hi = 100 }}; w = 240px }}\n\
               }} }} }} }} }} }}\n",
        rows = n.div_ceil(8),
    );
    Document::parse("scale.fui", src).unwrap_or_else(|e| panic!("{e}"))
}

fn scene(doc: &Document, metrics: &mut dyn fairlightui_core::text::TextMeasure) -> fairlightui_core::display::DisplayList {
    doc.scene(0.0, metrics).unwrap_or_else(|e| panic!("{e}")).display
}

fn main() {
    let mut m = fairlightui_text::bundled::shaper();
    println!("{:>7}  {:>8}  {:>10}  {:>9}  {:>8}", "sliders", "commands", "us/frame", "us/cmd", "of 16.7ms");
    // Past 512 the grid overflows the 2400x1600 viewport and clipping culls
    // the lower rows, so `commands` stops tracking the work done. Layout still
    // pays for every node, which is why us/cmd climbs there -- read those rows
    // as an upper bound on cost per *visible* command, not as a regression.
    for n in [8usize, 32, 128, 512, 1024, 2048] {
        let doc = document(n);
        // Warm up so allocator growth is not in the measurement.
        for _ in 0..5 {
            std::hint::black_box(scene(&doc, &mut m));
        }
        let reps = if n > 512 { 40 } else { 200 };
        let t0 = std::time::Instant::now();
        let mut cmds = 0;
        for _ in 0..reps {
            let d = scene(&doc, &mut m);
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
