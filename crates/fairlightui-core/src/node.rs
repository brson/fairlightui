//! The scene node, its style vocabulary, and the arena that holds a frame's tree.

use std::sync::Arc;

use crate::color::Color;
use crate::finish::Finish;
use crate::geom::Corners;
use crate::semantics::Semantics;
use crate::material::{MaterialId};
use crate::relief::{Relief};
use crate::text::{Font, Str, TextAlign, TextSpec, Tint};

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// A stable identity for a node, used by hit-testing and input bindings.
///
/// Ids are supplied by widget code rather than derived from tree position, so
/// that a control keeps its identity when siblings appear and disappear.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub struct Id(pub u64);

impl Id {
    /// Derive an id from a name, hashed with FNV-1a at construction.
    pub const fn new(name: &str) -> Self {
        let bytes = name.as_bytes();
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        let mut i = 0;
        while i < bytes.len() {
            hash ^= bytes[i] as u64;
            hash = hash.wrapping_mul(0x1000_0000_01b3);
            i += 1;
        }
        Id(hash)
    }

    /// Derive a distinct id for the `index`th item of a repeated group.
    ///
    /// The name's hash is carried on over a byte no name has and the
    /// index's eight, so an indexed id is the hash of both: the 0th is not
    /// the name itself, and `(a, i)` is `(b, j)` no more often than any two
    /// hashes are one.
    pub const fn indexed(self, index: usize) -> Self {
        let mut hash = (self.0 ^ 0xff).wrapping_mul(0x1000_0000_01b3);
        let bytes = (index as u64).to_le_bytes();
        let mut i = 0;
        while i < bytes.len() {
            hash ^= bytes[i] as u64;
            hash = hash.wrapping_mul(0x1000_0000_01b3);
            i += 1;
        }
        Id(hash)
    }
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// Which node this is, by where it is in what built it.
///
/// Every node has one, where only a control has an [`Id`]: it is what says a
/// node in this frame is the same node as one in the last, which is what
/// anything carried across frames -- an animation, a fade on the way out --
/// is attached to. An `Id` is chosen by whoever builds the node and means
/// "this can be pressed"; a key is derived from position and means nothing
/// but "this one". A document derives it from where the element is written
/// (see `fairlightui_lang`'s `Path`); a [`Builder`] with nothing better keys a
/// node from its parent's key and its place among its siblings.
///
/// [`Builder`]: crate::build::Builder
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord, Default)]
pub struct Key(pub u64);

impl Key {
    /// The root of a tree that says nothing more about it.
    pub const ROOT: Key = Key(0);

    /// The `n`th place under this one: splitmix64's finaliser over the two.
    ///
    /// Also what a document steps its paths with, so a texture seed and a key
    /// derived from one place are the same number until a written `seed`
    /// moves the seed.
    pub const fn then(self, n: u64) -> Key {
        let path = self.0;
        let mut z = path ^ n.wrapping_add(0x9e37_79b9_7f4a_7c15).wrapping_add(path << 6).wrapping_add(path >> 2);
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        Key(z ^ (z >> 31))
    }
}

/// How a node arranges its children.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Layout {
    /// Children are positioned only by their own `position`, which is how a
    /// bare `Rectangle` behaves in the `.slint` sources being ported.
    #[default]
    Stack,
    Row,
    Column,
}

/// Where a node's box comes from.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Position {
    /// Placed by the parent's layout.
    #[default]
    InFlow,
    /// Taken out of flow and pinned by the given insets. A side left as `None`
    /// is free; giving all four and an automatic size stretches the node.
    ///
    /// Insets may be percentages, which is how a control whose travel depends
    /// on a width it cannot know at build time positions itself. Pair a
    /// percentage inset with a negative [`Style::margin`] to center the node on
    /// that fraction rather than starting it there.
    Absolute { left: Option<Dim>, top: Option<Dim>, right: Option<Dim>, bottom: Option<Dim> },
}

/// One axis of a size constraint.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Dim {
    #[default]
    Auto,
    Px(f32),
    /// A fraction of the parent's inner size, where 1.0 is 100%.
    Pct(f32),
}

/// Four edge lengths.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Edges {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl Edges {
    pub const ZERO: Edges = Edges { left: 0.0, top: 0.0, right: 0.0, bottom: 0.0 };

    pub fn all(v: f32) -> Self {
        Edges { left: v, top: v, right: v, bottom: v }
    }

    pub fn xy(x: f32, y: f32) -> Self {
        Edges { left: x, top: y, right: x, bottom: y }
    }
}

