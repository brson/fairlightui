//! Procedural surface texture: the variation a real finish has across its
//! face, computed where it is drawn rather than read from an image.
//!
//! A texture changes three things the renderer already carries for every
//! surface -- the albedo, the roughness and the elevation -- and adds nothing
//! of its own to the G-buffer. The elevation is the one that makes it relief:
//! the deferred pass takes its normal from the elevation's differences, so a
//! height added here is lit, coated, occluded and shadowed like any other.
//!
//! The pattern is gradient noise summed over a few octaves, or cells with
//! that noise over them, and each octave fades out before it reaches the
//! pixel grid. A UI has no perspective, so how many device pixels a feature
//! covers is known from the fit alone and the cut-off is exact rather than
//! estimated from derivatives. What falls below it is not drawn, which is the
//! band-limited answer: noise finer than a pixel would only alias.
//!
//! **What is not drawn still counts.** Relief too fine to resolve is what a
//! rough surface *is*, so the slopes of the octaves faded out are added to the
//! roughness instead (the third value [`Texture::field`] returns). A textured
//! surface seen small is then a little rougher rather than a little glossier,
//! and zooming moves detail between the two without changing the surface.
//!
//! The renderer's shader computes the same values, step for step. Every step
//! is either an integer hash or plain `f32` arithmetic, so the two agree to
//! rounding;
//! `the_cpu_preview_predicts_a_textured_surface` in `fairlightui-gpu` holds
//! them together.

use crate::material::Grain;

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// What a surface's texture is made of.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Pattern {
    /// No texture: the surface is uniform.
    #[default]
    None,
    /// Noise with no direction: powder coat, bead blasting, cast metal, stone.
    Noise,
    /// Noise drawn out along the material's [`Grain`]: the lines a brush
    /// leaves along a linear grain, the rings a lathe leaves around a radial
    /// one.
    Streaks,
    /// Cells, each a shallow bowl, meeting at ridges: the dimples of a
    /// planishing hammer, peened metal, an orange's skin. Finer octaves are
    /// noise over them.
    Dimples,
    /// Cells, each a rounded plateau, parted by grooves: leather, pebbled
    /// plastic, crazed glaze. Finer octaves are noise over them.
    Pebbles,
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// How a surface varies across its face.
///
/// Lengths are in logical pixels and scale with the fit, as every other
/// length does. The amounts are each about the largest departure the pattern
/// makes, which most of the surface stays well inside.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Texture {
    /// Which pattern, if any.
    pub pattern: Pattern,
    /// The size of the pattern's largest features, in logical pixels.
    ///
    /// Each finer octave is half the size of the one before. An octave whose
    /// features would be smaller than [`TONE_FINEST`] device pixels is not
    /// drawn, so a texture smaller than that is no texture.
    pub scale: f32,
    /// How far the surface rises and falls, in logical pixels.
    ///
    /// Relief is the strongest of the three: a few tenths of a pixel reads
    /// as hammered. Octaves finer than [`RELIEF_FINEST`] device pixels add
    /// none, since a normal differenced from neighbouring pixels cannot show
    /// them.
    pub relief: f32,
    /// How much the albedo varies, as a fraction of itself. The average is
    /// the albedo.
    pub tone: f32,
    /// How much the roughness varies, on the roughness's own scale.
    pub gloss: f32,
    /// How many times longer a streak is than it is wide. Only
    /// [`Pattern::Streaks`] reads it.
    pub stretch: f32,
    /// How much each finer octave contributes, as a fraction of the one
    /// before: low is smooth, high is gritty.
    pub detail: f32,
    /// Which of the pattern's variants. Two surfaces of the same texture and
    /// seed side by side are identical, which is why each command adds its
    /// own; see [`Texture::seeded`].
    ///
    /// Only the low 24 bits ([`SEED_MASK`]) reach the renderer, which carries
    /// a seed as an `f32`.
    pub seed: u32,
}

impl Default for Texture {
    fn default() -> Self {
        Texture {
            pattern: Pattern::None,
            scale: 4.0,
            relief: 0.0,
            tone: 0.0,
            gloss: 0.0,
            stretch: 24.0,
            detail: 0.5,
            seed: 0,
        }
    }
}

