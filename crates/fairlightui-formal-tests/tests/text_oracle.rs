//! The rope's text summaries held to the Lean model's.
//!
//! `formal/Fairlight/Text.lean` transcribes `TextSummary::of` and
//! `<TextSummary as Summary>::add`, and `formal/Fairlight/Proofs/Text.lean`
//! proves that the summary of text cut into pieces anywhere is the sum of
//! the pieces' summaries, in any grouping. Here text is generated, heavy in
//! `\n`, `\r` and chars of every UTF-8 length, cut into pieces, some empty,
//! and the oracle's summaries of the whole, of each piece, and of the
//! pieces added from the left and from the right must be the Rust's.
//!
//! Needs the oracle built (`just formal-build`), so it runs only when asked:
//!
//! ```text
//! FORMAL_ORACLE_TEST=1 cargo test -p fairlightui-formal-tests --test text_oracle
//! ```
//!
//! Seeds come from `FORMAL_TEXT_SEED` and `FORMAL_TEXT_COUNT`.

use rmx::prelude::*;
use rmx::rand_pcg::Pcg64;
use rmx::serde_json::{Value as Json, json};

use fairlightui_buffer::TextSummary;
use fairlightui_formal_tests::*;
use fairlightui_sumtree::Summary;

/// Chars text is made of, each with how often it is picked: line breaks
/// most, then one of each UTF-8 length and either side of each boundary
/// between them, and the last char UTF-16 takes in one unit.
const CHARS: &[(char, u32)] = &[
    ('\n', 12),
    ('\r', 4),
    ('a', 6),
    (' ', 2),
    ('\u{7f}', 1),
    ('\u{80}', 1),
    ('é', 2),
    ('\u{7ff}', 1),
    ('\u{800}', 1),
    ('€', 2),
    ('\u{ffff}', 1),
    ('\u{10000}', 1),
    ('😀', 3),
    ('\u{10ffff}', 1),
];

fn char(rng: &mut Pcg64) -> char {
    let total: u32 = CHARS.iter().map(|(_, w)| w).sum();
    let mut n = rng.random_range(0..total);
    for &(c, w) in CHARS {
        if n < w {
            return c;
        }
        n -= w;
    }
    unreachable!()
}

/// Text cut into pieces: a fifth of the time none, and otherwise up to
/// eight pieces of up to twelve chars, a quarter of them empty.
fn pieces(rng: &mut Pcg64) -> Vec<String> {
    let n = match rng.random_range(0..5) {
        0 => 0,
        _ => rng.random_range(1..=8),
    };
    (0..n)
        .map(|_| match rng.random_range(0..4) {
            0 => String::new(),
            _ => (0..rng.random_range(1..=12)).map(|_| char(rng)).collect(),
        })
        .collect()
}

fn summary_json(s: &TextSummary) -> Json {
    json!([
        s.bytes(),
        s.chars(),
        s.utf16(),
        s.lines().row,
        s.lines().column,
        s.first_line_chars(),
        s.last_line_chars(),
        s.longest_line_chars()
    ])
}

fn add(a: &TextSummary, b: &TextSummary) -> TextSummary {
    let mut s = *a;
    s.add(b);
    s
}

#[test]
fn the_rusts_text_summaries_are_the_models() {
    if std::env::var("FORMAL_ORACLE_TEST").is_err() {
        println!("Skipping the oracle tests (set FORMAL_ORACLE_TEST=1 to run)");
        return;
    }
    let of = |seed| {
        let mut rng = Pcg64::seed_from_u64(seed);
        (0..20)
            .map(|_| {
                let ps = pieces(&mut rng);
                let sums: Vec<TextSummary> = ps.iter().map(|p| TextSummary::of(p)).collect();
                let left = sums.iter().fold(TextSummary::default(), |acc, s| add(&acc, s));
                let right = sums.iter().rev().fold(TextSummary::default(), |acc, s| add(s, &acc));
                let rust = json!([
                    summary_json(&TextSummary::of(&ps.concat())),
                    sums.iter().map(summary_json).collect::<Vec<_>>(),
                    summary_json(&left),
                    summary_json(&right),
                ]);
                let points: Vec<Vec<u32>> = ps.iter().map(|p| p.chars().map(u32::from).collect()).collect();
                Question { what: fmt!("seed {seed}: {ps:?}"), query: json!({"summary": points}), rust }
            })
            .collect()
    };
    let mut failures = Failures::default();
    let asked = ask_seeds(env_seeds("FORMAL_TEXT", 0, 200), of, |q, model| {
        if model != q.rust {
            failures.push(fmt!("{}\n  model: {model}\n  rust:  {}", q.what, q.rust));
        }
    });
    println!("{asked} texts");
    assert!(failures.count == 0, "{} texts differ:\n{}", failures.count, failures.shown());
}
