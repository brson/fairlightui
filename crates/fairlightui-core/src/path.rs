//! Turning path commands into line segments a renderer can stroke.
//!
//! [`PathCmd`] lives in a normalized 0-to-1 viewbox; this maps it onto a real
//! rectangle and subdivides the curves until they are straight to within a
//! tolerance measured in **device pixels**.
//!
//! # Why flatten rather than solve analytically
//!
//! Glyphs are rasterized from their Béziers directly, so it is fair to ask why
//! strokes are not. Two reasons.
//!
//! Filling and stroking are different problems. A fill is a winding-number
//! test, which is cheap and exact per curve. A stroke is a *distance* query,
//! and the distance from a point to a quadratic Bézier requires solving a
//! cubic per curve per fragment. Against a polyline it is a dot product.
//!
//! And flattening loses nothing here, because the tolerance is in device
//! pixels and the flattening happens **after** the fit is applied. Zoom in and
//! the same curve is simply flattened into more segments. It is resolution
//! independent in the way that matters, without a cubic solver in the shader.
//!
//! Nor is the segment count the cost to fear. A stroke drawn as one quad over
//! its path, every fragment looping every segment, costs `area x segments`,
//! and an analytic stroke would only swap N segments for M curves in that same
//! loop: a constant factor. What fixed it was banding the stroke so each
//! fragment loops only the segments near it (`band_stroke` in
//! `fairlightui-gpu`); see `botdocs/report-gpu-stroking.md`.

use crate::geom::{Point, Rect};
use crate::node::{LineCap, PathCmd};

/// A run of connected points, in absolute coordinates.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Polyline {
    pub points: Vec<Point>,
    /// Whether the last point joins back to the first.
    pub closed: bool,
}

impl Polyline {
    /// Segment count: one fewer than the points, plus the closing one.
    pub fn segments(&self) -> usize {
        if self.points.len() < 2 {
            return 0;
        }
        self.points.len() - 1 + usize::from(self.closed)
    }
}

/// Default flatness, in device pixels. A tenth of a pixel is below what
/// antialiasing can express, so the result is indistinguishable from exact.
pub const TOLERANCE: f32 = 0.1;

/// Map a normalized path onto `rect` and flatten it.
///
/// `tolerance` is in the same units as `rect`, so callers that have already
/// applied a zoom get more segments for free.
pub fn flatten(cmds: &[PathCmd], rect: Rect, tolerance: f32) -> Vec<Polyline> {
    let map = |x: f32, y: f32| Point::new(rect.x + x * rect.w, rect.y + y * rect.h);
    // Subdivision count is chosen from the control polygon's size in device
    // pixels, so a curve spanning two pixels is not cut into sixteen pieces.
    let tol = tolerance.max(1e-4);

    let mut out: Vec<Polyline> = Vec::new();
    let mut cur = Polyline::default();
    let mut pen = Point::new(0.0, 0.0);

    let flush = |cur: &mut Polyline, out: &mut Vec<Polyline>| {
        if cur.points.len() >= 2 {
            out.push(std::mem::take(cur));
        } else {
            cur.points.clear();
            cur.closed = false;
        }
    };

    for cmd in cmds {
        match *cmd {
            PathCmd::MoveTo(x, y) => {
                flush(&mut cur, &mut out);
                pen = map(x, y);
                cur.points.push(pen);
            }
            PathCmd::LineTo(x, y) => {
                pen = map(x, y);
                cur.points.push(pen);
            }
            PathCmd::QuadTo(cx, cy, x, y) => {
                let c = map(cx, cy);
                let e = map(x, y);
                let n = quad_steps(pen, c, e, tol);
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    cur.points.push(quad_at(pen, c, e, t));
                }
                pen = e;
            }
            PathCmd::CubicTo(ax, ay, bx, by, x, y) => {
                let a = map(ax, ay);
                let b = map(bx, by);
                let e = map(x, y);
                let n = cubic_steps(pen, a, b, e, tol);
                for i in 1..=n {
                    let t = i as f32 / n as f32;
                    cur.points.push(cubic_at(pen, a, b, e, t));
                }
                pen = e;
            }
            PathCmd::Close => {
                cur.closed = true;
                if let Some(first) = cur.points.first().copied() {
                    pen = first;
                }
                flush(&mut cur, &mut out);
            }
        }
    }
    flush(&mut cur, &mut out);
    out
}

