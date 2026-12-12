//! The laws on generated programs, larger than the exhaustive check reaches:
//! deeper expressions, in every context, with `let`s and loops nested.
//!
//! `DERIVE_SEED` and `DERIVE_COUNT` choose the programs.

mod common;

use rmx::prelude::*;
use rmx::rand_pcg::Pcg64;

use fairlightui_derive::expr::build::*;
use fairlightui_derive::*;

use common::*;

struct Gen {
    rng: Pcg64,
}

impl Gen {
    fn pick<T: Clone>(&mut self, xs: &[T]) -> T {
        xs[self.rng.random_range(0..xs.len())].clone()
    }

    /// An expression at most `depth` deep, of `atoms` and the names the
    /// `let`s and loops around it bound.
    fn expr(&mut self, atoms: &[Expr], depth: u32) -> Expr {
        if depth == 0 || self.rng.random_range(0..4) == 0 {
            return self.pick(atoms);
        }
        let mut sub = |g: &mut Gen| g.expr(atoms, depth - 1);
        match self.rng.random_range(0..12) {
            0 => unary(self.pick(&[Unary::Neg, Unary::Not]), sub(self)),
            1..=4 => {
                let op = self.pick(&Binary::ALL);
                binary(op, sub(self), sub(self))
            }
            5 => cond(sub(self), sub(self), sub(self)),
            6 => index(sub(self), self.pick(&[int(0), int(1), int(2)])),
            7 => field(sub(self), self.pick(&["a", "b"])),
            8 => {
                let n = self.rng.random_range(1..4);
                list((0..n).map(|_| sub(self)).collect())
            }
            9 => {
                let f = self.pick(&Builtin::ALL);
                call(f, (0..f.arity()).map(|_| sub(self)).collect())
            }
            10 => {
                let value = sub(self);
                let inner: Vec<Expr> = atoms.iter().cloned().chain([name("z")]).collect();
                let_in("z", value, self.expr(&inner, depth - 1))
            }
            _ => {
                let over = sub(self);
                let inner: Vec<Expr> = atoms.iter().cloned().chain([name("e"), name("n")]).collect();
                for_in("e", Some("n"), over, self.expr(&inner, depth - 1))
            }
        }
    }
}

#[test]
fn generated_programs_keep_the_laws() {
    let read = |name: &str, default: u64| match std::env::var(name) {
        Ok(s) => s.parse().unwrap_or_else(|_| panic!("{name} is a number, not `{s}`")),
        Err(_) => default,
    };
    let seed = read("DERIVE_SEED", 0);
    let count = read("DERIVE_COUNT", 2000);
    let inputs = inputs();
    let contexts = contexts();
    let mut tally = Tally::default();
    for seed in seed..seed + count {
        let mut g = Gen { rng: Pcg64::seed_from_u64(seed) };
        let cx = &contexts[g.rng.random_range(0..contexts.len())];
        let atoms: Vec<_> = cx.names.iter().cloned().chain(literals()).collect();
        let e = g.expr(&atoms, 6);
        let p = (cx.fill)(e.clone());
        if let Err(broken) = laws(&p, &inputs, &mut tally) {
            panic!("seed {seed}, in the {} context, {e:?}:\n{broken}", cx.name);
        }
    }
    eprintln!("{tally:?}");
    assert!(tally.valued * 20 > tally.programs, "only {} of {} made a value", tally.valued, tally.programs);
}
