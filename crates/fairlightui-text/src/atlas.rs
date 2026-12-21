//! Turning a display list's text into glyph outlines the renderer can draw.
//!
//! This is the bridge: `fairlightui-gpu` knows nothing about fonts, and this
//! crate knows nothing about wgpu. What crosses between them is a flat list of
//! quadratics and where each glyph sits.

use std::hash::Hasher as _;

use fairlightui_core::color::Color;
use fairlightui_core::display::{Cmd, DisplayList};
use fairlightui_core::text::{Available, Overflow, TextAlign, TextValign, Tint};

use crate::{GlyphOutlines, Line, ShapedText, Shaper};

/// One glyph to draw, in the renderer's terms.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Placement {
    pub cmd: u32,
    pub origin: [f32; 2],
    pub font_size: f32,
    pub bounds: [f32; 4],
    pub first_curve: u32,
    pub curve_count: u32,
    /// The glyph's own albedo: a layer of a colour emoji's, or the
    /// [`Tint`] over it. `None` is the text command's finish.
    pub color: Option<Color>,
}

/// Curves plus placements for every `Cmd::Text` in a display list.
#[derive(Clone, Debug, Default)]
pub struct TextAtlas {
    /// Flattened quadratics: p0, p1, p2 per curve, in em space.
    pub curves: Vec<[f32; 6]>,
    pub placements: Vec<Placement>,
}

/// Lay out every text command and collect the glyphs it needs.
///
/// Alignment is resolved here because it depends on the measured run width,
/// which is a font question rather than a layout-engine one.
pub fn build(list: &DisplayList, shaper: &Shaper) -> TextAtlas {
    let mut outlines = GlyphOutlines::new();
    let mut placements = Vec::new();
    place(list, shaper, &mut outlines, &mut placements, |spec, width| {
        std::borrow::Cow::Owned(set(shaper, spec, width))
    });
    let curves = outlines
        .curves
        .iter()
        .map(|q| [q.p0[0], q.p0[1], q.p1[0], q.p1[1], q.p2[0], q.p2[1]])
        .collect();
    TextAtlas { curves, placements }
}

/// The text of one command set in its box: wrapped against its width,
/// elided to it, or clipped by it.
///
/// Elision belongs here and not in layout: it needs the box the solver arrived
/// at, and it changes what is drawn rather than how big anything is.
/// `layout.rs` does the other half -- letting the box get smaller than the
/// text in the first place. Wrapped text is laid out against the same box,
/// which is the width its height was measured at.
fn set(shaper: &Shaper, spec: &fairlightui_core::text::TextSpec, width: f32) -> ShapedText {
    if spec.wrap {
        shaper.lay_out(spec, Available::Definite(width))
    } else {
        let run = match spec.overflow {
            Overflow::Elide => shaper.shape_elided(spec, width),
            Overflow::Clip => shaper.shape(spec),
        };
        ShapedText {
            width: run.width,
            line_height: run.height,
            baseline: run.baseline,
            font_size: run.font_size,
            weight: run.weight,
            lines: vec![Line { glyphs: run.glyphs, width: run.width, range: 0..spec.text.len() }],
        }
    }
}

