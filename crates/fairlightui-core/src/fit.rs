//! Presenting a display list in a target that is not its own size.
//!
//! A display list is flattened for one viewport and carries absolute
//! coordinates for it. Showing it in a window of a different size is a
//! separate question from laying it out, and this is the answer: a **uniform**
//! scale plus a centring offset. Proportions are preserved and the leftover
//! becomes a border, rather than the content stretching or reflowing.
//!
//! This is deliberately not a re-layout. Re-solving at the window size would
//! let panels grow and gaps stay put, which is right for an application window
//! and wrong for judging a design: the thing on screen would no longer be the
//! thing that was authored. Zooming keeps every proportion exactly.
//!
//! Because glyphs are rasterized from outlines rather than an atlas, scaling
//! is free of quality loss -- a 4x zoom is genuinely 4x the detail, not a
//! magnified bitmap. That is what makes this useful for inspecting small
//! elements.
//!
//! The same mechanism covers HiDPI: a 2x display is a fit with `scale = 2`.
//!
//! A fit is from a scene's pixels to a window's device pixels, and its
//! methods are typed so: see [`crate::window`].

use crate::display::{Cmd, Cut, DisplayList};
use crate::geom::{Corners, Point, Rect, Size};
use crate::relief::{Edge, Profile};
use crate::window::{DevicePoint, DeviceRect, DeviceSize};

/// Where a display list's viewport lands inside a target of another size:
/// from the scene's pixels to the target's device pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Fit {
    /// Device pixels per scene pixel.
    pub scale: f32,
    /// Where the scene's origin lands, in device pixels.
    pub dx: f32,
    pub dy: f32,
}

impl Default for Fit {
    fn default() -> Self {
        Fit::IDENTITY
    }
}

impl Fit {
    pub const IDENTITY: Fit = Fit { scale: 1.0, dx: 0.0, dy: 0.0 };

    /// The largest uniform scale that fits `natural` inside `target`, centred.
    ///
    /// A degenerate `natural` yields the identity rather than an infinity: a
    /// display list with no extent has no meaningful scale, and propagating a
    /// NaN into every coordinate would be a far worse failure than showing it
    /// at 1:1.
    pub fn contain(natural: Size, target: DeviceSize) -> Fit {
        if natural.w <= 0.0 || natural.h <= 0.0 {
            return Fit::IDENTITY;
        }
        let scale = (target.w / natural.w).min(target.h / natural.h);
        Fit::centred(natural, target, scale)
    }

    /// A given scale, centred in the target. Used when the scale is chosen by
    /// the caller rather than by the window.
    pub fn centred(natural: Size, target: DeviceSize, scale: f32) -> Fit {
        Fit {
            scale,
            dx: (target.w - natural.w * scale) / 2.0,
            dy: (target.h - natural.h * scale) / 2.0,
        }
    }

    /// A given scale, centred inside `area` rather than inside the whole
    /// target.
    ///
    /// [`Fit::centred`] is this with `area` at the origin. A host that keeps
    /// controls beside the scene has an area that is not: the viewer's canvas
    /// has a sidebar to the right of it, and a fit that ignored the offset
    /// would place the scene under the controls.
    ///
    /// Nothing here clamps the content to the area. A scale larger than the
    /// area holds is a zoom, and cropping it is the presenter's business --
    /// this is the same arithmetic as [`Fit::centred`] and gives negative
    /// offsets for the same reason.
    pub fn within(natural: Size, area: DeviceRect, scale: f32) -> Fit {
        let f = Fit::centred(natural, area.size(), scale);
        Fit { dx: f.dx + area.x, dy: f.dy + area.y, ..f }
    }

    pub fn is_identity(&self) -> bool {
        self.scale == 1.0 && self.dx == 0.0 && self.dy == 0.0
    }

    /// Where a point of the scene lands in the target.
    pub fn point(&self, p: Point) -> DevicePoint {
        DevicePoint::new(p.x * self.scale + self.dx, p.y * self.scale + self.dy)
    }

    /// Map a point back, for turning a cursor position into a hit test.
    ///
    /// Input arrives in target space and the display list is in its own, so
    /// without this every interaction would be offset by the border.
    pub fn unpoint(&self, p: DevicePoint) -> Point {
        Point::new((p.x - self.dx) / self.scale, (p.y - self.dy) / self.scale)
    }

