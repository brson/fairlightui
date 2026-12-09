//! Generated documents with mistakes made on purpose: what a complete load
//! accepts draws with nothing said, and nothing a lenient load is given
//! panics.

mod common;

use std::panic::{AssertUnwindSafe, catch_unwind};

use fairlightui_gen::{Config, generate};
use fairlightui_lang::{Document, Reuse};

const WILD: Config = Config { nodes: 30, depth: 4, wild: 0.5, frame: false };

/// How many seeds each property tries: 1,000, or `FUI_GEN_SEEDS` for a longer
/// hunt, with `FUI_GEN_WILD` for another rate of mistakes.
fn seeds() -> u64 {
    std::env::var("FUI_GEN_SEEDS").map_or(1000, |s| s.parse().expect("FUI_GEN_SEEDS is a count"))
}

fn wild() -> Config {
    let wild = std::env::var("FUI_GEN_WILD").map_or(WILD.wild, |s| s.parse().expect("FUI_GEN_WILD is a rate"));
    Config { wild, ..WILD }
}

/// A document a complete load takes is one whose every value is of the type
/// its position wants, so nothing it does at run time is a repair: it
/// draws, and its controls write what their slots hold, with nothing said.
///
/// Says whether the load took it.
fn sound(seed: u64, config: &Config) -> bool {
    let src = generate(seed, config);
    match Document::parse_complete("gen.fui", src.as_str()) {
        Ok(mut doc) => {
            common::exercise(&mut doc, &src, &format!("seed {seed}, {config:?}, accepted completely:\n{src}"));
            true
        }
        Err(_) => false,
    }
}

#[test]
fn what_a_complete_load_accepts_draws_with_nothing_said() {
    let (n, config) = (seeds(), wild());
    let accepted = (0..n).filter(|&seed| sound(seed, &config)).count() as u64;
    eprintln!("{accepted} of {n} accepted at {}", config.wild);
    // Both sides of the property are reached, or it says nothing.
    assert!(accepted >= n / 5 && accepted <= n * 4 / 5, "{accepted} of {n} accepted");
}

/// A lenient load is total: whatever it is given, it opens or says why not,
/// and what it opens draws, or keeps the last good frame, and is worked,
/// without a panic. Its mistakes include those only a frame finds, and each
/// frame is checked to be what building it whole makes.
#[test]
fn a_lenient_load_never_panics() {
    let config = Config { frame: true, ..wild() };
    for seed in 0..seeds() {
        let src = generate(seed, &config);
        let ran = catch_unwind(AssertUnwindSafe(|| {
            let Ok(mut doc) = Document::parse("gen.fui", src.as_str()) else { return };
            doc.set_reuse(Reuse::Verify);
            let _ = common::draw_shaped(&doc);
            for round in 0..common::ROUNDS {
                if let Ok(scene) = common::draw(&doc) {
                    common::work(&mut doc, &scene, round);
                }
            }
        }));
        if let Err(e) = ran {
            let what = e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string()));
            panic!("seed {seed}, {config:?}, panicked loaded leniently:\n{src}\n{}", what.unwrap_or_default());
        }
    }
}