/// Place every glyph of every text command in `list`, extracting into
/// `outlines` whatever it does not already hold, and setting each command's
/// text with `lay`.
fn place<'a>(
    list: &DisplayList,
    shaper: &Shaper,
    outlines: &mut GlyphOutlines,
    placements: &mut Vec<Placement>,
    mut lay: impl FnMut(&fairlightui_core::text::TextSpec, f32) -> std::borrow::Cow<'a, ShapedText>,
) {
    for (i, cmd) in list.cmds.iter().enumerate() {
        let Cmd::Text { rect, spec, .. } = cmd else { continue };
        if spec.text.is_empty() {
            continue;
        }
        // Elision belongs here and not in layout: it needs the box the solver
        // arrived at, and it changes what is drawn rather than how big anything
        // is. `layout.rs` does the other half — letting the box get smaller
        // than the text in the first place. Wrapped text is laid out against
        // the same box, which is the width its height was measured at.
        let laid = lay(spec, rect.w);
        let laid = &*laid;

        // The block is placed by `valign`, and each line within it by
        // `align`, so centred text is centred line by line.
        let top = match spec.valign {
            TextValign::Top => rect.y,
            TextValign::Center => rect.y + (rect.h - laid.height()) / 2.0,
            TextValign::Bottom => rect.y + rect.h - laid.height(),
        };
        for (k, line) in laid.lines.iter().enumerate() {
            let x = match spec.align {
                TextAlign::Left => rect.x,
                TextAlign::Center => rect.x + (rect.w - line.width) / 2.0,
                TextAlign::Right => rect.x + rect.w - line.width,
            };
            let baseline = top + laid.baseline + k as f32 * laid.line_height;
            for g in &line.glyphs {
                let origin = [x + g.x, baseline + g.y];
                let tint = Tint::at(&spec.tints, line.range.start as u32 + g.cluster).map(|t| t.color);
                let mut place = |glyph, color| {
                    let r = outlines.insert(shaper.font(g.face), g.face, laid.weight, glyph);
                    if !r.is_empty() {
                        placements.push(Placement {
                            cmd: i as u32,
                            origin,
                            font_size: laid.font_size,
                            bounds: r.bounds,
                            first_curve: r.start,
                            curve_count: r.count,
                            color,
                        });
                    }
                };
                // A colour emoji is its layers, bottom first, so that each is
                // drawn over the one before. The base glyph has no outline.
                match (g.face, shaper.emoji_tables.layers(g.glyph)) {
                    (fairlightui_core::text::Face::Emoji, Some(layers)) => {
                        for l in layers {
                            place(l.glyph, l.color);
                        }
                    }
                    _ => place(g.glyph, tint),
                }
            }
        }
    }

}

/// A display list's glyphs, remembered from one frame to the next.
///
/// [`build`] starts from nothing every time: every run shaped again, every
/// glyph's outline extracted again. A host drawing frame after frame of much
/// the same text holds one of these instead. Outlines are kept for the life of
/// the cache, since they are in em space and a font has only so many glyphs;
/// a run is kept by everything that changes how it is set, and the runs are
/// dropped wholesale past [`RUNS_KEPT`], since an animated readout makes a new
/// string every frame.
pub struct TextCache {
    shaper: Shaper,
    outlines: GlyphOutlines,
    runs: std::collections::HashMap<u64, Run>,
}

/// How many set runs a [`TextCache`] keeps before it starts again.
pub const RUNS_KEPT: usize = 1024;

struct Run {
    text: Box<str>,
    key: RunKey,
    set: ShapedText,
}

/// Everything besides the text that changes how a run is set.
#[derive(Clone, Copy, PartialEq)]
struct RunKey {
    face: fairlightui_core::text::Face,
    weight: u16,
    size: u32,
    spacing: u32,
    wrap: bool,
    elide: bool,
    max_lines: Option<u16>,
    /// The box's width, where it changes anything: wrapped or elided. A run
    /// that is only clipped is the same run in any box, and keying it by the
    /// width would set it again every frame its box moved.
    width: u32,
}

impl RunKey {
    fn of(spec: &fairlightui_core::text::TextSpec, width: f32) -> (u64, RunKey) {
        let elide = spec.overflow == Overflow::Elide;
        let key = RunKey {
            face: spec.font.face,
            weight: spec.font.weight,
            size: spec.font.size.to_bits(),
            spacing: spec.font.letter_spacing.to_bits(),
            wrap: spec.wrap,
            elide,
            max_lines: spec.max_lines,
            width: if spec.wrap || elide { width.to_bits() } else { 0 },
        };
        let mut h = rmx::rustc_hash::FxHasher::default();
        let mut eat = |bytes: &[u8]| h.write(bytes);
        eat(spec.text.as_str().as_bytes());
        eat(&[key.face as u8, key.wrap as u8, key.elide as u8]);
        eat(&key.weight.to_le_bytes());
        eat(&key.size.to_le_bytes());
        eat(&key.spacing.to_le_bytes());
        eat(&key.max_lines.map_or(0, |m| u32::from(m) + 1).to_le_bytes());
        eat(&key.width.to_le_bytes());
        (h.finish(), key)
    }
}

