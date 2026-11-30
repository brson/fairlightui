//! Every generated document loads completely and draws with nothing said,
//! before and after its controls are worked.

mod common;

use fairlightui_gen::{Config, generate};
use fairlightui_lang::Document;

/// Load `seed`'s document completely, draw it and work its controls,
/// panicking with the document and what was said if anything was, and say
/// how many times a control was worked.
fn holds(seed: u64, config: &Config) -> usize {
    let src = generate(seed, config);
    let about = format!("seed {seed}, {config:?}:\n{src}");
    let mut doc = Document::parse_complete("gen.fui", src.as_str()).unwrap_or_else(|e| panic!("{about}\n{e}"));
    common::exercise(&mut doc, &src, &about)
}

#[test]
fn small_documents_load_completely() {
    let config = Config { nodes: 12, depth: 3, ..Config::default() };
    let worked: usize = (0..300).map(|seed| holds(seed, &config)).sum();
    assert!(worked > 1000, "the controls were worked {worked} times");
}

/// Large enough for components, and for instances of them.
#[test]
fn medium_documents_load_completely() {
    let config = Config { nodes: 60, depth: 5, ..Config::default() };
    for seed in 0..200 {
        let _ = holds(seed, &config);
    }
}

#[test]
fn large_documents_load_completely() {
    let config = Config { nodes: 400, depth: 8, ..Config::default() };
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