/// Where along one axis of the parent a node's centre goes.
///
/// See [`Place`].
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Anchor {
    /// Fraction of the parent's box: 0 is the leading edge, 1 the trailing one.
    pub fraction: f32,
    /// Keep the whole node inside the parent, so an anchor at 0 or 1 puts an
    /// edge flush rather than leaving half the node hanging outside.
    pub clamp: bool,
}

impl Anchor {
    pub const fn at(fraction: f32) -> Self {
        Anchor { fraction, clamp: false }
    }

    pub const fn clamped(self) -> Self {
        Anchor { clamp: true, ..self }
    }
}

/// Placement that can only be resolved once a node's own size is known.
///
/// Both cases are ones a node cannot express before layout runs: centring on a
/// fraction of the parent needs half the node's own size, and staying inside
/// the parent needs all of it. Slint expressed them as bindings read back after
/// layout — `area-height: marks.height` — which a rebuild-per-frame engine has
/// no place for, so the caller was computing them from a copy of the layout
/// arithmetic instead.
///
/// The engine applies them at read-back, when both sizes are in hand. This is a
/// *placement* correction and never changes a size, so it needs no second solve
/// and nothing downstream re-measures. Descendants move with the node, because
/// read-back passes the corrected rect down.
///
/// The fraction is of the parent's box, the same box
/// [`Position::Absolute`] insets resolve against.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Place {
    pub x: Option<Anchor>,
    pub y: Option<Anchor>,
}

/// Cross-axis alignment of a row or column's children.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Align {
    #[default]
    Stretch,
    Start,
    Center,
    End,
}

/// Main-axis distribution of a row or column's children.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Justify {
    #[default]
    Start,
    Center,
    End,
    SpaceBetween,
}

/// Everything the layout engine needs about one node.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Style {
    pub layout: Layout,
    pub position: Position,
    pub width: Dim,
    pub height: Dim,
    pub min_width: Dim,
    pub min_height: Dim,
    pub max_width: Dim,
    pub max_height: Dim,
    pub margin: Edges,
    pub padding: Edges,
    /// Space between children along the main axis.
    pub gap: f32,
    pub align: Align,
    pub justify: Justify,
    /// Share of leftover main-axis space, equivalent to `horizontal-stretch`
    /// and `vertical-stretch` in the `.slint` sources.
    pub grow: f32,
    /// Share of the overflow this node gives back when the line is over-full.
    ///
    /// Zero by default, unlike CSS, because a control that asks for a size
    /// means it: a knob squeezed to 40% of its width is a bug, not a layout.
    /// A cell that should give way — a table's name column beside fixed
    /// numeric ones — says so.
    pub shrink: f32,
    /// The main-axis size this node starts from before `grow` and `shrink`
    /// share out the line, as CSS's `flex-basis`. `Auto` is its own size.
    ///
    /// Two children with `grow = 1` and a basis of zero split a line evenly,
    /// where with their own sizes as the basis the larger keeps its lead. As
    /// in CSS, neither goes below its content's minimum width unless its
    /// `min_width` says it may.
    pub basis: Dim,
    /// Where this node sits across its parent's axis, when not where the
    /// parent's [`Style::align`] puts every child.
    pub align_self: Option<Align>,
    /// Whether children that do not fit start a new line.
    pub wrap: bool,
    /// Width divided by height, if this node's shape is fixed.
    ///
    /// Every knob call site in the `.slint` sources threads one `size` into
    /// both dimensions; this says it once.
    pub aspect: Option<f32>,
    /// Corrections applied after the size is known. See [`Place`].
    pub place: Place,
    /// Whether this node clips its descendants to its own box.
    pub clip: bool,
    /// Whether this node's content is scrolled along an axis, and which.
    ///
    /// A scrolled node is the size its parent and its own style make it,
    /// not its content's, and clips its content to its box. How far the
    /// content is scrolled is not here: it is the router's, applied to the
    /// display list after it is built. See [`DisplayList::scrolled`].
    ///
    /// [`DisplayList::scrolled`]: crate::display::DisplayList::scrolled
    pub scroll: Option<ScrollAxis>,
    /// A hidden node is laid out but produces no drawing commands, matching
    /// how `visible` is used in the compressor UI to keep element ids in
    /// scope across mode switches.
    pub visible: bool,
}

impl Style {
    pub fn new(layout: Layout) -> Self {
        Style { layout, visible: true, ..Default::default() }
    }

    pub fn stack() -> Self {
        Self::new(Layout::Stack)
    }

    pub fn row() -> Self {
        Self::new(Layout::Row)
    }

    pub fn column() -> Self {
        Self::new(Layout::Column)
    }

