//! What changed between two texts, as one range replaced: what an editor
//! tells a copy of its text held elsewhere, and makes of a change to it.

use std::ops::Range;

use fairlightui_buffer::Rope;

/// The bytes of `a` that differ from `b`, and what `b` has there instead,
/// or `None` if they are the same: as little as the two do not share at
/// their starts and ends, on char boundaries.
///
/// O(n) in the bytes they share: for texts of the size an edit is
/// checked against by hand, not a million lines.
pub fn changed(a: &Rope, b: &Rope) -> Option<(Range<usize>, Range<usize>)> {
    let bytes = |r: &Rope| r.chunks().flat_map(str::bytes).collect::<Vec<u8>>();
    let (x, y) = (bytes(a), bytes(b));
    if x == y {
        return None;
    }
    let mut start = x.iter().zip(&y).take_while(|(p, q)| p == q).count();
    while !a.is_char_boundary(start) {
        start -= 1;
    }
    let most = x.len().min(y.len()) - start;
    let mut end = x.iter().rev().zip(y.iter().rev()).take(most).take_while(|(p, q)| p == q).count();
    while !a.is_char_boundary(x.len() - end) {
        end -= 1;
    }
    Some((start..x.len() - end, start..y.len() - end))
}

/// The changes that make `a` into `b`, in order and apart: the lines they
/// do not share, by the least that differ (Myers's diff), each cut down to
/// the chars that differ, as ranges of `a` and what `b` has there instead.
///
/// So two changes far apart are two, and what lies between them is not
/// touched: what a change made elsewhere is made as, so a caret between
/// them stays where it was. O((n + m) d) in lines and lines changed.
pub fn changes(a: &str, b: &str) -> Vec<(Range<usize>, Range<usize>)> {
    fn lines(s: &str) -> Vec<&str> {
        s.split_inclusive('\n').collect()
    }
    let (x, y) = (lines(a), lines(b));
    let starts = |l: &[&str]| {
        let mut out = vec![0];
        for l in l {
            out.push(out.last().copied().unwrap_or(0) + l.len());
        }
        out
    };
    let (sx, sy) = (starts(&x), starts(&y));
    myers(&x, &y)
        .into_iter()
        .filter_map(|(lx, ly)| {
            let (ra, rb) = (sx[lx.start]..sx[lx.end], sy[ly.start]..sy[ly.end]);
            let (p, q) = (&a[ra.clone()], &b[rb.clone()]);
            let (cut, made) = changed(&Rope::from(p), &Rope::from(q))?;
            Some((ra.start + cut.start..ra.start + cut.end, rb.start + made.start..rb.start + made.end))
        })
        .collect()
}

/// The runs of lines of `a` and of `b` that differ, in order, by the
/// shortest edit script between them.
fn myers(a: &[&str], b: &[&str]) -> Vec<(Range<usize>, Range<usize>)> {
    let (n, m) = (a.len() as isize, b.len() as isize);
    let off = n + m + 1;
    let mut v = vec![0isize; 2 * off as usize + 1];
    let mut trace = Vec::new();
    'search: for d in 0..=n + m {
        trace.push(v.clone());
        for k in (-d..=d).step_by(2) {
            let i = (k + off) as usize;
            let mut x = if k == -d || (k != d && v[i - 1] < v[i + 1]) { v[i + 1] } else { v[i - 1] + 1 };
            let mut y = x - k;
            while x < n && y < m && a[x as usize] == b[y as usize] {
                x += 1;
                y += 1;
            }
            v[i] = x;
            if x >= n && y >= m {
                break 'search;
            }
        }
    }
    // Back from the end, a line inserted or deleted at a time, joining
    // those with no shared line between them.
    let mut runs: Vec<(Range<usize>, Range<usize>)> = Vec::new();
    let (mut x, mut y) = (n, m);
    for (d, v) in trace.iter().enumerate().skip(1).rev() {
        let d = d as isize;
        let k = x - y;
        let back = if k == -d || (k != d && v[(k - 1 + off) as usize] < v[(k + 1 + off) as usize]) { k + 1 } else { k - 1 };
        let px = v[(back + off) as usize];
        let py = px - back;
        while x > px && y > py {
            x -= 1;
            y -= 1;
        }
        let (ex, ey) = (x as usize, y as usize);
        (x, y) = (px, py);
        let (sx, sy) = (x as usize, y as usize);
        match runs.last_mut() {
            Some((ra, rb)) if ra.start == ex && rb.start == ey => {
                ra.start = sx;
                rb.start = sy;
            }
            _ => runs.push((sx..ex, sy..ey)),
        }
    }
    runs.reverse();
    runs
}

