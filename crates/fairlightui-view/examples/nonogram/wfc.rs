//! Wave function collapse, which draws grids in the style of a small sample.
//!
//! This is the overlapping model. Every `size` by `size` window of the sample,
//! in each of its eight rotations and reflections, is a pattern, weighted by
//! how often it occurs. The output is a grid of overlapping windows, each
//! starting with every pattern possible. Repeatedly, the window with the
//! fewest patterns left is settled on one of them at random, by weight, and
//! the patterns that no longer agree with a neighbour's are struck out, which
//! can strike out more in turn. A window left with none is a contradiction,
//! and the draw starts over.
//!
//! On a 10x10 board the output keeps a sample's texture but not its larger
//! structure: lines turn and end as the sample's do, but rarely connect up.

use rmx::rand::Rng;
use rmx::rand::RngExt as _;

use crate::puzzle::Grid;

/// A set of patterns, one bit each.
type Bits = Vec<u64>;

/// Right, down, left and up, as the offset of a neighbouring window.
const DIRS: [(isize, isize); 4] = [(1, 0), (0, 1), (-1, 0), (0, -1)];

pub struct Wfc {
    size: usize,
    /// Each pattern's cells, row-major.
    patterns: Vec<Vec<bool>>,
    weights: Vec<f64>,
    /// For each direction and pattern, the patterns that may sit next to it that way.
    compat: [Vec<Bits>; 4],
}

impl Wfc {
    /// Learn the `size` by `size` patterns of `sample`, where `#` is filled and `.` empty.
    pub fn learn(sample: &str, size: usize) -> Wfc {
        let rows: Vec<Vec<bool>> = sample
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(|l| l.chars().map(|c| c == '#').collect())
            .collect();
        assert!(rows.iter().all(|r| r.len() == rows[0].len()), "the sample is not rectangular");

        let mut patterns: Vec<Vec<bool>> = Vec::new();
        let mut weights = Vec::new();
        for y in 0..=rows.len() - size {
            for x in 0..=rows[0].len() - size {
                let window: Vec<bool> = (0..size * size).map(|i| rows[y + i / size][x + i % size]).collect();
                for p in symmetries(&window, size) {
                    match patterns.iter().position(|q| *q == p) {
                        Some(i) => weights[i] += 1.0,
                        None => {
                            patterns.push(p);
                            weights.push(1.0);
                        }
                    }
                }
            }
        }

        let words = patterns.len().div_ceil(64);
        let compat = DIRS.map(|(dx, dy)| {
            patterns
                .iter()
                .map(|p| {
                    let mut bits = vec![0; words];
                    for (j, q) in patterns.iter().enumerate() {
                        if agree(p, q, size, dx, dy) {
                            bits[j / 64] |= 1 << (j % 64);
                        }
                    }
                    bits
                })
                .collect()
        });
        Wfc { size, patterns, weights, compat }
    }

    /// An `n` by `n` grid in the sample's style.
    pub fn draw(&self, n: usize, rng: &mut impl Rng) -> Grid {
        loop {
            if let Some(g) = self.attempt(n, rng) {
                return g;
            }
        }
    }