    /// Pin to all four edges of the parent, the `x: inset; width: parent.width
    /// - inset * 2` idiom that appears throughout the ported UIs.
    pub fn inset_fill(d: f32) -> Self {
        Self::stack().pin(d)
    }

    pub fn at(mut self, x: f32, y: f32) -> Self {
        self.position = Position::Absolute {
            left: Some(Dim::Px(x)),
            top: Some(Dim::Px(y)),
            right: None,
            bottom: None,
        };
        self
    }

    /// Place the left edge at a fraction of the parent's width, where 1.0 is
    /// the full width. Combine with a negative left margin to center on it.
    pub fn at_frac_x(mut self, frac: f32, y: f32) -> Self {
        self.position = Position::Absolute {
            left: Some(Dim::Pct(frac)),
            top: Some(Dim::Px(y)),
            right: None,
            bottom: None,
        };
        self
    }

    /// Set only the vertical offset, leaving any horizontal pinning intact.
    pub fn at_y(mut self, y: f32) -> Self {
        self.position = match self.position {
            Position::Absolute { left, right, bottom, .. } => {
                Position::Absolute { left, top: Some(Dim::Px(y)), right, bottom }
            }
            Position::InFlow => Position::Absolute {
                left: None,
                top: Some(Dim::Px(y)),
                right: None,
                bottom: None,
            },
        };
        self
    }

    /// Pin the left and right edges, leaving the vertical free.
    pub fn pin_x(mut self, left: f32, right: f32) -> Self {
        self.position =
            Position::Absolute { left: Some(Dim::Px(left)), top: None, right: Some(Dim::Px(right)), bottom: None };
        self
    }

    /// Pin to all four edges at distance `d`, keeping the current layout mode.
    ///
    /// [`Style::inset_fill`] is the same thing for a plain box; this is for a
    /// row or column that should fill its parent.
    pub fn pin(mut self, d: f32) -> Self {
        self.position = Position::Absolute {
            left: Some(Dim::Px(d)),
            top: Some(Dim::Px(d)),
            right: Some(Dim::Px(d)),
            bottom: Some(Dim::Px(d)),
        };
        self
    }

    pub fn size(mut self, w: f32, h: f32) -> Self {
        self.width = Dim::Px(w);
        self.height = Dim::Px(h);
        self
    }

    pub fn w(mut self, w: f32) -> Self {
        self.width = Dim::Px(w);
        self
    }

    pub fn h(mut self, h: f32) -> Self {
        self.height = Dim::Px(h);
        self
    }

    pub fn fill(mut self) -> Self {
        self.width = Dim::Pct(1.0);
        self.height = Dim::Pct(1.0);
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.gap = gap;
        self
    }

    pub fn padding(mut self, p: Edges) -> Self {
        self.padding = p;
        self
    }

    pub fn margin(mut self, m: Edges) -> Self {
        self.margin = m;
        self
    }

    pub fn align(mut self, a: Align) -> Self {
        self.align = a;
        self
    }

    pub fn justify(mut self, j: Justify) -> Self {
        self.justify = j;
        self
    }

    pub fn grow(mut self, g: f32) -> Self {
        self.grow = g;
        self
    }

    pub fn shrink(mut self, s: f32) -> Self {
        self.shrink = s;
        self
    }

    pub fn basis(mut self, d: Dim) -> Self {
        self.basis = d;
        self
    }

    pub fn align_self(mut self, a: Align) -> Self {
        self.align_self = Some(a);
        self
    }

    pub fn scroll(mut self, axis: ScrollAxis) -> Self {
        self.scroll = Some(axis);
        self
    }

    /// Let children that do not fit start a new line.
    pub fn wrap(mut self) -> Self {
        self.wrap = true;
        self
    }

    /// Constrain this node to a width-over-height ratio.
    pub fn aspect(mut self, ratio: f32) -> Self {
        self.aspect = Some(ratio);
        self
    }

    /// Constrain this node to a square, the case every knob wants.
    pub fn square(self) -> Self {
        self.aspect(1.0)
    }

    /// Centre this node on a fraction of the parent's width. See [`Place`].
    pub fn place_x(mut self, anchor: Anchor) -> Self {
        self.place.x = Some(anchor);
        self
    }

    /// Centre this node on a fraction of the parent's height. See [`Place`].
    pub fn place_y(mut self, anchor: Anchor) -> Self {
        self.place.y = Some(anchor);
        self
    }

    pub fn clip(mut self) -> Self {
        self.clip = true;
        self
    }

    pub fn hidden(mut self) -> Self {
        self.visible = false;
        self
    }

