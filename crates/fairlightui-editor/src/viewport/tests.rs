//! The viewport against what a view is: lines that overlap it, a place that
//! stays with its text through edits elsewhere, and a scrollbar that says
//! where it is.

use super::*;
use fairlightui_buffer::Buffer;
use rmx::proptest::prelude::*;

const LINE: f32 = 16.0;

/// Lines of the text, each named once, so a line can be told by its text.
fn lines(n: usize) -> String {
    (0..n).map(|i| format!("L{i}")).collect::<Vec<_>>().join("\n")
}

/// The text of line `row`, without the `x`s appended to it.
fn name(s: &Snapshot, row: usize) -> String {
    let r = s.text().line_range(row);
    s.text().slice(r).to_string().trim_end_matches('x').to_string()
}

fn start(s: &Snapshot, row: usize) -> usize {
    s.text().point_to_offset(Point { row, column: 0 })
}

#[test]
fn a_view_scrolls_within_its_text() {
    let b = Buffer::new(&lines(100));
    let mut v = Viewport::new(LINE, 100.0);
    assert_eq!(v.y(&b), 0.0);
    assert_eq!(v.rows(&b), 0..7);
    assert_eq!(v.first_top(&b), 0.0);

    v.scroll_by(&b, 20.0);
    assert_eq!(v.y(&b), 20.0);
    assert_eq!(v.rows(&b), 1..8);
    assert_eq!(v.first_top(&b), -4.0);

    v.scroll_by(&b, -100.0);
    assert_eq!(v.y(&b), 0.0);
    v.scroll_by(&b, 1e9);
    assert_eq!(v.y(&b), 1500.0);
    assert_eq!(v.rows(&b), 93..100);
    assert_eq!(v.fraction(&b), 1.0);

    // Text that fits does not scroll.
    let short = Buffer::new(&lines(3));
    let mut v = Viewport::new(LINE, 100.0);
    v.scroll_by(&short, 10.0);
    assert_eq!((v.y(&short), v.rows(&short), v.fraction(&short), v.shown(&short)), (0.0, 0..3, 0.0, 1.0));
}

#[test]
fn a_view_stays_with_its_text_through_edits_above_it() {
    let mut b = Buffer::new(&lines(100));
    let mut v = Viewport::new(LINE, 100.0);
    v.scroll_to(&b, 50.0 * 16.0 + 5.0);
    b.insert(0, "new\nlines\n");
    assert_eq!(v.rows(&b).start, 52);
    assert_eq!(name(&b, 52), "L50");
    assert_eq!(v.first_top(&b), -5.0);
    b.delete(0..start(&b, 12));
    assert_eq!(name(&b, v.rows(&b).start), "L50");
    b.undo();
    assert_eq!(name(&b, v.rows(&b).start), "L50");

    // Text under the view deleted leaves it at the end of what is left.
    b.delete(start(&b, 20)..b.len());
    assert_eq!(v.y(&b), v.max_y(&b));
}

#[derive(Clone, Debug)]
enum Op {
    /// A new line before line `.0`.
    Insert(usize),
    /// Lines `.0` to `.0 + .1`, not the last.
    Delete(usize, usize),
    /// An `x` at the end of line `.0`.
    Append(usize),
    Scroll(f64),
    Fraction(f32),
    Height(f32),
    Reveal(usize),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        any::<usize>().prop_map(Op::Insert),
        (any::<usize>(), 1..20usize).prop_map(|(a, n)| Op::Delete(a, n)),
        any::<usize>().prop_map(Op::Append),
        (-2000.0..2000.0f64).prop_map(Op::Scroll),
        (0.0..=1.0f32).prop_map(Op::Fraction),
        (0.0..400.0f32).prop_map(Op::Height),
        any::<usize>().prop_map(Op::Reveal),
    ]
}

