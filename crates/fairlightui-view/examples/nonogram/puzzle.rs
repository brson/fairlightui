//! Generating nonograms with one answer, graded by how hard it is to reach.
//!
//! A random grid's clues often admit more than one picture. The solver here
//! works the way a player does, reaching for the weakest technique that makes
//! progress, so solving a grid both proves its answer unique and grades it by
//! the strongest technique it needed. Generation is rejection: grids drawn
//! from a `Pattern` until one grades as asked.
//!
//! Most grids of any pattern are easy. At 10x10, around one in sixty is medium and one
//! in thirty hard, and so is expert, which at 10x10 means a hard puzzle that
//! keeps on stalling rather than one that needs anything deeper: among many
//! thousands of random grids, none needed more than single suppositions. A
//! hard candidate costs about two milliseconds to grade in a release build.

use rmx::rand::Rng;

use crate::pattern::Pattern;

/// Suppositions an expert puzzle of `n` by `n` needs, at the least.
///
/// Four at 10x10, and in proportion to the side. A smaller board has fewer
/// places to get stuck, and a 5x5 picture that needs four is so rare that
/// drawing one takes seconds.
fn expert_suppositions(n: usize) -> usize {
    n * 2 / 5
}

/// A square grid, row-major. Its size is its length.
pub type Grid = Vec<Vec<bool>>;

pub struct Puzzle {
    pub solution: Grid,
    pub rows: Vec<Vec<u8>>,
    pub cols: Vec<Vec<u8>>,
}