    pub fn visible_if(mut self, v: bool) -> Self {
        self.visible = v;
        self
    }
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// How a stroked path ends where it is open.
///
/// `Butt` stops square at the end point, `Round` adds a half disc about it,
/// and `Square` runs on half the width past it and stops square there. A
/// closed path has no ends, and joins between segments are round whatever the
/// cap.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LineCap {
    #[default]
    Butt,
    Round,
    Square,
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// A stroke description: a surface in its own right, plus how wide it is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Stroke {
    /// What the line is: its paint, its material and the light it makes.
    ///
    /// Its own, not the node's. A path's outline and its interior are two
    /// surfaces, so a grey pointer over a dial that glows is one node.
    pub finish: Finish,
    pub width: f32,
    pub cap: LineCap,
}

impl Stroke {
    pub fn new(finish: impl Into<Finish>, width: f32) -> Self {
        Stroke { finish: finish.into(), width, cap: LineCap::Butt }
    }

    pub fn cap(mut self, cap: LineCap) -> Self {
        self.cap = cap;
        self
    }

    /// Drive the line's emission. `Color::BLACK` is a matte line on a node
    /// whose other surfaces glow.
    pub fn with_emission(mut self, emission: Color) -> Self {
        self.finish = self.finish.with_emission(emission);
        self
    }

    pub fn with_material(mut self, material: MaterialId) -> Self {
        self.finish = self.finish.with_material(material);
        self
    }
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// A border drawn inside the node's box: the second surface a rect can have,
/// with a finish of its own for the same reason a [`Stroke`] has one.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Border {
    pub width: f32,
    pub finish: Finish,
}

impl Border {
    pub fn new(width: f32, finish: impl Into<Finish>) -> Self {
        Border { width, finish: finish.into() }
    }

    /// Drive the band's emission, so a lit ring around an unlit panel is one
    /// node. See [`Stroke::with_emission`].
    pub fn with_emission(mut self, emission: Color) -> Self {
        self.finish = self.finish.with_emission(emission);
        self
    }

    pub fn with_material(mut self, material: MaterialId) -> Self {
        self.finish = self.finish.with_material(material);
        self
    }
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// One segment of a path, in a normalized 0-to-1 box that is scaled to the
/// node's rect at flatten time. This matches the `viewbox` convention the
/// `.slint` sources use for their paths.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum PathCmd {
    MoveTo(f32, f32),
    LineTo(f32, f32),
    QuadTo(f32, f32, f32, f32),
    CubicTo(f32, f32, f32, f32, f32, f32),
    Close,
}

/// What a node draws in its own box, before its children.
///
/// Each drawn surface carries a [`Finish`] — paint, material and the light it
/// makes, which are three terms of the rendering equation and not three ways
/// of spelling one colour. A node with a border or a stroke draws two, and
/// they are independent: a lit ring on an unlit panel, a brushed rim on a
/// plastic face. What the node itself carries is
/// [`Relief`]: where its box sits and how it is
/// shaped.
#[derive(Clone, PartialEq, Debug, Default)]
pub enum Paint {
    /// Draws nothing; the node exists for layout or grouping only.
    #[default]
    None,
    Fill { finish: Finish, radius: Corners, border: Option<Border> },
    Text { spec: TextSpec, finish: Finish },
    /// A path, filled and/or stroked.
    ///
    /// Both are optional and independent, as in SVG and in the `.slint`
    /// sources: `sample_list.slint` fills its waveform thumbnails without a
    /// stroke, and the knob's pointer strokes without a fill.
    Path { cmds: Arc<[PathCmd]>, fill: Option<Finish>, stroke: Option<Stroke> },
    /// A column series: one rectangle per column, from normalized data.
    ///
    /// The geometry is a pure function of the node's resolved rect and the
    /// data, so it is derived at flatten time rather than built as nodes — the
    /// same arrangement [`Paint::Path`] uses for its viewbox.
    ///
    /// This exists because a waveform is *one* layout box. Building a node per
    /// column instead costs about 0.7us each in taffy, solving a flex problem
    /// for boxes that are not laying anything out; at 4096 columns that is
    /// 2.8ms of a 16.7ms frame. See `botdocs/report-gpu-stroking.md`.
    ///
    /// **Known limitation.** Expanding at flatten means the column count is
    /// chosen against the logical width, so a series does not gain detail under
    /// [`Fit`](crate::fit::Fit) the way glyphs and paths do — on a 2x display
    /// the columns are twice as wide rather than twice as many. Pinned by
    /// `a_zoomed_series_keeps_its_columns_rather_than_gaining_detail`; the fix
    /// is a `Cmd::Columns` the renderer expands after the fit.
    Columns { values: Arc<[Column]>, finish: Finish },
    /// Lines of text one under another, each `height` tall, clipped to the
    /// node's box: what a code view draws of the lines in view.
    ///
    /// The first line's top is `top` below the box's, which is at or above
    /// it when the view is scrolled part way into a line. Each line is one
    /// [`Cmd::Text`](crate::display::Cmd::Text) as drawn, set in `font` and
    /// `align` across the box's width. One layout box rather than a node a
    /// line, for the reason [`Paint::Columns`] is: nothing in it is laid
    /// out but by its line.
    ///
    /// Line `i` is drawn in `tints[i]`, and a line past the end of `tints`
    /// in the finish alone.
    Lines {
        lines: Arc<[Str]>,
        tints: Arc<[Arc<[Tint]>]>,
        font: Font,
        align: TextAlign,
        height: f32,
        top: f32,
        finish: Finish,
    },
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// One column of a [`Paint::Columns`] series: the low and high edge of a span,
/// normalized to the node's box with 0 at the top, as [`PathCmd`]'s viewbox is.
///
/// A min/max waveform envelope uses both; a series that grows from a baseline
/// passes the baseline as one of them.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Column {
    pub lo: f32,
    pub hi: f32,
}

