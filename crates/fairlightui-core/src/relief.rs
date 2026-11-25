//! Where a node's box sits and how it is shaped.
//!
//! The three fields here are what is left of `Surface` once paint, material
//! and light moved to a [`Finish`](crate::finish::Finish) per drawn surface,
//! and what separates them is how [`flatten`](crate::display::flatten) treats
//! a field:
//!
//! - `elevation` accumulates down the tree and `dim` multiplies down it, so
//!   both describe a node and everything under it.
//! - `profile` shapes the whole box. A border band rides the same dome as the
//!   face it rims, and a path ignores relief altogether.
//!
//! `dim` is not relief and rides along because it inherits the way elevation
//! does: it is the other quantity a node hands to its children.

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// How elevation varies across a shape's interior.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Profile {
    /// Constant elevation across the whole shape.
    #[default]
    Flat,
    /// Highest at the center, falling to the plane it sits on at the edge.
    ///
    /// This is what makes a knob a knob: one circle replaces the six nested
    /// gradient rings that were previously used to fake the same shading.
    ///
    /// "The plane it sits on" is the parent's, not zero. It used to be zero,
    /// which meant a dome's amplitude was its *absolute* height and its rim cut
    /// a moat to the backdrop through whatever it was resting on. See
    /// [`Physical::plane`](crate::display::Physical::plane).
    ///
    /// **The angle is the one the rim makes with that plane**, and `None` is
    /// the half-ellipsoid this has always been — whose rim is *vertical*
    /// whatever its height, since `sqrt(1 - (r/R)^2)` has an infinite tangent at
    /// `r = R`. That is worth having and worth knowing about: a wall at the rim
    /// draws a hard bright line on the key side and, past the key's terminator,
    /// a flat dark band on the other, which is most of what gives a shallow
    /// dome its edge. It is also why a *tall* one has a dark rim that no
    /// elevation will soften.
    ///
    /// With an angle the curve is `1 - (r/R)^n`, `n` chosen so the rim tangent
    /// is exactly what was asked for: a cone at the shallow end, a paraboloid
    /// around `2 * rise / R`, a flat top with a rolled edge as it steepens.
    /// `n` cannot go below 1 without spiking the centre, so an angle below
    /// `atan(rise / R)` -- the cone -- is met with the cone.
    Dome(Option<f32>),
    /// Flat on top with a ramp of the given width, in logical pixels, at the edge.
    ///
    /// **The sign of the elevation is what makes this read as raised or sunk**,
    /// not the choice of profile. Positive and the ramp rises inward, so the
    /// top edge turns away from the key and goes dark: outset. Negative and it
    /// falls inward, lighting the top edge, which is what the eye reads as a
    /// recess.
    Bevel(f32),
    /// A bevel sunk so that its rim is twice as deep as its floor: an
    /// undercut recess.
    ///
    /// The doc here used to read "inverted bevel", which is not what it
    /// computes — the ramp rises inward exactly as a bevel's does, so at any
    /// size where the ramp is visible it shades like a raised edge inside a
    /// dark surround, which reads as neither one thing nor the other. It is
    /// used at one logical pixel on meter and slider tracks, where what shows
    /// is the dark line of the undercut and the ramp is too small to read.
    ///
    /// For something that should simply look inset, use a [`Profile::Bevel`]
    /// with a negative elevation.
    Groove(f32),
    /// A solid turned about an axis through the box's centre, highest along
    /// the axis and meeting the plane at the two sides parallel to it.
    ///
    /// In a box with square corners this is an exact half-cylinder, cut off
    /// flat at its ends. Rounded corners turn it on a lathe: at each point
    /// along the axis the cross-section is the half-circle spanning the box's
    /// two edges there, so where a corner pulls the edges in the solid narrows
    /// *and lowers* with them rather than pinching into a ridge. A pill is a
    /// capsule with hemispherical caps, and a circle is a [`Profile::Dome`].
    ///
    /// Corners of different radii are met the same way: the edges at a point
    /// need not be symmetric about the axis, and the cross-section's centre
    /// moves off it to sit between them.
    ///
    /// **The angle is the one the rim makes with the plane**, as a
    /// [`Profile::Dome`]'s is, and `None` is the vertical rim of a true
    /// cylinder, with the hard edge that brings. With an angle the half circle
    /// of each cross-section becomes `1 - (r/R)^n`, scaled to the cross-section
    /// as the circle is, with `n` chosen so the rim meets the plane at the
    /// angle asked for. Because the scaling is the same everywhere, so is the
    /// rim's angle -- where a corner narrows the solid it lowers it in
    /// proportion, and the slope at the edge is unchanged. An angle under the
    /// cone's is met with the cone.
    ///
    /// A capped cylinder's caps are not quite a capped dome: each
    /// cross-section is the curve the dome would make across its own width,
    /// not a slice of the dome's surface, which only agree for a circle.
    Cylinder(Axis, Option<f32>),
    /// A plateau with an [`Edge`] shaped on each side, in the order top,
    /// right, bottom, left; `None` is a side that drops straight from the
    /// plateau to the plane.
    ///
    /// Each side is measured inward from itself, and **a point is as high as
    /// the lowest side allows**, so two edges that meet at a square corner
    /// mitre, and opposite edges that reach the centre meet in a ridge.
    ///
    /// Near a rounded corner its two sides are read together instead, at one
    /// fraction `t` of the way through each side's edge, and blended by the
    /// angle around the corner, so a corner turns from one side's edge into
    /// the other's rather than creasing, however different they are. The
    /// contour `t` of the way in is inset `t` of each side's depth, with a
    /// corner whose radius on each side is `max(r - d, r * (1 - t))`, `d`
    /// being that side's depth `t` in. Where an edge fits in its corner that
    /// is the distance from the outline; where it does not, the corner sweeps
    /// round, where distance would come to a point and mitre, and only the
    /// plateau's outline does. A [`Edge::plateau_radius`] rounds that too: the
    /// corner's radius then runs to it rather than to zero, and a square
    /// corner with one sweeps round rather than mitring.
    ///
    /// Experimental beside the other profiles, which it may later replace:
    /// with a `cove` of zero and a `round` of 100% it is the dome, and with
    /// the two halves of a width meeting halfway on a straight line it is the
    /// bevel -- exactly, wherever they fit in their corners, and without the
    /// mitre where they do not.
    Edge([Option<Edge>; 4]),
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// One side of a [`Profile::Edge`]: a concave cove rising out of the plane,
/// then a convex round up to the plateau.
///
/// The cove leaves the plane flat and the round arrives at the plateau flat,
/// and the two meet at `meet` with the slope of `angle`. Their curvature is not
/// a parameter of its own: each half is `1 - u^n` or `u^n`, with `n` solved
/// from the lengths and the angle so that the slopes agree where they meet.
/// Without an angle the halves are quarter-ellipses meeting vertically.
///
/// An angle shallower than either half's straight line cannot be met without
/// a cusp, and is raised to the steeper of the two lines: that half goes
/// straight and the other stays curved, still meeting it smoothly.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Edge {
    /// The cove's width. A percentage is of half the node's extent across
    /// this side: half the height for top and bottom, half the width for left
    /// and right.
    pub cove: Measure,
    /// The round's width, measured as the cove's is.
    pub round: Measure,
    /// The height the two halves meet at, above the plane. A percentage is of
    /// the rise.
    pub meet: Measure,
    /// The slope where the halves meet, in radians from the plane; `None` is
    /// vertical.
    pub angle: Option<f32>,
    /// The radius of the plateau's corners at this side's two ends, in
    /// logical pixels; zero for the corners the edge comes to on its own.
    ///
    /// A corner between two sides takes the larger of theirs. On its own an
    /// edge deeper than its corner's radius brings the plateau's corner to a
    /// point, and one on a square corner mitres; with a plateau radius the
    /// corner's contours run from the outline's radius to this one, so the
    /// corner sweeps round all the way up and the plateau is rounded.
    ///
    /// It cannot be smaller than the outline's radius less the edge's depth,
    /// which is what the corner's contours shrink to by themselves, nor larger
    /// than half the plateau's shorter side.
    pub plateau_radius: f32,
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// A length in an [`Edge`]: logical pixels, or a fraction of what the field
/// says it is measured against, where 1.0 is 100%.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Measure {
    Px(f32),
    Pct(f32),
}

