//! Where a frame differs from the last, and how far each pass carries it.
//!
//! A retained frame keeps every attachment between frames and redraws only
//! what changed. What changed in the G-buffer is found by comparing this
//! frame's instances with the last's; each later pass reads its input over
//! some neighbourhood, so the region a pass must recompute is the region its
//! input changed over, grown by how far that pass reads. Every region here is
//! derived that way, from what the shader reads, rather than padded by a
//! margin chosen by eye: a partial redraw must be the same picture as a whole
//! one, to the bit, and
//! `a_retained_frame_redrawn_in_part_is_the_frame_drawn_whole` in
//! `tests/render.rs` holds it to that.
//!
//! The same derivation draws a whole frame: its targets cleared are the last
//! frame of a scene with nothing in it, and what changed is everything drawn.

use crate::{GlyphInst, Globals, Instance, StrokeInst};

/// A rectangle of texels, `x0..x1` by `y0..y1`, at some level of some chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Region {
    pub x0: i32,
    pub y0: i32,
    pub x1: i32,
    pub y1: i32,
}

impl Region {
    pub const EMPTY: Region = Region { x0: 0, y0: 0, x1: 0, y1: 0 };

    pub fn whole((w, h): (u32, u32)) -> Region {
        Region { x0: 0, y0: 0, x1: w as i32, y1: h as i32 }
    }

    pub fn is_empty(&self) -> bool {
        self.x1 <= self.x0 || self.y1 <= self.y0
    }

