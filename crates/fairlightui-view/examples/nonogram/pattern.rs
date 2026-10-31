//! Pictures for puzzles to be drawn from.
//!
//! Each pattern is a family of random grids with a character of its own. The
//! generator draws from one until a grid grades as asked, so a puzzle is always
//! exactly the picture drawn: nothing is flipped afterwards to make it unique.
//! Smooth pictures, shapes and blobs, have long runs that pin their lines down,
//! so they are nearly always unique and nearly always easy; a hard one is a
//! rare draw. Mirrored grids are hard far more often than random ones.

use rmx::rand::Rng;
use rmx::rand::RngExt as _;

use crate::puzzle::Grid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    /// Each cell filled by a coin weighted to the density asked for.
    Random,
    /// A few discs, rings, rectangles and diamonds, where an overlap may cancel.
    Shapes,
    /// Smooth noise cut at a level, which leaves islands.
    Blobs,
    /// Random cells, each row reflected about the middle.
    Mirror,
}

impl Pattern {
    pub const ALL: [Pattern; 4] = [Pattern::Random, Pattern::Shapes, Pattern::Blobs, Pattern::Mirror];

    /// An `n` by `n` grid, where `density` is used by the patterns made of independent cells.
    pub fn draw(self, n: usize, density: f64, rng: &mut impl Rng) -> Grid {
        match self {
            Pattern::Random => (0..n).map(|_| (0..n).map(|_| rng.random_bool(density)).collect()).collect(),
            Pattern::Shapes => shapes(n, rng),
            Pattern::Blobs => blobs(n, rng),
            Pattern::Mirror => (0..n)
                .map(|_| {
                    let half: Vec<bool> = (0..n.div_ceil(2)).map(|_| rng.random_bool(density)).collect();
                    // An odd row's middle cell is its own reflection.
                    half.iter().chain(half.iter().rev().skip(n % 2)).copied().collect()
                })
                .collect(),
        }
    }
}

/// A few shapes, drawn again until they fill at least a quarter of the grid.
///
/// Shapes are centred away from the edges, but two small ones can still make
/// a picture that is mostly background, which plays as a chore of marking.
fn shapes(n: usize, rng: &mut impl Rng) -> Grid {
    loop {
        let g = shapes_once(n, rng);
        if g.iter().flatten().filter(|&&c| c).count() * 4 >= n * n {
            return g;
        }
    }
}

fn shapes_once(n: usize, rng: &mut impl Rng) -> Grid {
    let size = n as f64;
    let mut g = vec![vec![false; n]; n];
    for _ in 0..rng.random_range(2..4) {
        let (cx, cy) = (rng.random_range(size * 0.15..size * 0.85), rng.random_range(size * 0.15..size * 0.85));
        let r = rng.random_range(1.5..size * 0.45);
        let kind = rng.random_range(0..4);
        let cancel = rng.random_bool(0.3);
        for (y, row) in g.iter_mut().enumerate() {
            for (x, cell) in row.iter_mut().enumerate() {
                let (dx, dy) = (x as f64 + 0.5 - cx, y as f64 + 0.5 - cy);
                let d = dx.hypot(dy);
                let inside = match kind {
                    0 => d < r,
                    1 => d < r && d > r - 1.6,
                    2 => dx.abs() < r && dy.abs() < r * 0.6,
                    _ => dx.abs() + dy.abs() < r,
                };
                if inside {
                    *cell = !(cancel && *cell);
                }
            }
        }
    }
    g
}

/// Bilinear noise over a coarse lattice, filled above a random level.
fn blobs(n: usize, rng: &mut impl Rng) -> Grid {
    const LATTICE: usize = 4;
    let lattice: Vec<Vec<f64>> = (0..LATTICE).map(|_| (0..LATTICE).map(|_| rng.random_range(0.0..1.0)).collect()).collect();
    let scale = (LATTICE - 1) as f64 / (n - 1) as f64;
    let field: Vec<Vec<f64>> = (0..n)
        .map(|y| {
            (0..n)
                .map(|x| {
                    let (u, v) = (x as f64 * scale, y as f64 * scale);
                    let (i, j) = ((u as usize).min(LATTICE - 2), (v as usize).min(LATTICE - 2));
                    let (a, b) = (u - i as f64, v - j as f64);
                    let top = lattice[j][i] * (1.0 - a) + lattice[j][i + 1] * a;
                    let bottom = lattice[j + 1][i] * (1.0 - a) + lattice[j + 1][i + 1] * a;
                    top * (1.0 - b) + bottom * b
                })
                .collect()
        })
        .collect();
    // The level is a quantile of the field, so the fill is between about
    // two fifths and two thirds of the grid whatever the noise drew.
    let mut sorted: Vec<f64> = field.iter().flatten().copied().collect();
    sorted.sort_by(f64::total_cmp);
    let level = sorted[(sorted.len() as f64 * rng.random_range(0.35..0.6)) as usize];
    field.iter().map(|row| row.iter().map(|&v| v > level).collect()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rmx::rand::SeedableRng as _;
    use rmx::rand_pcg::Pcg64;

    #[test]
    fn every_pattern_draws_a_square_of_the_size_asked() {
        let mut rng = Pcg64::seed_from_u64(1);
        for n in [5, 10] {
            for p in Pattern::ALL {
                let g = p.draw(n, 0.5, &mut rng);
                assert_eq!(g.len(), n);
                assert!(g.iter().all(|row| row.len() == n), "{p:?}");
            }
        }
    }

    #[test]
    fn mirrored_rows_read_the_same_both_ways() {
        let mut rng = Pcg64::seed_from_u64(2);
        for n in [5, 10] {
            for row in Pattern::Mirror.draw(n, 0.5, &mut rng) {
                assert!(row.iter().eq(row.iter().rev()), "{row:?}");
            }
        }
    }
}