impl Column {
    pub const fn new(lo: f32, hi: f32) -> Self {
        Column { lo, hi }
    }
}

/// The axis a node's content is scrolled along. See [`Style::scroll`].
#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum ScrollAxis {
    Vertical,
    Horizontal,
}

/// A single scene node.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Node {
    pub style: Style,
    pub paint: Paint,
    pub relief: Relief,
    pub semantics: Semantics,
    pub id: Option<Id>,
    /// Which variant of a textured material this node wears.
    ///
    /// Stable identity for what has no [`Id`]: a document derives it from
    /// where the element is in the document, which survives every frame,
    /// state change, scroll and resize. `None` takes the [`Builder`]'s
    /// current seed when the node is built, and failing that the id's, and
    /// failing that 0.
    ///
    /// [`Builder`]: crate::build::Builder
    pub seed: Option<u32>,
    /// Which node this is from frame to frame. `None` until built: the
    /// [`Builder`] gives every node one that has none of its own.
    ///
    /// [`Builder`]: crate::build::Builder
    pub key: Option<Key>,
    /// How this node's values move when they change. `None` moves as its
    /// parent does, which for a root is at once; see [`crate::motion`].
    pub motion: Option<crate::motion::Motion>,
    /// How this node comes and goes. `None` as its parent does, which for a
    /// root is not at all; see [`crate::motion`].
    pub appear: Option<crate::motion::Appear>,
    /// Other nodes' outlines cut out of this one's; see
    /// [`Carve`](crate::relief::Carve). Only a [`Paint::Fill`] is carved.
    pub carve: Arc<[crate::relief::Carve]>,
}

impl Node {
    /// The seed this node is drawn with: its own, or one from its id, or 0.
    pub fn seed_or_id(&self) -> u32 {
        match (self.seed, self.id) {
            (Some(s), _) => s,
            (None, Some(Id(h))) => (h ^ (h >> 32)) as u32,
            (None, None) => 0,
        }
    }

    pub fn new(style: Style) -> Self {
        Node { style, ..Default::default() }
    }

    pub fn fill(style: Style, finish: impl Into<Finish>) -> Self {
        Node {
            style,
            paint: Paint::Fill { finish: finish.into(), radius: Corners::ZERO, border: None },
            ..Default::default()
        }
    }

    pub fn rounded(style: Style, finish: impl Into<Finish>, radius: f32) -> Self {
        Node {
            style,
            paint: Paint::Fill {
                finish: finish.into(),
                radius: Corners::uniform(radius),
                border: None,
            },
            ..Default::default()
        }
    }

    /// Text is paint on a surface, so its colour is an albedo. A lit legend
    /// passes the emitter's chroma and the light it makes in one [`Finish`].
    pub fn text(style: Style, spec: TextSpec, finish: impl Into<Finish>) -> Self {
        Node { style, paint: Paint::Text { spec, finish: finish.into() }, ..Default::default() }
    }

    pub fn path(style: Style, cmds: impl Into<Arc<[PathCmd]>>, stroke: Stroke) -> Self {
        Node {
            style,
            paint: Paint::Path { cmds: cmds.into(), fill: None, stroke: Some(stroke) },
            ..Default::default()
        }
    }

