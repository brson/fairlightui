//! Physical surface description: the plane that makes this toolkit worth building.
//!
//! Every drawing primitive carries a `Surface` alongside its color. The
//! renderer writes it to a G-buffer and a deferred pass computes lighting from
//! it, so depth and material response are computed rather than painted.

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
    Bevel(f32),
    /// Inverted bevel: a recessed channel of the given width at the edge.
    Groove(f32),
}

/// An index into the [`MaterialTable`].
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash, PartialOrd, Ord)]
pub struct MaterialId(pub u8);

impl MaterialId {
    /// The default material, entry zero, which every table must define.
    pub const DEFAULT: MaterialId = MaterialId(0);
}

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
    /// Per-node multiplier on the material's emissive term.
    ///
    /// The material says what a backlit button is made of; this says how hard
    /// this particular one is driven, so a meter LED can track its signal
    /// without a material per brightness. 1.0 leaves the material alone.
    pub emissive: f32,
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
        emissive: 1.0,
    };

    pub fn raised(elevation: f32) -> Self {
        Surface { elevation, ..Surface::FLAT }
    }

    pub fn dome(elevation: f32) -> Self {
        Surface { elevation, profile: Profile::Dome, ..Surface::FLAT }
    }

    /// Drive this surface's emission, as a multiple of its material's.
    pub fn with_emissive(self, emissive: f32) -> Self {
        Surface { emissive, ..self }
    }

    pub fn with_material(self, material: MaterialId) -> Self {
        Surface { material, ..self }
    }

    pub fn with_profile(self, profile: Profile) -> Self {
        Surface { profile, ..self }
    }
}

/// The lighting response of a named material.
///
/// Keeping these in a table indexed by [`MaterialId`] means the G-buffer needs
/// eight bits for the whole material description, and the tuning surface is one
/// table rather than parameters scattered through every widget.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Material {
    pub name: &'static str,
    /// GGX roughness, 0 is a mirror and 1 is fully diffuse.
    pub roughness: f32,
    /// 0 for dielectrics, 1 for metals.
    pub metallic: f32,
    /// Specular intensity for dielectrics.
    pub specular: f32,
    /// Self-illumination as a multiple of diffuse white, added after lighting.
    ///
    /// Unbounded: 1.0 is as bright as a fully lit white surface, and the
    /// values that make a backlit control read as genuinely luminous are
    /// several times that. Whether the display can show it is the output
    /// transform's problem, not this table's.
    pub emissive: f32,
}

impl Default for Material {
    fn default() -> Self {
        Material { name: "default", roughness: 0.6, metallic: 0.0, specular: 0.5, emissive: 0.0 }
    }
}

/// The set of materials a scene can reference.
#[derive(Clone, Debug)]
pub struct MaterialTable {
    entries: Vec<Material>,
}

impl MaterialTable {
    /// The maximum number of materials, set by the eight bits the G-buffer
    /// reserves for the id.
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
            "material table is limited to {} entries by the G-buffer id width",
            Self::CAPACITY
        );
        self.entries.push(m);
        MaterialId((self.entries.len() - 1) as u8)
    }

    pub fn get(&self, id: MaterialId) -> &Material {
        self.entries.get(id.0 as usize).unwrap_or(&self.entries[0])
    }

    pub fn find(&self, name: &str) -> Option<MaterialId> {
        self.entries.iter().position(|m| m.name == name).map(|i| MaterialId(i as u8))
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
        assert_eq!(t.get(MaterialId::DEFAULT).name, "default");
    }

    #[test]
    fn push_returns_increasing_ids() {
        let mut t = MaterialTable::new();
        let a = t.push(Material { name: "aluminium", roughness: 0.35, metallic: 1.0, ..Default::default() });
        let b = t.push(Material { name: "plastic", ..Default::default() });
        assert_eq!(a, MaterialId(1));
        assert_eq!(b, MaterialId(2));
        assert_eq!(t.find("aluminium"), Some(a));
        assert_eq!(t.find("nothing"), None);
    }

    #[test]
    fn unknown_id_falls_back_to_default() {
        let t = MaterialTable::new();
        assert_eq!(t.get(MaterialId(200)).name, "default");
    }
}