/// The bits of a [`Texture::seed`] the renderer keeps.
pub const SEED_MASK: u32 = (1 << crate::display::SEED_BITS) - 1;

/// How many octaves a pattern sums at most.
pub const OCTAVES: u32 = 5;

/// The feature size, in device pixels, at which an octave's tone and gloss
/// have faded out. Whole at twice this.
pub const TONE_FINEST: f32 = 1.0;

/// The feature size, in device pixels, at which an octave's relief has faded
/// out. Whole at twice this.
///
/// Coarser than [`TONE_FINEST`] because the normal is a difference across two
/// pixels, which turns finer relief into speckle rather than into a surface.
pub const RELIEF_FINEST: f32 = 2.0;

/// How many cells a [`Pattern::Streaks`] pattern has around its centre on a
/// radial grain, at its largest octave and a `stretch` of 1.
///
/// A turned surface's pattern is periodic around the centre, so its cells
/// are counted around the circle rather than measured in pixels, and the
/// count has to be a whole number for the pattern to meet itself. The rings
/// are measured in pixels as usual.
pub const RADIAL_CELLS: f32 = 512.0;

/// Scales the summed noise so its peaks are near 1 and an amount reads as
/// about the largest departure. Gradient noise alone peaks near 0.7 and
/// mostly stays under 0.3.
pub const NOISE_GAIN: f32 = 1.6;

impl Texture {
    /// This texture as one command wears it: the material's seed with the
    /// command's added, as the renderer adds them. See
    /// [`Physical::seed`](crate::display::Physical::seed).
    pub fn seeded(mut self, node: u32) -> Texture {
        self.seed = (self.seed & SEED_MASK).wrapping_add(node & SEED_MASK);
        self
    }

    /// Whether this texture changes anything.
    pub fn is_none(&self) -> bool {
        self.pattern == Pattern::None
    }

    /// The pattern's fields at a point: what the tone and gloss are scaled
    /// by and what the relief is, each about -1 to 1, and the variance of the
    /// slope the relief would have had in the octaves too fine to draw, per
    /// device pixel of relief squared.
    ///
    /// `p` and `centre` are in device pixels from the surface's anchor, and
    /// `unit` is device pixels per logical pixel. `centre` is where a radial
    /// grain turns about and is not read otherwise. The first two differ only
    /// in which octaves they keep; see [`RELIEF_FINEST`]. The third is
    /// applied by [`fold`](Self::fold).
    ///
    /// Must match `texture_field` in `fairlightui-gpu`'s shaders.
    pub fn field(&self, grain: Grain, p: [f32; 2], centre: [f32; 2], unit: f32) -> [f32; 3] {
        let cell = self.scale * unit;
        let (q, period, along_at) = match (self.pattern, grain) {
            (Pattern::None, _) => return [0.0; 3],
            (Pattern::Noise | Pattern::Dimples | Pattern::Pebbles, _) => {
                ([p[0] / cell, p[1] / cell], 0.0, f32::INFINITY)
            }
            (Pattern::Streaks, Grain::Linear(angle)) => {
                let (s, c) = angle.sin_cos();
                let along = p[0] * c + p[1] * s;
                let across = -p[0] * s + p[1] * c;
                ([across / cell, along / (cell * self.stretch)], 0.0, f32::INFINITY)
            }
            (Pattern::Streaks, Grain::Radial) => {
                let o = [p[0] - centre[0], p[1] - centre[1]];
                let r = (o[0] * o[0] + o[1] * o[1]).sqrt();
                let turn = o[1].atan2(o[0]) / std::f32::consts::TAU;
                let cells = radial_cells(self.stretch);
                // How long a cell is around the circle at this radius, at
                // the largest octave.
                ([r / cell, turn * cells], cells, std::f32::consts::TAU * r / cells)
            }
        };
        fbm(self.pattern, q, period, cell, along_at, self.detail, self.seed)
    }

