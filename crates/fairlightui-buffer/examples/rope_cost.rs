//! What the rope's operations cost, beside crop's.
//!
//!     cargo run --release -p fairlightui-buffer --example rope_cost
//!
//! crop is the yardstick: a rope with gap-buffer leaves of 2 KB, tuned
//! for edits, that this one was nearly taken instead of. The aim is to be in
//! its range, not to beat it; see `botdocs/plan-code-editor.md`.
//!
//! The text is a source file of this repository repeated to the size a row
//! names. Each row is the median of several runs.

use std::hint::black_box;
use std::time::Instant;

use fairlightui_buffer::{Point, Rope};

const SOURCE: &str = include_str!("../../fairlightui-core/src/ui.rs");

fn text(bytes: usize) -> String {
    SOURCE.repeat(bytes / SOURCE.len() + 1)[..bytes].to_string()
}

/// A deterministic stream of numbers, so both ropes see the same edits.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % below.max(1)
    }
}

fn boundary(s: &str, mut at: usize) -> usize {
    while !s.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// Median time of `f` per operation, in nanoseconds, over five runs.
fn time(ops: usize, mut f: impl FnMut()) -> f64 {
    let mut runs: Vec<f64> = (0..5)
        .map(|_| {
            let t = Instant::now();
            f();
            t.elapsed().as_secs_f64() * 1e9 / ops as f64
        })
        .collect();
    runs.sort_by(f64::total_cmp);
    runs[2]
}

fn row(name: &str, ours: f64, theirs: f64) {
    println!("{name:<34} {ours:>10.0} {theirs:>10.0} {:>8.2}x", ours / theirs);
}

fn main() {
    println!("{:<34} {:>10} {:>10} {:>9}", "ns per operation", "ours", "crop", "ratio");

    for mb in [1, 10] {
        let s = text(mb << 20);
        let ours = time(1, || drop(black_box(Rope::from(s.as_str()))));
        let theirs = time(1, || drop(black_box(crop::Rope::from(s.as_str()))));
        row(&format!("build from {mb} MB"), ours, theirs);
    }

    let s = text(1 << 20);
    let base = Rope::from(s.as_str());
    let crop_base = crop::Rope::from(s.as_str());

    // Typing: a char at a time, each after the last, from a few places,
    // the last first so that typing at one moves none of the others.
    const TYPED: usize = 20_000;
    let starts: Vec<usize> = (0..10).map(|i| boundary(&s, s.len() * i / 10)).collect();
    let ours = time(TYPED, || {
        let mut r = base.clone();
        for &start in starts.iter().rev() {
            for k in 0..TYPED / starts.len() {
                r.insert(start + k, "x");
            }
        }
        black_box(r);
    });
    let theirs = time(TYPED, || {
        let mut r = crop_base.clone();
        for &start in starts.iter().rev() {
            for k in 0..TYPED / starts.len() {
                r.insert(start + k, "x");
            }
        }
        black_box(r);
    });
    row("type a char (1 MB)", ours, theirs);

    // Backspacing.
    let ours = time(TYPED, || {
        let mut r = base.clone();
        let mut at = boundary(&s, s.len() / 2);
        for _ in 0..TYPED {
            let prev = r.prev_grapheme_boundary(at).unwrap_or(0);
            r.delete(prev..at);
            at = prev;
        }
        black_box(r);
    });
    let theirs = time(TYPED, || {
        let mut r = crop_base.clone();
        let mut at = boundary(&s, s.len() / 2);
        let bytes = s.as_bytes();
        for _ in 0..TYPED {
            // crop has no graphemes without a feature; back a char.
            let mut prev = at - 1;
            while prev > 0 && (bytes[prev] & 0xc0) == 0x80 {
                prev -= 1;
            }
            r.delete(prev..at);
            at = prev;
        }
        black_box(r);
    });
    row("backspace (1 MB)", ours, theirs);

    // Edits anywhere: replace a few bytes with a few others.
    const EDITS: usize = 20_000;
    let ours = time(EDITS, || {
        let mut r = base.clone();
        let mut rng = Lcg(1);
        for _ in 0..EDITS {
            let a = boundary(&s, rng.next(r.len().min(s.len())));
            let b = boundary(&s, (a + rng.next(8)).min(r.len().min(s.len())));
            r.replace(a..b, "edit");
        }
        black_box(r);
    });
    let theirs = time(EDITS, || {
        let mut r = crop_base.clone();
        let mut rng = Lcg(1);
        for _ in 0..EDITS {
            let a = boundary(&s, rng.next(r.byte_len().min(s.len())));
            let b = boundary(&s, (a + rng.next(8)).min(r.byte_len().min(s.len())));
            r.replace(a..b, "edit");
        }
        black_box(r);
    });
    row("replace at random (1 MB)", ours, theirs);

    // An edit to a rope a snapshot shares, then the snapshot dropped: what
    // handing text to another thread costs an edit.
    let ours = time(EDITS, || {
        let mut r = base.clone();
        let mut rng = Lcg(2);
        for _ in 0..EDITS {
            let snapshot = r.clone();
            let a = boundary(&s, rng.next(s.len()));
            r.insert(a, "x");
            drop(snapshot);
        }
        black_box(r);
    });
    let theirs = time(EDITS, || {
        let mut r = crop_base.clone();
        let mut rng = Lcg(2);
        for _ in 0..EDITS {
            let snapshot = r.clone();
            let a = boundary(&s, rng.next(s.len()));
            r.insert(a, "x");
            drop(snapshot);
        }
        black_box(r);
    });
    row("snapshot, edit, drop (1 MB)", ours, theirs);

    // Lookups.
    const LOOKUPS: usize = 200_000;
    let rows = base.max_point().row;
    let ours = time(LOOKUPS, || {
        let mut rng = Lcg(3);
        for _ in 0..LOOKUPS {
            black_box(base.point_to_offset(Point::new(rng.next(rows + 1), 0)));
        }
    });
    let theirs = time(LOOKUPS, || {
        let mut rng = Lcg(3);
        for _ in 0..LOOKUPS {
            black_box(crop_base.byte_of_line(rng.next(rows + 1)));
        }
    });
    row("start of line n", ours, theirs);

    let ours = time(LOOKUPS, || {
        let mut rng = Lcg(4);
        for _ in 0..LOOKUPS {
            black_box(base.offset_to_point(boundary(&s, rng.next(s.len()))).row);
        }
    });
    let theirs = time(LOOKUPS, || {
        let mut rng = Lcg(4);
        for _ in 0..LOOKUPS {
            black_box(crop_base.line_of_byte(boundary(&s, rng.next(s.len()))));
        }
    });
    row("line of byte b", ours, theirs);

    let ours = time(LOOKUPS, || {
        let mut rng = Lcg(5);
        for _ in 0..LOOKUPS {
            black_box(base.offset_to_utf16(boundary(&s, rng.next(s.len()))));
        }
    });
    let theirs = time(LOOKUPS, || {
        let mut rng = Lcg(5);
        for _ in 0..LOOKUPS {
            black_box(crop_base.utf16_code_unit_of_byte(boundary(&s, rng.next(s.len()))));
        }
    });
    row("UTF-16 of byte b", ours, theirs);

    // A screen of lines, as the view will read them each frame.
    let ours = time(1000, || {
        for i in 0..1000 {
            let first = (i * 997) % rows.saturating_sub(60).max(1);
            for row in first..first + 60 {
                black_box(base.chunks_in(base.line_range(row)).count());
            }
        }
    });
    let theirs = time(1000, || {
        for i in 0..1000 {
            let first = (i * 997) % rows.saturating_sub(60).max(1);
            for row in first..first + 60 {
                black_box(crop_base.line(row).chunks().count());
            }
        }
    });
    row("a screen of 60 lines", ours, theirs);
}