/// Segments for *filling*, which closes every subpath whether it said so or not.
///
/// A fill has no notion of an open contour: SVG closes one implicitly, and so
/// does the waveform thumbnail in `sample_list.slint`, whose `Z` is the last
/// thing in the command list rather than something every subpath repeats. The
/// winding test needs the closing edge or the contour leaks.
pub fn fill_segments(polylines: &[Polyline]) -> Vec<[f32; 4]> {
    let mut out = Vec::new();
    for p in polylines {
        if p.points.len() < 2 {
            continue;
        }
        for w in p.points.windows(2) {
            out.push([w[0].x, w[0].y, w[1].x, w[1].y]);
        }
        let (a, b) = (p.points[p.points.len() - 1], p.points[0]);
        if a != b {
            out.push([a.x, a.y, b.x, b.y]);
        }
    }
    out
}

/// Where a butt or square cap ends a stroke.
///
/// A line through `at` with `out` its unit normal, pointing away from the
/// stroke. Nothing of the stroke lies past it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cut {
    pub at: Point,
    pub out: Point,
}

/// One straight piece of a stroke, and the cuts it must respect.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Segment {
    /// `[x0, y0, x1, y1]`, in the direction of the path.
    pub line: [f32; 4],
    /// The cut at the start of its run, if the piece is close enough to it
    /// for its round end to cross it.
    pub start: Option<Cut>,
    /// The same at the run's end.
    pub end: Option<Cut>,
}

/// The pieces a stroke of `half_width` is drawn from, with its caps.
///
/// A renderer takes the distance to the nearest piece, rounding the ends of
/// each, which is what joins them; a round cap is that rounding at an open
/// end. A butt cap cuts the rounding off square with the end, and a square cap
/// is a butt cap on a run extended by `half_width` at each end. Closed runs
/// have no ends and so no caps.
///
/// The cut reaches back past the end piece to every piece with a join within
/// `half_width` of the end along the path, because on a curve flattened finer
/// than the stroke is wide, the round join a few pieces back would otherwise
/// show past the end. A renderer applies a cut only near the piece's end that
/// faces it, so the body of a piece that turns sharply away is untouched.
///
/// Zero-length pieces are dropped: they add nothing their neighbours do not
/// cover, and have no direction to cut along. A run with nothing else is a
/// dot, which a round cap draws as a disc, a square cap as a square on the
/// axes, and a butt cap not at all.
pub fn stroke_segments(polylines: &[Polyline], cap: LineCap, half_width: f32) -> Vec<Segment> {
    let mut out = Vec::new();
    for p in polylines {
        let first = out.len();
        let mut push = |a: Point, b: Point| {
            if a != b {
                out.push(Segment { line: [a.x, a.y, b.x, b.y], start: None, end: None });
            }
        };
        for w in p.points.windows(2) {
            push(w[0], w[1]);
        }
        if p.closed {
            push(p.points[p.points.len() - 1], p.points[0]);
        }
        let run = first..out.len();

        if run.is_empty() {
            let c = p.points[0];
            match cap {
                LineCap::Butt => {}
                LineCap::Round => {
                    out.push(Segment { line: [c.x, c.y, c.x, c.y], start: None, end: None });
                }
                LineCap::Square => {
                    let (a, b) = (Point::new(c.x - half_width, c.y), Point::new(c.x + half_width, c.y));
                    out.push(Segment {
                        line: [a.x, a.y, b.x, b.y],
                        start: Some(Cut { at: a, out: Point::new(-1.0, 0.0) }),
                        end: Some(Cut { at: b, out: Point::new(1.0, 0.0) }),
                    });
                }
            }
            continue;
        }
        if p.closed || cap == LineCap::Round {
            continue;
        }

        let run = &mut out[run];
        let extend = if cap == LineCap::Square { half_width } else { 0.0 };
        let (start, end) = {
            let s = &mut run[0].line;
            let d = direction(s);
            s[0] -= d.x * extend;
            s[1] -= d.y * extend;
            let at = Point::new(s[0], s[1]);
            let start = Cut { at, out: Point::new(-d.x, -d.y) };
            let e = &mut run[run.len() - 1].line;
            let d = direction(e);
            e[2] += d.x * extend;
            e[3] += d.y * extend;
            (start, Cut { at: Point::new(e[2], e[3]), out: d })
        };

        let mut walked = 0.0;
        for s in run.iter_mut() {
            if walked >= half_width {
                break;
            }
            s.start = Some(start);
            walked += length(&s.line);
        }
        let mut walked = 0.0;
        for s in run.iter_mut().rev() {
            if walked >= half_width {
                break;
            }
            s.end = Some(end);
            walked += length(&s.line);
        }
    }
    out
}