    /// A roughness with the unresolved relief `fine` folded into it, as
    /// [`Texture::field`] gave it, for a texture drawn at `unit` under a rig
    /// whose `relief` is `rig_relief`.
    ///
    /// The slopes add in variance to the microfacets' own: GGX's alpha
    /// squared is about twice the slope variance, as Beckmann's is, so
    /// `alpha^2 + 2 * sigma^2`. The rig's relief scales the slopes as it
    /// scales every height the deferred pass differences.
    ///
    /// Must match `textured` in `fairlightui-gpu`'s shaders.
    pub fn fold(&self, roughness: f32, fine: f32, unit: f32, rig_relief: f32) -> f32 {
        let h = self.relief * unit * rig_relief;
        let a = roughness * roughness;
        (a * a + 2.0 * fine * h * h).sqrt().sqrt()
    }
}

/// The whole number of cells around the circle a radial streak pattern has.
pub fn radial_cells(stretch: f32) -> f32 {
    (RADIAL_CELLS / stretch.max(1.0)).round().max(1.0)
}

/// The root mean square of [`gradient_noise`]'s slope, per cell. Measured:
/// `the_slopes_are_what_the_fold_assumes`.
pub const NOISE_SLOPE: f32 = 0.71;

/// The dimple's height is the squared distance to the nearest cell point,
/// less its mean, which is this.
pub const DIMPLE_MEAN: f32 = 0.22;
/// Its slope, per cell, as [`NOISE_SLOPE`] is.
pub const DIMPLE_SLOPE: f32 = 0.94;

/// How wide a pebble's groove is, from where two cells meet to where the
/// plateau begins, as a fraction of a cell.
pub const PEBBLE_GROOVE: f32 = 0.3;
/// The pebble's plateau height, from 0 in a groove to 1, averages this.
pub const PEBBLE_MEAN: f32 = 0.66;
/// Brings the pebble's spread to gradient noise's, so a cell octave weighs
/// what a noise octave does in the sum.
pub const PEBBLE_SCALE: f32 = 0.45;
/// Its slope, per cell, scaled, as [`NOISE_SLOPE`] is.
pub const PEBBLE_SLOPE: f32 = 2.1;

/// Octaves at `q`, faded by size, as `[tone, relief, fine]`; see
/// [`Texture::field`].
///
/// The largest octave is the pattern's own shape -- noise, or a cell -- and
/// every finer one is [`gradient_noise`]. `cell` is the largest octave's cell
/// across, in device pixels, and `along` its length the other way, which is
/// infinite except around a radial grain, where it shrinks toward the centre.
/// An octave fades by the smaller, and a pebble's by its groove, which is
/// what is finest about it.
fn fbm(pattern: Pattern, q: [f32; 2], period: f32, cell: f32, along: f32, detail: f32, seed: u32) -> [f32; 3] {
    let mut amp = 1.0;
    let mut norm = 0.0;
    let mut tone = 0.0;
    let mut relief = 0.0;
    let mut fine = 0.0;
    let mut scale = 1.0;
    for i in 0..OCTAVES {
        let (finest, slope) = match (i, pattern) {
            (0, Pattern::Dimples) => (1.0, DIMPLE_SLOPE),
            (0, Pattern::Pebbles) => (2.0 * PEBBLE_GROOVE, PEBBLE_SLOPE),
            _ => (1.0, NOISE_SLOPE),
        };
        let size = (cell / scale).min(along / scale);
        let wt = (size * finest / TONE_FINEST - 1.0).clamp(0.0, 1.0);
        let wr = (size * finest / RELIEF_FINEST - 1.0).clamp(0.0, 1.0);
        norm += amp;
        if wt > 0.0 {
            let at = [q[0] * scale, q[1] * scale];
            let n = match (i, pattern) {
                (0, Pattern::Dimples) => {
                    let w = cells(at, seed);
                    w[0] * w[0] - DIMPLE_MEAN
                }
                (0, Pattern::Pebbles) => {
                    let w = cells(at, seed);
                    (smoothstep(PEBBLE_GROOVE, w[1] - w[0]) - PEBBLE_MEAN) * PEBBLE_SCALE
                }
                _ => gradient_noise(at, period * scale, seed.wrapping_add(i)),
            };
            tone += amp * wt * n;
            relief += amp * wr * n;
        }
        // The slope this octave would have had, in the part of it not drawn.
        let missing = (1.0 - wr) * amp * slope / size;
        fine += missing * missing;
        amp *= detail;
        scale *= 2.0;
    }
    let k = NOISE_GAIN / norm;
    [tone * k, relief * k, fine * k * k]
}