    /// A filled path. Every subpath is closed for the purpose of filling,
    /// whether or not it says so, which is what SVG does and what the waveform
    /// thumbnails in `sample_list.slint` rely on.
    pub fn filled_path(
        style: Style,
        cmds: impl Into<Arc<[PathCmd]>>,
        fill: impl Into<Finish>,
    ) -> Self {
        Node {
            style,
            paint: Paint::Path { cmds: cmds.into(), fill: Some(fill.into()), stroke: None },
            ..Default::default()
        }
    }

    /// Add a stroke to a path that already has a fill, or replace its stroke.
    pub fn stroked(mut self, s: Stroke) -> Self {
        if let Paint::Path { stroke, .. } = &mut self.paint {
            *stroke = Some(s);
        }
        self
    }

    /// A column series filling this node's box. See [`Paint::Columns`].
    ///
    /// Pass every column the data has; how many are actually drawn is decided
    /// against the resolved width, which only the engine knows.
    pub fn columns(
        style: Style,
        values: impl Into<Arc<[Column]>>,
        finish: impl Into<Finish>,
    ) -> Self {
        Node {
            style,
            paint: Paint::Columns { values: values.into(), finish: finish.into() },
            ..Default::default()
        }
    }

    pub fn id(mut self, id: Id) -> Self {
        self.id = Some(id);
        self
    }

    /// Set which variant of a textured material this wears; see
    /// [`Node::seed`](Node#structfield.seed).
    /// How this node and everything inside it moves when it changes; see
    /// [`crate::motion`].
    pub fn motion(mut self, motion: crate::motion::Motion) -> Self {
        self.motion = Some(motion);
        self
    }

    /// How this node and everything inside it comes and goes; see
    /// [`crate::motion`].
    pub fn appear(mut self, appear: crate::motion::Appear) -> Self {
        self.appear = Some(appear);
        self
    }

    /// Cut other nodes' outlines out of this one's; see
    /// [`Carve`](crate::relief::Carve).
    pub fn carve(mut self, carve: impl Into<Arc<[crate::relief::Carve]>>) -> Self {
        self.carve = carve.into();
        self
    }

    pub fn seed(mut self, seed: u32) -> Self {
        self.seed = Some(seed);
        self
    }

    /// Where this node's box sits and how it is shaped. What it is *made of*
    /// is a [`Finish`] per surface it draws.
    pub fn relief(mut self, r: Relief) -> Self {
        self.relief = r;
        self
    }

    pub fn elevation(mut self, e: f32) -> Self {
        self.relief.elevation = e;
        self
    }

    pub fn semantics(mut self, s: Semantics) -> Self {
        self.semantics = s;
        self
    }

    /// Replace the fill's finish, keeping radius and border.
    pub fn paint_fill(mut self, finish: impl Into<Finish>) -> Self {
        let finish = finish.into();
        self.paint = match self.paint {
            Paint::Fill { radius, border, .. } => Paint::Fill { finish, radius, border },
            _ => Paint::Fill { finish, radius: Corners::ZERO, border: None },
        };
        self
    }

    pub fn border(self, width: f32, finish: impl Into<Finish>) -> Self {
        self.bordered(Border::new(width, finish))
    }

    /// The same, for a border that carries more than a width and a colour —
    /// a light or a material of its own.
    pub fn bordered(mut self, b: Border) -> Self {
        if let Paint::Fill { border, .. } = &mut self.paint {
            *border = Some(b);
        }
        self
    }

    /// Drive the emission of **every** surface this node draws.
    ///
    /// The common case, and what the node's single emission used to mean: a
    /// lamp is lit all over. Give one outline a light of its own with
    /// [`Border::with_emission`] or [`Stroke::with_emission`] *after* this,
    /// since this writes over what they hold.
    pub fn emission(mut self, emission: Color) -> Self {
        for f in self.finishes_mut() {
            *f = f.with_emission(emission);
        }
        self
    }

    /// The same for material: what every surface this node draws is made of.
    pub fn material(mut self, material: MaterialId) -> Self {
        for f in self.finishes_mut() {
            *f = f.with_material(material);
        }
        self
    }

    /// Every finish this node draws with, in the order they are drawn.
    pub fn finishes_mut(&mut self) -> impl Iterator<Item = &mut Finish> {
        let (body, outline) = match &mut self.paint {
            Paint::None => (None, None),
            Paint::Fill { finish, border, .. } => {
                (Some(finish), border.as_mut().map(|b| &mut b.finish))
            }
            Paint::Text { finish, .. } => (Some(finish), None),
            Paint::Path { fill, stroke, .. } => {
                (fill.as_mut(), stroke.as_mut().map(|s| &mut s.finish))
            }
            Paint::Columns { finish, .. } | Paint::Lines { finish, .. } => (Some(finish), None),
        };
        body.into_iter().chain(outline)
    }
}

