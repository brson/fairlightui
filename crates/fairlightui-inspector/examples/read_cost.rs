//! What the lighting page's reading a scene costs: the first scene of a
//! reading of the document, then each animated frame of it, then the scene
//! after each step of a slider, which rewrites the rig's first literal.
//!
//!     cargo run --release -p fairlightui-inspector --example read_cost [doc.fui]

use std::path::PathBuf;
use std::time::Instant;

use fairlightui_core::source::{Revision, Site, UseOf};
use fairlightui_inspector::lighting_page::LightingPage;
use fairlightui_lang::{Document, Hosted};

fn main() {
    let path = std::env::args().nth(1).map_or_else(|| PathBuf::from("swatches/stress.fui"), PathBuf::from);
    let mut metrics = fairlightui_text::bundled::shaper();
    let mut hosted = Hosted::new(Document::open(&path).unwrap_or_else(|e| panic!("{e}")));
    hosted.set_sources(true);
    let mut page = LightingPage::default();
    let mut sent = 0;
    let mut timed = |page: &mut LightingPage, hosted: &mut Hosted, sent: u64, t: f64, what: &str| {
        let scene = hosted.frame(t, &mut metrics);
        page.observe(&scene, sent);
        let start = Instant::now();
        page.read();
        println!("{what:<18} read in {:>7.2} ms", start.elapsed().as_secs_f64() * 1e3);
        scene
    };
    let mut scene = timed(&mut page, &mut hosted, sent, 0.0, "the first scene");
    for i in 1..4 {
        scene = timed(&mut page, &mut hosted, sent, i as f64 * 0.1, "an animated frame");
    }
    for step in 0..4 {
        let sources = scene.sources.as_ref().expect("asked for");
        let rig = sources.outline.uses.iter().find(|u| matches!(u.of, UseOf::Rig(_))).expect("a rig");
        let site: Site = rig.derived.literals()[0].clone();
        let revision = Revision::Edit(site.edit(format!("{}", 10 + step)));
        page.revised(&revision);
        hosted.revise(revision).unwrap_or_else(|e| panic!("{e}"));
        sent += 1;
        scene = timed(&mut page, &mut hosted, sent, 0.4, "a slider's step");
    }
}