    /// Where a rectangle of the scene lands in the target.
    pub fn rect(&self, r: Rect) -> DeviceRect {
        let p = self.point(r.origin());
        DeviceRect::new(p.x, p.y, r.w * self.scale, r.h * self.scale)
    }

    /// The area the content occupies inside the target, border excluded.
    pub fn content(&self, natural: Size) -> DeviceRect {
        self.rect(Rect::from_size(natural))
    }

    /// A rectangle of a list being fitted, in the list's types: the one
    /// place a geom `Rect` holds device pixels, in a list
    /// [`DisplayList::fitted`] made, whose `scale` says so.
    fn placed(&self, r: Rect) -> Rect {
        let d = self.rect(r);
        Rect::new(d.x, d.y, d.w, d.h)
    }
}

impl DisplayList {
    /// A copy of this list presented under `fit`.
    ///
    /// Every length scales, including the ones that are easy to forget:
    /// corner radii, border and stroke widths, bevel and groove widths, font
    /// size, letter spacing, and **elevation**. Elevation is a height in the
    /// same units as x and y, so leaving it alone would flatten the relief in
    /// proportion to the zoom -- surface normals depend on the ratio between
    /// height and width, and only scaling both keeps them identical.
    ///
    /// Deliberately *not* scaled: colours, material ids, emission strength and
    /// gradient angles. None of them is a length. Emission in particular is a
    /// multiple of diffuse white, so a zoomed UI glows exactly as much as an
    /// unzoomed one.
    ///
    /// Only the commands move. The semantics and the scroll regions stay in
    /// the list's own space, which is where the router reads them.
    ///
    /// The result is a list for the renderer, whose commands' rectangles are
    /// in the target's device pixels though they are geom types, as its
    /// `scale` says. Hit-test and route against the list as built.
    pub fn fitted(&self, fit: Fit) -> DisplayList {
        if fit.is_identity() {
            return self.clone();
        }
        let s = fit.scale;
        let mut out = self.clone();
        out.viewport = Size::new(self.viewport.w * s, self.viewport.h * s);
        out.scale = self.scale * s;
        for cmd in &mut out.cmds {
            match cmd {
                Cmd::Rect { rect, radius, border, physical, cuts, .. } => {
                    *rect = fit.placed(*rect);
                    *radius = scale_corners(*radius, s);
                    if let Some(b) = border {
                        b.width *= s;
                    }
                    scale_physical(physical, s);
                    if !cuts.is_empty() {
                        *cuts = cuts
                            .iter()
                            .map(|c| Cut {
                                rect: fit.placed(c.rect),
                                radius: scale_corners(c.radius, s),
                                edge: c.edge.map(|e| scale_edge(e, s)),
                                fillet: c.fillet * s,
                            })
                            .collect();
                    }
                }
                Cmd::Text { rect, spec, physical, .. } => {
                    *rect = fit.placed(*rect);
                    spec.font.size *= s;
                    spec.font.letter_spacing *= s;
                    scale_physical(physical, s);
                }
                Cmd::Path { rect, stroke, physical, .. } => {
                    // `cmds` is deliberately untouched. Path coordinates live
                    // in a normalized 0-to-1 viewbox scaled to `rect` when
                    // drawn, so scaling the rect has already moved them.
                    // Scaling them here too sent a knob's pointer off the knob
                    // -- invisible for as long as nothing rendered paths.
                    *rect = fit.placed(*rect);
                    if let Some(st) = stroke {
                        st.width *= s;
                    }
                    scale_physical(physical, s);
                }
                Cmd::Columns { rect, physical, .. } => {
                    // `values` is untouched, like a path's viewbox: the spans
                    // are normalized to `rect`, which has just been scaled. And
                    // because the count is chosen from the *scaled* width when
                    // the series is drawn, zooming buys more columns rather
                    // than wider ones -- which is the whole reason this stays a
                    // command instead of being expanded at flatten time.
                    *rect = fit.placed(*rect);
                    scale_physical(physical, s);
                }
                Cmd::PushClip(rect) => *rect = fit.placed(*rect),
                Cmd::PopClip | Cmd::Scroll(_) | Cmd::EndScroll => {}
            }
        }
        out
    }
}

