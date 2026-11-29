//! Every generated document loads completely and draws with nothing said.

use fairlightui_core::text::FixedMetrics;
use fairlightui_gen::{Config, generate};
use fairlightui_lang::Document;

/// Load `seed`'s document completely and draw a frame, panicking with the
/// document and what was said if anything was.
///
/// Drawn twice: with fixed metrics, and with the bundled fonts, whose
/// shaping and wrapping the fixed metrics stand in for. A box whose padding
/// is wider than it once offered its text a negative width, which the fixed
/// metrics took and the wrapper looped on.
fn holds(seed: u64, config: &Config) {
    let src = generate(seed, config);
    let fail = |e: &str| -> ! { panic!("seed {seed}, {config:?}:\n{src}\n{e}") };
    let doc = Document::parse_complete("gen.fui", src.as_str()).unwrap_or_else(|e| fail(&e));
    doc.scene(0.0, &mut FixedMetrics::default()).unwrap_or_else(|e| fail(&e));
    doc.scene(0.0, &mut fairlightui_text::bundled::shaper()).unwrap_or_else(|e| fail(&e));
    let said = doc.take_warnings();
    if !said.is_empty() {
        fail(&said.concat());
    }
}

#[test]
fn small_documents_load_completely() {
    let config = Config { nodes: 12, depth: 3 };
    for seed in 0..300 {
        holds(seed, &config);
    }
}

#[test]
fn large_documents_load_completely() {
    let config = Config { nodes: 400, depth: 8 };
    for seed in 0..20 {
        holds(seed, &config);
    }
}

#[test]
fn a_seed_is_one_document() {
    let config = Config::default();
    assert_eq!(generate(7, &config), generate(7, &config));
    assert_ne!(generate(7, &config), generate(8, &config));
}
