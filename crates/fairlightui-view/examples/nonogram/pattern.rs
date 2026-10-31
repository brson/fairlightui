//! Pictures for puzzles to be drawn from.
//!
//! Each pattern is a family of random grids with a character of its own. The
//! generator draws from one until a grid grades as asked, so a puzzle is always
//! exactly the picture drawn: nothing is flipped afterwards to make it unique.
//! Smooth pictures, shapes, blobs and caves, have long runs that pin their
//! lines down, so they are nearly always unique and nearly always easy; a
//! hard one is a rare draw. Truchet tiles are the opposite: their cells touch
//! at corners, which leaves a line open to more than one reading, and a third
//! of them are hard.
//!
//! Pipes and circuits are drawn by wave function collapse from the samples
//! below, and of every sample tried these were the two that reach every level
//! at 10x10. The lesson of the rest generalizes: long connected structure
//! (roads, spirals) pins a board down and is easy, small separate pieces
//! (tetrominoes, dashes) slide and are ambiguous, and thin lines that turn
//! and end are between the two. At 5x5 every sample is mostly easy.
//!
//! Mazes were tried and dropped. Whether on a lattice or grown pixel by pixel,
//! with loops or without, their corridors pin the board down so firmly that
//! nearly every one is easy.

use rmx::rand::Rng;
use rmx::rand::RngExt as _;

use std::sync::OnceLock;

use crate::puzzle::{Grid, Tier};
use crate::wfc::Wfc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pattern {
    /// Each cell filled by a coin weighted to the density asked for.
    Random,
    /// A few discs, rings, rectangles and diamonds, where an overlap may cancel.
    Shapes,
    /// Smooth noise cut at a level, which leaves islands.
    Blobs,
    /// Random cells smoothed by their neighbours, which leaves ragged chambers.
    Caves,
    /// A 2x2 motif, each tile of it turned at random, which weaves lines.
    Truchet,
    /// Random cells reflected left to right or turned half around, then a few
    /// cells changed.
    ///
    /// Perfect symmetry lets a player solve half the board and copy it, and
    /// its clues read the same both ways. The changed cells look like the
    /// picture's own irregularity, and spoil the copy.
    Mirror,
    /// Thin pipes that turn and end, in the style of `PIPES`.
    Pipes,
    /// Traces and pads, in the style of `CIRCUIT`.
    Circuit,
}

/// Pipes, learned in 3x3 windows; at 2x2 they are easier and less often expert.
const PIPES: &str = "
    ............
    .#####......
    .#...#..###.
    .#...####.#.
    .###......#.
    ...#..#####.
    ...#..#.....
    .###..#.##..
    .#....###...
    .#..........
    .######.....
    ............
";

/// A circuit board, learned in 2x2 windows; at 3x3 two thirds of draws are ambiguous.
const CIRCUIT: &str = "
    ............
    .##.....##..
    .##.....#...
    ..#######...
    .........#..
    .###.....#..
    ...#..####..
    ...#..#.....
    .###..#..##.
    ......####..
    .##.........
    ............
";

fn pipes() -> &'static Wfc {
    static WFC: OnceLock<Wfc> = OnceLock::new();
    WFC.get_or_init(|| Wfc::learn(PIPES, 3))
}

fn circuit() -> &'static Wfc {
    static WFC: OnceLock<Wfc> = OnceLock::new();
    WFC.get_or_init(|| Wfc::learn(CIRCUIT, 2))
}

impl Pattern {
    pub const ALL: [Pattern; 8] = [
        Pattern::Random,
        Pattern::Shapes,
        Pattern::Blobs,
        Pattern::Caves,
        Pattern::Truchet,
        Pattern::Mirror,
        Pattern::Pipes,
        Pattern::Circuit,
    ];

    /// Whether drawing this pattern at `n` by `n` finds `tier` often enough to offer it.
    ///
    /// A level is offered where at least one draw in two thousand grades as
    /// it, which a debug build finds in well under a second. The exceptions
    /// were measured over 20,000 draws of each: the smooth pictures are rarely
    /// medium, since what sliding cannot settle in them usually takes a
    /// supposition, and Truchet tiles almost never are.
    pub fn offers(self, n: usize, tier: Tier) -> bool {
        use Pattern::*;
        use Tier::*;
        !matches!(
            (self, n, tier),
            (Shapes, 5, Expert)
                | (Blobs, _, Medium)
                | (Blobs, 10, Expert)
                | (Caves, 5, Medium | Expert)
                | (Truchet, 10, Medium)
                | (Pipes, 5, Expert)
        )
    }

