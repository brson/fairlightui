//! Glyph outlines as quadratic Béziers, in em space.
//!
//! Slug evaluates quadratics directly in the fragment shader, so this is the
//! only glyph data the GPU needs: no atlas, no distance field, no per-size
//! anything. TrueType outlines are already quadratic; CFF ones are cubic and
//! get subdivided.
//!
//! Coordinates are divided by units-per-em, so a glyph lives in roughly
//! `0..1` horizontally with the baseline at `y = 0` and descenders below it.
//! The shader scales by the font size, which is what makes the result
//! resolution independent.
//!
//! Bands, the paper's acceleration structure, are deliberately absent. They
//! are an optimisation, and the paper notes their split variant actively hurts
//! at small sizes; UI text is 6 to 14 px, where a glyph has tens of curves and
//! the straightforward loop is affordable. If profiling disagrees, this is
//! where they go.

use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::prelude::*;
use skrifa::instance::Size as SkSize;
use skrifa::{GlyphId, MetadataProvider};

use fairlightui_core::text::Face;

use crate::Font;

/// One quadratic Bézier: start, control, end, in em space.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Quad {
    pub p0: [f32; 2],
    pub p1: [f32; 2],
    pub p2: [f32; 2],
}

/// Where one glyph's curves live in [`GlyphOutlines::curves`].
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct GlyphRange {
    pub start: u32,
    pub count: u32,
    /// Bounding box in em space: min x, min y, max x, max y.
    pub bounds: [f32; 4],
}

impl GlyphRange {
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
}

/// Every curve of every glyph asked for, in one buffer.
#[derive(Clone, Debug, Default)]
pub struct GlyphOutlines {
    pub curves: Vec<Quad>,
    /// By face, the weight it was drawn at, and glyph id.
    ranges: Vec<((Face, u16, u32), GlyphRange)>,
}

impl GlyphOutlines {
    pub fn new() -> Self {
        Self::default()
    }

    /// Extract `glyph` if it has not been extracted already, and return where
    /// its curves are.
    ///
    /// `font` must be the font that sets `face`. The face is the key because
    /// glyph ids are only unique within one font, and the weight because one
    /// glyph of a variable font has a different outline at each.
    pub fn insert(&mut self, font: &Font, face: Face, weight: u16, glyph: GlyphId) -> GlyphRange {
        let instance = font.instance(weight);
        let key = (face, instance.weight, glyph.to_u32());
        if let Some((_, r)) = self.ranges.iter().find(|(k, _)| *k == key) {
            return *r;
        }
        let range = self.extract(font, &instance, glyph);
        self.ranges.push((key, range));
        range
    }

    /// `weight` is the weight the font drew, after [`Font::weight_for`].
    pub fn get(&self, face: Face, weight: u16, glyph: GlyphId) -> Option<GlyphRange> {
        let key = (face, weight, glyph.to_u32());
        self.ranges.iter().find(|(k, _)| *k == key).map(|(_, r)| *r)
    }

    pub fn len(&self) -> usize {
        self.ranges.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    fn extract(&mut self, font: &Font, instance: &crate::Instance, glyph: GlyphId) -> GlyphRange {
        let start = self.curves.len() as u32;
        let scale = 1.0 / font.units_per_em();
        let f = font.font_ref_for_outlines();
        let outlines = f.outline_glyphs();
        let Some(g) = outlines.get(glyph) else {
            return GlyphRange { start, count: 0, bounds: [0.0; 4] };
        };
        let mut pen = QuadPen { out: Some(&mut self.curves), scale, ..Default::default() };
        let settings = DrawSettings::unhinted(SkSize::unscaled(), instance.location());
        if g.draw(settings, &mut pen).is_err() {
            self.curves.truncate(start as usize);
            return GlyphRange { start, count: 0, bounds: [0.0; 4] };
        }
        pen.finish_contour();

        let count = self.curves.len() as u32 - start;
        let mut bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for q in &self.curves[start as usize..] {
            for p in [q.p0, q.p1, q.p2] {
                bounds[0] = bounds[0].min(p[0]);
                bounds[1] = bounds[1].min(p[1]);
                bounds[2] = bounds[2].max(p[0]);
                bounds[3] = bounds[3].max(p[1]);
            }
        }
        if count == 0 {
            bounds = [0.0; 4];
        }
        GlyphRange { start, count, bounds }
    }
}

impl Font {
    pub(crate) fn font_ref_for_outlines(&self) -> FontRef<'_> {
        FontRef::new(&self.data).expect("validated on construction")
    }
}

