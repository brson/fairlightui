//! The display list: the boundary everything downstream consumes.
//!
//! Flattening turns a laid-out tree into an ordered, absolute-coordinate list
//! of drawing commands. The color pass, the material pass, hit-testing, the
//! semantics walk and the snapshot tests are all consumers of this one
//! structure, which is why it is data and not a trait.
//!
//! # What the display list commits to, and what it does not
//!
//! A command is a brush and a [`Physical`], and that is all. Nothing here
//! names a tone curve, a headroom, a nit, a colour space or a transfer
//! function, and this module depends on neither [`crate::lighting`] nor
//! [`crate::output`]. A renderer is free to light in HDR and tone map, to
//! light in low dynamic range and clamp, or to ignore [`Physical`] entirely
//! and blit flat colours — see `two_renderers_can_read_the_same_list`.
//!
//! Two commitments are real, and neither is about HDR:
//!
//! 1. **Colour is unbounded linear light**, not an encoded value. Any renderer
//!    doing arithmetic on colour wants this anyway.
//! 2. **Colour is albedo, so lighting is expected to happen.** A renderer that
//!    does not multiply by irradiance will produce a flat, contrastless image
//!    in which the intended near-blacks sit at mid grey, because the darkness
//!    is meant to come from dim light rather than dark paint. `emissive` has
//!    the same character: multiples of diffuse white presuppose a reference
//!    white to be a multiple of.
//!
//! So the model is dynamic-range agnostic but not lighting agnostic. That is
//! the deliberate line: how bright a display goes is a property of the
//! display, and whether surfaces are lit is a property of the design.

use std::fmt::Write as _;
use std::sync::Arc;

use crate::color::{Brush, Color};
use crate::geom::{Corners, Rect, Size};
use crate::layout::Layout;
use crate::node::{Border, Id, Node, NodeId, Paint, PathCmd, Stroke, Tree};
use crate::semantics::Semantics;
use crate::surface::{MaterialId, Profile, Surface};
use crate::text::TextSpec;

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// A primitive's resolved physical description.
///
/// `elevation` is absolute here, accumulated from every ancestor, whereas the
/// [`Surface`] on a node holds a delta. Material does not inherit: elevation is
/// a displacement and composes, a material is a property of one surface and
/// does not.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Physical {
    pub elevation: f32,
    pub profile: Profile,
    pub material: MaterialId,
    /// Light this primitive produces, in multiples of diffuse white. Zero for
    /// an ordinary surface.
    ///
    /// A request, not a promise: a renderer decides what its display can
    /// actually pay, typically through
    /// [`OutputTransform::grant_emission`](crate::output::OutputTransform::grant_emission).
    pub emissive: f32,
}

impl Default for Physical {
    fn default() -> Self {
        // Zero, matching `Surface::FLAT`: an ordinary surface makes no light.
        // This read 1.0 while emission was a multiplier on a material term,
        // which would now mean a default primitive glows at diffuse white.
        Physical {
            elevation: 0.0,
            profile: Profile::Flat,
            material: MaterialId::DEFAULT,
            emissive: 0.0,
        }
    }
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// One drawing command in absolute coordinates.
///
/// `Text` carries an unshaped [`TextSpec`]. In M2 it is replaced by positioned
/// glyph runs, at which point the renderer stops seeing strings.
#[derive(Clone, PartialEq, Debug)]
pub enum Cmd {
    Rect {
        rect: Rect,
        radius: Corners,
        brush: Brush,
        border: Option<Border>,
        physical: Physical,
        id: Option<Id>,
    },
    Text {
        rect: Rect,
        spec: TextSpec,
        color: Color,
        physical: Physical,
        id: Option<Id>,
    },
    Path {
        rect: Rect,
        cmds: Arc<[PathCmd]>,
        stroke: Stroke,
        physical: Physical,
        id: Option<Id>,
    },
    PushClip(Rect),
    PopClip,
}

impl Cmd {
    /// The rectangle this command occupies, or `None` for clip markers.
    pub fn rect(&self) -> Option<Rect> {
        match self {
            Cmd::Rect { rect, .. } | Cmd::Text { rect, .. } | Cmd::Path { rect, .. } => Some(*rect),
            Cmd::PushClip(_) | Cmd::PopClip => None,
        }
    }

