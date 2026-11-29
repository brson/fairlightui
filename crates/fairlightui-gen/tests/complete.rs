//! Every generated document loads completely and draws with nothing said,
//! before and after its controls are worked.

use fairlightui_core::semantics::Actions;
use fairlightui_core::text::FixedMetrics;
use fairlightui_core::ui::Action;
use fairlightui_gen::{Config, generate};
use fairlightui_lang::Document;

/// Load `seed`'s document completely and draw a frame, panicking with the
/// document and what was said if anything was, and say how many times a
/// control was worked.
///
/// Drawn twice: with fixed metrics, and with the bundled fonts, whose
/// shaping and wrapping the fixed metrics stand in for. A box whose padding
/// is wider than it once offered its text a negative width, which the fixed
/// metrics took and the wrapper looped on.
fn holds(seed: u64, config: &Config) -> usize {
    let src = generate(seed, config);
    let fail = |e: &str| -> ! { panic!("seed {seed}, {config:?}:\n{src}\n{e}") };
    let mut doc = Document::parse_complete("gen.fui", src.as_str()).unwrap_or_else(|e| fail(&e));
    doc.scene(0.0, &mut fairlightui_text::bundled::shaper()).unwrap_or_else(|e| fail(&e));
    // Every control, worked a few times over, and the scene drawn after each
    // round: what a press or a drag writes is of the slot's type, and what
    // reads it still reads.
    let mut worked = 0;
    for round in 0..3 {
        let scene = doc.scene(0.0, &mut FixedMetrics::default()).unwrap_or_else(|e| fail(&e));
        let said = doc.take_warnings();
        if !said.is_empty() {
            fail(&format!("after {round} rounds:\n{}", said.concat()));
        }
        for e in &scene.display.semantics {
            let (Some(id), actions) = (e.id, e.semantics.actions) else { continue };
            if actions.contains(Actions::ACTIVATE) {
                doc.apply(Action::Activate { id });
                doc.apply(Action::AltActivate { id });
                worked += 1;
            }
            if actions.contains(Actions::SET_VALUE) {
                doc.apply(Action::Begin { id });
                doc.apply(Action::SetValue { id, normalized: [0.3, 1.0, 0.0][round] });
                doc.apply(Action::End { id });
                worked += 1;
            }
        }
    }
    worked
}

#[test]
fn small_documents_load_completely() {
    let config = Config { nodes: 12, depth: 3 };
    let worked: usize = (0..300).map(|seed| holds(seed, &config)).sum();
    assert!(worked > 1000, "the controls were worked {worked} times");
}

/// Large enough for components, and for instances of them.
#[test]
fn medium_documents_load_completely() {
    let config = Config { nodes: 60, depth: 5 };
    for seed in 0..200 {
        let _ = holds(seed, &config);
    }
}

#[test]
fn large_documents_load_completely() {
    let config = Config { nodes: 400, depth: 8 };
    for seed in 0..20 {
        let _ = holds(seed, &config);
    }
}

#[test]
fn a_seed_is_one_document() {
    let config = Config::default();
    assert_eq!(generate(7, &config), generate(7, &config));
    assert_ne!(generate(7, &config), generate(8, &config));
}