impl Puzzle {
    /// An `n` by `n` puzzle drawn from `pattern`, with exactly one solution, graded `tier`.
    pub fn generate(n: usize, tier: Tier, pattern: Pattern, rng: &mut impl Rng) -> Puzzle {
        assert!(pattern.offers(n, tier), "{pattern:?} is not offered at {tier:?} on {n}x{n}");
        loop {
            let p = Puzzle::from_solution(pattern.draw(n, tier.density(), rng));
            // Most sparse candidates are ambiguous, and searching shows that
            // far sooner than probing does.
            if tier >= Tier::Hard && !unique(&p.rows, &p.cols) {
                continue;
            }
            if grade(&p.rows, &p.cols, tier).is_some_and(|(_, t)| t == tier) {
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

/// How much reasoning a puzzle asks for, named by the strongest technique it needs.
///
/// Every tier has exactly one solution. The solver always reaches for the
/// weakest technique that makes progress, so a puzzle is graded by the
/// hardest step that nothing weaker could have taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tier {
    /// Each line alone, by where its runs can slide: whatever a run covers
    /// both packed to the left and packed to the right is filled.
    Easy,
    /// Each line alone, by every way its runs fit what is known.
    Medium,
    /// Supposing one cell and following the lines to a contradiction, a few
    /// times over.
    Hard,
    /// Supposing at least `expert_suppositions` times, or reasoning beyond
    /// single suppositions altogether.
    Expert,
}

impl Tier {
    pub const ALL: [Tier; 4] = [Tier::Easy, Tier::Medium, Tier::Hard, Tier::Expert];

    /// The fraction of cells to fill in a random candidate, where this tier is most common.
    ///
    /// Sparse grids have short clues that pin little down, so they are harder
    /// when they are unique at all; dense ones are almost always easy.
    fn density(self) -> f64 {
        match self {
            Tier::Easy => 0.58,
            Tier::Medium => 0.5,
            Tier::Hard | Tier::Expert => 0.4,
        }
    }
}

/// A grid being solved, where `None` is a cell not yet known.
type Board = Vec<Vec<Option<bool>>>;

/// What a line's clue and known cells force, or `None` on a contradiction.
type Rule = fn(&[u8], &[Option<bool>]) -> Option<Vec<Option<bool>>>;

/// Whether the clues have exactly one answer.
pub fn unique(rows: &[Vec<u8>], cols: &[Vec<u8>]) -> bool {
    let mut found = Vec::new();
    Solver { rows, cols }.search(vec![vec![None; rows.len()]; rows.len()], &mut found);
    found.len() == 1
}

/// Solve, and say how hard that was.
///
/// `None` if the clues have more than one answer, or once the puzzle proves
/// harder than `ceiling`.
pub fn grade(rows: &[Vec<u8>], cols: &[Vec<u8>], ceiling: Tier) -> Option<(Grid, Tier)> {
    let s = Solver { rows, cols };
    let n = rows.len();
    let mut b = vec![vec![None; n]; n];
    let mut tier = Tier::Easy;
    let mut suppositions = 0;
    loop {
        s.settle(&mut b, slide)?;
        if solved(&b) {
            if suppositions >= expert_suppositions(n) {
                tier = Tier::Expert;
            }
            return Some((known(b), tier));
        }
        if ceiling == Tier::Easy {
            return None;
        }
        if s.sweep(&mut b, deduce)? {
            tier = tier.max(Tier::Medium);
        } else if ceiling == Tier::Medium {
            return None;
        } else if s.probe(&mut b) {
            tier = tier.max(Tier::Hard);
            suppositions += 1;
            if ceiling == Tier::Hard && suppositions >= expert_suppositions(n) {
                return None;
            }
        } else if ceiling == Tier::Hard {
            return None;
        } else {
            let mut found = Vec::new();
            s.search(b, &mut found);
            return match <[Board; 1]>::try_from(found) {
                Ok([b]) => Some((known(b), Tier::Expert)),
                Err(_) => None,
            };
        }
    }
}

struct Solver<'a> {
    rows: &'a [Vec<u8>],
    cols: &'a [Vec<u8>],
}

impl Solver<'_> {
    /// Apply `rule` to every row and then every column, and say whether anything changed.
    fn sweep(&self, b: &mut Board, rule: Rule) -> Option<bool> {
        let mut progress = false;
        for (r, clue) in self.rows.iter().enumerate() {
            let next = rule(clue, &b[r])?;
            progress |= next != b[r];
            b[r] = next;
        }
        for (c, clue) in self.cols.iter().enumerate() {
            let line: Vec<Option<bool>> = b.iter().map(|row| row[c]).collect();
            let next = rule(clue, &line)?;
            progress |= next != line;
            for (row, cell) in b.iter_mut().zip(next) {
                row[c] = cell;
            }
        }
        Some(progress)
    }

    /// Sweep with `rule` until it stops changing anything.
    fn settle(&self, b: &mut Board, rule: Rule) -> Option<()> {
        while self.sweep(b, rule)? {}
        Some(())
    }

    /// Settle the first unknown cell whose opposite line logic refutes, and say whether there was one.
    ///
    /// One at a time, because each is a supposition a player makes, and
    /// counting them grades the puzzle.
    fn probe(&self, b: &mut Board) -> bool {
        let n = b.len();
        for r in 0..n {
            for c in 0..n {
                if b[r][c].is_some() {
                    continue;
                }
                for v in [true, false] {
                    let mut trial = b.clone();
                    trial[r][c] = Some(v);
                    if self.settle(&mut trial, deduce).is_none() {
                        b[r][c] = Some(!v);
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Collect complete solutions extending `b`, stopping once there are two.
    fn search(&self, mut b: Board, found: &mut Vec<Board>) {
        if found.len() >= 2 || self.settle(&mut b, deduce).is_none() {
            return;
        }
        let unknown = b.iter().enumerate().find_map(|(r, row)| row.iter().position(Option::is_none).map(|c| (r, c)));
        let Some((r, c)) = unknown else {
            found.push(b);
            return;
        };
        for v in [true, false] {
            let mut trial = b.clone();
            trial[r][c] = Some(v);
            self.search(trial, found);
        }
    }
}

fn solved(b: &Board) -> bool {
    b.iter().flatten().all(Option::is_some)
}

fn known(b: Board) -> Grid {
    b.into_iter().map(|row| row.into_iter().map(|c| c.expect("the board is solved")).collect()).collect()
}

/// What sliding each run between its leftmost and rightmost packing forces.
///
/// A run covers the cells where its two extremes overlap, and no run can
/// reach a cell outside every run's span. This is the reasoning a player
/// does first, and it is weaker than `deduce`, which considers every
/// placement at once.
fn slide(clue: &[u8], known: &[Option<bool>]) -> Option<Vec<Option<bool>>> {
    let n = known.len();
    let left = leftmost(clue, known)?;
    let flipped: Vec<_> = known.iter().rev().copied().collect();
    let runs: Vec<_> = clue.iter().rev().copied().collect();
    let right: Vec<usize> = leftmost(&runs, &flipped)?
        .into_iter()
        .rev()
        .zip(clue)
        .map(|(at, &run)| n - at - run as usize)
        .collect();
    let mut out = known.to_vec();
    let mut reachable = vec![false; n];
    for ((&l, &r), &run) in left.iter().zip(&right).zip(clue) {
        let run = run as usize;
        reachable[l..r + run].fill(true);
        for cell in out.iter_mut().take(l + run).skip(r) {
            *cell = Some(true);
        }
    }
    for (cell, reachable) in out.iter_mut().zip(reachable) {
        if !reachable {
            *cell = Some(false);
        }
    }
    Some(out)
}

/// The start of each run in the placement that packs every run furthest left.
fn leftmost(clue: &[u8], known: &[Option<bool>]) -> Option<Vec<usize>> {
    let mut starts = Vec::new();
    first(clue, 0, known, &mut starts).then_some(starts)
}

/// Place `runs` from `start` onward at their earliest fit, pushing their starts.
fn first(runs: &[u8], start: usize, known: &[Option<bool>], starts: &mut Vec<usize>) -> bool {
    let n = known.len();
    let Some((&run, rest)) = runs.split_first() else {
        return (start..n).all(|i| known[i] != Some(true));
    };
    let run = run as usize;
    let tail: usize = rest.iter().map(|&r| r as usize + 1).sum();
    let mut at = start;
    while at + run + tail <= n {
        if at > start && known[at - 1] == Some(true) {
            return false;
        }
        let fits = (at..at + run).all(|i| known[i] != Some(false)) && (at + run == n || known[at + run] != Some(true));
        if fits {
            starts.push(at);
            if first(rest, (at + run + 1).min(n), known, starts) {
                return true;
            }
            starts.pop();
        }
        at += 1;
    }
    false
}

/// Everything a single line's clue and known cells force.
///
/// Enumerates every placement of the runs that agrees with what is known, and
/// keeps the cells on which all of them agree. `None` if no placement fits.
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
    use rmx::rand::RngExt as _;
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
    fn generated_puzzles_grade_as_asked_and_solve_to_their_solution() {
        let mut rng = Pcg64::seed_from_u64(7);
        for n in [5, 10] {
            for tier in Tier::ALL {
                for pattern in Pattern::ALL.into_iter().filter(|p| p.offers(n, tier)) {
                    let p = Puzzle::generate(n, tier, pattern, &mut rng);
                    assert_eq!(p.size(), n);
                    let graded = grade(&p.rows, &p.cols, Tier::Expert);
                    assert_eq!(graded, Some((p.solution, tier)), "{n}x{n} {tier:?} {pattern:?}");
                }
            }
        }
    }

    #[test]
    fn sliding_is_sound_and_no_stronger_than_every_placement() {
        let mut rng = Pcg64::seed_from_u64(3);
        let mut weaker = 0;
        for _ in 0..2000 {
            let line: Vec<bool> = (0..10).map(|_| rng.random_bool(0.5)).collect();
            let known: Vec<Option<bool>> = line.iter().map(|&c| rng.random_bool(0.3).then_some(c)).collect();
            let clue = clue(&line);
            let slid = slide(&clue, &known).unwrap();
            let all = deduce(&clue, &known).unwrap();
            for ((s, a), &truth) in slid.iter().zip(&all).zip(&line) {
                assert!(s.is_none_or(|s| s == truth), "{clue:?} {known:?}");
                assert!(s.is_none() || s == a);
            }
            weaker += (slid != all) as usize;
        }
        assert!(weaker > 0, "sliding should miss something that every placement finds");
    }

    #[test]
    fn sliding_finds_the_overlap() {
        let out = slide(&[7], &[None; 10]).unwrap();
        assert_eq!(out, deduce(&[7], &[None; 10]).unwrap());
    }

    #[test]
    fn an_ambiguous_grid_is_refused() {
        // Two diagonal cells have the same clues as the other diagonal.
        let mut g = vec![vec![false; 5]; 5];
        g[0][0] = true;
        g[1][1] = true;
        let p = Puzzle::from_solution(g);
        assert!(grade(&p.rows, &p.cols, Tier::Expert).is_none());
    }
}
