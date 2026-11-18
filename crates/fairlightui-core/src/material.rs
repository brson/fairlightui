//! What a surface is made of: the table of materials, and the grain a brushed
//! one is combed into.
//!
//! A material is *response* and nothing else -- what a surface does with the
//! light that arrives. What it returns is its albedo and what it makes is its
//! emission, and all three sit side by side in a
//! [`Finish`](crate::finish::Finish). Where the surface sits and how it is
//! shaped is a [`Relief`](crate::relief::Relief).
//!
//! Kept as a table indexed by [`MaterialId`] so the tuning surface is one
//! table rather than parameters scattered through every widget.

use crate::text::Str;
use crate::texture::Texture;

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
/// How a surface responds to light.
///
/// This is purely about *response*: emission is not here, because a material
/// describes what a surface does with light that arrives, and emission is
/// light it makes. The two sit side by side on
/// [`Finish`](crate::finish::Finish) rather than inside one another.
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
    /// This is the brushed_metal dial. `roughness` says how big the highlight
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
    /// How much of a clear lacquer covers it, from 0 for none to 1.
    ///
    /// A second, glossy dielectric layer over whatever is under it: the coat
    /// of a car's paint, a knob cap's gloss over its colour, piano black.
    /// It reflects the key and the studio as a lacquer of
    /// [`Material::clearcoat_roughness`] does, and what it reflects the
    /// surface under it does not receive, so a matte paint under a coat is a
    /// matte colour with a sharp reflection on it.
    pub clearcoat: f32,
    /// The coat's own microfacet roughness, on the same scale as
    /// `roughness`. Ignored when `clearcoat` is 0.
    ///
    /// The default,
    /// [`CLEARCOAT_ROUGHNESS`](crate::lighting::CLEARCOAT_ROUGHNESS), is a
    /// polished lacquer. Raising it gives a satin or frosted coat: the sharp
    /// reflection over the paint softens while the paint's own roughness
    /// stays what it was.
    pub clearcoat_roughness: f32,
    /// How much of a soft retroreflective sheen the surface has, from 0 for
    /// none to 1: the fibres of velvet and felt, the soft-touch coating on a
    /// hardware knob, peach-fuzz rubber.
    ///
    /// A lobe of its own (Estevez and Kulla's "Charlie") that is strongest at
    /// grazing, so it rims a dome or a rod rather than putting a highlight on
    /// a face, and the surface under it receives what it reflects. Its colour
    /// is the albedo's hue lifted halfway to white; see
    /// [`sheen_tint`](crate::lighting::sheen_tint).
    pub sheen: f32,
    /// How far the sheen's fibres lean: low is a tight rim at the silhouette,
    /// as of short-pile velvet, and high spreads it over the face, as of felt.
    /// Ignored when `sheen` is 0.
    pub sheen_roughness: f32,
    /// How the surface varies across its face: a pattern in its albedo, its
    /// roughness and its height. See [`Texture`].
    ///
    /// The one field here that is not uniform over a surface. It is still
    /// response rather than shape -- a hammered panel is a panel, and its
    /// dimples are what its metal is like -- so it belongs to the material,
    /// and the profile a node is given is laid over it.
    pub texture: Texture,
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
            clearcoat: 0.0,
            clearcoat_roughness: crate::lighting::CLEARCOAT_ROUGHNESS,
            sheen: 0.0,
            sheen_roughness: 0.5,
            texture: Texture::default(),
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

    /// Replace the entry at `id`, keeping its id, which is how a later
    /// definition of a name supersedes an earlier one without moving every
    /// finish that already refers to it.
    pub fn set(&mut self, id: MaterialId, m: Material) {
        self.entries[id.0 as usize] = m;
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
