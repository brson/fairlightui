//! The laws, checked on every expression up to a size in every context, and
//! on generated larger ones.
//!
//! `DERIVE_SIZE` sets the size the exhaustive check goes to, in nodes, 3 by
//! default; 4 takes minutes. `DERIVE_SEED` and `DERIVE_COUNT` set the
//! generated programs.

mod common;

use common::*;

fn read(name: &str, default: u64) -> u64 {
    match std::env::var(name) {
        Ok(s) => s.parse().unwrap_or_else(|_| panic!("{name} is a number, not `{s}`")),
        Err(_) => default,
    }
}

#[test]
fn every_small_expression_keeps_the_laws() {
    let most = read("DERIVE_SIZE", 3) as usize;
    let inputs = inputs();
    for cx in contexts() {
        let atoms: Vec<_> = cx.names.iter().cloned().chain(literals()).collect();
        let mut tally = Tally::default();
        for (n, es) in expressions(&atoms, most).iter().enumerate() {
            for e in es {
                let p = (cx.fill)(e.clone());
                if let Err(broken) = laws(&p, &inputs, &mut tally) {
                    panic!("in the {} context, of size {}, {e:?}:\n{broken}", cx.name, n + 1);
                }
            }
        }
        eprintln!("{}: {tally:?}", cx.name);
        // The check is only as good as the share of programs that make a
        // value; a context where almost nothing evaluates tests nothing.
        assert!(tally.valued * 20 > tally.programs, "{}: only {} of {} made a value", cx.name, tally.valued, tally.programs);
        assert!(tally.replayed > 0, "{}: no edit was replayed", cx.name);
    }
}
