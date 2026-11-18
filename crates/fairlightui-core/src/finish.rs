//! The paint, material and light of one drawn surface. Its shape is its
//! [`Relief`](crate::relief::Relief).
//!
//! # Why these three and not others
//!
//! [`Relief`](crate::relief::Relief), the shape of a surface, used to carry
//! `material` and `emission` as well, under the name `Surface`, and the split
//! was not a judgement about physics — it was where the fields happened to be
//! put while emission was still a scalar multiplying a node's one colour. What separates them is how
//! [`flatten`](crate::display::flatten) treats them:
//!
//! - `elevation` accumulates down the tree and `dim` multiplies down it. They
//!   describe a *node* and everything under it.
//! - `profile` shapes the node's whole box, and a border band sits on the same
//!   dome as the face it rims. A path ignores it entirely.
//! - `albedo`, `material` and `emission` are read once, at the surface that
//!   carries them, and passed straight through.
//!
//! So the last three travel together, next to each other, once per drawn
//! thing — which is also what the deferred renderer has always done: a
//! fragment has a base colour, a roughness and metalness, and an emission,
//! and it has never known which node it came from.
//!
//! # What it buys
//!
//! A node draws more than one surface whenever it has a border or a stroke,
//! and those used to share the node's single material and single emission.
//! A lit ring around an unlit panel, a matte pointer over a dial that glows,
//! a brushed_metal rim on a plastic face: each is one node with two finishes.
//!
//! [`is_plausible_pairing`](crate::lighting::is_plausible_pairing) is the
//! other half of the argument. A metal's base colour *is* its specular
//! reflectance, so a dark base with `metallic` above a half is not a surface
//! that exists — and only the pair says so. The pair is one value now.

use crate::color::{Brush, Color};
use crate::material::MaterialId;

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// The paint, material and light of one drawn surface.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Finish {
    /// The fraction of incident light this surface returns.
    ///
    /// Albedo, not "colour": for a dielectric it is diffuse reflectance and
    /// for a metal it is specular reflectance, which is why the plausible
    /// range depends on `material`.
    pub albedo: Brush,
    /// What it is made of, as an index into the
    /// [`MaterialTable`](crate::material::MaterialTable).
    pub material: MaterialId,
    /// Light this surface produces, in the same linear units as everything
    /// else, and black for an ordinary surface.
    ///
    /// Independent of `albedo` rather than derived from it: a dark window with
    /// a bright lamp behind it is what an indicator physically is, and while
    /// emission was a multiplier on the paint it could not be said at all.
    ///
    /// Premultiplied, chroma times strength, which is the form that survives
    /// the G-buffer's blender. [`Emission::radiance`](crate::paint_kind::Emission::radiance)
    /// produces it.
    pub emission: Color,
}

impl Finish {
    /// Nothing drawn: transparent paint, no light.
    pub const NONE: Finish = Finish {
        albedo: Brush::NONE,
        material: MaterialId::DEFAULT,
        emission: Color::BLACK,
    };

    /// Plain paint, in the default material, making no light.
    pub fn new(albedo: impl Into<Brush>) -> Self {
        Finish { albedo: albedo.into(), material: MaterialId::DEFAULT, emission: Color::BLACK }
    }

    pub fn with_material(self, material: MaterialId) -> Self {
        Finish { material, ..self }
    }

    /// Drive this surface's emission, in multiples of diffuse white.
    pub fn with_emission(self, emission: Color) -> Self {
        Finish { emission, ..self }
    }

    pub fn with_albedo(self, albedo: impl Into<Brush>) -> Self {
        Finish { albedo: albedo.into(), ..self }
    }

    /// The same surface with its light turned down (or up), which is what
    /// driving an indicator from a signal does.
    ///
    /// The paint does not move: a lens is as dark as it is whatever sits
    /// behind it, so a driven indicator and an idle one differ in exactly one
    /// term.
    pub fn dimmed(self, k: f32) -> Self {
        Finish { emission: self.emission.scale(k), ..self }
    }

    /// Whether this surface makes any light of its own.
    pub fn emits(&self) -> bool {
        self.emission.r > 0.0 || self.emission.g > 0.0 || self.emission.b > 0.0
    }

    /// Whether drawing this would put nothing on the screen.
    ///
    /// Decided by the paint alone, emission or not. The paint's alpha is the
    /// surface's coverage, and a surface's light is weighted by its coverage
    /// as everything else about it is, so transparent paint makes no light
    /// either: there is no lamp behind clear glass. A lamp is a surface of its
    /// own, under the glass.
    pub fn is_invisible(&self) -> bool {
        self.albedo.is_invisible()
    }

    /// The single colour a consumer that cannot draw a gradient should use.
    pub fn solid(&self) -> Color {
        match self.albedo {
            Brush::Solid(c) => c,
            Brush::Linear { from, .. } => from,
        }
    }
}

impl Default for Finish {
    fn default() -> Self {
        Finish::NONE
    }
}

impl From<Color> for Finish {
    fn from(c: Color) -> Self {
        Finish::new(c)
    }
}

impl From<Brush> for Finish {
    fn from(b: Brush) -> Self {
        Finish::new(b)
    }
}

/// Reflectance that has been checked against the physical range. There is no
/// `From<Emission>` to match it, on purpose — see the note on
/// [`Emission`](crate::paint_kind::Emission)'s conversion to a brush.
impl From<crate::paint_kind::Albedo> for Finish {
    fn from(a: crate::paint_kind::Albedo) -> Self {
        Finish::new(a.color())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_colour_is_a_finish_so_the_simple_case_stays_simple() {
        let f: Finish = Color::hex(0x3f3f3f).into();
        assert_eq!(f.material, MaterialId::DEFAULT);
        assert!(!f.emits());
        assert!(!f.is_invisible());
    }

    #[test]
    fn transparent_paint_is_invisible_however_much_light_it_makes() {
        // The renderer weights emission by the paint's alpha, so a lamp
        // behind clear glass draws nothing, and flattening should not keep a
        // command for it.
        let f = Finish::new(Color::TRANSPARENT).with_emission(Color::WHITE.scale(6.0));
        assert!(f.is_invisible());
        assert!(Finish::NONE.is_invisible());
    }
}