    /// One try at a draw, or `None` on a contradiction.
    fn attempt(&self, n: usize, rng: &mut impl Rng) -> Option<Grid> {
        let w = n - self.size + 1;
        let count = self.patterns.len();
        let words = count.div_ceil(64);
        let mut all = vec![!0u64; words];
        all[words - 1] >>= words * 64 - count;
        let mut wave = vec![all; w * w];
        let has = |b: &Bits, j: usize| b[j / 64] >> (j % 64) & 1 == 1;
        let size = |b: &Bits| b.iter().map(|x| x.count_ones()).sum::<u32>();

        loop {
            // The unsettled window with the fewest patterns left, ties broken at random.
            let mut fewest: Option<(usize, f64)> = None;
            for (i, b) in wave.iter().enumerate() {
                let k = size(b);
                if k > 1 {
                    let key = k as f64 + rng.random_range(0.0..0.5);
                    if fewest.is_none_or(|(_, f)| key < f) {
                        fewest = Some((i, key));
                    }
                }
            }
            let Some((at, _)) = fewest else { break };

            let choices: Vec<usize> = (0..count).filter(|&j| has(&wave[at], j)).collect();
            let total: f64 = choices.iter().map(|&j| self.weights[j]).sum();
            let mut r = rng.random_range(0.0..total);
            // Rounding can leave a sliver of `r` past the last weight.
            let pick = *choices
                .iter()
                .find(|&&j| {
                    r -= self.weights[j];
                    r < 0.0
                })
                .unwrap_or(choices.last().expect("an unsettled window has patterns"));
            wave[at] = vec![0; words];
            wave[at][pick / 64] |= 1 << (pick % 64);

            let mut changed = vec![at];
            while let Some(c) = changed.pop() {
                let (cx, cy) = (c % w, c / w);
                for (d, &(dx, dy)) in DIRS.iter().enumerate() {
                    let (Some(nx), Some(ny)) = (cx.checked_add_signed(dx), cy.checked_add_signed(dy)) else {
                        continue;
                    };
                    if nx >= w || ny >= w {
                        continue;
                    }
                    let mut allowed = vec![0u64; words];
                    for j in (0..count).filter(|&j| has(&wave[c], j)) {
                        for (a, b) in allowed.iter_mut().zip(&self.compat[d][j]) {
                            *a |= b;
                        }
                    }
                    let neighbour = &mut wave[ny * w + nx];
                    let before = neighbour.clone();
                    for (a, b) in neighbour.iter_mut().zip(&allowed) {
                        *a &= b;
                    }
                    if *neighbour != before {
                        if size(neighbour) == 0 {
                            return None;
                        }
                        changed.push(ny * w + nx);
                    }
                }
            }
        }

        // Each cell comes from the window that starts at it, or for the last
        // few rows and columns, from the last window that covers it.
        let pattern = |i: usize| (0..count).find(|&j| has(&wave[i], j)).expect("every window is settled");
        let g = (0..n)
            .map(|y| {
                (0..n)
                    .map(|x| {
                        let (wx, wy) = (x.min(w - 1), y.min(w - 1));
                        self.patterns[pattern(wy * w + wx)][(y - wy) * self.size + (x - wx)]
                    })
                    .collect()
            })
            .collect();
        Some(g)
    }
}

/// Whether `q`, offset by `(dx, dy)` from `p`, agrees with it where they overlap.
fn agree(p: &[bool], q: &[bool], size: usize, dx: isize, dy: isize) -> bool {
    (0..size).all(|y| {
        (0..size).all(|x| {
            let (qx, qy) = (x as isize - dx, y as isize - dy);
            let outside = qx < 0 || qy < 0 || qx >= size as isize || qy >= size as isize;
            outside || p[y * size + x] == q[qy as usize * size + qx as usize]
        })
    })
}

/// A square window's four rotations, each also reflected.
fn symmetries(p: &[bool], size: usize) -> Vec<Vec<bool>> {
    let turn = |p: &[bool]| -> Vec<bool> { (0..size * size).map(|i| p[(size - 1 - i % size) * size + i / size]).collect() };
    let reflect = |p: &[bool]| -> Vec<bool> { (0..size * size).map(|i| p[i / size * size + size - 1 - i % size]).collect() };
    let mut out = Vec::new();
    let mut q = p.to_vec();
    for _ in 0..4 {
        out.push(reflect(&q));
        let next = turn(&q);
        out.push(q);
        q = next;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use rmx::rand::SeedableRng as _;
    use rmx::rand_pcg::Pcg64;

    const SAMPLE: &str = "
        ........
        .####...
        .#..#...
        .#..###.
        .##.....
        ..#####.
        ........
    ";

    #[test]
    fn a_lopsided_window_has_eight_distinct_symmetries() {
        // An L with arms of three and two, which no symmetry maps to itself.
        let p = vec![true, true, true, true, false, false, false, false, false];
        let all = symmetries(&p, 3);
        assert_eq!(all.len(), 8);
        for (i, a) in all.iter().enumerate() {
            assert!(all[..i].iter().all(|b| b != a), "symmetry {i} repeats");
        }
        assert!(all.contains(&p));
    }

    #[test]
    fn every_window_drawn_is_a_window_of_the_sample() {
        let mut rng = Pcg64::seed_from_u64(1);
        for size in [2, 3] {
            let wfc = Wfc::learn(SAMPLE, size);
            for n in [5, 10] {
                for _ in 0..20 {
                    let g = wfc.draw(n, &mut rng);
                    assert_eq!(g.len(), n);
                    for y in 0..=n - size {
                        for x in 0..=n - size {
                            let window: Vec<bool> = (0..size * size).map(|i| g[y + i / size][x + i % size]).collect();
                            assert!(wfc.patterns.contains(&window), "{size}x{size} window at {x},{y} of {g:?}");
                        }
                    }
                }
            }
        }
    }
}