fn length(s: &[f32; 4]) -> f32 {
    (s[2] - s[0]).hypot(s[3] - s[1])
}

fn direction(s: &[f32; 4]) -> Point {
    let l = length(s);
    Point::new((s[2] - s[0]) / l, (s[3] - s[1]) / l)
}

fn quad_at(p0: Point, p1: Point, p2: Point, t: f32) -> Point {
    let u = 1.0 - t;
    Point::new(
        u * u * p0.x + 2.0 * u * t * p1.x + t * t * p2.x,
        u * u * p0.y + 2.0 * u * t * p1.y + t * t * p2.y,
    )
}

fn cubic_at(p0: Point, p1: Point, p2: Point, p3: Point, t: f32) -> Point {
    let u = 1.0 - t;
    Point::new(
        u * u * u * p0.x + 3.0 * u * u * t * p1.x + 3.0 * u * t * t * p2.x + t * t * t * p3.x,
        u * u * u * p0.y + 3.0 * u * u * t * p1.y + 3.0 * u * t * t * p2.y + t * t * t * p3.y,
    )
}

/// Steps for a quadratic, from the deviation of its control point.
///
/// The error of an `n`-segment approximation falls as `1/n^2`, and the worst
/// deviation is bounded by a quarter of `|p0 - 2*p1 + p2|`.
fn quad_steps(p0: Point, p1: Point, p2: Point, tol: f32) -> usize {
    let dx = p0.x - 2.0 * p1.x + p2.x;
    let dy = p0.y - 2.0 * p1.y + p2.y;
    let dev = (dx * dx + dy * dy).sqrt() / 4.0;
    steps_for(dev, tol)
}

fn cubic_steps(p0: Point, p1: Point, p2: Point, p3: Point, tol: f32) -> usize {
    // The standard bound: the larger of the two second differences.
    let a = ((p0.x - 2.0 * p1.x + p2.x).powi(2) + (p0.y - 2.0 * p1.y + p2.y).powi(2)).sqrt();
    let b = ((p1.x - 2.0 * p2.x + p3.x).powi(2) + (p1.y - 2.0 * p2.y + p3.y).powi(2)).sqrt();
    steps_for(a.max(b) * 0.75, tol)
}

