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
//! If a UI ever wants thousands of curves per frame, the analytic stroke is
//! the upgrade, and this module is what it would replace.

use crate::geom::{Point, Rect};
use crate::node::PathCmd;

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

/// Every segment of every polyline, as `[x0, y0, x1, y1]`.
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

pub fn segments(polylines: &[Polyline]) -> Vec<[f32; 4]> {
    let mut out = Vec::new();
    for p in polylines {
        for w in p.points.windows(2) {
            out.push([w[0].x, w[0].y, w[1].x, w[1].y]);
        }
        if p.closed && p.points.len() >= 2 {
            let (a, b) = (p.points[p.points.len() - 1], p.points[0]);
            out.push([a.x, a.y, b.x, b.y]);
        }
    }
    out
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
        assert_eq!(segments(&p).len(), 1);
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
        assert_eq!(segments(&p).len(), 2);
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
        assert_eq!(segments(&p).len(), 3, "the closing segment is missing");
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
        let segs = segments(&poly);
        for i in 0..=200 {
            let t = i as f32 / 200.0;
            let want = quad_at(p0, c, p2, t);
            let d = segs
                .iter()
                .map(|s| dist_to_seg(want, Point::new(s[0], s[1]), Point::new(s[2], s[3])))
                .fold(f32::MAX, f32::min);
            assert!(d < TOLERANCE * 2.0, "off by {d} at t={t}");
        }
    }

    #[test]
    fn a_tighter_tolerance_produces_more_segments() {
        let cmds = [PathCmd::MoveTo(0.0, 1.0), PathCmd::QuadTo(0.5, -1.0, 1.0, 1.0)];
        let coarse = segments(&flatten(&cmds, unit(), 2.0)).len();
        let fine = segments(&flatten(&cmds, unit(), 0.02)).len();
        assert!(fine > coarse * 2, "coarse {coarse} fine {fine}");
    }

    #[test]
    fn zooming_gets_more_segments_at_the_same_tolerance() {
        // The reason flattening is not a resolution compromise: the tolerance
        // is in device pixels, so a bigger rect is subdivided further.
        let cmds = [PathCmd::MoveTo(0.0, 1.0), PathCmd::QuadTo(0.5, -1.0, 1.0, 1.0)];
        let small = segments(&flatten(&cmds, Rect::new(0.0, 0.0, 50.0, 50.0), TOLERANCE)).len();
        let big = segments(&flatten(&cmds, Rect::new(0.0, 0.0, 400.0, 400.0), TOLERANCE)).len();
        assert!(big > small, "small {small} big {big}");
    }

    #[test]
    fn a_cubic_is_flattened_too() {
        let p = flatten(
            &[PathCmd::MoveTo(0.0, 0.0), PathCmd::CubicTo(0.0, 1.0, 1.0, 1.0, 1.0, 0.0)],
            unit(),
            TOLERANCE,
        );
        assert!(segments(&p).len() > 4);
    }

    #[test]
    fn a_degenerate_curve_does_not_ask_for_unbounded_subdivision() {
        let p = flatten(
            &[PathCmd::MoveTo(0.0, 0.0), PathCmd::QuadTo(1e30, 1e30, 1.0, 1.0)],
            unit(),
            TOLERANCE,
        );
        assert!(segments(&p).len() <= 256);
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
        assert_eq!(segments(&flatten(&cmds, Rect::new(0.0, 0.0, 100.0, 100.0), TOLERANCE)).len(), 1);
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