impl TextCache {
    pub fn new(shaper: Shaper) -> Self {
        TextCache { shaper, outlines: GlyphOutlines::new(), runs: Default::default() }
    }

    /// Every glyph `list` draws, placed into `placements` (which is cleared),
    /// with its curves at the ranges given in [`TextCache::curves`].
    pub fn place(&mut self, list: &DisplayList, placements: &mut Vec<Placement>) {
        placements.clear();
        // Set what this frame has not seen before, first, so that placing
        // borrows the runs only to read them.
        for cmd in &list.cmds {
            let Cmd::Text { rect, spec, .. } = cmd else { continue };
            if spec.text.is_empty() {
                continue;
            }
            let (h, key) = RunKey::of(spec, rect.w);
            let known = self.runs.get(&h).is_some_and(|r| r.key == key && &*r.text == spec.text.as_str());
            if !known {
                if self.runs.len() >= RUNS_KEPT {
                    self.runs.clear();
                }
                let set = set(&self.shaper, spec, rect.w);
                self.runs.insert(h, Run { text: spec.text.as_str().into(), key, set });
            }
        }
        let runs = &self.runs;
        let shaper = &self.shaper;
        place(list, shaper, &mut self.outlines, placements, |spec, width| {
            let (h, key) = RunKey::of(spec, width);
            match runs.get(&h) {
                Some(r) if r.key == key && &*r.text == spec.text.as_str() => std::borrow::Cow::Borrowed(&r.set),
                // Two runs in one frame whose hashes met: the second took the
                // slot, so the first is set again rather than drawn as the
                // other.
                _ => std::borrow::Cow::Owned(set(shaper, spec, width)),
            }
        });
    }