    pub fn id(&self) -> Option<Id> {
        match self {
            Cmd::Rect { id, .. } | Cmd::Text { id, .. } | Cmd::Path { id, .. } => *id,
            Cmd::PushClip(_) | Cmd::PopClip => None,
        }
    }
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// An entry in the parallel semantics list.
///
/// Kept out of [`Cmd`] because accessibility, hit-testing and the audit
/// harness want one entry per meaningful control, not one per rectangle drawn.
/// Entries are in back-to-front order, so a reverse scan visits the topmost
/// control first.
#[derive(Clone, PartialEq, Debug)]
pub struct SemanticEntry {
    pub rect: Rect,
    /// The clip in force where this entry was emitted. Carrying it here is
    /// what lets hit-testing be a single reverse scan with no clip stack.
    pub clip: Rect,
    pub id: Option<Id>,
    pub semantics: Semantics,
}

impl SemanticEntry {
    /// The visible part of this entry, which is what can be clicked.
    pub fn visible_rect(&self) -> Rect {
        self.rect.intersect(&self.clip)
    }
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// A frame's drawing commands, in back-to-front order.
#[derive(Clone, Debug, Default)]
pub struct DisplayList {
    pub cmds: Vec<Cmd>,
    pub semantics: Vec<SemanticEntry>,
    pub viewport: Size,
}

impl DisplayList {
    pub fn len(&self) -> usize {
        self.cmds.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cmds.is_empty()
    }

    pub fn clear(&mut self) {
        self.cmds.clear();
        self.semantics.clear();
    }

    /// The union of every command's rectangle.
    pub fn bounds(&self) -> Rect {
        self.cmds.iter().filter_map(|c| c.rect()).fold(Rect::ZERO, |a, b| a.union(&b))
    }