impl Measure {
    /// This length in pixels, `whole` being what a percentage is of.
    pub fn px(self, whole: f32) -> f32 {
        match self {
            Measure::Px(v) => v,
            Measure::Pct(f) => f * whole,
        }
    }

    /// This length scaled as a fit scales a scene: pixels grow, fractions do
    /// not.
    pub fn scaled(self, s: f32) -> Measure {
        match self {
            Measure::Px(v) => Measure::Px(v * s),
            pct => pct,
        }
    }
}

/// An [`Edge`] in the numbers its height is computed from.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EdgeShape {
    /// The cove's width in pixels.
    pub cove: f32,
    /// The round's width in pixels.
    pub round: f32,
    /// Where the halves meet, as a fraction of the rise.
    pub meet: f32,
    /// The tangent of the slope they meet at, raised to what the two halves
    /// can reach without a cusp; zero for vertical.
    pub tan: f32,
}

impl EdgeShape {
    /// A side with no edge: the plateau runs to it.
    pub const NONE: EdgeShape = EdgeShape { cove: 0.0, round: 0.0, meet: 0.0, tan: 0.0 };
}

impl Edge {
    /// This edge in pixels, on a side whose half extent across is `half` and
    /// whose shape rises `rise` pixels, either way.
    ///
    /// A cove and round wider together than `half` are scaled down to fit it,
    /// since one profile lands on nodes of many sizes. A meeting height past
    /// the rise is the rise.
    pub fn shape(&self, half: f32, rise: f32) -> EdgeShape {
        let rise = rise.abs();
        let mut cove = self.cove.px(half).max(0.0);
        let mut round = self.round.px(half).max(0.0);
        let width = cove + round;
        if width > half {
            let k = half / width;
            cove *= k;
            round *= k;
        }
        let meet = match self.meet {
            Measure::Pct(f) => f,
            Measure::Px(v) if rise > 0.0 => v / rise,
            Measure::Px(_) => 0.0,
        }
        .clamp(0.0, 1.0);
        let tan = match self.angle {
            None => 0.0,
            Some(a) => {
                let b = meet * rise;
                let mut t = a.tan();
                if cove > 0.0 {
                    t = t.max(b / cove);
                }
                if round > 0.0 {
                    t = t.max((rise - b) / round);
                }
                // Positive, so the shader never reads it as vertical.
                t.max(1e-6)
            }
        };
        EdgeShape { cove, round, meet, tan }
    }
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// Which way a [`Profile::Cylinder`] runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Axis {
    /// Along x: the cylinder rises across y.
    Horizontal,
    /// Along y: the cylinder rises across x.
    Vertical,
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// How a node's box sits and is shaped.
///
/// **What is not here.** Paint, material and emission are a
/// [`Finish`](crate::finish::Finish) per drawn surface: a node with a border
/// or a stroke has two of those and one of these.
///
/// `elevation` is a delta in logical pixels relative to the parent's plane and
/// accumulates down the tree, so a panel raises its whole group and a knob
/// inside it raises further. This mirrors the additive accumulation the
/// existing height-map renderer already does in the framebuffer.
///
/// `profile` shapes the whole box, which is why it stayed: a border band rides
/// the same dome as the face it rims, and a path ignores relief altogether. It
/// ramps between the parent's plane and this node's elevation above it, so
/// `elevation` reads the same whatever profile is on it and whatever the parent
/// is doing — a `Dome` at `-6.0` dishes six pixels into its parent, and one at
/// `0.0` is flush.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Relief {
    pub elevation: f32,
    pub profile: Profile,
    /// How far this surface and everything under it is turned down, 1.0 for
    /// full brightness.
    ///
    /// **A multiplier on radiance, not on paint.** Dimming by scaling the
    /// colour is the obvious thing and it is wrong here: a dielectric's
    /// specular sheen is a few percent of the key whatever its albedo, so it
    /// does not scale with the paint and becomes a larger share as the surface
    /// darkens. Measured on this theme, `#27272d` dimmed to 0.4 that way comes
    /// out 49% too bright — dark rows read as barely dimmed, which is the one
    /// direction that defeats the purpose.
    ///
    /// It is also not alpha. Compositing an already-lit subtree against
    /// whatever is behind it is a different operation from turning it down, and
    /// this pipeline lights *after* the primitives are drawn.
    ///
    /// Multiplies down the tree, so a dimmed control inside a dimmed row is
    /// dimmed once by each. Diffuse, specular and emission all scale together —
    /// a muted row's indicator should go out with it.
    pub dim: f32,
}