/// Collects an outline as closed contours of quadratics.
#[derive(Default)]
struct QuadPen<'a> {
    out: Option<&'a mut Vec<Quad>>,
    scale: f32,
    start: [f32; 2],
    cur: [f32; 2],
    open: bool,
}

impl<'a> QuadPen<'a> {
    fn push(&mut self, p0: [f32; 2], p1: [f32; 2], p2: [f32; 2]) {
        if let Some(out) = self.out.as_mut() {
            out.push(Quad { p0, p1, p2 });
        }
    }

    /// A straight line is a quadratic whose control point is the midpoint, so
    /// the shader needs only one primitive.
    fn line(&mut self, to: [f32; 2]) {
        let mid = [(self.cur[0] + to[0]) * 0.5, (self.cur[1] + to[1]) * 0.5];
        self.push(self.cur, mid, to);
        self.cur = to;
    }

    /// Close the contour if the pen never returned to its start. Slug counts
    /// ray crossings, so an open contour would leak.
    fn finish_contour(&mut self) {
        if self.open && (self.cur[0] != self.start[0] || self.cur[1] != self.start[1]) {
            let s = self.start;
            self.line(s);
        }
        self.open = false;
    }

    fn s(&self, x: f32, y: f32) -> [f32; 2] {
        [x * self.scale, y * self.scale]
    }
}