    pub fn union(self, o: Region) -> Region {
        if self.is_empty() {
            return o;
        }
        if o.is_empty() {
            return self;
        }
        Region { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }

    pub fn intersect(self, o: Region) -> Region {
        let r = Region { x0: self.x0.max(o.x0), y0: self.y0.max(o.y0), x1: self.x1.min(o.x1), y1: self.y1.min(o.y1) };
        if r.is_empty() { Region::EMPTY } else { r }
    }

    /// Grown by `by` texels on every side, and kept within `size`.
    pub fn grow(self, by: i32, size: (u32, u32)) -> Region {
        if self.is_empty() {
            return self;
        }
        Region { x0: self.x0 - by, y0: self.y0 - by, x1: self.x1 + by, y1: self.y1 + by }.intersect(Region::whole(size))
    }

    /// The texels covering a rectangle in pixels, `[x0, y0, x1, y1]`.
    fn covering(r: [f32; 4], size: (u32, u32)) -> Region {
        Region { x0: r[0].floor() as i32, y0: r[1].floor() as i32, x1: r[2].ceil() as i32, y1: r[3].ceil() as i32 }
            .intersect(Region::whole(size))
    }

    /// As `set_scissor_rect` takes it.
    pub fn scissor(&self) -> (u32, u32, u32, u32) {
        if self.is_empty() {
            return (0, 0, 0, 0);
        }
        (self.x0 as u32, self.y0 as u32, (self.x1 - self.x0) as u32, (self.y1 - self.y0) as u32)
    }
}

/// The texels of the level below, `size` large, that changed when `r` of the
/// level above did, for a pass whose texel `x` reads `2x .. 2x + 3` above.
///
/// That is the pyramid's (its highest is over three by three) and the bloom
/// chain's down passes (a bilinear tap at the centre of a block of two, which
/// on an odd level falls a little past it).
pub(crate) fn halved(r: Region, size: (u32, u32)) -> Region {
    if r.is_empty() {
        return r;
    }
    let lo = |v: i32| (v - 2).max(0) / 2;
    let hi = |v: i32| (v + 1) / 2;
    Region { x0: lo(r.x0), y0: lo(r.y0), x1: hi(r.x1), y1: hi(r.y1) }.intersect(Region::whole(size))
}

/// The texels of the level above, `size` large, that a pass over `r` below
/// reads: the inverse of [`halved`].
fn doubled(r: Region, size: (u32, u32)) -> Region {
    if r.is_empty() {
        return r;
    }
    Region { x0: 2 * r.x0, y0: 2 * r.y0, x1: 2 * r.x1 + 1, y1: 2 * r.y1 + 1 }.intersect(Region::whole(size))
}

pub(crate) fn mip_size((w, h): (u32, u32), level: u32) -> (u32, u32) {
    ((w >> level).max(1), (h >> level).max(1))
}

pub(crate) fn bloom_size((mut w, mut h): (u32, u32), shift: u32) -> (u32, u32) {
    for _ in 0..shift {
        w = (w / 2).max(1);
        h = (h / 2).max(1);
    }
    (w, h)
}

/// What each pass of a frame runs over.
#[derive(Debug)]
pub(crate) struct Plan {
    /// Whether the targets start this frame cleared, rather than holding the
    /// last frame; the regions are then what differs from an empty frame.
    pub cleared: bool,
    /// The G-buffer, cleared and drawn again over this, when not cleared.
    pub gbuffer: Region,
    /// Each level of the elevation pyramid.
    pub pyramid: Vec<Region>,
    pub lit: Region,
    /// Each level of the bloom chain, deepest last: its down pass and its
    /// up pass both run over this.
    pub bloom: Vec<Region>,
    pub output: Region,
}

impl Plan {
    /// Every pass's region, from what changed in the G-buffer, `gbuffer`,
    /// and the pixels any surface covered in either frame, `covered`.
    pub fn new(
        cleared: bool,
        gbuffer: Region,
        covered: Region,
        size: (u32, u32),
        g: &Globals,
        pyramid_levels: u32,
        bloom_levels: u32,
    ) -> Plan {
        let mut pyramid = vec![gbuffer];
        for level in 1..pyramid_levels {
            let above = *pyramid.last().expect("level 0");
            pyramid.push(halved(above, mip_size(size, level)));
        }

        // A pixel no surface covers in either frame is written as nothing in
        // both, whatever lies around it, so the light's reach stops there.
        let lit = gbuffer.grow(light_reach(g, pyramid_levels), size).intersect(covered);

        let mut bloom = Vec::new();
        let mut output = lit;
        if g.bloom_strength > 0.0 && bloom_levels > 0 {
            // Down the chain: what each level's down pass changes. The cut
            // reads `lit` with one bilinear tap at the centre of each block
            // of two, as a down pass reads the level above.
            let mut down = vec![halved(lit, bloom_size(size, 1))];
            for i in 1..bloom_levels {
                let above = down[i as usize - 1];
                down.push(halved(above, bloom_size(size, i + 1)));
            }
            // Up it: a level's final value adds a tent over the level below
            // it, `bloom_radius / 16` of the level below's texels out and a
            // bilinear tap wider, about the point half its own coordinate:
            // what changed below spreads twice that, and a little for the
            // odd levels, whose halves are not quite half.
            let reach = (2.0 * g.bloom_radius.max(0.0) / 16.0 + 3.0).ceil() as i32;
            let mut fin = down.clone();
            for i in (0..bloom_levels as usize - 1).rev() {
                let below = fin[i + 1];
                let size_i = bloom_size(size, i as u32 + 1);
                let spread = if below.is_empty() {
                    below
                } else {
                    Region { x0: 2 * below.x0, y0: 2 * below.y0, x1: 2 * below.x1, y1: 2 * below.y1 }.grow(reach, size_i)
                };
                fin[i] = fin[i].union(spread);
            }
            // A level's down pass reads the level above, which holds that
            // level's *final* value from the last frame wherever it was not
            // drawn again: so every texel a down pass reads must have been
            // drawn again this frame, and the region above grows to cover
            // what the region below reads.
            let mut runs = fin;
            for i in (1..bloom_levels as usize).rev() {
                let reads = doubled(runs[i], bloom_size(size, i as u32));
                runs[i - 1] = runs[i - 1].union(reads);
            }
            // The output pass takes the chain's top level with one bilinear
            // tap, which reaches a texel either side.
            let top = runs[0];
            if !top.is_empty() {
                output = output.union(
                    Region { x0: 2 * top.x0 - 2, y0: 2 * top.y0 - 2, x1: 2 * top.x1 + 2, y1: 2 * top.y1 + 2 }
                        .intersect(Region::whole(size)),
                );
            }
            bloom = runs;
        }
        Plan { cleared, gbuffer, pyramid, lit, bloom, output }
    }