impl Default for Relief {
    fn default() -> Self {
        Relief::FLAT
    }
}

impl Relief {
    pub const FLAT: Relief = Relief { elevation: 0.0, profile: Profile::Flat, dim: 1.0 };

    pub fn raised(elevation: f32) -> Self {
        Relief { elevation, ..Relief::FLAT }
    }

    pub fn dome(elevation: f32) -> Self {
        Relief { elevation, profile: Profile::Dome(None), ..Relief::FLAT }
    }

    /// A dome whose rim meets its plane at `radians` rather than vertically.
    pub fn capped(elevation: f32, radians: f32) -> Self {
        Relief { elevation, profile: Profile::Dome(Some(radians)), ..Relief::FLAT }
    }

    /// Turn this surface and everything under it down to `dim` of full.
    pub fn dimmed(self, dim: f32) -> Self {
        Relief { dim, ..self }
    }

    pub fn with_profile(self, profile: Profile) -> Self {
        Relief { profile, ..self }
    }
}

/// How many [`Carve`]s one node may have: as many as a renderer keeps at once
/// while it finds a point's depth through their edges.
pub const MAX_CARVES: usize = 8;

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// Another node's outline cut out of this one's, with room around it.
///
/// The cut is the other node's rounded rect grown by `gap` on every side,
/// its radii grown with it, which is the exact outline of everything within
/// `gap` of it. What is left of this node is its own outline less the cut:
/// its coverage, its border band and every profile that shapes on the distance
/// from the outline follow the cut, so a dome or a bevel slopes down into it.
///
/// An [`Profile::Edge`] is shaped per side rather than on that distance, and
/// does not on its own. The cut's own `edge` is laid along it instead, and
/// where it meets a side's edge the two turn into each other round a
/// `fillet`, as two sides' edges do round a rounded corner: the outline is
/// rounded to the fillet where the cut crosses a side, and the plateau's
/// corner there to the edge's [`Edge::plateau_radius`]. With no fillet the
/// outline comes to a point there and the two edges crease. With no `edge`
/// the cut is a cliff.
///
/// Only a filled box is carved; the node named is found in the same tree by
/// its id, whether or not it draws anything, and is cut by its laid-out rect
/// and its radius if it has one.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Carve {
    /// The node whose outline is cut out.
    pub by: crate::node::Id,
    /// How far clear of that outline the cut runs, in logical pixels.
    pub gap: f32,
    /// The edge laid along the cut. Its percentages are of half this node's
    /// shorter side, and of the rise, as a side's are.
    pub edge: Option<Edge>,
    /// The radius the outline is rounded to where the cut crosses this
    /// node's side, in logical pixels; zero for a point.
    pub fillet: f32,
}


