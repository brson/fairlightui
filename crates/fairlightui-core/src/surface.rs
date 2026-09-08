//! Physical surface description: the plane that makes this toolkit worth building.
//!
//! Every drawing primitive carries a `Surface` alongside its color. The
//! renderer writes it to a G-buffer and a deferred pass computes lighting from
//! it, so depth and material response are computed rather than painted.

use crate::color::Color;
use crate::text::Str;

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// How elevation varies across a shape's interior.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Profile {
    /// Constant elevation across the whole shape.
    #[default]
    Flat,
    /// Highest at the center, falling to the base plane at the edge.
    ///
    /// This is what makes a knob a knob: one circle replaces the six nested
    /// gradient rings that were previously used to fake the same shading.
    Dome,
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
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// An index into the [`MaterialTable`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash, PartialOrd, Ord)]
pub struct MaterialId(pub u8);

impl MaterialId {
    /// The default material, entry zero, which every table must define.
    pub const DEFAULT: MaterialId = MaterialId(0);
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// The physical description of a primitive's surface.
///
/// `elevation` is a delta in logical pixels relative to the parent's plane and
/// accumulates down the tree, so a panel raises its whole group and a knob
/// inside it raises further. This mirrors the additive accumulation the
/// existing height-map renderer already does in the framebuffer.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Surface {
    pub elevation: f32,
    pub profile: Profile,
    pub material: MaterialId,
    /// Light this surface produces, in the same linear units as everything
    /// else. Black for an ordinary surface.
    ///
    /// Emission belongs here and not on the material because a material
    /// describes how a surface *responds* to light, and emission is light it
    /// *makes*. Keeping them apart means an indicator's lens can be the glossy
    /// plastic it actually is, and one lens serves every brightness rather
    /// than needing a material per level.
    ///
    /// **A colour, and independent of the node's own.** It was a scalar, and
    /// the colour emitted was the node's albedo scaled by it — so a surface
    /// was paint or light and could not be both, and a dark window with a
    /// bright lamp behind it was not expressible at all. That single colour
    /// serving two roles is what `LENS_REFLECTANCE` existed to paper over: it
    /// synthesised a plausible dark albedo for an emitter, because there was
    /// no albedo to read. There is one now, so it does not.
    ///
    /// Premultiplied: chroma times strength, which is the form that survives
    /// the G-buffer's blender. `Emission::radiance` produces it.
    pub emission: Color,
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

impl Default for Surface {
    fn default() -> Self {
        Surface::FLAT
    }
}

impl Surface {
    pub const FLAT: Surface = Surface {
        elevation: 0.0,
        profile: Profile::Flat,
        material: MaterialId::DEFAULT,
        emission: Color::BLACK,
        dim: 1.0,
    };

    pub fn raised(elevation: f32) -> Self {
        Surface { elevation, ..Surface::FLAT }
    }

    pub fn dome(elevation: f32) -> Self {
        Surface { elevation, profile: Profile::Dome, ..Surface::FLAT }
    }

    /// Drive this surface's emission, in multiples of diffuse white.
    pub fn with_emission(self, emission: Color) -> Self {
        Surface { emission, ..self }
    }

    /// Whether this surface makes any light of its own.
    pub fn emits(&self) -> bool {
        self.emission.r > 0.0 || self.emission.g > 0.0 || self.emission.b > 0.0
    }

    /// Turn this surface and everything under it down to `dim` of full.
    pub fn dimmed(self, dim: f32) -> Self {
        Surface { dim, ..self }
    }

    pub fn with_material(self, material: MaterialId) -> Self {
        Surface { material, ..self }
    }

