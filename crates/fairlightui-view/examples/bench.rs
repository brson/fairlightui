//! What a frame costs on the CPU: rebuild, layout, flatten.
//!
//!     cargo run --release -p fairlightui-view --example bench
//!
//! The design rests on rebuild-per-frame being cheap enough that no
//! incremental layout, dirty tracking or reactive property graph is needed.
//! This is the measurement behind that claim. For scale, Spineless Traversal
//! (PLDI 2025) measures Chrome taking 2.1ms to *incrementally* lay out a
//! 2301-node tree with 23 nodes dirty.

#[path = "../src/demo.rs"]
mod demo;
use fairlightui_core::geom::Size;
fn main() {
    let size = Size::new(demo::WIDTH, demo::HEIGHT);
    let n = 2000;
    // Warm up so allocation growth is not in the measurement.
    for i in 0..50 { std::hint::black_box(demo::scene(size, i as f32 * 0.01)); }
    let t0 = std::time::Instant::now();
    let mut cmds = 0;
    for i in 0..n {
        let s = demo::scene(size, i as f32 * 0.001);
        cmds += s.display.len();
        std::hint::black_box(&s);
    }
    let el = t0.elapsed();
    println!("build + layout + flatten: {:.0}us/frame  ({} commands)", el.as_secs_f64() * 1e6 / n as f64, cmds / n);
    println!("as a share of a 16.7ms frame: {:.2}%", el.as_secs_f64() * 1e3 / n as f64 / 16.7 * 100.0);
}
