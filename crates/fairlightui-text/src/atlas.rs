//! Turning a display list's text into glyph outlines the renderer can draw.
//!
//! This is the bridge: `fairlightui-gpu` knows nothing about fonts, and this
//! crate knows nothing about wgpu. What crosses between them is a flat list of
//! quadratics and where each glyph sits.

use fairlightui_core::color::Color;
use fairlightui_core::display::{Cmd, DisplayList};
use fairlightui_core::text::{Overflow, TextAlign, TextValign};

use crate::{GlyphOutlines, Shaper};

/// One glyph to draw, in the renderer's terms.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Placement {
    pub cmd: u32,
    pub origin: [f32; 2],
    pub font_size: f32,
    pub bounds: [f32; 4],
    pub first_curve: u32,
    pub curve_count: u32,
    /// The glyph's own albedo, for a layer of a colour emoji. `None` is the
    /// text command's finish, which is every other glyph.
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

    for (i, cmd) in list.cmds.iter().enumerate() {
        let Cmd::Text { rect, spec, .. } = cmd else { continue };
        if spec.text.is_empty() {
            continue;
        }
        // Elision belongs here and not in layout: it needs the box the solver
        // arrived at, and it changes what is drawn rather than how big anything
        // is. `layout.rs` does the other half — letting the box get smaller
        // than the text in the first place.
        let run = match spec.overflow {
            Overflow::Elide => shaper.shape_elided(spec, rect.w),
            Overflow::Clip => shaper.shape(spec),
        };

        let x = match spec.align {
            TextAlign::Left => rect.x,
            TextAlign::Center => rect.x + (rect.w - run.width) / 2.0,
            TextAlign::Right => rect.x + rect.w - run.width,
        };
        let baseline = match spec.valign {
            TextValign::Top => rect.y + run.baseline,
            TextValign::Center => rect.y + (rect.h - run.height) / 2.0 + run.baseline,
            TextValign::Bottom => rect.y + rect.h - run.height + run.baseline,
        };

        for g in &run.glyphs {
            let origin = [x + g.x, baseline + g.y];
            let mut place = |glyph, color| {
                let r = outlines.insert(shaper.font(g.face), g.face, run.weight, glyph);
                if !r.is_empty() {
                    placements.push(Placement {
                        cmd: i as u32,
                        origin,
                        font_size: run.font_size,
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
                _ => place(g.glyph, None),
            }
        }
    }

    let curves = outlines
        .curves
        .iter()
        .map(|q| [q.p0[0], q.p0[1], q.p1[0], q.p1[1], q.p2[0], q.p2[1]])
        .collect();
    TextAtlas { curves, placements }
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

    #[test]
    fn empty_text_produces_nothing() {
        let s = shaper();
        let a = build(&list_with("", TextAlign::Left), &s);
        assert!(a.placements.is_empty());
    }
}