    pub fn with_profile(self, profile: Profile) -> Self {
        Surface { profile, ..self }
    }
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// How a surface responds to light.
///
/// This is purely about *response*: emission is not here, because a material
/// describes what a surface does with light that arrives, and emission is
/// light it makes. That lives on [`Surface::emissive`].
///
/// Kept in a table indexed by [`MaterialId`] so the tuning surface is one table
/// rather than parameters scattered through every widget. The id is an
/// authoring handle only -- the renderer resolves it to these numbers when it
/// builds instances, because an index cannot be blended across an edge.
#[derive(Clone, PartialEq, Debug)]
pub struct Material {
    /// For authoring and for the viewer's inspector. Not consulted by shading.
    pub name: Str,
    /// Microfacet roughness. 0 is a mirror, 1 is fully diffuse. This is the
    /// dial that does most of the visible work.
    pub roughness: f32,
    /// 0 for dielectrics, 1 for metals, and nothing in between for a real
    /// surface.
    ///
    /// This is not a style knob: it changes what the *base colour* means. A
    /// dielectric's colour is diffuse albedo; a metal's is specular
    /// reflectance, and a metal has no diffuse term at all. See
    /// [`is_plausible_pairing`](crate::lighting::is_plausible_pairing).
    pub metallic: f32,
    /// Dielectric reflectance, on the usual 0-to-1 remapping where 0.5 gives
    /// the 4% that almost every non-metal has.
    ///
    /// Leave it at 0.5 unless there is a reason. Water, gems and coatings sit
    /// a little higher. Ignored entirely when `metallic` is 1, since a metal's
    /// reflectance comes from its base colour.
    pub specular: f32,
    /// How much the microfacets are combed into a grain, from 0 for none to 1.
    ///
    /// This is the brushed-metal dial. `roughness` says how big the highlight
    /// is; this says how much of that size is spent along [`Material::grain`]
    /// instead of across it, so the round blob becomes a streak while covering
    /// the same area. 0.9 is the practical ceiling and reads as strongly
    /// brushed; a machined faceplate is nearer 0.6.
    ///
    /// Only the specular lobe changes shape. Nothing else about the surface
    /// does, so an anisotropic material is still worth pairing with the
    /// `roughness` its finish implies.
    pub anisotropy: f32,
    /// Which way the grain runs. Ignored when `anisotropy` is 0.
    pub grain: Grain,
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// The direction a surface is brushed, sanded or turned in.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Grain {
    /// A fixed direction, in radians anticlockwise from the x axis.
    ///
    /// The grain is an orientation rather than a heading, so this is periodic
    /// in pi and `Linear(0.0)` and `Linear(PI)` are the same surface.
    Linear(f32),
    /// Around the centre of the primitive: what a lathe leaves on a knob cap.
    ///
    /// The direction is per fragment, so the highlight runs as an arc
    /// concentric with the shape rather than as a straight streak.
    Radial,
}

impl Default for Grain {
    fn default() -> Self {
        Grain::Linear(0.0)
    }
}

/// Reflectance of a dielectric at `specular` = 1.
///
/// The 0-to-1 `specular` value is a remapping of this, so 0.5 gives the 4% that
/// almost every non-metal has. Public because the renderer needs the same
/// number: see `fairlightui-gpu`'s shader preamble.
pub const DIELECTRIC_F0: f32 = 0.08;

impl Material {
    /// The dielectric reflectance the 0-to-1 `specular` value stands for.
    pub fn f0(&self) -> f32 {
        DIELECTRIC_F0 * self.specular
    }
}

impl Default for Material {
    fn default() -> Self {
        Material {
            name: Str::Static("default"),
            roughness: 0.6,
            metallic: 0.0,
            specular: 0.5,
            anisotropy: 0.0,
            grain: Grain::Linear(0.0),
        }
    }
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// The set of materials a scene can reference.
#[derive(Clone, Debug)]
pub struct MaterialTable {
    entries: Vec<Material>,
}

impl MaterialTable {
    /// The maximum number of materials, set by the width of [`MaterialId`].
    ///
    /// The G-buffer used to set it, and no longer does: it carries a material's
    /// numbers rather than its id.
    pub const CAPACITY: usize = 256;

    pub fn new() -> Self {
        MaterialTable { entries: vec![Material::default()] }
    }

    /// Add a material and return its id.
    ///
    /// # Panics
    ///
    /// Panics if the table already holds [`MaterialTable::CAPACITY`] entries.
    pub fn push(&mut self, m: Material) -> MaterialId {
        assert!(
            self.entries.len() < Self::CAPACITY,
            "material table is limited to {} entries by the width of a MaterialId",
            Self::CAPACITY
        );
        self.entries.push(m);
        MaterialId((self.entries.len() - 1) as u8)
    }

    pub fn get(&self, id: MaterialId) -> &Material {
        self.entries.get(id.0 as usize).unwrap_or(&self.entries[0])
    }

    pub fn find(&self, name: &str) -> Option<MaterialId> {
        self.entries.iter().position(|m| m.name.as_str() == name).map(|i| MaterialId(i as u8))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        false
    }

    pub fn iter(&self) -> impl Iterator<Item = &Material> {
        self.entries.iter()
    }
}

impl Default for MaterialTable {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_material_is_entry_zero() {
        let t = MaterialTable::new();
        assert_eq!(t.len(), 1);
        assert_eq!(t.get(MaterialId::DEFAULT).name.as_str(), "default");
    }

    #[test]
    fn the_default_specular_is_four_percent() {
        // The value almost every dielectric has, and the reason 0.5 rather
        // than 0.04 is the number an author sees.
        assert!((Material::default().f0() - 0.04).abs() < 1e-6);
    }

    #[test]
    fn push_returns_increasing_ids() {
        let mut t = MaterialTable::new();
        let a = t.push(Material {
            name: Str::Static("aluminium"),
            roughness: 0.35,
            metallic: 1.0,
            ..Default::default()
        });
        let b = t.push(Material { name: Str::Static("plastic"), ..Default::default() });
        assert_eq!(a, MaterialId(1));
        assert_eq!(b, MaterialId(2));
        assert_eq!(t.find("aluminium"), Some(a));
        assert_eq!(t.find("nothing"), None);
    }

    #[test]
    fn unknown_id_falls_back_to_default() {
        let t = MaterialTable::new();
        assert_eq!(t.get(MaterialId(200)).name.as_str(), "default");
    }
}
