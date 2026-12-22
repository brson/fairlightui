//! What the viewed app's animated frames cost with sources off and on, or
//! with only one of them, to count the instructions of that alone.
//!
//!     cargo run --release -p fairlightui-inspector --example frame_cost [doc.fui] [on|off]

use std::path::PathBuf;
use std::time::Instant;

use fairlightui_lang::{Document, Hosted};

fn main() {
    let path = std::env::args().nth(1).map_or_else(|| PathBuf::from("swatches/stress.fui"), PathBuf::from);
    let runs: &[bool] = match std::env::args().nth(2).as_deref() {
        None => &[false, true, false],
        Some("on") => &[true],
        Some("off") => &[false],
        Some(other) => panic!("`on` or `off`, not `{other}`"),
    };
    let mut metrics = fairlightui_text::bundled::shaper();
    let mut hosted = Hosted::new(Document::open(&path).unwrap_or_else(|e| panic!("{e}")));
    for &on in runs {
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
