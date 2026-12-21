//! What the lighting page's reading a scene costs: the first scene of a
//! reading of the document, and then each animated frame of it.
//!
//!     cargo run --release -p fairlightui-inspector --example read_cost [doc.fui]

use std::path::PathBuf;
use std::time::Instant;

use fairlightui_inspector::lighting_page::LightingPage;
use fairlightui_lang::{Document, Hosted};

fn main() {
    let path = std::env::args().nth(1).map_or_else(|| PathBuf::from("swatches/stress.fui"), PathBuf::from);
    let mut metrics = fairlightui_text::bundled::shaper();
    let mut hosted = Hosted::new(Document::open(&path).unwrap_or_else(|e| panic!("{e}")));
    hosted.set_sources(true);
    let mut page = LightingPage::default();
    for i in 0..6 {
        let scene = hosted.frame(i as f64 * 0.1, &mut metrics);
        page.observe(&scene, 0);
        let t = Instant::now();
        page.read();
        let what = if i == 0 { "the first scene" } else { "an animated frame" };
        println!("{what:<18} read in {:>7.2} ms", t.elapsed().as_secs_f64() * 1e3);
    }
}