    /// Every curve extracted so far, in em space. Only ever appended to, so
    /// a renderer that has the first `n` already needs only the rest.
    pub fn curves(&self) -> &[crate::outline::Quad] {
        &self.outlines.curves
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::prelude::*;

    fn shaper() -> Shaper {
        crate::bundled::shaper()
    }

    fn list_with(text: &'static str, align: TextAlign) -> DisplayList {
        list_in(text, align, Face::Sans)
    }

    fn list_in(text: &'static str, align: TextAlign, face: Face) -> DisplayList {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(Node::text(
                Style::inset_fill(0.0),
                TextSpec {
                    text: text.into(),
                    font: fairlightui_core::text::Font::new(20.0).face(face),
                    align,
                    ..Default::default()
                },
                Color::WHITE,
            ));
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(200.0, 40.0), &mut m);
        display::flatten(tree, &l)
    }

    /// Each placement's curves, as numbers, so two atlases that number their
    /// curves differently can still be compared glyph for glyph.
    fn drawn(placements: &[Placement], curves: &[[f32; 6]]) -> Vec<(Placement, Vec<[f32; 6]>)> {
        placements
            .iter()
            .map(|p| {
                let r = p.first_curve as usize..(p.first_curve + p.curve_count) as usize;
                (Placement { first_curve: 0, ..*p }, curves[r].to_vec())
            })
            .collect()
    }

    fn cached(cache: &mut TextCache, list: &DisplayList) -> Vec<(Placement, Vec<[f32; 6]>)> {
        let mut placements = Vec::new();
        cache.place(list, &mut placements);
        let curves: Vec<[f32; 6]> =
            cache.curves().iter().map(|q| [q.p0[0], q.p0[1], q.p1[0], q.p1[1], q.p2[0], q.p2[1]]).collect();
        drawn(&placements, &curves)
    }

    #[test]
    fn a_cache_draws_what_building_afresh_draws_frame_after_frame() {
        let mut cache = TextCache::new(shaper());
        let lists = [
            list_with("ABC", TextAlign::Left),
            list_in("mono 0123", TextAlign::Center, Face::Mono),
            list_with("ABC", TextAlign::Right),
            list_with("ABC", TextAlign::Left),
        ];
        for list in &lists {
            let fresh = build(list, &shaper());
            assert_eq!(cached(&mut cache, list), drawn(&fresh.placements, &fresh.curves));
        }
    }

    #[test]
    fn a_glyph_seen_before_is_not_extracted_again() {
        let mut cache = TextCache::new(shaper());
        let mut placements = Vec::new();
        cache.place(&list_with("ABBA", TextAlign::Left), &mut placements);
        let after_first = cache.curves().len();
        cache.place(&list_with("BAAB", TextAlign::Center), &mut placements);
        assert_eq!(cache.curves().len(), after_first);
    }

    #[test]
    fn wrapped_text_is_set_again_when_its_box_changes_width() {
        let wrapped = |w: f32| {
            let mut b = Builder::new();
            let tree = b.build(Node::new(Style::stack().fill()), |b| {
                b.leaf(Node::text(
                    Style::stack().size(w, 200.0),
                    TextSpec {
                        text: "one two three four five six".into(),
                        font: fairlightui_core::text::Font::new(20.0),
                        wrap: true,
                        ..Default::default()
                    },
                    Color::WHITE,
                ));
            });
            let mut m = FixedMetrics::default();
            let l = layout::solve(tree, Size::new(400.0, 200.0), &mut m);
            display::flatten(tree, &l)
        };
        let mut cache = TextCache::new(shaper());
        for w in [400.0, 120.0, 400.0] {
            let list = wrapped(w);
            let fresh = build(&list, &shaper());
            assert_eq!(cached(&mut cache, &list), drawn(&fresh.placements, &fresh.curves), "at {w}");
        }
    }

    #[test]
    fn every_visible_glyph_gets_a_placement() {
        let s = shaper();
        let a = build(&list_with("ABC", TextAlign::Left), &s);
        assert_eq!(a.placements.len(), 3);
        assert!(!a.curves.is_empty());
        // Advancing, left to right.
        assert!(a.placements[1].origin[0] > a.placements[0].origin[0]);
        assert!(a.placements[2].origin[0] > a.placements[1].origin[0]);
    }

    #[test]
    fn a_space_contributes_no_glyph_but_still_advances() {
        let s = shaper();
        let a = build(&list_with("A B", TextAlign::Left), &s);
        assert_eq!(a.placements.len(), 2, "the space should have no outline");
        assert!(a.placements[1].origin[0] > a.placements[0].origin[0] * 2.0);
    }

    #[test]
    fn alignment_moves_the_run_within_its_box() {
        let s = shaper();
        let left = build(&list_with("ABC", TextAlign::Left), &s);
        let centre = build(&list_with("ABC", TextAlign::Center), &s);
        let right = build(&list_with("ABC", TextAlign::Right), &s);
        let x = |a: &TextAtlas| a.placements[0].origin[0];
        assert!(x(&left) < x(&centre), "{} {}", x(&left), x(&centre));
        assert!(x(&centre) < x(&right));
    }

    #[test]
    fn mono_text_is_placed_and_drawn_in_the_mono_face() {
        let s = shaper();
        let x = |a: &TextAtlas| a.placements.iter().map(|p| p.origin[0]).collect::<Vec<_>>();
        let mono = build(&list_in("iMi", TextAlign::Left, Face::Mono), &s);
        let sans = build(&list_in("iMi", TextAlign::Left, Face::Sans), &s);
        let (m, p) = (x(&mono), x(&sans));
        assert!(((m[1] - m[0]) - (m[2] - m[1])).abs() < 0.01, "mono advances differ: {m:?}");
        assert!((p[2] - p[1]) > (p[1] - p[0]) * 1.5, "sans should not be fixed-width: {p:?}");
        // Same characters, different outlines.
        assert_ne!(mono.curves, sans.curves);
    }

    #[test]
    fn a_repeated_glyph_shares_one_extraction() {
        let s = shaper();
        let one = build(&list_with("A", TextAlign::Left), &s);
        let many = build(&list_with("AAAA", TextAlign::Left), &s);
        assert_eq!(many.placements.len(), 4);
        assert_eq!(many.curves.len(), one.curves.len(), "curves were duplicated");
    }

    /// A long name in a narrow cell, the sample-browser case, end to end.
    fn narrow_cell(overflow: Overflow) -> TextAtlas {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::row().fill()), |b| {
            b.leaf(Node::text(
                Style::stack().grow(1.0).shrink(1.0),
                TextSpec {
                    text: "BD_808_Punchy.wav".into(),
                    font: fairlightui_core::text::Font::new(12.0),
                    overflow,
                    ..Default::default()
                },
                Color::WHITE,
            ));
            b.leaf(Node::new(Style::stack().w(60.0)));
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(100.0, 20.0), &mut m);
        build(&display::flatten(tree, &l), &shaper())
    }

    #[test]
    fn an_eliding_cell_draws_fewer_glyphs_and_stays_in_its_box() {
        let elided = narrow_cell(Overflow::Elide);
        let clipped = narrow_cell(Overflow::Clip);
        assert!(
            elided.placements.len() < clipped.placements.len(),
            "{} vs {}",
            elided.placements.len(),
            clipped.placements.len()
        );
        // The cell is the 40px left over once the fixed column takes its 60.
        let right = |a: &TextAtlas| {
            a.placements.iter().map(|p| p.origin[0]).fold(f32::MIN, f32::max)
        };
        assert!(right(&elided) < 40.0, "elided run ran past its cell: {}", right(&elided));
        assert!(right(&clipped) > 40.0, "the clipped run should overrun, or this proves nothing");
    }

    #[test]
    fn an_emoji_in_a_label_is_drawn_as_coloured_layers() {
        let s = shaper();
        let a = build(&list_with("GO \u{1F680}", TextAlign::Left), &s);
        let (text, layers): (Vec<&Placement>, Vec<&Placement>) =
            a.placements.iter().partition(|p| p.color.is_none());
        assert_eq!(text.len(), 2, "G and O keep the label's colour");
        assert!(layers.len() >= 2, "the rocket should be several layers: {}", layers.len());
        // All the layers of one emoji share an origin, after the text.
        let o = layers[0].origin;
        assert!(layers.iter().all(|p| p.origin == o));
        assert!(o[0] > text[1].origin[0]);
    }

    #[test]
    fn layers_are_drawn_in_the_fonts_order() {
        // Bottom first: the order of the placements is the paint order.
        let s = shaper();
        let a = build(&list_with("\u{1F600}", TextAlign::Left), &s);
        let emoji = crate::bundled::emoji();
        let tables = crate::bundled::emoji_tables();
        let want: Vec<_> = tables.layers(emoji.glyph_for('\u{1F600}').unwrap()).unwrap().iter().map(|l| l.color).collect();
        let got: Vec<_> = a.placements.iter().map(|p| p.color).collect();
        assert_eq!(got, want);
    }

    fn wrapped_in(text: &'static str, w: f32, align: TextAlign) -> TextAtlas {
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(Node::text(
                Style::stack().w(w),
                TextSpec {
                    text: text.into(),
                    font: fairlightui_core::text::Font::new(10.0),
                    align,
                    wrap: true,
                    ..Default::default()
                },
                Color::WHITE,
            ));
        });
        let mut m = crate::bundled::shaper();
        let l = layout::solve(tree, Size::new(400.0, 400.0), &mut m);
        build(&display::flatten(tree, &l), &m)
    }

    #[test]
    fn wrapped_text_is_drawn_on_successive_baselines() {
        let a = wrapped_in("one two three four five six", 40.0, TextAlign::Left);
        let mut baselines: Vec<f32> = a.placements.iter().map(|p| p.origin[1]).collect();
        baselines.dedup();
        assert!(baselines.len() >= 3, "{baselines:?}");
        let step = baselines[1] - baselines[0];
        assert!(step > 10.0, "a line apart at size 10: {step}");
        assert!(baselines.windows(2).all(|w| (w[1] - w[0] - step).abs() < 0.01), "evenly spaced");
        // Every line starts at the box's left edge.
        let firsts: Vec<f32> = baselines
            .iter()
            .map(|y| a.placements.iter().find(|p| p.origin[1] == *y).unwrap().origin[0])
            .collect();
        assert!(firsts.iter().all(|x| (x - firsts[0]).abs() < 1.5), "{firsts:?}");
    }

    #[test]
    fn wrapped_text_in_a_row_takes_the_room_left_and_grows_down() {
        // A row 160 wide holding a fixed 100 and a paragraph: the paragraph
        // gets the 60 left over and is as tall as it needs to be there.
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::row().fill().align(Align::Start)), |b| {
            b.leaf(Node::new(Style::stack().size(100.0, 10.0)));
            b.leaf(Node::text(
                Style::stack().grow(1.0).shrink(1.0),
                TextSpec {
                    text: "the quick brown fox jumps over the lazy dog".into(),
                    font: fairlightui_core::text::Font::new(10.0),
                    wrap: true,
                    ..Default::default()
                },
                Color::WHITE,
            ));
        });
        let mut m = crate::bundled::shaper();
        let l = layout::solve(tree, Size::new(160.0, 200.0), &mut m);
        let list = display::flatten(tree, &l);
        let rect = list
            .cmds
            .iter()
            .find_map(|c| match c {
                Cmd::Text { rect, .. } => Some(*rect),
                _ => None,
            })
            .unwrap();
        assert!((rect.x - 100.0).abs() < 0.01 && rect.w <= 60.01, "{rect:?}");
        let one_line = crate::bundled::shaper().shape(&TextSpec::new("x", fairlightui_core::text::Font::new(10.0))).height;
        assert!(rect.h > one_line * 3.0, "{} is not several lines of {one_line}", rect.h);
        // And what is drawn stays inside the box it was given.
        let a = build(&list, &m);
        assert!(a.placements.iter().all(|p| p.origin[0] >= rect.x - 0.01 && p.origin[0] < rect.x + rect.w));
        assert!(a.placements.iter().all(|p| p.origin[1] <= rect.y + rect.h));
    }

    #[test]
    fn centred_lines_are_centred_one_by_one() {
        // A short last line under a long first one: centred, it starts
        // further right.
        let a = wrapped_in("wwwww wwwww i", 70.0, TextAlign::Center);
        let first_x = a.placements.first().unwrap().origin[0];
        let last_x = a.placements.last().unwrap().origin[0];
        assert!(last_x > first_x + 10.0, "{first_x} {last_x}");
    }

    #[test]
    fn a_glyph_is_in_the_tint_over_its_byte_on_whatever_line_it_is_set() {
        let (red, blue) = (Color::hex(0xff0000), Color::hex(0x0000ff));
        // Two lines once wrapped, "ab ce" and "fg", so the second line's
        // glyphs are found by their place in the whole text.
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| {
            b.leaf(Node::text(
                Style::stack().size(60.0, 200.0),
                TextSpec {
                    text: "ab ce fg".into(),
                    font: fairlightui_core::text::Font::new(20.0).face(Face::Mono),
                    wrap: true,
                    tints: [Tint { start: 1, end: 4, color: red }, Tint { start: 7, end: 8, color: blue }].into(),
                    ..Default::default()
                },
                Color::WHITE,
            ));
        });
        let mut m = FixedMetrics::default();
        let l = layout::solve(tree, Size::new(400.0, 200.0), &mut m);
        let a = build(&display::flatten(tree, &l), &shaper());
        let colors: Vec<_> = a.placements.iter().map(|p| p.color).collect();
        assert_eq!(colors, [None, Some(red), Some(red), None, None, Some(blue)]);
        let rows: Vec<_> = a.placements.iter().map(|p| p.origin[1]).collect();
        assert!(rows[4] > rows[3], "{rows:?} on two lines");
    }

    #[test]
    fn empty_text_produces_nothing() {
        let s = shaper();
        let a = build(&list_with("", TextAlign::Left), &s);
        assert!(a.placements.is_empty());
    }
}