    pub fn is_empty(&self) -> bool {
        self.gbuffer.is_empty() && self.output.is_empty()
    }
}

/// How far from a changed pixel of the G-buffer the deferred pass's output
/// may change, in pixels: the normal's neighbours, occlusion's widest read of
/// the pyramid, and the shadow's march. Mirrors `deferred_fs`,
/// `ambient_visibility` and `key_visibility`.
pub(crate) fn light_reach(g: &Globals, levels: u32) -> i32 {
    // The coarsest texel a read averaged over `radius` pixels touches. A
    // bilinear read of a level reaches the texels whose centres are within a
    // texel of it, which hold pixels a texel and a half away; half a texel
    // more for the odd levels, whose halving is a little off the blocks of
    // two.
    let texel = |radius: f32| {
        let lod = radius.max(1.0).log2().clamp(0.0, levels.saturating_sub(1) as f32);
        lod.ceil().exp2()
    };
    // The normal is differenced from the neighbours, and its derivative
    // across the quad from theirs.
    let mut reach = 2.0f32;
    if g.ao_strength > 0.0 {
        // Five radii doubling from `ao_radius`, each read over twice itself.
        reach = reach.max(2.0 * texel(32.0 * g.ao_radius));
    }
    let flat = (g.key_dir[0] * g.key_dir[0] + g.key_dir[1] * g.key_dir[1]).sqrt();
    if g.shadow_strength > 0.0 && flat > 1e-4 {
        let te = g.key_dir[2] / flat;
        let tr = g.key_softness;
        let lower = ((te - tr) / (1.0 + te * tr)).max(te / 64.0).max(1e-4);
        // From the lowest point to the highest: no march is longer. The
        // lowest is carried for the height view, in its units.
        let span = g.height_max - (g.view_lo * g.view_scale).min(0.0);
        let march = span / lower;
        let gap = 2.0 * (march - 1.0).max(0.0) / 24.0;
        reach = reach.max(march + 2.0 * texel(gap));
    }
    reach.ceil() as i32 + 2
}

/// Something drawn from an instance buffer, as far as telling two frames
/// apart needs: which entries of the curve texture it reads, and its bytes
/// with the indices of those entries taken out, since an entry that moved
/// draws the same as one that did not.
pub(crate) trait Drawn: bytemuck::Pod {
    /// Entries of the curve texture read, as `(first, count)`, at most two.
    fn reads(&self) -> [(usize, usize); 2];
    fn unindexed(&self) -> Self;
    /// The pixels the quad covers, `[x0, y0, x1, y1]`.
    fn quad(&self) -> [f32; 4];
}

fn entry_range(first: f32, count: f32) -> (usize, usize) {
    (first.max(0.0) as usize, count.max(0.0) as usize)
}

impl Drawn for Instance {
    fn reads(&self) -> [(usize, usize); 2] {
        // An edge profile's kind is 7 and its parameter the first of its
        // five entries; see `profile_lanes`.
        let edge = if self.surface[3] == 7.0 { entry_range(self.misc[0], 5.0) } else { (0, 0) };
        // A series' columns, or, the count negated, a rect's cuts at four
        // entries each; see `cut_lanes`.
        let series = match self.seed[3] {
            n if n > 0.0 => entry_range(self.seed[2], n),
            n if n < 0.0 => entry_range(self.seed[2], -4.0 * n),
            _ => (0, 0),
        };
        [edge, series]
    }

    fn unindexed(&self) -> Self {
        let mut i = *self;
        if i.surface[3] == 7.0 {
            i.misc[0] = 0.0;
        }
        if i.seed[3] != 0.0 {
            i.seed[2] = 0.0;
        }
        i
    }

    fn quad(&self) -> [f32; 4] {
        // `rect_vs` grows the quad by a pixel for antialiasing.
        let r = self.rect;
        [r[0] - 2.0, r[1] - 2.0, r[0] + r[2] + 2.0, r[1] + r[3] + 2.0]
    }
}

impl Drawn for GlyphInst {
    fn reads(&self) -> [(usize, usize); 2] {
        [entry_range(self.range[0], self.range[1]), (0, 0)]
    }

    fn unindexed(&self) -> Self {
        let mut i = *self;
        i.range[0] = 0.0;
        i
    }

    fn quad(&self) -> [f32; 4] {
        let r = self.rect;
        [r[0] - 1.0, r[1] - 1.0, r[0] + r[2] + 1.0, r[1] + r[3] + 1.0]
    }
}

impl Drawn for StrokeInst {
    fn reads(&self) -> [(usize, usize); 2] {
        [entry_range(self.range[0], self.range[1]), (0, 0)]
    }

    fn unindexed(&self) -> Self {
        let mut i = *self;
        i.range[0] = 0.0;
        i
    }

