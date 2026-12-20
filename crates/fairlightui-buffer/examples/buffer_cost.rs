//! What a buffer's history costs over its rope.
//!
//!     cargo run --release -p fairlightui-buffer --example buffer_cost
//!
//! The same edits to a bare `Rope` and to a `Buffer`, which also keeps
//! fragments for anchors and undo; then what anchors and undo themselves
//! cost. Each row is the median of five runs.

use std::hint::black_box;
use std::time::Instant;

use fairlightui_buffer::{Buffer, Rope};

const SOURCE: &str = include_str!("../../fairlightui-core/src/ui.rs");

fn text(bytes: usize) -> String {
    SOURCE.repeat(bytes / SOURCE.len() + 1)[..bytes].to_string()
}

fn boundary(s: &str, mut at: usize) -> usize {
    while !s.is_char_boundary(at) {
        at -= 1;
    }
    at
}

struct Lcg(u64);

impl Lcg {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % below.max(1)
    }
}

/// Median time per operation, in nanoseconds: `setup` is not timed.
fn time<T>(ops: usize, mut setup: impl FnMut() -> T, mut f: impl FnMut(&mut T)) -> f64 {
    let mut runs: Vec<f64> = (0..5)
        .map(|_| {
            let mut x = setup();
            let t = Instant::now();
            f(&mut x);
            let ns = t.elapsed().as_secs_f64() * 1e9 / ops as f64;
            drop(black_box(x));
            ns
        })
        .collect();
    runs.sort_by(f64::total_cmp);
    runs[2]
}

fn row(name: &str, ns: f64) {
    println!("{name:<44} {ns:>10.0}");
}

fn main() {
    let s = text(1 << 20);
    println!("{:<44} {:>10}", "ns per operation, 1 MB of text", "ns");

    const TYPED: usize = 20_000;
    let starts: Vec<usize> = (0..10).map(|i| boundary(&s, s.len() * i / 10)).collect();
    let typing_rope = |r: &mut Rope| {
        for &start in starts.iter().rev() {
            for k in 0..TYPED / starts.len() {
                r.insert(start + k, "x");
            }
        }
    };
    let typing = |b: &mut Buffer| {
        for &start in starts.iter().rev() {
            for k in 0..TYPED / starts.len() {
                b.insert(start + k, "x");
            }
        }
    };
    row("type a char: rope", time(TYPED, || Rope::from(s.as_str()), typing_rope));
    row("type a char: buffer", time(TYPED, || Buffer::new(&s), typing));

    let backspace_rope = |r: &mut Rope| {
        let mut at = boundary(&s, s.len() / 2);
        for _ in 0..TYPED {
            let prev = r.prev_grapheme_boundary(at).unwrap_or(0);
            r.delete(prev..at);
            at = prev;
        }
    };
    let backspace = |b: &mut Buffer| {
        let mut at = boundary(&s, s.len() / 2);
        for _ in 0..TYPED {
            let prev = b.text().prev_grapheme_boundary(at).unwrap_or(0);
            b.delete(prev..at);
            at = prev;
        }
    };
    row("backspace: rope", time(TYPED, || Rope::from(s.as_str()), backspace_rope));
    row("backspace: buffer", time(TYPED, || Buffer::new(&s), backspace));

    const EDITS: usize = 20_000;
    let edits = |b: &mut Buffer| {
        let mut rng = Lcg(1);
        for _ in 0..EDITS {
            let len = b.len();
            let a = boundary(&s, rng.next(len.min(s.len())));
            let e = boundary(&s, (a + rng.next(8)).min(len.min(s.len())));
            b.edit(a..e, "edit");
        }
    };
    row("replace at random: buffer", time(EDITS, || Buffer::new(&s), edits));

    // Undo and redo of edits made one transaction each, and of all of them
    // as one.
    let edited = || {
        let mut b = Buffer::new(&s);
        edits(&mut b);
        b
    };
    row(
        "undo a random edit",
        time(EDITS, edited, |b| {
            while b.undo().is_some() {}
        }),
    );
    row(
        "redo a random edit",
        time(
            EDITS,
            || {
                let mut b = edited();
                while b.undo().is_some() {}
                b
            },
            |b| while b.redo().is_some() {},
        ),
    );
    row(
        "undo 20,000 typed chars as one, per char",
        time(
            TYPED,
            || {
                let mut b = Buffer::new(&s);
                b.start_transaction();
                typing(&mut b);
                b.end_transaction();
                b
            },
            |b| drop(b.undo()),
        ),
    );

    // Anchors made before 20,000 edits, then found after them.
    const LOOKUPS: usize = 200_000;
    let mut rng = Lcg(3);
    let fresh = Buffer::new(&s);
    let anchors: Vec<_> = (0..1000).map(|_| fresh.anchor_after(boundary(&s, rng.next(s.len())))).collect();
    let mut aged = Buffer::new(&s);
    let made: Vec<_> = (0..1000).map(|_| aged.anchor_after(boundary(&s, rng.next(s.len())))).collect();
    edits(&mut aged);
    row(
        "make an anchor, after 20,000 edits",
        time(
            LOOKUPS,
            || (),
            |_| {
                let mut rng = Lcg(4);
                for _ in 0..LOOKUPS {
                    let mut at = rng.next(aged.len());
                    while !aged.text().is_char_boundary(at) {
                        at -= 1;
                    }
                    black_box(aged.anchor_after(at));
                }
            },
        ),
    );
    row(
        "find an anchor, no edits",
        time(
            LOOKUPS,
            || (),
            |_| {
                for i in 0..LOOKUPS {
                    black_box(fresh.offset_of(&anchors[i % anchors.len()]));
                }
            },
        ),
    );
    row(
        "find an anchor made before 20,000 edits",
        time(
            LOOKUPS,
            || (),
            |_| {
                for i in 0..LOOKUPS {
                    black_box(aged.offset_of(&made[i % made.len()]));
                }
            },
        ),
    );
}