/// An index into a [`Tree`]'s node arena.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)]
pub struct NodeId(pub u32);

pub(crate) struct Entry {
    pub node: Node,
    pub first_child: Option<NodeId>,
    pub last_child: Option<NodeId>,
    pub next_sibling: Option<NodeId>,
}

/// A frame's scene tree, arena-allocated.
///
/// Children are a linked list so that depth-first construction needs no
/// per-level scratch buffer, and the whole arena is reused between frames.
#[derive(Default)]
pub struct Tree {
    pub(crate) entries: Vec<Entry>,
    pub(crate) root: Option<NodeId>,
}

impl Tree {
    pub fn new() -> Self {
        Tree::default()
    }

    pub fn root(&self) -> Option<NodeId> {
        self.root
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn node(&self, id: NodeId) -> &Node {
        &self.entries[id.0 as usize].node
    }

    pub fn node_mut(&mut self, id: NodeId) -> &mut Node {
        &mut self.entries[id.0 as usize].node
    }

    /// The node after `id` under the same parent.
    pub fn next_sibling(&self, id: NodeId) -> Option<NodeId> {
        self.entries[id.0 as usize].next_sibling
    }

    pub fn children(&self, id: NodeId) -> ChildIter<'_> {
        ChildIter { tree: self, next: self.entries[id.0 as usize].first_child }
    }

    /// Drop all nodes but keep the allocation, so the next frame does not
    /// re-allocate. This is what makes rebuilding every frame cheap.
    pub fn clear(&mut self) {
        self.entries.clear();
        self.root = None;
    }
}

/// The nodes a tree has gained since some point of a depth-first build, as
/// they stand, with their links counted from the first.
///
/// What one element built, once it is built, is the nodes it added: built
/// depth-first, they are contiguous, and none of their links leaves them.
/// Two runs are equal when they are the same nodes in the same shape,
/// wherever in a tree each was built.
#[derive(Clone, PartialEq, Debug)]
pub struct Run {
    nodes: Vec<(Node, [Option<u32>; 3])>,
}

impl Run {
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// The first node at which this run and `other` differ, or the shorter's
    /// end, if they do.
    pub fn first_difference(&self, other: &Run) -> Option<usize> {
        (0..self.len().max(other.len())).find(|&i| self.nodes.get(i) != other.nodes.get(i))
    }
}

impl Tree {
    /// Every node from `from` on, as a [`Run`].
    pub fn run(&self, from: usize) -> Run {
        let base = from as u32;
        let rel = |n: Option<NodeId>| {
            n.map(|n| {
                assert!(n.0 >= base && (n.0 as usize) < self.entries.len(), "a run's link leaves it");
                n.0 - base
            })
        };
        let nodes = self.entries[from..]
            .iter()
            .map(|e| (e.node.clone(), [rel(e.first_child), rel(e.last_child), rel(e.next_sibling)]))
            .collect();
        Run { nodes }
    }
}

pub struct ChildIter<'a> {
    tree: &'a Tree,
    next: Option<NodeId>,
}