    fn quad(&self) -> [f32; 4] {
        let r = self.rect;
        [r[0] - 1.0, r[1] - 1.0, r[0] + r[2] + 1.0, r[1] + r[3] + 1.0]
    }
}

/// The floats of the curve texture's entries `(first, count)`, two texels of
/// four each, or as many as there are.
fn entries(data: &[f32], (first, count): (usize, usize)) -> &[f32] {
    let a = (first * 8).min(data.len());
    let b = ((first + count) * 8).min(data.len());
    &data[a..b]
}

fn same<T: Drawn>(a: &T, da: &[f32], b: &T, db: &[f32]) -> bool {
    bytemuck::bytes_of(&a.unindexed()) == bytemuck::bytes_of(&b.unindexed())
        && a.reads().iter().zip(b.reads()).all(|(&ra, rb)| {
            // Compared as bits: a NaN equal to itself, and -0 not to 0.
            bytemuck::cast_slice::<f32, u32>(entries(da, ra)) == bytemuck::cast_slice::<f32, u32>(entries(db, rb))
        })
}

/// The pixels where one draw sequence differs from another.
///
/// Where both have the same instance at the same place in the sequence, it
/// draws the same pixels in the same order, so only the places that differ
/// count: aligned from the front and from the back, then pairwise between
/// when as many are left on each side, which is an edit in place, and
/// otherwise all of what is left of both.
pub(crate) fn changed<T: Drawn>(old: &[T], old_data: &[f32], new: &[T], new_data: &[f32], size: (u32, u32)) -> Region {
    let mut out = Region::EMPTY;
    let mut mark = |i: &T| out = out.union(Region::covering(i.quad(), size));
    let front = old.iter().zip(new).take_while(|(a, b)| same(*a, old_data, *b, new_data)).count();
    let back = old[front..]
        .iter()
        .rev()
        .zip(new[front..].iter().rev())
        .take_while(|(a, b)| same(*a, old_data, *b, new_data))
        .count();
    let (old_mid, new_mid) = (&old[front..old.len() - back], &new[front..new.len() - back]);
    if old_mid.len() == new_mid.len() {
        for (a, b) in old_mid.iter().zip(new_mid) {
            if !same(a, old_data, b, new_data) {
                mark(a);
                mark(b);
            }
        }
    } else {
        old_mid.iter().chain(new_mid).for_each(&mut mark);
    }
    out
}

/// The pixels a sequence's quads cover.
pub(crate) fn covered<T: Drawn>(all: &[T], size: (u32, u32)) -> Region {
    all.iter().fold(Region::EMPTY, |r, i| r.union(Region::covering(i.quad(), size)))
}

/// Everything a frame was drawn from that the next must be compared with.
pub(crate) struct Drawing {
    pub size: (u32, u32),
    pub format: wgpu::TextureFormat,
    pub globals: Globals,
    pub slots: Vec<[[f32; 4]; 3]>,
    pub layered: bool,
    pub rects: Vec<Instance>,
    pub fills: Vec<StrokeInst>,
    pub strokes: Vec<StrokeInst>,
    pub glyphs: Vec<GlyphInst>,
    pub data: Vec<f32>,
}

impl Drawing {
    /// The pixels any of its quads cover.
    pub fn covered(&self) -> Region {
        covered(&self.rects, self.size)
            .union(covered(&self.fills, self.size))
            .union(covered(&self.strokes, self.size))
            .union(covered(&self.glyphs, self.size))
    }

    /// Where `self`, the next frame, differs from `last` in the G-buffer, or
    /// `None` where everything may: a different rig, size, format or table
    /// of layers.
    pub fn changed_since(&self, last: &Drawing) -> Option<Region> {
        if self.size != last.size
            || self.format != last.format
            || self.layered != last.layered
            || bytemuck::bytes_of(&self.globals) != bytemuck::bytes_of(&last.globals)
            || bytemuck::cast_slice::<[[f32; 4]; 3], u8>(&self.slots) != bytemuck::cast_slice::<[[f32; 4]; 3], u8>(&last.slots)
        {
            return None;
        }
        let s = self.size;
        Some(
            changed(&last.rects, &last.data, &self.rects, &self.data, s)
                .union(changed(&last.fills, &last.data, &self.fills, &self.data, s))
                .union(changed(&last.strokes, &last.data, &self.strokes, &self.data, s))
                .union(changed(&last.glyphs, &last.data, &self.glyphs, &self.data, s)),
        )
    }
}

/// A frame kept between renders: its own attachments, and what it was drawn
/// from, to tell the next frame what changed.
#[derive(Default)]
pub struct Retained {
    pub(crate) targets: Option<crate::Targets>,
    pub(crate) last: Option<Drawing>,
}

impl Retained {
    /// Forget the last frame, so the next is drawn whole: for when what it
    /// was drawn into is not what the next will be.
    pub fn forget(&mut self) {
        self.last = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halving_covers_every_texel_that_reads_a_changed_one() {
        // Brute force over a small level: texel x below reads 2x .. 2x + 3
        // above, clamped, and is changed iff any of those is.
        for w in [7u32, 8, 9, 15, 16] {
            let below = w / 2;
            for x0 in 0..w as i32 {
                for x1 in x0 + 1..=w as i32 {
                    let r = halved(Region { x0, y0: 0, x1, y1: 1 }, (below, 1));
                    for x in 0..below as i32 {
                        let reads = (2 * x..2 * x + 3).any(|a| a.min(w as i32 - 1) >= x0 && a.min(w as i32 - 1) < x1);
                        if reads {
                            assert!(x >= r.x0 && x < r.x1, "w {w}, {x0}..{x1}: {x} missing from {r:?}");
                        }
                    }
                }
            }
        }
    }
}