/// What a view says agrees with what it is.
fn check(v: &Viewport, s: &Snapshot) {
    let (y, h, line) = (v.y(s), v.height, v.line);
    let count = s.text().line_count();
    assert!((0.0..=v.max_y(s)).contains(&y), "{y} within the text");

    // The rows are those that overlap the view, and there are some unless
    // the view has no height.
    let overlaps = |row: usize| (row as f64) * line < y + h && (row as f64 + 1.0) * line > y;
    let rows = v.rows(s);
    assert!(rows.end <= count);
    assert!(rows.clone().all(overlaps), "{rows:?} in view at {y} of {h}");
    assert!(rows.start == 0 || !overlaps(rows.start - 1));
    assert!(rows.end == count || !overlaps(rows.end));
    assert!(h == 0.0 || !rows.is_empty());

    let top = v.first_top(s);
    assert!(top <= 0.0 && top > -v.line());
    assert!((f64::from(top) + y - rows.start as f64 * line).abs() < 1e-6);

    // The scrollbar says where the view is, as nearly as an `f32` can.
    let mut w = v.clone();
    w.set_fraction(s, v.fraction(s));
    assert!((w.y(s) - y).abs() <= v.max_y(s) * 1e-6, "{} for {y}", w.y(s));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn a_view_is_where_it_says(n in 1..200usize, ops in prop::collection::vec(op(), 1..60)) {
        let mut b = Buffer::new(&lines(n));
        let mut v = Viewport::new(LINE, 100.0);
        let mut made = n;
        for op in ops {
            let count = b.text().line_count();
            // Where the view was, and the edit made, if any.
            let row = b.text().offset_to_point(b.offset_of(&v.top)).row;
            let (named, into, at) = (name(&b, row), v.into, start(&b, row));
            let edited = match op {
                Op::Insert(r) => {
                    let p = start(&b, r % count);
                    b.insert(p, &format!("L{made}\n"));
                    made += 1;
                    Some(p..p)
                }
                Op::Delete(r, k) => {
                    let r = r % count;
                    let end = (r + k).min(count - 1);
                    let range = start(&b, r)..start(&b, end);
                    b.delete(range.clone());
                    Some(range)
                }
                Op::Append(r) => {
                    let p = b.text().line_range(r % count).end;
                    b.insert(p, "x");
                    Some(p..p)
                }
                Op::Scroll(dy) => {
                    let y = v.y(&b);
                    v.scroll_by(&b, dy);
                    prop_assert_eq!(v.y(&b), (y + dy).clamp(0.0, v.max_y(&b)));
                    None
                }
                Op::Fraction(f) => {
                    v.set_fraction(&b, f);
                    prop_assert!((v.fraction(&b) - f).abs() < 1e-4 || v.max_y(&b) == 0.0);
                    None
                }
                Op::Height(h) => {
                    v.set_height(&b, h);
                    None
                }
                Op::Reveal(r) => {
                    // The line is in view, whole if it fits, and the view
                    // moved no further than it had to.
                    let r = r % count;
                    let y = v.y(&b);
                    v.reveal(&b, r);
                    let (top, line, h, now) = (r as f64 * v.line, v.line, v.height, v.y(&b));
                    prop_assert!(v.rows(&b).contains(&r) || h == 0.0);
                    if line <= h {
                        prop_assert!(top >= now - 1e-6 && top + line <= now + h + 1e-6, "{top} in {now} of {h}");
                    } else {
                        prop_assert!((now - top.min(v.max_y(&b))).abs() < 1e-6);
                    }
                    if top >= y && top + line <= y + h {
                        prop_assert_eq!(now, y);
                    }
                    None
                }
            };
            // An edit that does not reach the top line's start leaves the
            // same line at the top, as far into it, unless the text left is
            // too short to scroll that far.
            if let Some(r) = edited
                && (r.end < at || r.start > at)
            {
                let row = b.text().offset_to_point(b.offset_of(&v.top)).row;
                if row as f64 * v.line + v.into <= v.max_y(&b) {
                    prop_assert_eq!(name(&b, row), named);
                    prop_assert_eq!(v.into, into);
                }
            }
            check(&v, &b);
        }
    }
}

#[test]
fn taller_lines_keep_the_line_at_the_top() {
    let b = Buffer::new(&lines(100));
    let mut v = Viewport::new(LINE, 100.0);
    // A quarter of the way into line 20.
    v.scroll_to(&b, 20.0 * f64::from(LINE) + 4.0);
    v.set_line(&b, 2.0 * LINE);
    assert_eq!(v.line(), 2.0 * LINE);
    assert_eq!(v.rows(&b).start, 20);
    assert_eq!(v.y(&b), 20.0 * f64::from(2.0 * LINE) + 8.0);
    // Near the end, as far down as the taller text now goes.
    v.scroll_by(&b, 1e9);
    v.set_line(&b, LINE);
    assert_eq!(v.y(&b), v.max_y(&b));
}
