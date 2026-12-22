//! What the viewed app's animated frames cost with sources off and on.
//!
//!     cargo run --release -p fairlightui-inspector --example frame_cost [doc.fui]

use std::path::PathBuf;
use std::time::Instant;

use fairlightui_lang::{Document, Hosted};

fn main() {
    let path = std::env::args().nth(1).map_or_else(|| PathBuf::from("swatches/stress.fui"), PathBuf::from);
    let mut metrics = fairlightui_text::bundled::shaper();
    let mut hosted = Hosted::new(Document::open(&path).unwrap_or_else(|e| panic!("{e}")));
    for on in [false, true, false] {
        hosted.set_sources(on);
        let mut times = Vec::new();
        for i in 0..40 {
            let t = Instant::now();
            hosted.frame(i as f64 / 60.0, &mut metrics);
            times.push(t.elapsed().as_secs_f64() * 1e3);
        }
        times.sort_by(f64::total_cmp);
        println!("sources {:<5} median {:>7.2} ms, worst {:>7.2} ms", on, times[20], times[39]);
    }
}