impl Iterator for ChildIter<'_> {
    type Item = NodeId;

    fn next(&mut self) -> Option<NodeId> {
        let cur = self.next?;
        self.next = self.tree.entries[cur.0 as usize].next_sibling;
        Some(cur)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An indexed id is none of its name's other ids, nor the name itself,
    /// nor another name's.
    #[test]
    fn indexed_ids_are_distinct() {
        let mut seen = std::collections::HashSet::new();
        for name in ["k", "cell", "c0", "c1", "a", "b"] {
            let id = Id::new(name);
            assert!(seen.insert(id), "{name}");
            for i in 0..1000 {
                assert!(seen.insert(id.indexed(i)), "({name}, {i})");
            }
        }
    }

    #[test]
    fn a_nodes_emission_reaches_every_surface_it_draws() {
        // What the node's single `emission` used to mean, kept as one call
        // because "the whole lamp is lit" is the common case. It is a
        // convenience over the finishes, not a field: nothing inherits.
        let lit = Color::WHITE.scale(6.0);
        let mut node = Node::fill(Style::stack(), Color::hex(0x202020))
            .bordered(Border::new(1.0, Color::hex(0x4a4a4a)))
            .emission(lit);
        assert_eq!(node.finishes_mut().count(), 2);
        assert!(node.finishes_mut().all(|f| f.emission == lit));

        // And the outline gets the last word when it is given after.
        let node = node.bordered(Border::new(1.0, Color::hex(0x4a4a4a)));
        let Paint::Fill { finish, border, .. } = &node.paint else { panic!("a fill") };
        assert_eq!(finish.emission, lit, "the face lost its light");
        assert_eq!(border.expect("a border").finish.emission, Color::BLACK);
    }

    #[test]
    fn a_path_with_no_fill_has_one_finish_and_it_is_the_strokes() {
        let mut node = Node::path(
            Style::stack(),
            [PathCmd::MoveTo(0.0, 0.0), PathCmd::LineTo(1.0, 1.0)].as_slice(),
            Stroke::new(Color::WHITE, 1.0),
        );
        assert_eq!(node.finishes_mut().count(), 1);
        let node = node.material(MaterialId(3));
        let Paint::Path { stroke, .. } = &node.paint else { panic!("a path") };
        assert_eq!(stroke.expect("a stroke").finish.material, MaterialId(3));
    }

    #[test]
    fn a_node_that_paints_nothing_has_no_finishes() {
        let mut node = Node::new(Style::stack());
        assert_eq!(node.finishes_mut().count(), 0);
        // And asking it to emit is a no-op rather than a panic: a group node
        // is a layout box and makes no light because it draws no surface.
        let node = node.emission(Color::WHITE);
        assert_eq!(node.paint, Paint::None);
    }

    #[test]
    fn ids_are_stable_and_distinct() {
        assert_eq!(Id::new("input-knob"), Id::new("input-knob"));
        assert_ne!(Id::new("input-knob"), Id::new("output-knob"));
    }

    #[test]
    fn indexed_ids_differ_per_index() {
        let base = Id::new("detent");
        let ids: Vec<Id> = (0..5).map(|i| base.indexed(i)).collect();
        for i in 0..ids.len() {
            for j in (i + 1)..ids.len() {
                assert_ne!(ids[i], ids[j], "collision at {i} and {j}");
            }
        }
        assert_ne!(ids[0], base.indexed(1));
    }

    #[test]
    fn style_builders_compose() {
        let s = Style::column().gap(4.0).padding(Edges::all(2.0)).grow(1.0).clip();
        assert_eq!(s.layout, Layout::Column);
        assert_eq!(s.gap, 4.0);
        assert_eq!(s.padding, Edges::all(2.0));
        assert_eq!(s.grow, 1.0);
        assert!(s.clip);
        assert!(s.visible);
    }

    #[test]
    fn a_control_holds_its_size_unless_it_offers_to_shrink() {
        // The default differs from CSS on purpose, so it is worth pinning.
        assert_eq!(Style::row().shrink, 0.0);
        assert_eq!(Style::row().shrink(1.0).shrink, 1.0);
    }

    #[test]
    fn square_is_an_aspect_ratio_of_one() {
        assert_eq!(Style::stack().square().aspect, Some(1.0));
        assert_eq!(Style::stack().aspect, None);
    }

    #[test]
    fn an_anchor_is_unclamped_until_it_is_asked_for() {
        let free = Anchor::at(0.25);
        assert_eq!((free.fraction, free.clamp), (0.25, false));
        assert!(free.clamped().clamp);
    }

    #[test]
    fn placing_one_axis_leaves_the_other_to_the_solver() {
        let s = Style::stack().place_y(Anchor::at(0.5).clamped());
        assert_eq!(s.place.x, None);
        assert_eq!(s.place.y, Some(Anchor { fraction: 0.5, clamp: true }));
    }

    #[test]
    fn percentage_insets_survive_the_builders() {
        let s = Style::stack().at_frac_x(0.25, 4.0);
        match s.position {
            Position::Absolute { left, top, .. } => {
                assert_eq!(left, Some(Dim::Pct(0.25)));
                assert_eq!(top, Some(Dim::Px(4.0)));
            }
            _ => panic!("expected absolute"),
        }
    }

    #[test]
    fn at_y_keeps_horizontal_pinning() {
        let s = Style::stack().pin_x(5.0, 6.0).at_y(7.0);
        match s.position {
            Position::Absolute { left, top, right, bottom } => {
                assert_eq!(left, Some(Dim::Px(5.0)));
                assert_eq!(right, Some(Dim::Px(6.0)));
                assert_eq!(top, Some(Dim::Px(7.0)));
                assert_eq!(bottom, None);
            }
            _ => panic!("expected absolute"),
        }
    }

    #[test]
    fn inset_fill_pins_all_four_sides() {
        let s = Style::inset_fill(3.0);
        match s.position {
            Position::Absolute { left, top, right, bottom } => {
                let px = Some(Dim::Px(3.0));
                assert_eq!((left, top, right, bottom), (px, px, px, px));
            }
            _ => panic!("expected absolute"),
        }
    }
}
