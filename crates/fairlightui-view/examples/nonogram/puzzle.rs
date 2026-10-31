//! Generating nonograms that logic alone can solve.
//!
//! A random grid's clues usually admit more than one picture, or one picture
//! that only guessing reaches. So a grid is kept only if the line solver
//! settles every cell, which proves both that the answer is unique and that a
//! player never has to guess. At 10x10 a candidate costs microseconds, and
//! rejection is cheap enough that nothing smarter is needed.

use rmx::rand::Rng;
use rmx::rand::RngExt as _;

/// The fraction of cells filled in a candidate.
///
/// Sparse grids have short clues that pin little down, so most are rejected;
/// dense ones solve easily but play as a chore of filling. A little over half
/// is where the puzzles are both accepted and interesting.
const DENSITY: f64 = 0.58;

/// A square grid, row-major. Its size is its length.
pub type Grid = Vec<Vec<bool>>;

pub struct Puzzle {
    pub solution: Grid,
    pub rows: Vec<Vec<u8>>,
    pub cols: Vec<Vec<u8>>,
}

impl Puzzle {
    /// An `n` by `n` puzzle with exactly one solution, reachable line by line.
    pub fn generate(n: usize, rng: &mut impl Rng) -> Puzzle {
        loop {
            let solution = (0..n).map(|_| (0..n).map(|_| rng.random_bool(DENSITY)).collect()).collect();
            let p = Puzzle::from_solution(solution);
            if solve(&p.rows, &p.cols).is_some() {
                return p;
            }
        }
    }

    pub fn from_solution(solution: Grid) -> Puzzle {
        let n = solution.len();
        let rows = (0..n).map(|r| clue(&row(&solution, r))).collect();
        let cols = (0..n).map(|c| clue(&col(&solution, c))).collect();
        Puzzle { solution, rows, cols }
    }

    pub fn size(&self) -> usize {
        self.solution.len()
    }
}

pub fn row(g: &Grid, r: usize) -> Vec<bool> {
    g[r].clone()
}

pub fn col(g: &Grid, c: usize) -> Vec<bool> {
    g.iter().map(|row| row[c]).collect()
}

/// The lengths of the runs of filled cells, in order.
pub fn clue(line: &[bool]) -> Vec<u8> {
    line.split(|filled| !filled).filter(|run| !run.is_empty()).map(|run| run.len() as u8).collect()
}

/// Solve by line logic alone, or `None` if it stalls before every cell is known.
pub fn solve(rows: &[Vec<u8>], cols: &[Vec<u8>]) -> Option<Grid> {
    let n = rows.len();
    let mut g = vec![vec![None; n]; n];
    loop {
        let mut progress = false;
        for r in 0..n {
            let next = deduce(&rows[r], &g[r])?;
            progress |= next != g[r];
            g[r] = next;
        }
        for c in 0..n {
            let line: Vec<Option<bool>> = g.iter().map(|row| row[c]).collect();
            let next = deduce(&cols[c], &line)?;
            progress |= next != line;
            for (row, cell) in g.iter_mut().zip(next) {
                row[c] = cell;
            }
        }
        if !progress {
            break;
        }
    }
    g.into_iter().map(|row| row.into_iter().collect()).collect()
}

/// Everything a single line's clue and known cells force.
///
/// Enumerates every placement of the runs that agrees with what is known, and
/// keeps the cells on which all of them agree. `None` if no placement fits,
/// which a consistent puzzle never reaches.
fn deduce(clue: &[u8], known: &[Option<bool>]) -> Option<Vec<Option<bool>>> {
    let mut agreed: Option<Vec<Option<bool>>> = None;
    let mut line = vec![false; known.len()];
    place(clue, 0, known, &mut line, &mut |l| {
        let a = agreed.get_or_insert_with(|| l.iter().map(|&c| Some(c)).collect());
        for (a, &c) in a.iter_mut().zip(l) {
            if *a != Some(c) {
                *a = None;
            }
        }
    });
    let agreed = agreed?;
    Some(known.iter().zip(agreed).map(|(k, a)| k.or(a)).collect())
}

/// Place `runs` from `start` onward, calling `found` with each complete line.
fn place(
    runs: &[u8],
    start: usize,
    known: &[Option<bool>],
    line: &mut [bool],
    found: &mut impl FnMut(&[bool]),
) {
    let n = known.len();
    let Some((&run, rest)) = runs.split_first() else {
        if (start..n).all(|i| known[i] != Some(true)) {
            found(line);
        }
        return;
    };
    let run = run as usize;
    let tail: usize = rest.iter().map(|&r| r as usize + 1).sum();
    let mut at = start;
    while at + run + tail <= n {
        // The gap before the run is empty, so a known filled cell there means
        // every later start leaves it uncovered too.
        if at > start && known[at - 1] == Some(true) {
            return;
        }
        let fits = (at..at + run).all(|i| known[i] != Some(false))
            && (at + run == n || known[at + run] != Some(true));
        if fits {
            line[at..at + run].fill(true);
            place(rest, (at + run + 1).min(n), known, line, found);
            line[at..at + run].fill(false);
        }
        at += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rmx::rand::SeedableRng as _;
    use rmx::rand_pcg::Pcg64;

    #[test]
    fn clues_are_run_lengths() {
        let line = [true, true, false, true, false, false, true, true, true, false];
        assert_eq!(clue(&line), vec![2, 1, 3]);
        assert_eq!(clue(&[false; 10]), Vec::<u8>::new());
        assert_eq!(clue(&[true; 10]), vec![10]);
    }

    #[test]
    fn a_full_run_is_forced() {
        let out = deduce(&[10], &[None; 10]).unwrap();
        assert!(out.iter().all(|c| *c == Some(true)));
    }

    #[test]
    fn overlap_is_forced() {
        // A run of 7 in 10 always covers cells 3 through 6.
        let out = deduce(&[7], &[None; 10]).unwrap();
        for (i, c) in out.iter().enumerate() {
            assert_eq!(*c, if (3..7).contains(&i) { Some(true) } else { None }, "cell {i}");
        }
    }

    #[test]
    fn an_empty_clue_clears_the_line() {
        let out = deduce(&[], &[None; 10]).unwrap();
        assert!(out.iter().all(|c| *c == Some(false)));
    }

    #[test]
    fn a_contradiction_is_none() {
        let mut known = [None; 10];
        known[0] = Some(true);
        known[2] = Some(true);
        assert!(deduce(&[1], &known).is_none());
    }

    #[test]
    fn generated_puzzles_solve_to_their_solution() {
        let mut rng = Pcg64::seed_from_u64(7);
        for n in [5, 10] {
            for _ in 0..50 {
                let p = Puzzle::generate(n, &mut rng);
                assert_eq!(p.size(), n);
                assert_eq!(solve(&p.rows, &p.cols), Some(p.solution));
            }
        }
    }

    #[test]
    fn an_ambiguous_grid_is_refused() {
        // Two diagonal cells have the same clues as the other diagonal.
        let mut g = vec![vec![false; 5]; 5];
        g[0][0] = true;
        g[1][1] = true;
        let p = Puzzle::from_solution(g);
        assert!(solve(&p.rows, &p.cols).is_none());
    }
}