impl OutlinePen for QuadPen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.finish_contour();
        self.cur = self.s(x, y);
        self.start = self.cur;
        self.open = true;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let to = self.s(x, y);
        self.line(to);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        let c = self.s(cx, cy);
        let to = self.s(x, y);
        self.push(self.cur, c, to);
        self.cur = to;
    }

    fn curve_to(&mut self, c1x: f32, c1y: f32, c2x: f32, c2y: f32, x: f32, y: f32) {
        // CFF outlines are cubic. Subdivide into quadratics; four is well
        // inside a pixel at any size a UI uses.
        let p0 = self.cur;
        let p1 = self.s(c1x, c1y);
        let p2 = self.s(c2x, c2y);
        let p3 = self.s(x, y);
        const N: usize = 4;
        let cubic = |t: f32| {
            let u = 1.0 - t;
            [
                u * u * u * p0[0] + 3.0 * u * u * t * p1[0] + 3.0 * u * t * t * p2[0] + t * t * t * p3[0],
                u * u * u * p0[1] + 3.0 * u * u * t * p1[1] + 3.0 * u * t * t * p2[1] + t * t * t * p3[1],
            ]
        };
        let deriv = |t: f32| {
            let u = 1.0 - t;
            [
                3.0 * u * u * (p1[0] - p0[0]) + 6.0 * u * t * (p2[0] - p1[0]) + 3.0 * t * t * (p3[0] - p2[0]),
                3.0 * u * u * (p1[1] - p0[1]) + 6.0 * u * t * (p2[1] - p1[1]) + 3.0 * t * t * (p3[1] - p2[1]),
            ]
        };
        for i in 0..N {
            let t0 = i as f32 / N as f32;
            let t1 = (i + 1) as f32 / N as f32;
            let a = cubic(t0);
            let b = cubic(t1);
            let da = deriv(t0);
            // Control point where the end tangents meet, falling back to the
            // midpoint when they are parallel.
            let h = (t1 - t0) / 2.0;
            let c = [a[0] + da[0] * h, a[1] + da[1] * h];
            let c = if c[0].is_finite() && c[1].is_finite() {
                c
            } else {
                [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5]
            };
            self.push(a, c, b);
        }
        self.cur = p3;
    }

    fn close(&mut self) {
        self.finish_contour();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn font() -> Font {
        crate::bundled::sans()
    }

    #[test]
    fn a_glyph_yields_curves_inside_its_em_box() {
        let f = font();
        let mut o = GlyphOutlines::new();
        let r = o.insert(&f, Face::Sans, 400, f.glyph_for('M').unwrap());
        assert!(r.count > 4, "M should have several curves, got {}", r.count);
        // Em space: roughly 0..1 across, baseline at 0, cap height under 1.
        assert!(r.bounds[0] > -0.2 && r.bounds[2] < 1.5, "{:?}", r.bounds);
        assert!(r.bounds[1] > -0.1 && r.bounds[3] < 1.2, "{:?}", r.bounds);
    }

    #[test]
    fn a_descender_goes_below_the_baseline() {
        let f = font();
        let mut o = GlyphOutlines::new();
        let g = o.insert(&f, Face::Sans, 400, f.glyph_for('g').unwrap());
        assert!(g.bounds[1] < -0.01, "g should descend: {:?}", g.bounds);
        let m = o.insert(&f, Face::Sans, 400, f.glyph_for('M').unwrap());
        assert!(m.bounds[1] >= -0.01, "M should sit on the baseline: {:?}", m.bounds);
    }

    #[test]
    fn every_contour_is_closed() {
        // Slug counts ray crossings, so an unclosed contour leaks fill across
        // the rest of the glyph.
        let f = font();
        let mut o = GlyphOutlines::new();
        for ch in ['A', 'O', 'g', '8', 'i', 'W'] {
            let start_len = o.curves.len();
            let r = o.insert(&f, Face::Sans, 400, f.glyph_for(ch).unwrap());
            let curves = &o.curves[start_len..start_len + r.count as usize];
            // Walk the chain: each curve's end must be the next one's start,
            // and each contour must return to where it began.
            let mut contour_start = curves[0].p0;
            for (i, q) in curves.iter().enumerate() {
                let next = curves.get(i + 1);
                let ends_contour = match next {
                    Some(n) => n.p0 != q.p2,
                    None => true,
                };
                if ends_contour {
                    let d = (q.p2[0] - contour_start[0]).abs() + (q.p2[1] - contour_start[1]).abs();
                    assert!(d < 1e-5, "{ch}: contour ending at curve {i} is open by {d}");
                    if let Some(n) = next {
                        contour_start = n.p0;
                    }
                }
            }
        }
    }

    #[test]
    fn ranges_are_contiguous_and_do_not_overlap() {
        let f = font();
        let mut o = GlyphOutlines::new();
        let mut expected = 0u32;
        for ch in ['A', 'B', 'C'] {
            let r = o.insert(&f, Face::Sans, 400, f.glyph_for(ch).unwrap());
            assert_eq!(r.start, expected);
            expected += r.count;
        }
        assert_eq!(o.curves.len() as u32, expected);
        assert_eq!(o.len(), 3);
    }

    #[test]
    fn inserting_twice_reuses_the_first_extraction() {
        let f = font();
        let mut o = GlyphOutlines::new();
        let gid = f.glyph_for('A').unwrap();
        let a = o.insert(&f, Face::Sans, 400, gid);
        let n = o.curves.len();
        let b = o.insert(&f, Face::Sans, 400, gid);
        assert_eq!(a, b);
        assert_eq!(o.curves.len(), n, "the glyph was extracted twice");
    }

    #[test]
    fn the_same_glyph_id_in_two_faces_is_two_glyphs() {
        // Glyph ids are per font. Keyed by id alone, a mono glyph would be
        // drawn with whatever sans glyph happened to share its number.
        let sans = font();
        let mono = crate::bundled::mono();
        let gid = sans.glyph_for('A').unwrap();
        let mut o = GlyphOutlines::new();
        let a = o.insert(&sans, Face::Sans, 400, gid);
        let b = o.insert(&mono, Face::Mono, 400, gid);
        assert_ne!(a.start, b.start, "the mono glyph reused the sans extraction");
        assert_eq!(o.get(Face::Sans, 400, gid), Some(a));
        assert_eq!(o.get(Face::Mono, 400, gid), Some(b));
    }

    #[test]
    fn a_blank_glyph_has_no_curves() {
        let f = font();
        let mut o = GlyphOutlines::new();
        let r = o.insert(&f, Face::Sans, 400, f.glyph_for(' ').unwrap());
        assert!(r.is_empty(), "space should have no outline");
    }
}
