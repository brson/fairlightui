//! A property's own slider, held to the evaluator: the literal its solve
//! writes, as written in the file, makes the property what the slider asks,
//! however much what it feeds magnifies the places it is written to.

use std::sync::Arc;

use fairlightui_core::source::{Derived, Site, UseOf};
use fairlightui_core::text::FixedMetrics;
use fairlightui_lang::{Document, Hosted};
use fairlightui_inspector::literals::solve_edit;

/// A frame of `doc`, written as `name`: the rig's exposure, and its
/// derivation.
fn exposure(name: &str, doc: &str) -> (f32, Arc<Derived>) {
    let dir = std::env::temp_dir().join(format!("fairlightui-solve-edit-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("doc.fui");
    std::fs::write(&path, doc).unwrap();
    let mut hosted = Hosted::new(Document::open(&path).unwrap_or_else(|e| panic!("{e}\n{doc}")));
    hosted.set_sources(true);
    let scene = hosted.frame(0.0, &mut FixedMetrics::default());
    let sources = scene.sources.expect("asked for");
    let d = sources
        .outline
        .uses
        .iter()
        .rev()
        .find_map(|u| matches!(&u.of, UseOf::Rig(n) if &**n == "exposure").then(|| u.derived.clone()))
        .expect("the document writes its exposure");
    assert!(!d.value.starts_with("will not read"), "{}:\n{doc}", d.value);
    (scene.lighting.exposure, d)
}

#[test]
fn a_solved_literal_is_written_as_finely_as_what_it_feeds_needs() {
    // Exposure runs from 0 to 4.
    let (lo, hi) = (0.0, 4.0);
    for (i, (doc, text)) in [
        ("let base = 0.0007\nlighting { exposure = base * 1000 }", "0.0007"),
        ("let base = 7e-4\nlighting { exposure = base * 1000 }", "7e-4"),
        ("let base = 0.7\nlighting { exposure = base + 0.25 }", "0.7"),
    ]
    .into_iter()
    .enumerate()
    {
        let doc = format!("{doc}\nscene {{ size = (10px, 10px) }}\n");
        let name = format!("case-{i}");
        let (_, d) = exposure(&name, &doc);
        let site: Site = d.literals().into_iter().find(|s| &*s.text == text).expect("the literal").clone();
        for k in 0..7 {
            // Targets no thousandth of the literal lands on.
            let normalized = (k as f32 + 0.37) / 8.0;
            let target = lo + normalized * (hi - lo);
            let edit = solve_edit(&d, &site, (lo, hi), normalized).expect("the target is another than it is");
            let moved = edit.apply(&doc).expect("the edit is of the document as it is");
            let (got, _) = exposure(&name, &moved);
            assert!((got - target).abs() <= (hi - lo) * 1e-3, "`{text}` solved for {target} makes {got}:\n{moved}");
        }
    }
}