#[cfg(test)]
mod tests {
    use super::*;

    fn edge(cove: Measure, round: Measure, meet: Measure, angle: Option<f32>) -> Edge {
        Edge { cove, round, meet, angle, plateau_radius: 0.0 }
    }

    #[test]
    fn percentages_are_of_the_half_extent_and_the_rise() {
        let e = edge(Measure::Pct(0.25), Measure::Pct(0.5), Measure::Pct(0.4), None);
        let s = e.shape(20.0, 10.0);
        assert_eq!((s.cove, s.round, s.meet, s.tan), (5.0, 10.0, 0.4, 0.0));
    }

    #[test]
    fn an_edge_wider_than_the_half_extent_is_scaled_to_fit_it() {
        let e = edge(Measure::Px(10.0), Measure::Px(30.0), Measure::Pct(0.5), None);
        let s = e.shape(20.0, 6.0);
        assert_eq!((s.cove, s.round), (5.0, 15.0));
    }

    #[test]
    fn a_meeting_height_in_pixels_is_a_share_of_the_rise_and_no_more() {
        let e = edge(Measure::Px(2.0), Measure::Px(2.0), Measure::Px(3.0), None);
        assert_eq!(e.shape(20.0, 6.0).meet, 0.5);
        assert_eq!(e.shape(20.0, -6.0).meet, 0.5);
        assert_eq!(e.shape(20.0, 2.0).meet, 1.0);
        assert_eq!(e.shape(20.0, 0.0).meet, 0.0);
    }

    /// An angle steep enough is kept. One shallower than either half's
    /// straight line is raised to the steeper line, so neither exponent goes
    /// below 1 and the halves still meet at one slope.
    #[test]
    fn a_shallow_angle_is_raised_to_the_steeper_halfs_line() {
        // Cove: 3px up over 4px. Round: 3px up over 12px.
        let at = |deg: f32| edge(Measure::Px(4.0), Measure::Px(12.0), Measure::Pct(0.5), Some(deg.to_radians())).shape(20.0, 6.0).tan;
        assert!((at(60.0) - 60f32.to_radians().tan()).abs() < 1e-6);
        assert!((at(10.0) - 0.75).abs() < 1e-6, "{}", at(10.0));
    }

    #[test]
    fn a_fit_scales_pixels_and_not_percentages() {
        assert_eq!(Measure::Px(4.0).scaled(2.0), Measure::Px(8.0));
        assert_eq!(Measure::Pct(0.5).scaled(2.0), Measure::Pct(0.5));
    }
}