fn scale_corners(c: Corners, s: f32) -> Corners {
    Corners { tl: c.tl * s, tr: c.tr * s, br: c.br * s, bl: c.bl * s }
}

fn scale_physical(p: &mut crate::display::Physical, s: f32) {
    p.elevation *= s;
    // Both heights, or a fitted scene's shapes would ramp from the wrong plane.
    p.plane *= s;
    p.profile = match p.profile {
        Profile::Bevel(w) => Profile::Bevel(w * s),
        Profile::Groove(w) => Profile::Groove(w * s),
        Profile::Edge(sides) => Profile::Edge(sides.map(|e| e.map(|e| scale_edge(e, s)))),
        other => other,
    };
}

fn scale_edge(e: Edge, s: f32) -> Edge {
    Edge {
        cove: e.cove.scaled(s),
        round: e.round.scaled(s),
        meet: e.meet.scaled(s),
        plateau_radius: e.plateau_radius * s,
        ..e
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prelude::*;

    fn nat() -> Size {
        Size::new(800.0, 400.0)
    }

    #[test]
    fn a_fit_within_an_area_starts_at_its_origin() {
        // The area is the whole of what the content is centred in, so an
        // exactly proportional one leaves the origin as the only offset.
        let area = DeviceRect::new(240.0, 0.0, 800.0, 400.0);
        let f = Fit::within(nat(), area, 1.0);
        assert_eq!((f.scale, f.dx, f.dy), (1.0, 240.0, 0.0));
    }

    #[test]
    fn a_fit_within_an_area_centres_what_is_smaller_than_it() {
        let area = DeviceRect::new(240.0, 10.0, 1000.0, 600.0);
        let f = Fit::within(nat(), area, 1.0);
        assert_eq!(f.dx, 240.0 + 100.0);
        assert_eq!(f.dy, 10.0 + 100.0);
        // And the content really lands inside the area it was given.
        let c = f.content(nat());
        assert_eq!((c.x, c.y, c.w, c.h), (340.0, 110.0, 800.0, 400.0));
    }

    #[test]
    fn a_fit_within_an_area_is_the_centred_one_when_the_area_is_the_target() {
        // Not a coincidence worth leaving to chance: `within` is `centred`
        // plus an origin, and a caller with no sidebar must be able to reach
        // for either.
        let t = DeviceSize::new(1000.0, 600.0);
        for scale in [0.5f32, 1.0, 3.0] {
            assert_eq!(
                Fit::within(nat(), DeviceRect::from_size(t), scale),
                Fit::centred(nat(), t, scale),
            );
        }
    }

    #[test]
    fn a_zoom_past_the_area_overhangs_it_on_both_sides() {
        // A crop, not a clamp: the scene is centred and the overhang is equal,
        // which is what makes a zoom look like magnification rather than a
        // drift toward one corner.
        let area = DeviceRect::new(240.0, 0.0, 400.0, 400.0);
        let f = Fit::within(nat(), area, 2.0);
        assert_eq!(f.dx, 240.0 - 600.0);
        let c = f.content(nat());
        assert_eq!(c.x - area.x, area.max_x() - (c.x + c.w));
    }

    #[test]
    fn a_wider_target_pillarboxes() {
        // Height is the binding constraint, so the border is left and right.
        let f = Fit::contain(nat(), DeviceSize::new(1600.0, 400.0));
        assert_eq!(f.scale, 1.0);
        assert_eq!(f.dx, 400.0);
        assert_eq!(f.dy, 0.0);
    }

    #[test]
    fn a_taller_target_letterboxes() {
        let f = Fit::contain(nat(), DeviceSize::new(800.0, 800.0));
        assert_eq!(f.scale, 1.0);
        assert_eq!(f.dx, 0.0);
        assert_eq!(f.dy, 200.0);
    }

    #[test]
    fn an_exactly_proportional_target_has_no_border() {
        let f = Fit::contain(nat(), DeviceSize::new(1600.0, 800.0));
        assert_eq!(f.scale, 2.0);
        assert_eq!((f.dx, f.dy), (0.0, 0.0));
    }

    #[test]
    fn the_content_never_leaves_the_target() {
        // The property that matters: whatever the target, the scaled content
        // fits inside it and is centred.
        for (w, h) in [(100.0, 100.0), (1920.0, 1080.0), (300.0, 2000.0), (37.0, 991.0)] {
            let t = DeviceSize::new(w, h);
            let f = Fit::contain(nat(), t);
            let c = f.content(nat());
            assert!(c.x >= -0.01 && c.y >= -0.01, "{t:?} -> {c:?}");
            assert!(c.x + c.w <= w + 0.01 && c.y + c.h <= h + 0.01, "{t:?} -> {c:?}");
            assert!((c.x - (w - c.w) / 2.0).abs() < 0.01, "not centred: {c:?}");
        }
    }

    #[test]
    fn a_degenerate_viewport_does_not_produce_nan() {
        let f = Fit::contain(Size::new(0.0, 0.0), DeviceSize::new(100.0, 100.0));
        assert!(f.scale.is_finite() && f.dx.is_finite());
        assert_eq!(f, Fit::IDENTITY);
    }

    #[test]
    fn unpoint_inverts_point() {
        let f = Fit::contain(nat(), DeviceSize::new(1000.0, 900.0));
        for (x, y) in [(0.0, 0.0), (400.0, 200.0), (799.0, 399.0)] {
            let back = f.unpoint(f.point(Point::new(x, y)));
            assert!((back.x - x).abs() < 1e-3 && (back.y - y).abs() < 1e-3);
        }
    }

    fn sample() -> DisplayList {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(
                Node::rounded(Style::stack().at(10.0, 20.0).size(100.0, 50.0), Albedo::hex(0x3f3f3f), 8.0)
                    .relief(Relief {
                        elevation: 4.0,
                        profile: Profile::Bevel(2.0),
                        ..Relief::FLAT
                    })
                    .carve([Carve {
                        by: Id::new("text"),
                        gap: 2.0,
                        edge: Some(Edge {
                            cove: Measure::Px(1.0),
                            round: Measure::Pct(0.5),
                            meet: Measure::Pct(0.3),
                            angle: None,
                            plateau_radius: 2.0,
                        }),
                        fillet: 3.0,
                    }]),
            );
            b.leaf(Node::text(
                Style::stack().at(10.0, 100.0).size(100.0, 20.0),
                TextSpec::new("HI", crate::text::Font::new(10.0)),
                Color::WHITE,
            ).id(Id::new("text")));
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, nat(), &mut m);
        display::flatten(tree, &l)
    }

    #[test]
    fn every_length_scales_together() {
        let list = sample();
        let two = list.fitted(Fit { scale: 2.0, dx: 0.0, dy: 0.0 });
        let mut checked = 0;
        for (a, b) in list.cmds.iter().zip(two.cmds.iter()) {
            match (a, b) {
                (
                    Cmd::Rect { rect: r0, radius: c0, physical: p0, cuts: k0, .. },
                    Cmd::Rect { rect: r1, radius: c1, physical: p1, cuts: k1, .. },
                ) => {
                    assert_eq!(r1.w, r0.w * 2.0);
                    assert_eq!(c1.tl, c0.tl * 2.0);
                    assert_eq!(p1.elevation, p0.elevation * 2.0);
                    for (k0, k1) in k0.iter().zip(k1.iter()) {
                        assert_eq!((k1.rect.x, k1.rect.w), (k0.rect.x * 2.0, k0.rect.w * 2.0));
                        assert_eq!(k1.radius.tl, k0.radius.tl * 2.0);
                        assert_eq!(k1.fillet, k0.fillet * 2.0);
                        let (e0, e1) = (k0.edge.unwrap(), k1.edge.unwrap());
                        assert_eq!((e1.cove, e1.round), (Measure::Px(2.0), e0.round), "pixels scale, fractions do not");
                        assert_eq!(e1.plateau_radius, e0.plateau_radius * 2.0);
                        checked += 1;
                    }
                    if let (Profile::Bevel(w0), Profile::Bevel(w1)) = (p0.profile, p1.profile) {
                        assert_eq!(w1, w0 * 2.0);
                        checked += 1;
                    }
                }
                (Cmd::Text { spec: s0, .. }, Cmd::Text { spec: s1, .. }) => {
                    assert_eq!(s1.font.size, s0.font.size * 2.0);
                    checked += 1;
                }
                _ => {}
            }
        }
        assert!(checked >= 3, "the sample stopped covering bevels, cuts and text");
    }

    #[test]
    fn what_is_not_a_length_does_not_scale() {
        let list = sample();
        let two = list.fitted(Fit { scale: 2.0, dx: 0.0, dy: 0.0 });
        for (a, b) in list.cmds.iter().zip(two.cmds.iter()) {
            if let (
                Cmd::Rect { finish: f0, physical: p0, .. },
                Cmd::Rect { finish: f1, physical: p1, .. },
            ) = (a, b)
            {
                assert_eq!(f0.albedo, f1.albedo, "colour changed under zoom");
                assert_eq!(f0.emission, f1.emission, "emission is light, not a length");
                assert_eq!(f0.material, f1.material);
                // `physical` is not compared: a bevel's width is a length and
                // is *supposed* to scale, which `relief_keeps_its_shape_under_zoom`
                // pins from the other side.
                let _ = (p0, p1);
            }
        }
    }

    #[test]
    fn relief_keeps_its_shape_under_zoom() {
        // Elevation over width is what a surface normal is made of. If that
        // ratio moved, a zoomed knob would look flatter than the same knob at
        // 1:1, which is exactly the bug this test exists to catch.
        let list = sample();
        let ratio = |l: &DisplayList| {
            l.cmds.iter().find_map(|c| match c {
                Cmd::Rect { rect, physical, .. } if physical.elevation > 0.0 => {
                    Some(physical.elevation / rect.w)
                }
                _ => None,
            })
        };
        let before = ratio(&list).expect("the sample has a raised rect");
        for s in [0.5, 2.0, 7.3] {
            let after = ratio(&list.fitted(Fit { scale: s, dx: 0.0, dy: 0.0 })).unwrap();
            assert!((after - before).abs() < 1e-5, "relief changed at {s}x: {before} -> {after}");
        }
    }

    #[test]
    fn the_identity_fit_is_the_original() {
        let list = sample();
        assert_eq!(list.fitted(Fit::IDENTITY).snapshot(), list.snapshot());
    }

    #[test]
    fn scaling_composes() {
        let list = sample();
        let once = list.fitted(Fit { scale: 6.0, dx: 0.0, dy: 0.0 });
        let twice = list
            .fitted(Fit { scale: 2.0, dx: 0.0, dy: 0.0 })
            .fitted(Fit { scale: 3.0, dx: 0.0, dy: 0.0 });
        assert_eq!(once.snapshot(), twice.snapshot());
    }

    #[test]
    fn a_paths_viewbox_is_not_scaled_with_the_geometry() {
        // Path commands are a normalized 0-to-1 box mapped onto `rect`, so
        // scaling the rect is the whole transform. Scaling the commands too
        // would put a knob's pointer outside the knob, and nothing would have
        // noticed until paths started rendering.
        use crate::node::{PathCmd, Stroke};
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(Node::path(
                Style::stack().at(10.0, 10.0).size(50.0, 50.0),
                std::sync::Arc::from(
                    [PathCmd::MoveTo(0.5, 0.5), PathCmd::LineTo(0.9, 0.5)].as_slice(),
                ),
                Stroke::new(Color::WHITE, 2.0).cap(crate::node::LineCap::Round),
            ));
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, nat(), &mut m);
        let list = display::flatten(tree, &l);
        let two = list.fitted(Fit { scale: 2.0, dx: 0.0, dy: 0.0 });

        let path_of = |d: &DisplayList| {
            d.cmds.iter().find_map(|c| match c {
                Cmd::Path { rect, cmds, stroke, .. } => {
                    Some((*rect, cmds.to_vec(), stroke.unwrap().width))
                }
                _ => None,
            })
        };
        let (r0, c0, w0) = path_of(&list).expect("the sample has a path");
        let (r1, c1, w1) = path_of(&two).unwrap();
        assert_eq!(c0, c1, "the viewbox was scaled as if it were absolute");
        assert_eq!(r1.w, r0.w * 2.0, "the rect should carry the scale");
        assert_eq!(w1, w0 * 2.0, "stroke width is a length and should scale");
    }

    #[test]
    fn the_viewport_follows_the_content() {
        let list = sample();
        let two = list.fitted(Fit { scale: 2.0, dx: 0.0, dy: 0.0 });
        assert_eq!(two.viewport.w, list.viewport.w * 2.0);
    }
}