#[cfg(test)]
mod tests {
    use super::*;
    use rmx::proptest::prelude::*;

    fn text() -> impl Strategy<Value = String> {
        prop::collection::vec(prop::sample::select(vec!["a", "b", "é", "😀", "\n", "aa"]), 0..20).prop_map(|v| v.concat())
    }

    #[test]
    fn a_change_is_what_the_two_do_not_share() {
        let r = |s: &str| Rope::from(s);
        assert_eq!(changed(&r("abc"), &r("abc")), None);
        assert_eq!(changed(&r("abc"), &r("axc")), Some((1..2, 1..2)));
        assert_eq!(changed(&r("aa"), &r("aaa")), Some((2..2, 2..3)));
        // Two chars that share a first byte are replaced whole.
        assert_eq!(changed(&r("é"), &r("è")), Some((0..2, 0..2)));
    }

    #[test]
    fn changes_far_apart_are_two() {
        let a = "one\ntwo\nthree\nfour\nfive\n";
        let b = "zero\none\ntwo\nthree\nfour\nfivE\n";
        assert_eq!(changes(a, b), [(0..0, 0..5), (22..23, 27..28)]);
        assert_eq!(changes(a, a), []);
        assert_eq!(changes("", "x"), [(0..0, 0..1)]);
    }

    /// Lines from a few, so that texts share some.
    fn lines() -> impl Strategy<Value = String> {
        prop::collection::vec(prop::sample::select(vec!["a\n", "b\n", "ab\n", "é\n", "a", "\n"]), 0..12).prop_map(|v| v.concat())
    }

    proptest! {
        #[test]
        fn the_changes_made_to_one_are_the_other(a in lines(), b in lines()) {
            let found = changes(&a, &b);
            let mut made = a.clone();
            for (x, y) in found.iter().rev() {
                made.replace_range(x.clone(), &b[y.clone()]);
            }
            prop_assert_eq!(&made, &b);
            for pair in found.windows(2) {
                prop_assert!(pair[0].0.end <= pair[1].0.start && pair[0].1.end <= pair[1].1.start, "{:?} in order", pair);
            }
            // The lines changed are the fewest that can be: what the two
            // do not share of a longest run of lines in common.
            let (x, y): (Vec<&str>, Vec<&str>) = (a.split_inclusive('\n').collect(), b.split_inclusive('\n').collect());
            let mut lcs = vec![vec![0usize; y.len() + 1]; x.len() + 1];
            for i in (0..x.len()).rev() {
                for j in (0..y.len()).rev() {
                    lcs[i][j] = if x[i] == y[j] { lcs[i + 1][j + 1] + 1 } else { lcs[i + 1][j].max(lcs[i][j + 1]) };
                }
            }
            let runs = myers(&x, &y);
            let touched: usize = runs.iter().map(|(p, q)| p.len() + q.len()).sum();
            prop_assert_eq!(touched, x.len() + y.len() - 2 * lcs[0][0]);
            for (p, q) in &runs {
                prop_assert!(!p.is_empty() || !q.is_empty());
            }
        }

        #[test]
        fn the_change_made_to_one_is_the_other(a in text(), b in text()) {
            let (ra, rb) = (Rope::from(a.as_str()), Rope::from(b.as_str()));
            match changed(&ra, &rb) {
                None => prop_assert_eq!(&a, &b),
                Some((x, y)) => {
                    let mut made = a.clone();
                    made.replace_range(x.clone(), &b[y.clone()]);
                    prop_assert_eq!(&made, &b);
                    // As little as can be: where both sides have text, they
                    // differ in their first char and in their last.
                    let (p, q) = (&a[x.clone()], &b[y.clone()]);
                    if !p.is_empty() && !q.is_empty() {
                        prop_assert_ne!(p.chars().next(), q.chars().next());
                        prop_assert_ne!(p.chars().last(), q.chars().last());
                    }
                }
            }
        }
    }
}