/// Hermite's step from 0 at 0 to 1 at `edge`.
fn smoothstep(edge: f32, x: f32) -> f32 {
    let t = (x / edge).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Worley's cells: the distances from `q` to the nearest and second-nearest
/// of one point scattered in each unit cell, searched over the nine cells
/// about `q`'s.
///
/// Nine rather than the twenty-five that would make the second distance
/// exact: it is wrong only where a cell's point sits in a far corner, where
/// it makes a groove a little wider, and the shader pays for every cell.
pub fn cells(q: [f32; 2], seed: u32) -> [f32; 2] {
    let ix = q[0].floor() as i32;
    let iy = q[1].floor() as i32;
    let f = [q[0] - ix as f32, q[1] - iy as f32];
    let s = pcg(seed);
    let mut d1 = 8.0f32;
    let mut d2 = 8.0f32;
    for dy in -1..=1 {
        let row = pcg((iy.wrapping_add(dy) as u32).wrapping_add(s));
        for dx in -1..=1 {
            let h = pcg((ix.wrapping_add(dx) as u32).wrapping_add(row));
            let px = dx as f32 + (h & 0xffff) as f32 / 65536.0 - f[0];
            let py = dy as f32 + (h >> 16) as f32 / 65536.0 - f[1];
            let d = px * px + py * py;
            if d < d1 {
                d2 = d1;
                d1 = d;
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    [d1.sqrt(), d2.sqrt()]
}

/// Gradient noise on the unit lattice, about -0.7 to 0.7. Periodic in y with
/// `period` cells when that is positive.
pub fn gradient_noise(q: [f32; 2], period: f32, seed: u32) -> f32 {
    let i = [q[0].floor(), q[1].floor()];
    let f = [q[0] - i[0], q[1] - i[1]];
    let u = [fade(f[0]), fade(f[1])];
    let ix = i[0] as i32;
    let iy = i[1] as i32;
    let p = period as i32;
    let wrap = |y: i32| if p > 0 { y.rem_euclid(p) } else { y };
    let corner = |dx: i32, dy: i32| {
        let g = gradient(hash(ix.wrapping_add(dx) as u32, wrap(iy.wrapping_add(dy)) as u32, seed));
        g[0] * (f[0] - dx as f32) + g[1] * (f[1] - dy as f32)
    };
    let a = corner(0, 0) + (corner(1, 0) - corner(0, 0)) * u[0];
    let b = corner(0, 1) + (corner(1, 1) - corner(0, 1)) * u[0];
    a + (b - a) * u[1]
}

/// Perlin's quintic, which has no second-derivative seam at a cell's edge.
/// Relief needs that, since its normal is a derivative and a kink in it is a
/// visible line.
fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// A lattice point's gradient, each component -1 to 1, from its hash.
fn gradient(h: u32) -> [f32; 2] {
    [(h & 0xffff) as f32 / 32767.5 - 1.0, (h >> 16) as f32 / 32767.5 - 1.0]
}

/// One step of PCG, as Jarzynski and Olano recommend for hashing on a GPU.
fn pcg(v: u32) -> u32 {
    let state = v.wrapping_mul(747796405).wrapping_add(2891336453);
    let word = ((state >> ((state >> 28) + 4)) ^ state).wrapping_mul(277803737);
    (word >> 22) ^ word
}

/// A lattice point and seed to 32 well-mixed bits.
fn hash(x: u32, y: u32, seed: u32) -> u32 {
    pcg(x.wrapping_add(pcg(y.wrapping_add(pcg(seed)))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(scale: f32) -> Texture {
        Texture { pattern: Pattern::Noise, scale, tone: 1.0, ..Default::default() }
    }

    fn stats(t: &Texture, grain: Grain, unit: f32, n: u32) -> (f32, f32) {
        let mut sum = 0.0;
        let mut sq = 0.0;
        for y in 0..n {
            for x in 0..n {
                let p = [x as f32 + 0.5, y as f32 + 0.5];
                let v = t.field(grain, p, [n as f32 * 0.5; 2], unit)[0];
                sum += v;
                sq += v * v;
            }
        }
        let count = (n * n) as f32;
        let mean = sum / count;
        (mean, (sq / count - mean * mean).sqrt())
    }

    #[test]
    fn a_pattern_averages_to_nothing() {
        // The tone multiplies the albedo by `1 + tone * n`, so a pattern
        // whose mean is not zero would change the colour as well as varying
        // it.
        for grain in [Grain::Linear(0.3), Grain::Radial] {
            for pattern in [Pattern::Noise, Pattern::Streaks, Pattern::Dimples, Pattern::Pebbles] {
                let t = Texture { pattern, ..noise(6.0) };
                let (mean, sd) = stats(&t, grain, 1.0, 256);
                assert!(mean.abs() < 0.05, "{pattern:?} on {grain:?} averaged {mean}");
                assert!(sd > 0.15, "{pattern:?} on {grain:?} hardly varied: {sd}");
            }
        }
    }

    #[test]
    fn a_pattern_scales_with_the_fit() {
        // At twice the unit the same logical point is twice as many device
        // pixels from the anchor, and has to be the same point of the
        // pattern -- provided no octave is cut off at one unit and kept at
        // the other, which a coarse scale and one octave arranges.
        let t = Texture { detail: 0.0, ..noise(16.0) };
        for (x, y) in [(3.0, 7.5), (40.25, 11.0), (-9.0, 100.0)] {
            let one = t.field(Grain::Linear(0.0), [x, y], [0.0; 2], 1.0);
            let two = t.field(Grain::Linear(0.0), [x * 2.0, y * 2.0], [0.0; 2], 2.0);
            assert!((one[0] - two[0]).abs() < 1e-5, "{one:?} at 1x, {two:?} at 2x");
        }
    }

    #[test]
    fn what_is_finer_than_a_pixel_is_not_drawn() {
        let fine = noise(TONE_FINEST);
        assert_eq!(stats(&fine, Grain::Linear(0.0), 1.0, 32).1, 0.0);
        // Relief keeps fewer octaves than tone does: at a scale between the
        // two cut-offs there is tone and no relief.
        let between = Texture { relief: 1.0, ..noise(RELIEF_FINEST) };
        let f = between.field(Grain::Linear(0.0), [10.3, 4.7], [0.0; 2], 1.0);
        assert!(f[0] != 0.0 && f[1] == 0.0, "{f:?}");
    }

    #[test]
    fn relief_too_fine_to_draw_is_roughness_instead() {
        let t = |scale| Texture { relief: 0.5, ..noise(scale) };
        let rough = |scale: f32, unit| {
            let t = t(scale);
            let f = t.field(Grain::Linear(0.0), [10.3, 4.7], [0.0; 2], unit);
            t.fold(0.3, f[2], unit, 1.0)
        };
        // Some of the finest octaves are always past the cut-off, so a
        // texture with relief is never quite as glossy as without it; the
        // smaller it is drawn, the more of it is roughness.
        assert!(rough(32.0, 1.0) > 0.3);
        assert!(rough(1.0, 1.0) > rough(4.0, 1.0) && rough(4.0, 1.0) > rough(32.0, 1.0));
        // Zoom in and detail moves out of the roughness into the picture.
        assert!(rough(4.0, 4.0) < rough(4.0, 1.0));
        // And no relief is no roughness, however fine.
        let flat = noise(1.0);
        let f = flat.field(Grain::Linear(0.0), [10.3, 4.7], [0.0; 2], 1.0);
        assert!((flat.fold(0.3, f[2], 1.0, 1.0) - 0.3).abs() < 1e-6);
    }

    /// The root mean square slope of `g`, per unit, by central differences.
    fn slope(g: impl Fn([f32; 2]) -> f32) -> f32 {
        let (mut sum, n, e) = (0.0f64, 300, 1e-3f32);
        for y in 0..n {
            for x in 0..n {
                let q = [x as f32 * 0.0731 + 0.3, y as f32 * 0.0677 + 0.1];
                let dx = (g([q[0] + e, q[1]]) - g([q[0] - e, q[1]])) / (2.0 * e);
                let dy = (g([q[0], q[1] + e]) - g([q[0], q[1] - e])) / (2.0 * e);
                sum += (dx * dx + dy * dy) as f64;
            }
        }
        (sum / (n * n) as f64).sqrt() as f32
    }

    #[test]
    fn the_slopes_are_what_the_fold_assumes() {
        let near = |got: f32, want: f32| (got - want).abs() < want * 0.1;
        let noise = slope(|q| gradient_noise(q, 0.0, 3));
        assert!(near(noise, NOISE_SLOPE), "noise {noise}");
        let dimple = slope(|q| cells(q, 3)[0].powi(2));
        assert!(near(dimple, DIMPLE_SLOPE), "dimple {dimple}");
        let pebble = slope(|q| {
            let w = cells(q, 3);
            smoothstep(PEBBLE_GROOVE, w[1] - w[0]) * PEBBLE_SCALE
        });
        assert!(near(pebble, PEBBLE_SLOPE), "pebble {pebble}");
    }

    #[test]
    fn a_cell_is_a_bowl_or_a_plateau() {
        // At a cell's point a dimple is at its deepest and a pebble at its
        // highest; where two cells meet, the reverse.
        let w = cells([0.5, 0.5], 1);
        assert!(w[0] < w[1]);
        let mut centre = [0.0, 0.0];
        let mut edge = [0.0, 0.0];
        for i in 0..2000 {
            let q = [i as f32 * 0.137, i as f32 * 0.071];
            let w = cells(q, 4);
            if w[0] < 0.05 {
                centre = [w[0], w[1]];
            }
            if w[1] - w[0] < 0.01 {
                edge = [w[0], w[1]];
            }
        }
        assert!(centre[0] * centre[0] < edge[0] * edge[0], "a dimple is not deepest at its point");
        assert!(
            smoothstep(PEBBLE_GROOVE, centre[1] - centre[0]) > smoothstep(PEBBLE_GROOVE, edge[1] - edge[0]),
            "a pebble is not highest at its point"
        );
    }

    #[test]
    fn a_streak_runs_along_its_grain() {
        // Along the grain the pattern changes `stretch` times more slowly
        // than across it.
        let t = Texture { pattern: Pattern::Streaks, stretch: 32.0, ..noise(4.0) };
        let roughness = |dx: f32, dy: f32| {
            let mut s = 0.0;
            for i in 0..512 {
                let p = [i as f32 * 0.37 + 50.0, i as f32 * 0.21 + 50.0];
                let a = t.field(Grain::Linear(0.0), p, [0.0; 2], 1.0)[0];
                let b = t.field(Grain::Linear(0.0), [p[0] + dx, p[1] + dy], [0.0; 2], 1.0)[0];
                s += (a - b).abs();
            }
            s
        };
        let (along, across) = (roughness(1.0, 0.0), roughness(0.0, 1.0));
        assert!(along * 8.0 < across, "along {along}, across {across}");
    }

    #[test]
    fn a_turned_pattern_meets_itself_all_the_way_round() {
        // The angle jumps from a half turn to minus a half turn on the
        // negative x axis, and the lattice's period has to hide it.
        let t = Texture { pattern: Pattern::Streaks, stretch: 6.0, ..noise(4.0) };
        let at = |y: f32| t.field(Grain::Radial, [-60.0, y], [0.0; 2], 1.0)[0];
        let (above, below) = (at(-0.01), at(0.01));
        assert!((above - below).abs() < 0.01, "{above} above the seam and {below} below it");
    }

    #[test]
    fn the_hash_is_pinned() {
        // The reference PCG's outputs. The shader's copy is held to these
        // through `the_cpu_preview_predicts_a_textured_surface`; this catches
        // a change on this side without a GPU.
        assert_eq!(pcg(0), 129708002);
        assert_eq!(pcg(1), 2831084092);
        assert_eq!(hash(3, 4, 5), hash(3, 4, 5));
        assert_ne!(hash(3, 4, 5), hash(4, 3, 5));
    }
}