    /// An `n` by `n` grid, where `density` is used by the patterns made of independent cells.
    pub fn draw(self, n: usize, density: f64, rng: &mut impl Rng) -> Grid {
        match self {
            Pattern::Random => (0..n).map(|_| (0..n).map(|_| rng.random_bool(density)).collect()).collect(),
            Pattern::Shapes => shapes(n, rng),
            Pattern::Blobs => blobs(n, rng),
            Pattern::Caves => caves(n, rng),
            Pattern::Truchet => truchet(n, rng),
            Pattern::Mirror => mirror(n, density, rng),
            Pattern::Pipes => pipes().draw(n, rng),
            Pattern::Circuit => circuit().draw(n, rng),
        }
    }
}

fn caves(n: usize, rng: &mut impl Rng) -> Grid {
    let density = rng.random_range(0.45..0.6);
    let mut g: Grid = (0..n).map(|_| (0..n).map(|_| rng.random_bool(density)).collect()).collect();
    for _ in 0..rng.random_range(1..4) {
        let before = g.clone();
        for (y, row) in g.iter_mut().enumerate() {
            for (x, cell) in row.iter_mut().enumerate() {
                // Beyond the edge counts as empty, so caves open onto it
                // rather than walling it.
                let filled = (y.saturating_sub(1)..(y + 2).min(n))
                    .flat_map(|yy| (x.saturating_sub(1)..(x + 2).min(n)).map(move |xx| (yy, xx)))
                    .filter(|&(yy, xx)| (yy, xx) != (y, x) && before[yy][xx])
                    .count();
                if filled >= 5 {
                    *cell = true;
                } else if filled <= 2 {
                    *cell = false;
                }
            }
        }
    }
    g
}

fn truchet(n: usize, rng: &mut impl Rng) -> Grid {
    const MOTIFS: [[[bool; 2]; 2]; 3] = [
        [[true, false], [false, true]],
        [[true, true], [true, false]],
        [[true, false], [false, false]],
    ];
    let motif = MOTIFS[rng.random_range(0..MOTIFS.len())];
    let mut g = vec![vec![false; n]; n];
    // Tiles cover an odd board's last row and column with their first half.
    for ty in 0..n.div_ceil(2) {
        for tx in 0..n.div_ceil(2) {
            let turn = rng.random_range(0..4);
            for v in 0..2 {
                for u in 0..2 {
                    let (y, x) = (ty * 2 + v, tx * 2 + u);
                    if y < n && x < n {
                        let (a, b) = match turn {
                            0 => (v, u),
                            1 => (1 - u, v),
                            2 => (1 - v, 1 - u),
                            _ => (u, 1 - v),
                        };
                        g[y][x] = motif[a][b];
                    }
                }
            }
        }
    }
    g
}

fn mirror(n: usize, density: f64, rng: &mut impl Rng) -> Grid {
    let mut g: Grid = (0..n)
        .map(|_| {
            let half: Vec<bool> = (0..n.div_ceil(2)).map(|_| rng.random_bool(density)).collect();
            // An odd row's middle cell is its own reflection.
            half.iter().chain(half.iter().rev().skip(n % 2)).copied().collect()
        })
        .collect();
    if rng.random_bool(0.5) {
        // Turned half around instead: the bottom half is the top, rotated.
        for y in n.div_ceil(2)..n {
            g[y] = g[n - 1 - y].iter().rev().copied().collect();
        }
    }
    // Three to six changes at 10x10, and in proportion to the side.
    for _ in 0..rng.random_range(n * 3 / 10..=n * 6 / 10) {
        let (y, x) = (rng.random_range(0..n), rng.random_range(0..n));
        g[y][x] = !g[y][x];
    }
    g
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
    fn a_mirror_is_symmetric_but_for_a_few_cells() {
        let mut rng = Pcg64::seed_from_u64(2);
        for n in [5, 10] {
            for _ in 0..100 {
                let g = Pattern::Mirror.draw(n, 0.5, &mut rng);
                let off = |f: &dyn Fn(usize, usize) -> bool| (0..n).flat_map(|y| (0..n).map(move |x| (y, x))).filter(|&(y, x)| !f(y, x)).count();
                let mirrored = off(&|y, x| g[y][x] == g[y][n - 1 - x]);
                let turned = off(&|y, x| g[y][x] == g[n - 1 - y][n - 1 - x]);
                // Each changed cell spoils itself and its partner.
                assert!(mirrored.min(turned) <= 2 * n * 6 / 10, "{g:?}");
            }
        }
    }

    #[test]
    fn truchet_tiles_are_turns_of_one_motif() {
        let mut rng = Pcg64::seed_from_u64(4);
        for _ in 0..100 {
            let g = Pattern::Truchet.draw(10, 0.5, &mut rng);
            let tiles: Vec<usize> =
                (0..25).map(|t| (0..4).filter(|&i| g[t / 5 * 2 + i / 2][t % 5 * 2 + i % 2]).count()).collect();
            assert!(tiles.iter().all(|&k| k == tiles[0]), "{g:?}");
        }
    }
}
