//! What a frame costs on the CPU: evaluate, build, layout, flatten.
//!
//!     cargo run --release -p fairlightui-desktop --example bench
//!
//! The design rests on rebuild-per-frame being cheap enough that no
//! incremental layout, dirty tracking or reactive property graph is needed.
//! This is the measurement behind that claim, taken on the compressor, which is
//! a document: the cost includes evaluating it, every frame, as the viewer
//! does. When the compressor was Rust, with a band of swatches below it, it
//! was 132us here; as a document with the same band it was about 300us, and
//! without the band it is about 250us, under 2% of a frame. For scale,
//! Spineless Traversal
//! (PLDI 2025) measures Chrome taking 2.1ms to *incrementally* lay out a
//! 2301-node tree with 23 nodes dirty.

// Each user takes what it needs of the fixture.
#[allow(dead_code)]
#[path = "../tests/common/compressor.rs"]
mod compressor;
fn main() {
    let doc = compressor::document();
    let mut metrics = fairlightui_text::bundled::shaper();
    let n = 2000;
    // Warm up so allocation growth is not in the measurement.
    for i in 0..50 { std::hint::black_box(compressor::scene_with(&doc, i as f64 * 0.01, &mut metrics)); }
    let t0 = std::time::Instant::now();
    let mut cmds = 0;
    for i in 0..n {
        let s = compressor::scene_with(&doc, i as f64 * 0.001, &mut metrics);
        cmds += s.display.len();
        std::hint::black_box(&s);
    }
    let el = t0.elapsed();
    println!("evaluate + build + layout + flatten: {:.0}us/frame  ({} commands)", el.as_secs_f64() * 1e6 / n as f64, cmds / n);
    println!("as a share of a 16.7ms frame: {:.2}%", el.as_secs_f64() * 1e3 / n as f64 / 16.7 * 100.0);
}