    /// A stable text rendering, for snapshot tests and debugging.
    ///
    /// Coordinates print to two decimals, which is finer than a pixel and
    /// coarse enough that the last bit of float noise does not churn
    /// snapshots.
    pub fn snapshot(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "viewport {}x{}", f(self.viewport.w), f(self.viewport.h));
        let mut depth = 0usize;
        for cmd in &self.cmds {
            if matches!(cmd, Cmd::PopClip) {
                depth = depth.saturating_sub(1);
            }
            let pad = "  ".repeat(depth);
            match cmd {
                Cmd::PushClip(r) => {
                    let _ = writeln!(s, "{pad}clip {}", rect_str(r));
                    depth += 1;
                }
                Cmd::PopClip => {
                    let _ = writeln!(s, "{pad}end-clip");
                }
                Cmd::Rect { rect, radius, brush, border, physical, id } => {
                    let _ = write!(s, "{pad}rect {} {}", rect_str(rect), brush_str(brush));
                    if !radius.is_zero() {
                        let _ = write!(s, " r={}", corners_str(radius));
                    }
                    if let Some(b) = border {
                        let _ = write!(s, " border={}/{}", f(b.width), brush_str(&b.brush));
                    }
                    let _ = writeln!(s, "{}{}", phys_str(physical), id_str(id));
                }
                Cmd::Text { rect, spec, color, physical, id } => {
                    let _ = writeln!(
                        s,
                        "{pad}text {} {:?} size={} w={}{}{}{}",
                        rect_str(rect),
                        spec.text.as_str(),
                        f(spec.font.size),
                        spec.font.weight,
                        color_str(color),
                        phys_str(physical),
                        id_str(id)
                    );
                }
                Cmd::Path { rect, cmds, stroke, physical, id } => {
                    let _ = writeln!(
                        s,
                        "{pad}path {} segs={} stroke={}/{}{}{}",
                        rect_str(rect),
                        cmds.len(),
                        f(stroke.width),
                        brush_str(&stroke.brush),
                        phys_str(physical),
                        id_str(id)
                    );
                }
            }
        }
        s
    }
}

fn f(v: f32) -> String {
    // Normalize negative zero so it cannot flip a snapshot.
    let v = if v == 0.0 { 0.0 } else { v };
    let s = format!("{v:.2}");
    if s == "-0.00" { "0.00".to_string() } else { s }
}

fn rect_str(r: &Rect) -> String {
    format!("({}, {}) {}x{}", f(r.x), f(r.y), f(r.w), f(r.h))
}

fn corners_str(c: &Corners) -> String {
    if c.tl == c.tr && c.tr == c.br && c.br == c.bl {
        f(c.tl)
    } else {
        format!("{}/{}/{}/{}", f(c.tl), f(c.tr), f(c.br), f(c.bl))
    }
}

fn color_str(c: &Color) -> String {
    // Print the sRGB hue and, separately, how far past diffuse white it goes.
    // An HDR value would otherwise be indistinguishable from a clamped one in
    // a snapshot, which is exactly the mistake worth catching.
    let k = c.over_white_factor();
    let [r, g, b, a] = if k > 1.0 { c.scale(1.0 / k).to_srgb8() } else { c.to_srgb8() };
    let mut s = if a == 255 {
        format!(" #{r:02x}{g:02x}{b:02x}")
    } else {
        format!(" #{r:02x}{g:02x}{b:02x}{a:02x}")
    };
    if k > 1.0 {
        let _ = write!(s, " x{k:.2}");
    }
    s
}

fn brush_str(b: &Brush) -> String {
    match b {
        Brush::Solid(c) => color_str(c).trim_start().to_string(),
        Brush::Linear { angle_deg, from, to } => format!(
            "linear({}deg,{},{})",
            f(*angle_deg),
            color_str(from).trim_start(),
            color_str(to).trim_start()
        ),
    }
}

fn phys_str(p: &Physical) -> String {
    let mut s = String::new();
    if p.elevation != 0.0 {
        let _ = write!(s, " elev={}", f(p.elevation));
    }
    match p.profile {
        Profile::Flat => {}
        Profile::Dome => s.push_str(" dome"),
        Profile::Bevel(w) => {
            let _ = write!(s, " bevel={}", f(w));
        }
        Profile::Groove(w) => {
            let _ = write!(s, " groove={}", f(w));
        }
    }
    if p.material != MaterialId::DEFAULT {
        let _ = write!(s, " mat={}", p.material.0);
        if p.emissive != 1.0 {
            let _ = write!(s, " emit={}", f(p.emissive));
        }
    }
    s
}

fn id_str(id: &Option<Id>) -> String {
    match id {
        Some(_) => " #id".to_string(),
        None => String::new(),
    }
}

/// Flatten a laid-out tree into a display list.
pub fn flatten(tree: &Tree, layout: &Layout) -> DisplayList {
    let mut out = DisplayList { viewport: layout.viewport(), ..Default::default() };
    if let Some(root) = tree.root() {
        let clip = Rect::from_size(layout.viewport());
        emit(tree, layout, root, Surface::FLAT.elevation, clip, &mut out);
    }
    out
}

fn emit(
    tree: &Tree,
    layout: &Layout,
    id: NodeId,
    parent_elevation: f32,
    clip: Rect,
    out: &mut DisplayList,
) {
    let node = tree.node(id);
    if !node.style.visible {
        // Hidden subtrees are laid out but never drawn, which is how the
        // compressor UI keeps element ids in scope across mode switches.
        return;
    }

    let rect = layout.rect(id);
    let physical = Physical {
        elevation: parent_elevation + node.surface.elevation,
        profile: node.surface.profile,
        material: node.surface.material,
        emissive: node.surface.emissive,
    };

    if !clip.intersect(&rect).is_empty() || rect.is_empty() {
        emit_paint(node, rect, physical, out);
    }

    if node.semantics != Semantics::NONE {
        out.semantics.push(SemanticEntry {
            rect,
            clip,
            id: node.id,
            semantics: node.semantics.clone(),
        });
    }

    let child_clip = if node.style.clip {
        out.cmds.push(Cmd::PushClip(rect));
        clip.intersect(&rect)
    } else {
        clip
    };

    for child in tree.children(id) {
        emit(tree, layout, child, physical.elevation, child_clip, out);
    }

    if node.style.clip {
        out.cmds.push(Cmd::PopClip);
    }
}

fn emit_paint(node: &Node, rect: Rect, physical: Physical, out: &mut DisplayList) {
    match &node.paint {
        Paint::None => {}
        Paint::Fill { brush, radius, border } => {
            let invisible = brush.is_invisible() && border.is_none();
            if !invisible {
                out.cmds.push(Cmd::Rect {
                    rect,
                    radius: radius.clamped_to(rect.size()),
                    brush: *brush,
                    border: *border,
                    physical,
                    id: node.id,
                });
            }
        }
        Paint::Text { spec, color } => {
            if !spec.text.is_empty() && color.a > 0.0 {
                out.cmds.push(Cmd::Text {
                    rect,
                    spec: spec.clone(),
                    color: *color,
                    physical,
                    id: node.id,
                });
            }
        }
        Paint::Path { cmds, stroke } => {
            if !cmds.is_empty() && !stroke.brush.is_invisible() {
                out.cmds.push(Cmd::Path {
                    rect,
                    cmds: cmds.clone(),
                    stroke: *stroke,
                    physical,
                    id: node.id,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::Builder;
    use crate::layout::solve;
    use crate::node::{Layout as L, Style};
    use crate::semantics::{Actions, Role};
    use crate::text::{FixedMetrics, Font};

    fn run(build: impl FnOnce(&mut Builder), root: Node, w: f32, h: f32) -> DisplayList {
        let mut b = Builder::new();
        let tree = b.build(root, build);
        let mut m = FixedMetrics::default();
        let l = solve(tree, Size::new(w, h), &mut m);
        flatten(tree, &l)
    }

    #[test]
    fn elevation_accumulates_down_the_tree() {
        let dl = run(
            |b| {
                b.child(
                    Node::fill(Style::inset_fill(0.0), Color::WHITE).elevation(0.4),
                    |b| {
                        b.leaf(Node::fill(Style::inset_fill(0.0), Color::BLACK).elevation(0.2));
                    },
                );
            },
            Node::fill(Style::new(L::Stack).fill(), Color::BLACK).elevation(0.1),
            50.0,
            50.0,
        );
        let elevs: Vec<f32> = dl
            .cmds
            .iter()
            .filter_map(|c| match c {
                Cmd::Rect { physical, .. } => Some(physical.elevation),
                _ => None,
            })
            .collect();
        assert_eq!(elevs, vec![0.1, 0.5, 0.7]);
    }

    #[test]
    fn material_does_not_inherit() {
        let mut table = crate::surface::MaterialTable::new();
        let metal = table.push(crate::surface::Material { name: "metal".into(), ..Default::default() });
        let dl = run(
            |b| {
                b.leaf(Node::fill(Style::inset_fill(0.0), Color::WHITE));
            },
            Node::fill(Style::stack().fill(), Color::BLACK)
                .surface(Surface::FLAT.with_material(metal)),
            50.0,
            50.0,
        );
        let mats: Vec<MaterialId> = dl
            .cmds
            .iter()
            .filter_map(|c| match c {
                Cmd::Rect { physical, .. } => Some(physical.material),
                _ => None,
            })
            .collect();
        assert_eq!(mats, vec![metal, MaterialId::DEFAULT]);
    }

    #[test]
    fn hidden_subtrees_produce_no_commands() {
        let dl = run(
            |b| {
                b.child(Node::fill(Style::inset_fill(0.0).hidden(), Color::WHITE), |b| {
                    b.leaf(Node::fill(Style::inset_fill(0.0), Color::BLACK));
                });
                b.leaf(Node::fill(Style::inset_fill(0.0), Color::WHITE));
            },
            Node::new(Style::stack().fill()),
            50.0,
            50.0,
        );
        assert_eq!(dl.len(), 1);
    }

    #[test]
    fn clip_brackets_the_children() {
        let dl = run(
            |b| {
                b.child(Node::fill(Style::inset_fill(0.0).clip(), Color::WHITE), |b| {
                    b.leaf(Node::fill(Style::inset_fill(0.0), Color::BLACK));
                });
            },
            Node::new(Style::stack().fill()),
            50.0,
            50.0,
        );
        assert!(matches!(dl.cmds[0], Cmd::Rect { .. }));
        assert!(matches!(dl.cmds[1], Cmd::PushClip(_)));
        assert!(matches!(dl.cmds[2], Cmd::Rect { .. }));
        assert!(matches!(dl.cmds[3], Cmd::PopClip));
    }

    #[test]
    fn fully_transparent_fills_are_dropped() {
        let dl = run(
            |b| {
                b.leaf(Node::fill(Style::inset_fill(0.0), Color::TRANSPARENT));
            },
            Node::new(Style::stack().fill()),
            50.0,
            50.0,
        );
        assert!(dl.is_empty());
    }

    #[test]
    fn empty_text_is_dropped() {
        let dl = run(
            |b| {
                b.leaf(Node::text(Style::stack(), TextSpec::new("", Font::new(10.0)), Color::WHITE));
            },
            Node::new(Style::column().fill()),
            50.0,
            50.0,
        );
        assert!(dl.is_empty());
    }

    #[test]
    fn semantics_are_collected_separately_from_paint() {
        let dl = run(
            |b| {
                b.leaf(
                    Node::fill(Style::inset_fill(0.0), Color::WHITE)
                        .id(Id::new("btn"))
                        .semantics(
                            Semantics::new(Role::Button).label("MAIN").actions(Actions::ACTIVATE),
                        ),
                );
            },
            Node::new(Style::stack().fill()),
            50.0,
            50.0,
        );
        assert_eq!(dl.cmds.len(), 1);
        assert_eq!(dl.semantics.len(), 1);
        assert_eq!(dl.semantics[0].semantics.role, Role::Button);
        assert_eq!(dl.semantics[0].id, Some(Id::new("btn")));
    }

    #[test]
    fn radius_is_clamped_into_a_circle() {
        let dl = run(
            |b| {
                b.leaf(Node::rounded(Style::inset_fill(0.0), Color::WHITE, 999.0));
            },
            Node::new(Style::stack().fill()),
            40.0,
            40.0,
        );
        match &dl.cmds[0] {
            Cmd::Rect { radius, .. } => assert_eq!(*radius, Corners::uniform(20.0)),
            other => panic!("expected rect, got {other:?}"),
        }
    }

    #[test]
    fn a_default_primitive_makes_no_light() {
        assert_eq!(Physical::default().emissive, 0.0);
        assert_eq!(Physical::default().emissive, Surface::FLAT.emissive);
    }

    #[test]
    fn two_renderers_can_read_the_same_list() {
        // The layering claim, made executable. One consumer ignores `Physical`
        // completely and treats a brush as a finished colour; the other lights
        // it. Both compile and both work, which is what "the model does not
        // care how you render it" has to mean.
        let dl = run(
            |b| {
                b.leaf(
                    Node::fill(Style::inset_fill(0.0), Color::hex(0x4fc3f7))
                        .surface(Surface::FLAT.with_emissive(6.0)),
                );
            },
            Node::new(Style::stack().fill()),
            10.0,
            10.0,
        );

        let brush_of = |c: &Cmd| match c {
            Cmd::Rect { brush: Brush::Solid(col), .. } => *col,
            _ => panic!("expected a solid rect"),
        };
        let physical_of = |c: &Cmd| match c {
            Cmd::Rect { physical, .. } => *physical,
            _ => panic!("expected a rect"),
        };

        // Consumer A: no lighting, no tone curve, no notion of dynamic range.
        let flat = brush_of(&dl.cmds[0]);
        assert!(!flat.is_over_white());

        // Consumer B: the same command, lit.
        let p = physical_of(&dl.cmds[0]);
        let lit = crate::lighting::shade_flat(
            flat,
            &crate::surface::Material::default(),
            p.emissive,
            &crate::lighting::Lighting::STUDIO,
        );
        assert!(lit.is_over_white(), "the lit reading should exceed white: {lit:?}");
        assert!(lit.luminance() > flat.luminance());
    }

    #[test]
    fn snapshot_is_stable_and_readable() {
        let dl = run(
            |b| {
                b.leaf(Node::rounded(Style::stack().at(4.0, 4.0).size(12.0, 8.0), Color::hex(0x4fc3f7), 2.0));
            },
            Node::fill(Style::stack().fill(), Color::hex(0x101014)),
            20.0,
            20.0,
        );
        let snap = dl.snapshot();
        assert_eq!(snap, dl.snapshot(), "snapshot must be deterministic");
        assert_eq!(
            snap,
            "viewport 20.00x20.00\n\
             rect (0.00, 0.00) 20.00x20.00 #101014\n\
             rect (4.00, 4.00) 12.00x8.00 #4fc3f7 r=2.00\n"
        );
    }
}
