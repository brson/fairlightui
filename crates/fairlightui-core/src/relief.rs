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