fn steps_for(deviation: f32, tol: f32) -> usize {
    if !deviation.is_finite() || deviation <= tol {
        return 1;
    }
    // Capped so that a degenerate control point cannot ask for a million
    // segments; 256 is far past what any pixel grid can show.
    ((deviation / tol).sqrt().ceil() as usize).clamp(1, 256)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit() -> Rect {
        Rect::new(0.0, 0.0, 100.0, 100.0)
    }

    #[test]
    fn a_line_is_two_points_and_one_segment() {
        let p = flatten(
            &[PathCmd::MoveTo(0.0, 0.0), PathCmd::LineTo(1.0, 1.0)],
            unit(),
            TOLERANCE,
        );
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].points, vec![Point::new(0.0, 0.0), Point::new(100.0, 100.0)]);
        assert_eq!(round(&p).len(), 1);
    }

    #[test]
    fn the_viewbox_maps_onto_the_rect() {
        let p = flatten(
            &[PathCmd::MoveTo(0.5, 0.5), PathCmd::LineTo(1.0, 0.5)],
            Rect::new(10.0, 20.0, 40.0, 80.0),
            TOLERANCE,
        );
        assert_eq!(p[0].points[0], Point::new(30.0, 60.0));
        assert_eq!(p[0].points[1], Point::new(50.0, 60.0));
    }

    #[test]
    fn a_move_starts_a_new_polyline() {
        let p = flatten(
            &[
                PathCmd::MoveTo(0.0, 0.0),
                PathCmd::LineTo(0.5, 0.0),
                PathCmd::MoveTo(0.0, 1.0),
                PathCmd::LineTo(0.5, 1.0),
            ],
            unit(),
            TOLERANCE,
        );
        assert_eq!(p.len(), 2, "the two runs must not be joined by a stray segment");
        assert_eq!(round(&p).len(), 2);
    }

    #[test]
    fn a_lone_move_produces_nothing() {
        let p = flatten(&[PathCmd::MoveTo(0.5, 0.5)], unit(), TOLERANCE);
        assert!(p.is_empty());
    }

    #[test]
    fn closing_adds_the_segment_back_to_the_start() {
        let p = flatten(
            &[
                PathCmd::MoveTo(0.0, 0.0),
                PathCmd::LineTo(1.0, 0.0),
                PathCmd::LineTo(1.0, 1.0),
                PathCmd::Close,
            ],
            unit(),
            TOLERANCE,
        );
        assert!(p[0].closed);
        assert_eq!(p[0].points.len(), 3);
        assert_eq!(round(&p).len(), 3, "the closing segment is missing");
    }

    #[test]
    fn a_curve_is_flattened_within_tolerance() {
        // Sample the true curve densely and check every sample is near the
        // polyline. That is the property, rather than a segment count.
        let (p0, c, p2) = (Point::new(0.0, 100.0), Point::new(50.0, -100.0), Point::new(100.0, 100.0));
        let poly = flatten(
            &[PathCmd::MoveTo(0.0, 1.0), PathCmd::QuadTo(0.5, -1.0, 1.0, 1.0)],
            unit(),
            TOLERANCE,
        );
        let segs = round(&poly);
        for i in 0..=200 {
            let t = i as f32 / 200.0;
            let want = quad_at(p0, c, p2, t);
            let d = segs
                .iter()
                .map(|s| dist_to_seg(want, Point::new(s.line[0], s.line[1]), Point::new(s.line[2], s.line[3])))
                .fold(f32::MAX, f32::min);
            assert!(d < TOLERANCE * 2.0, "off by {d} at t={t}");
        }
    }

    #[test]
    fn a_tighter_tolerance_produces_more_segments() {
        let cmds = [PathCmd::MoveTo(0.0, 1.0), PathCmd::QuadTo(0.5, -1.0, 1.0, 1.0)];
        let coarse = round(&flatten(&cmds, unit(), 2.0)).len();
        let fine = round(&flatten(&cmds, unit(), 0.02)).len();
        assert!(fine > coarse * 2, "coarse {coarse} fine {fine}");
    }

    #[test]
    fn zooming_gets_more_segments_at_the_same_tolerance() {
        // The reason flattening is not a resolution compromise: the tolerance
        // is in device pixels, so a bigger rect is subdivided further.
        let cmds = [PathCmd::MoveTo(0.0, 1.0), PathCmd::QuadTo(0.5, -1.0, 1.0, 1.0)];
        let small = round(&flatten(&cmds, Rect::new(0.0, 0.0, 50.0, 50.0), TOLERANCE)).len();
        let big = round(&flatten(&cmds, Rect::new(0.0, 0.0, 400.0, 400.0), TOLERANCE)).len();
        assert!(big > small, "small {small} big {big}");
    }

    #[test]
    fn a_cubic_is_flattened_too() {
        let p = flatten(
            &[PathCmd::MoveTo(0.0, 0.0), PathCmd::CubicTo(0.0, 1.0, 1.0, 1.0, 1.0, 0.0)],
            unit(),
            TOLERANCE,
        );
        assert!(round(&p).len() > 4);
    }

    #[test]
    fn a_degenerate_curve_does_not_ask_for_unbounded_subdivision() {
        let p = flatten(
            &[PathCmd::MoveTo(0.0, 0.0), PathCmd::QuadTo(1e30, 1e30, 1.0, 1.0)],
            unit(),
            TOLERANCE,
        );
        assert!(round(&p).len() <= 256);
    }

    #[test]
    fn the_knob_pointer_is_a_single_segment() {
        // What this was built for. A straight indicator must not become a
        // curve's worth of segments.
        let a = (-240.0f32 + 0.5 * 300.0).to_radians();
        let cmds = [
            PathCmd::MoveTo(0.5 + a.cos() * 0.21, 0.5 + a.sin() * 0.21),
            PathCmd::LineTo(0.5 + a.cos() * 0.42, 0.5 + a.sin() * 0.42),
        ];
        assert_eq!(round(&flatten(&cmds, Rect::new(0.0, 0.0, 100.0, 100.0), TOLERANCE)).len(), 1);
    }

    fn round(p: &[Polyline]) -> Vec<Segment> {
        stroke_segments(p, LineCap::Round, 1.0)
    }

    fn line(cap: LineCap, half: f32) -> Vec<Segment> {
        let p = flatten(&[PathCmd::MoveTo(0.2, 0.5), PathCmd::LineTo(0.8, 0.5)], unit(), TOLERANCE);
        stroke_segments(&p, cap, half)
    }

    #[test]
    fn a_round_cap_cuts_nothing() {
        let s = line(LineCap::Round, 3.0);
        assert_eq!(s.len(), 1);
        assert_eq!((s[0].start, s[0].end), (None, None));
    }

    #[test]
    fn a_butt_cap_cuts_square_with_the_end() {
        let s = line(LineCap::Butt, 3.0);
        assert_eq!(s[0].line, [20.0, 50.0, 80.0, 50.0]);
        assert_eq!(s[0].start, Some(Cut { at: Point::new(20.0, 50.0), out: Point::new(-1.0, 0.0) }));
        assert_eq!(s[0].end, Some(Cut { at: Point::new(80.0, 50.0), out: Point::new(1.0, 0.0) }));
    }

    #[test]
    fn a_square_cap_is_a_butt_cap_half_a_width_further_out() {
        let s = line(LineCap::Square, 3.0);
        assert_eq!(s[0].line, [17.0, 50.0, 83.0, 50.0]);
        assert_eq!(s[0].start.map(|c| c.at), Some(Point::new(17.0, 50.0)));
        assert_eq!(s[0].end.map(|c| c.at), Some(Point::new(83.0, 50.0)));
    }

    #[test]
    fn a_closed_path_has_no_caps() {
        let p = flatten(
            &[PathCmd::MoveTo(0.0, 0.0), PathCmd::LineTo(1.0, 0.0), PathCmd::LineTo(1.0, 1.0), PathCmd::Close],
            unit(),
            TOLERANCE,
        );
        for s in stroke_segments(&p, LineCap::Butt, 3.0) {
            assert_eq!((s.start, s.end), (None, None));
        }
    }

    #[test]
    fn a_cut_reaches_only_the_pieces_near_its_end() {
        // Pieces of 10, 2 and 2 at a half width of 3. The first ends 4 from the
        // end, so its join cannot reach past it; the second's join, 2 from the
        // start, sits 10 from the start.
        let p = flatten(
            &[
                PathCmd::MoveTo(0.0, 0.5),
                PathCmd::LineTo(0.10, 0.5),
                PathCmd::LineTo(0.12, 0.5),
                PathCmd::LineTo(0.14, 0.5),
            ],
            unit(),
            TOLERANCE,
        );
        let s = stroke_segments(&p, LineCap::Butt, 3.0);
        let ends: Vec<bool> = s.iter().map(|s| s.end.is_some()).collect();
        let starts: Vec<bool> = s.iter().map(|s| s.start.is_some()).collect();
        assert_eq!(ends, [false, true, true]);
        assert_eq!(starts, [true, false, false]);
    }

    #[test]
    fn a_dot_is_drawn_by_its_cap() {
        let p = flatten(&[PathCmd::MoveTo(0.5, 0.5), PathCmd::LineTo(0.5, 0.5)], unit(), TOLERANCE);
        assert!(stroke_segments(&p, LineCap::Butt, 3.0).is_empty());
        assert_eq!(stroke_segments(&p, LineCap::Round, 3.0)[0].line, [50.0, 50.0, 50.0, 50.0]);
        assert_eq!(stroke_segments(&p, LineCap::Square, 3.0)[0].line, [47.0, 50.0, 53.0, 50.0]);
    }

    fn dist_to_seg(p: Point, a: Point, b: Point) -> f32 {
        let (vx, vy) = (b.x - a.x, b.y - a.y);
        let (wx, wy) = (p.x - a.x, p.y - a.y);
        let len2 = vx * vx + vy * vy;
        let t = if len2 <= 0.0 { 0.0 } else { ((wx * vx + wy * vy) / len2).clamp(0.0, 1.0) };
        let (cx, cy) = (a.x + vx * t, a.y + vy * t);
        ((p.x - cx).powi(2) + (p.y - cy).powi(2)).sqrt()
    }
}
