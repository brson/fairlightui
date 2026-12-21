//! The display list: the boundary everything downstream consumes.
//!
//! Flattening turns a laid-out tree into an ordered, absolute-coordinate list
//! of drawing commands. The color pass, the material pass, hit-testing, the
//! semantics walk and the snapshot tests are all consumers of this one
//! structure, which is why it is data and not a trait.
//!
//! # What the display list commits to, and what it does not
//!
//! This module depends on neither [`crate::lighting`] nor [`crate::output`]. A
//! renderer is free to light in HDR and tone map, to light in low dynamic
//! range and clamp, or to ignore the physical plane entirely and blit flat
//! colours — see `two_renderers_can_read_the_same_list`.
//!
//! A command is a [`Finish`] per surface it draws and a [`Physical`], and that
//! is all. Nothing here names a tone curve, a headroom, a nit, a colour space
//! or a transfer function.
//!
//! Two commitments are real, and neither is about HDR:
//!
//! 1. **Colour is unbounded linear light**, not an encoded value. Any renderer
//!    doing arithmetic on colour wants this anyway.
//! 2. **Colour is albedo, so lighting is expected to happen.** A renderer that
//!    does not multiply by irradiance will produce a flat, contrastless image
//!    in which the intended near-blacks sit at mid grey, because the darkness
//!    is meant to come from dim light rather than dark paint. `emission` has
//!    the same character: multiples of diffuse white presuppose a reference
//!    white to be a multiple of.
//!
//! So the model is dynamic-range agnostic but not lighting agnostic. That is
//! the deliberate line: how bright a display goes is a property of the
//! display, and whether surfaces are lit is a property of the design.

use std::borrow::Cow;
use rmx::rustc_hash::FxHashMap;
use std::fmt::Write as _;
use std::sync::Arc;

use crate::color::{Brush, Color};
use crate::finish::Finish;
use crate::geom::{Corners, Point, Rect, Size};
use crate::layout::Layout;
use crate::motion::{Appear, Entry, Motion};
use crate::node::{Border, Column, Id, Key, Node, NodeId, Paint, PathCmd, ScrollAxis, Stroke, Tree};
use crate::semantics::Semantics;
use crate::material::{MaterialId};
use crate::relief::{Axis, Carve, Edge, Measure, Profile, Relief};
use crate::text::{Face, TextSpec};

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// A command's resolved relief: where its box sits and how it is shaped.
///
/// What the surfaces are made of and what they emit is not here — that is a
/// [`Finish`] per drawn surface, because a command with a border or a stroke
/// draws two of them. This is the part that is one per command, and the part
/// that composes down the tree.
///
/// `elevation` is absolute here, accumulated from every ancestor, whereas the
/// [`Relief`] on a node holds a delta.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Physical {
    pub elevation: f32,
    /// The absolute elevation this command's profile is shaped *from*: its
    /// parent's plane.
    ///
    /// A profile needs two heights and not one. `elevation` is where the shape
    /// arrives -- a dome's summit, a bevel's tabletop -- and this is where it
    /// starts, which is the surface it is sitting on. Without it a shape can
    /// only be scaled from zero, so a child's `elevation` stops meaning how far
    /// it stands proud of its parent the moment the parent is raised: a dome
    /// inside a panel at `+1` with a delta of `+4` was a 5px dome whose rim sank
    /// to the *backdrop*, and one whose delta exactly cancelled its parent was
    /// flat rather than dished.
    ///
    /// Zero for a root, which is why nothing about an unnested shape changes.
    pub plane: f32,
    pub profile: Profile,
    /// Accumulated radiance multiplier, 1.0 for full brightness. See
    /// [`Relief::dim`].
    ///
    /// Absolute here, like `elevation`, but composed by *multiplying* rather
    /// than adding: two nested dims of 0.5 give 0.25, and a renderer that
    /// ignores this field draws everything at full brightness rather than
    /// wrongly.
    pub dim: f32,
    /// Which variant of its material's texture this command wears, so that
    /// two surfaces of one textured material are not the same picture.
    ///
    /// The node's own, not composed: see [`Node::seed`](crate::node::Node::seed).
    /// Only the low [`SEED_BITS`] are kept, which is what a renderer can
    /// carry exactly in an `f32`.
    pub seed: u32,
}

/// How many bits of a [`Physical::seed`] are kept.
pub const SEED_BITS: u32 = 24;

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// A [`Carve`] resolved: the outline cut out of a rect, in absolute
/// coordinates.
///
/// The gap is already in it. A rounded rect grown by `g` on every side, with
/// every radius grown by `g`, is exactly the set of points within `g` of it,
/// so the cut is one rounded rect and a renderer need know nothing of gaps.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cut {
    pub rect: Rect,
    pub radius: Corners,
    /// The edge laid along the cut; see [`Carve::edge`].
    pub edge: Option<Edge>,
    /// See [`Carve::fillet`].
    pub fillet: f32,
}

impl Default for Physical {
    fn default() -> Self {
        Physical { elevation: 0.0, plane: 0.0, profile: Profile::Flat, dim: 1.0, seed: 0 }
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
        finish: Finish,
        border: Option<Border>,
        physical: Physical,
        /// Outlines cut out of this one; see [`Cut`].
        cuts: Arc<[Cut]>,
        id: Option<Id>,
        /// Which node drew this; see [`Key`].
        key: Key,
        /// How it moves when it changes; see [`crate::motion`].
        motion: Motion,
        /// How it comes and goes; see [`crate::motion`].
        entry: Entry,
    },
    Text {
        rect: Rect,
        spec: TextSpec,
        finish: Finish,
        physical: Physical,
        id: Option<Id>,
        /// Which node drew this; see [`Key`].
        key: Key,
        /// How it moves when it changes; see [`crate::motion`].
        motion: Motion,
        /// How it comes and goes; see [`crate::motion`].
        entry: Entry,
    },
    Path {
        rect: Rect,
        cmds: Arc<[PathCmd]>,
        fill: Option<Finish>,
        stroke: Option<Stroke>,
        physical: Physical,
        id: Option<Id>,
        /// Which node drew this; see [`Key`].
        key: Key,
        /// How it moves when it changes; see [`crate::motion`].
        motion: Motion,
        /// How it comes and goes; see [`crate::motion`].
        entry: Entry,
    },
    /// A column series, still as data.
    ///
    /// It stays unexpanded all the way to the renderer for the same reason a
    /// path keeps its viewbox and a glyph keeps its outline: how finely to
    /// resolve it depends on the device pixels it lands on, and
    /// [`Fit`](crate::fit::Fit) is applied to this list *after* it is built.
    /// Expanding earlier would fix the column count to the logical width and
    /// throw away half the detail on a 2x display.
    ///
    /// Call [`column_rects`] to draw it.
    Columns {
        rect: Rect,
        values: Arc<[Column]>,
        finish: Finish,
        physical: Physical,
        id: Option<Id>,
        /// Which node drew this; see [`Key`].
        key: Key,
        /// How it moves when it changes; see [`crate::motion`].
        motion: Motion,
        /// How it comes and goes; see [`crate::motion`].
        entry: Entry,
    },
    PushClip(Rect),
    PopClip,
    /// The commands up to the matching [`Cmd::EndScroll`] are the content
    /// of the [`ScrollRegion`] at this index in [`DisplayList::scrolls`].
    ///
    /// As built, the content is where it is at no scroll, and a renderer
    /// draws it so; [`DisplayList::scrolled`] moves it.
    Scroll(u32),
    EndScroll,
}

impl Cmd {
    /// The rectangle this command occupies, or `None` for clip markers.
    pub fn rect(&self) -> Option<Rect> {
        match self {
            Cmd::Rect { rect, .. }
            | Cmd::Text { rect, .. }
            | Cmd::Path { rect, .. }
            | Cmd::Columns { rect, .. } => Some(*rect),
            Cmd::PushClip(_) | Cmd::PopClip | Cmd::Scroll(_) | Cmd::EndScroll => None,
        }
    }

    pub fn id(&self) -> Option<Id> {
        match self {
            Cmd::Rect { id, .. }
            | Cmd::Text { id, .. }
            | Cmd::Path { id, .. }
            | Cmd::Columns { id, .. } => *id,
            Cmd::PushClip(_) | Cmd::PopClip | Cmd::Scroll(_) | Cmd::EndScroll => None,
        }
    }

    /// How it moves, or `None` for clip markers.
    pub fn motion(&self) -> Option<Motion> {
        match self {
            Cmd::Rect { motion, .. }
            | Cmd::Text { motion, .. }
            | Cmd::Path { motion, .. }
            | Cmd::Columns { motion, .. } => Some(*motion),
            Cmd::PushClip(_) | Cmd::PopClip | Cmd::Scroll(_) | Cmd::EndScroll => None,
        }
    }

    /// How it comes and goes, or `None` for clip markers.
    pub fn entry(&self) -> Option<Entry> {
        match self {
            Cmd::Rect { entry, .. }
            | Cmd::Text { entry, .. }
            | Cmd::Path { entry, .. }
            | Cmd::Columns { entry, .. } => Some(*entry),
            Cmd::PushClip(_) | Cmd::PopClip | Cmd::Scroll(_) | Cmd::EndScroll => None,
        }
    }

    /// Which node drew this, or `None` for clip markers.
    pub fn key(&self) -> Option<Key> {
        match self {
            Cmd::Rect { key, .. }
            | Cmd::Text { key, .. }
            | Cmd::Path { key, .. }
            | Cmd::Columns { key, .. } => Some(*key),
            Cmd::PushClip(_) | Cmd::PopClip | Cmd::Scroll(_) | Cmd::EndScroll => None,
        }
    }

    /// Every surface this command draws, in draw order: one for most
    /// primitives, two where a rect has a border or a path has both a fill and
    /// a stroke.
    ///
    /// The companion to [`Cmd::physical`], and the reason a renderer can ask
    /// "does this frame contain a brushed material" without knowing which
    /// primitive would carry it.
    pub fn finishes(&self) -> impl Iterator<Item = Finish> {
        let pair = match self {
            Cmd::Rect { finish, border, .. } => (Some(*finish), border.map(|b| b.finish)),
            Cmd::Text { finish, .. } | Cmd::Columns { finish, .. } => (Some(*finish), None),
            Cmd::Path { fill, stroke, .. } => (*fill, stroke.map(|s| s.finish)),
            Cmd::PushClip(_) | Cmd::PopClip | Cmd::Scroll(_) | Cmd::EndScroll => (None, None),
        };
        pair.0.into_iter().chain(pair.1)
    }

    /// The relief this command carries, or `None` for clip markers. The
    /// companion to [`Cmd::rect`] and [`Cmd::id`], for consumers that want the
    /// physical plane without matching on the kind.
    pub fn physical(&self) -> Option<Physical> {
        match self {
            Cmd::Rect { physical, .. }
            | Cmd::Text { physical, .. }
            | Cmd::Path { physical, .. }
            | Cmd::Columns { physical, .. } => Some(*physical),
            Cmd::PushClip(_) | Cmd::PopClip | Cmd::Scroll(_) | Cmd::EndScroll => None,
        }
    }
}

/// The thinnest a column is drawn, in the units `rect` is in.
///
/// A span of zero is silence, and silence should read as a centre line rather
/// than as nothing at all.
pub const MIN_COLUMN_SPAN: f32 = 1.0;

/// The rectangles a [`Cmd::Columns`] draws as, in `rect`'s coordinate space.
///
/// **How many columns to draw is decided here**, and it has to be this late:
/// the right number is one per *device* pixel of the width, and a display list
/// is scaled by [`Fit`](crate::fit::Fit) after it is built. Deciding at flatten
/// time instead fixes the count to the logical width, so a 2x display gets
/// columns twice as wide rather than twice as many.
///
/// A 4096-sample waveform in a 200px box draws 200 columns, each reducing its
/// group by min and max. Twenty columns to a pixel would be wasted work that
/// also aliases, and averaging instead of min/max would flatten exactly the
/// peaks a waveform exists to show. So the drawn count is bounded by the width
/// and a longer buffer costs nothing to display.
///
/// # Interior boundaries land on whole pixels
///
/// Every column is antialiased, and that is exactly the problem: two columns
/// sharing an edge each cover part of the pixel it falls in, and compositing
/// two half-covered edges gives three quarters, not one. So the *inside* of a
/// solid series came out full of holes -- measured at alpha 191 of 255 between
/// columns 2.5px wide, and a slow fade from 253 down to 191 across a series
/// whose columns were a hair under a pixel, as the boundaries drifted through
/// the pixel grid.
///
/// Snapping the shared boundaries removes it at the source: adjacent columns
/// meet on a pixel edge, so each covers whole pixels and there is nothing to
/// blend. The count is `floor` of the width rather than `ceil` so that a
/// column is never asked to be narrower than the pixel it must fill.
///
/// The two *outer* edges are left exactly where the box is, because nothing
/// abuts them -- there the antialiasing is the whole point, and the series
/// still tiles its box exactly.
pub fn column_rects(rect: Rect, values: &[Column]) -> impl Iterator<Item = Rect> + '_ {
    let n = if values.is_empty() || rect.w <= 0.0 || rect.h < 0.0 {
        0
    } else {
        values.len().min((rect.w.floor() as usize).max(1)).max(1)
    };
    let cw = rect.w / n.max(1) as f32;
    let edge = move |i: usize| match i {
        0 => rect.x,
        i if i == n => rect.x + rect.w,
        i => (rect.x + i as f32 * cw).round(),
    };

    (0..n).map(move |i| {
        // Since `n <= values.len()`, consecutive bounds differ by at least
        // `values.len() / n >= 1`, so no group is ever empty.
        let (start, end) = (i * values.len() / n, (i + 1) * values.len() / n);
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for v in &values[start..end] {
            lo = lo.min(v.lo);
            hi = hi.max(v.hi);
        }

        let (mut y, mut h) = (rect.y + lo * rect.h, (hi - lo) * rect.h);
        if h < MIN_COLUMN_SPAN {
            y -= (MIN_COLUMN_SPAN - h) / 2.0;
            h = MIN_COLUMN_SPAN;
        }
        // No clamp on the width: with `floor` above, `cw` is at least a pixel,
        // so a rounded interior boundary always advances and every column comes
        // out positive. Clamping instead would push the last column past the
        // box it is supposed to tile.
        let (left, right) = (edge(i), edge(i + 1));
        Rect::new(left, y, right - left, h)
    })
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
    /// The innermost scrolled node this entry is in, if any.
    pub scroll: Option<InScroll>,
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// Where a [`SemanticEntry`] is in the content of a [`ScrollRegion`].
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct InScroll {
    /// The region's index in [`DisplayList::scrolls`].
    pub region: u32,
    /// The clip in force inside the region's content, which moves with it.
    pub clip: Rect,
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// A node whose content scrolls.
///
/// Everything here is as built, where the content is at no scroll, except
/// in a list [`scrolled`](DisplayList::scrolled), where `rect` and `clip`
/// are where the region is drawn.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ScrollRegion {
    /// Which node, from frame to frame, which is what a scroll is kept by.
    pub key: Key,
    pub axis: ScrollAxis,
    /// The node's box.
    pub rect: Rect,
    /// The clip in force inside the box: the box and every clip around it.
    pub clip: Rect,
    /// The same, counting only the clips inside the region this one is in,
    /// which move with that region's content.
    pub inner: Rect,
    /// How big the content is, from the box's origin. See
    /// [`Layout::extent`].
    pub extent: Size,
    /// The region this one is in, by index, which always comes before it.
    pub parent: Option<u32>,
}

impl ScrollRegion {
    /// How far the content can scroll: the extent past the box.
    pub fn max(&self) -> f32 {
        match self.axis {
            ScrollAxis::Vertical => self.extent.h - self.rect.h,
            ScrollAxis::Horizontal => self.extent.w - self.rect.w,
        }
    }

    /// The displacement of the content at `offset`, which is up or left.
    fn shift(&self, offset: f32) -> Point {
        match self.axis {
            ScrollAxis::Vertical => Point::new(0.0, -offset),
            ScrollAxis::Horizontal => Point::new(-offset, 0.0),
        }
    }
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
#[derive(Clone, Debug)]
pub struct DisplayList {
    pub cmds: Vec<Cmd>,
    pub semantics: Vec<SemanticEntry>,
    /// Every scrolled node, outermost first; see [`Cmd::Scroll`].
    pub scrolls: Vec<ScrollRegion>,
    pub viewport: Size,
    /// Device pixels per logical pixel: how much [`DisplayList::fitted`] has
    /// scaled every length in the list. 1 for a list as built.
    ///
    /// For the lengths the list does not carry. A material's texture is
    /// measured in logical pixels and lives in the material table, which a
    /// fit does not touch, so the renderer scales it by this instead.
    pub scale: f32,
}

impl Default for DisplayList {
    fn default() -> Self {
        DisplayList { cmds: Vec::new(), semantics: Vec::new(), scrolls: Vec::new(), viewport: Size::default(), scale: 1.0 }
    }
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
        self.scrolls.clear();
    }

    /// This list with each scrolled node's content moved by `offset`, which
    /// says how far for each, clamped to between none and the region's
    /// [`max`](ScrollRegion::max).
    ///
    /// For drawing and for hitting what is drawn. The commands, the
    /// semantics and the regions themselves are moved, and the clips with
    /// them, so a control scrolled out of its box cannot be hit. The
    /// markers stay, so a renderer can ignore them; scrolling the result
    /// again would move everything twice.
    pub fn scrolled(&self, offset: impl Fn(&ScrollRegion) -> f32) -> Cow<'_, DisplayList> {
        let offsets: Vec<f32> = self.scrolls.iter().map(|r| offset(r).clamp(0.0, r.max().max(0.0))).collect();
        if offsets.iter().all(|&o| o == 0.0) {
            return Cow::Borrowed(self);
        }
        let mut out = self.clone();
        // How far each region's content moves, its own scroll and every one
        // around it, and where its box clips once those around it moved.
        let mut moved: Vec<Point> = Vec::with_capacity(self.scrolls.len());
        for (i, r) in self.scrolls.iter().enumerate() {
            let (around, clip) = match r.parent {
                Some(p) => {
                    let (m, c) = (moved[p as usize], out.scrolls[p as usize].clip);
                    (m, r.inner.translate(m.x, m.y).intersect(&c))
                }
                None => (Point::new(0.0, 0.0), r.clip),
            };
            let own = r.shift(offsets[i]);
            moved.push(Point::new(around.x + own.x, around.y + own.y));
            let region = &mut out.scrolls[i];
            region.rect = r.rect.translate(around.x, around.y);
            region.clip = clip;
        }
        let mut within: Vec<u32> = Vec::new();
        for cmd in &mut out.cmds {
            match cmd {
                Cmd::Scroll(i) => within.push(*i),
                Cmd::EndScroll => {
                    within.pop();
                }
                _ => {
                    if let Some(&i) = within.last() {
                        let m = moved[i as usize];
                        translate(cmd, m.x, m.y);
                    }
                }
            }
        }
        for e in &mut out.semantics {
            if let Some(s) = e.scroll {
                let m = moved[s.region as usize];
                e.rect = e.rect.translate(m.x, m.y);
                e.clip = s.clip.translate(m.x, m.y).intersect(&out.scrolls[s.region as usize].clip);
            }
        }
        Cow::Owned(out)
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
            if matches!(cmd, Cmd::PopClip | Cmd::EndScroll) {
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
                Cmd::Scroll(i) => {
                    let r = &self.scrolls[*i as usize];
                    let axis = match r.axis {
                        ScrollAxis::Vertical => "vertical",
                        ScrollAxis::Horizontal => "horizontal",
                    };
                    let _ = writeln!(s, "{pad}scroll {axis} {}x{}", f(r.extent.w), f(r.extent.h));
                    depth += 1;
                }
                Cmd::EndScroll => {
                    let _ = writeln!(s, "{pad}end-scroll");
                }
                Cmd::Rect { rect, radius, finish, border, physical, cuts, id, motion, .. } => {
                    let _ = write!(s, "{pad}rect {} {}", rect_str(rect), finish_str(finish));
                    if !radius.is_zero() {
                        let _ = write!(s, " r={}", corners_str(radius));
                    }
                    if let Some(b) = border {
                        let _ = write!(s, " border={}/{}", f(b.width), finish_str(&b.finish));
                    }
                    for c in cuts.iter() {
                        let _ = write!(s, " cut={}", rect_str(&c.rect));
                        if !c.radius.is_zero() {
                            let _ = write!(s, "/r={}", corners_str(&c.radius));
                        }
                        if c.edge.is_some() {
                            let _ = write!(s, "/edge={}", edge_str(&c.edge));
                        }
                        if c.fillet != 0.0 {
                            let _ = write!(s, "/fillet={}", f(c.fillet));
                        }
                    }
                    let _ = writeln!(s, "{}{}", phys_str(physical), tail_str(id, motion));
                }
                Cmd::Text { rect, spec, finish, physical, id, motion, .. } => {
                    let _ = writeln!(
                        s,
                        "{pad}text {} {:?} size={} w={}{} {}{}{}",
                        rect_str(rect),
                        spec.text.as_str(),
                        f(spec.font.size),
                        spec.font.weight,
                        match spec.font.face {
                            Face::Sans => "",
                            Face::Mono => " mono",
                            Face::Emoji => " emoji",
                        },
                        finish_str(finish),
                        phys_str(physical),
                        tail_str(id, motion)
                    );
                }
                Cmd::Columns { rect, values, finish, physical, id, motion, .. } => {
                    // The series as data, plus how many it resolves to here.
                    // Printing the expanded rects instead would bury a frame's
                    // real content under 800 near-identical lines.
                    let _ = writeln!(
                        s,
                        "{pad}columns {} n={} drawn={} {}{}{}",
                        rect_str(rect),
                        values.len(),
                        column_rects(*rect, values).count(),
                        finish_str(finish),
                        phys_str(physical),
                        tail_str(id, motion)
                    );
                }
                Cmd::Path { rect, cmds, fill, stroke, physical, id, motion, .. } => {
                    let _ = write!(s, "{pad}path {} segs={}", rect_str(rect), cmds.len());
                    if let Some(b) = fill {
                        let _ = write!(s, " fill={}", finish_str(b));
                    }
                    if let Some(st) = stroke {
                        let _ = write!(s, " stroke={}/{}", f(st.width), finish_str(&st.finish));
                    }
                    let _ = writeln!(s, "{}{}", phys_str(physical), tail_str(id, motion));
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

/// One surface: its albedo, and whatever else it says about itself.
///
/// Material and emission print only when they are not the default, so a plain
/// painted rect snapshots as one colour and nothing else, and every line that
/// carries more says which surface it belongs to by position.
fn finish_str(fin: &Finish) -> String {
    let mut s = brush_str(&fin.albedo);
    if fin.material != MaterialId::DEFAULT {
        let _ = write!(s, " mat={}", fin.material.0);
    }
    if fin.emits() {
        let _ = write!(s, " emit={}", emit_str(fin.emission));
    }
    s
}

fn phys_str(p: &Physical) -> String {
    let mut s = String::new();
    if p.elevation != 0.0 {
        let _ = write!(s, " elev={}", f(p.elevation));
    }
    // Only when a shape is sitting on something, which is the case where the
    // two heights differ and the one that used to be impossible to see.
    if p.plane != 0.0 {
        let _ = write!(s, " from={}", f(p.plane));
    }
    match p.profile {
        Profile::Flat => {}
        Profile::Dome(None) => s.push_str(" dome"),
        Profile::Dome(Some(a)) => {
            let _ = write!(s, " dome={}deg", f(a.to_degrees()));
        }
        Profile::Bevel(w) => {
            let _ = write!(s, " bevel={}", f(w));
        }
        Profile::Groove(w) => {
            let _ = write!(s, " groove={}", f(w));
        }
        Profile::Cylinder(axis, rim) => {
            s.push_str(match axis {
                Axis::Horizontal => " cylinder=horizontal",
                Axis::Vertical => " cylinder=vertical",
            });
            if let Some(a) = rim {
                let _ = write!(s, ",{}deg", f(a.to_degrees()));
            }
        }
        Profile::Edge(sides) => {
            s.push_str(" edge=");
            if sides.iter().all(|e| *e == sides[0]) {
                s.push_str(&edge_str(&sides[0]));
            } else {
                let all: Vec<String> = sides.iter().map(edge_str).collect();
                let _ = write!(s, "({})", all.join(","));
            }
        }
    }
    if p.dim != 1.0 {
        let _ = write!(s, " dim={}", f(p.dim));
    }
    s
}

/// One side of an edge profile as `cove/round/meet`, an angle after it if
/// there is one and a plateau radius after that as `rN`, or `none`.
fn edge_str(e: &Option<Edge>) -> String {
    let Some(e) = e else { return "none".to_string() };
    let m = |v: Measure| match v {
        Measure::Px(v) => f(v),
        Measure::Pct(v) => format!("{}%", f(v * 100.0)),
    };
    let mut s = format!("{}/{}/{}", m(e.cove), m(e.round), m(e.meet));
    if let Some(a) = e.angle {
        let _ = write!(s, "/{}deg", f(a.to_degrees()));
    }
    if e.plateau_radius != 0.0 {
        let _ = write!(s, "/r{}", f(e.plateau_radius));
    }
    s
}

fn emit_str(e: Color) -> String {
    format!("({} {} {})", f(e.r), f(e.g), f(e.b))
}

/// The id, if there is one, and the motion, if there is any.
fn tail_str(id: &Option<Id>, motion: &Motion) -> String {
    let mut s = String::new();
    if id.is_some() {
        s.push_str(" #id");
    }
    if let Motion::Spring(sp) = motion {
        let _ = write!(s, " spring({}s,{})", f(sp.duration), f(sp.bounce));
        if sp.animates != crate::motion::Animates::ALL {
            let names: Vec<&str> = crate::motion::Animates::NAMED
                .iter()
                .filter(|(_, a)| sp.animates.contains(*a))
                .map(|(n, _)| *n)
                .collect();
            let _ = write!(s, "[{}]", names.join(","));
        }
    }
    s
}

/// Move a command by `(dx, dy)`.
fn translate(cmd: &mut Cmd, dx: f32, dy: f32) {
    match cmd {
        Cmd::Rect { rect, cuts, .. } => {
            *rect = rect.translate(dx, dy);
            if !cuts.is_empty() {
                *cuts = cuts.iter().map(|c| Cut { rect: c.rect.translate(dx, dy), ..*c }).collect();
            }
        }
        Cmd::Text { rect, .. } | Cmd::Path { rect, .. } | Cmd::Columns { rect, .. } | Cmd::PushClip(rect) => {
            *rect = rect.translate(dx, dy);
        }
        Cmd::PopClip | Cmd::Scroll(_) | Cmd::EndScroll => {}
    }
}

/// Flatten a laid-out tree into a display list.
pub fn flatten(tree: &Tree, layout: &Layout) -> DisplayList {
    let mut out = DisplayList { viewport: layout.viewport(), ..Default::default() };
    if let Some(root) = tree.root() {
        let clip = Rect::from_size(layout.viewport());
        let root_from =
            From { elevation: Relief::FLAT.elevation, dim: Relief::FLAT.dim, motion: Motion::Still, entry: Entry::None };
        let carvers = carvers(tree);
        let clips = Clips { clip, inner: clip, region: None };
        emit(tree, layout, &carvers, root, root_from, clips, &mut out);
    }
    out
}

/// The node each carved-by id names, or nothing when no node carves.
///
/// A carve names a node that may be drawn after the one it cuts, so the
/// names are found before anything is emitted.
fn carvers(tree: &Tree) -> FxHashMap<Id, NodeId> {
    let ids = || (0..tree.len() as u32).map(NodeId);
    if ids().all(|n| tree.node(n).carve.is_empty()) {
        return FxHashMap::default();
    }
    ids().filter_map(|n| tree.node(n).id.map(|id| (id, n))).collect()
}

/// A carve as the outline it cuts, grown by its gap.
///
/// # Panics
///
/// If no node in the tree has the id it names. A document reports that
/// itself and drops the carve before the tree gets here.
fn cut_of(tree: &Tree, layout: &Layout, carvers: &FxHashMap<Id, NodeId>, carve: &Carve) -> Cut {
    let n = *carvers.get(&carve.by).unwrap_or_else(|| panic!("a carve names {:?}, which no node has", carve.by));
    let rect = layout.rect(n);
    let radius = match &tree.node(n).paint {
        Paint::Fill { radius, .. } => radius.clamped_to(rect.size()),
        _ => Corners::ZERO,
    };
    let g = carve.gap;
    Cut {
        rect: Rect::new(rect.x - g, rect.y - g, rect.w + 2.0 * g, rect.h + 2.0 * g),
        radius: Corners { tl: radius.tl + g, tr: radius.tr + g, br: radius.br + g, bl: radius.bl + g },
        edge: carve.edge,
        fillet: carve.fillet,
    }
}

/// The clips in force where a node is emitted.
#[derive(Clone, Copy)]
struct Clips {
    /// Every clip around it, as built.
    clip: Rect,
    /// Only those inside the innermost scrolled node around it, which is
    /// what culls: what is outside its box is still drawn, since a scroll
    /// may bring it in.
    inner: Rect,
    region: Option<u32>,
}

/// What a node takes from its parent.
#[derive(Clone, Copy)]
struct From {
    elevation: f32,
    dim: f32,
    motion: Motion,
    entry: Entry,
}

fn emit(
    tree: &Tree,
    layout: &Layout,
    carvers: &FxHashMap<Id, NodeId>,
    id: NodeId,
    parent: From,
    clips: Clips,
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
        elevation: parent.elevation + node.relief.elevation,
        // The surface this one is sitting on, which is where its profile's edge
        // belongs. A shape is a ramp between two heights and the renderer can
        // only guess the second one when it is zero.
        plane: parent.elevation,
        profile: node.relief.profile,
        dim: parent.dim * node.relief.dim,
        seed: node.seed_or_id() & ((1 << SEED_BITS) - 1),
    };

    // Inherited, because what moves is absolute: see `crate::motion`.
    let motion = node.motion.unwrap_or(parent.motion);
    // Resolved where it is written, so a subtree comes and goes about its
    // root: rising by the root's own elevation, growing about its centre.
    let entry = match node.appear {
        None => parent.entry,
        Some(Appear::None) => Entry::None,
        Some(Appear::Fade) => Entry::Fade,
        Some(Appear::Rise) => Entry::Rise(physical.elevation - physical.plane),
        Some(Appear::Grow) => Entry::Grow(rect.center()),
    };

    if !clips.inner.intersect(&rect).is_empty() || rect.is_empty() {
        let cuts: Arc<[Cut]> = node.carve.iter().map(|c| cut_of(tree, layout, carvers, c)).collect();
        emit_paint(node, rect, physical, cuts, motion, entry, out);
    }

    if node.semantics != Semantics::NONE {
        out.semantics.push(SemanticEntry {
            rect,
            clip: clips.clip,
            id: node.id,
            semantics: node.semantics.clone(),
            scroll: clips.region.map(|region| InScroll { region, clip: clips.inner }),
        });
    }

    // A scrolled node clips, whether or not it says so: what it scrolls
    // into view comes from outside its box.
    let clipped = node.style.clip || node.style.scroll.is_some();
    let mut child = clips;
    if clipped {
        out.cmds.push(Cmd::PushClip(rect));
        child.clip = clips.clip.intersect(&rect);
        child.inner = clips.inner.intersect(&rect);
    }
    if let Some(axis) = node.style.scroll {
        let extent = layout.extent(id);
        let index = out.scrolls.len() as u32;
        out.scrolls.push(ScrollRegion {
            key: node.key.expect("a flattened node was built, and building keys it"),
            axis,
            rect,
            clip: child.clip,
            inner: child.inner,
            extent,
            parent: clips.region,
        });
        out.cmds.push(Cmd::Scroll(index));
        child.inner = Rect::new(rect.x, rect.y, extent.w, extent.h);
        child.region = Some(index);
    }

    for c in tree.children(id) {
        let from = From { elevation: physical.elevation, dim: physical.dim, motion, entry };
        emit(tree, layout, carvers, c, from, child, out);
    }

    if node.style.scroll.is_some() {
        out.cmds.push(Cmd::EndScroll);
    }
    if clipped {
        out.cmds.push(Cmd::PopClip);
    }
}

fn emit_paint(
    node: &Node,
    rect: Rect,
    physical: Physical,
    cuts: Arc<[Cut]>,
    motion: Motion,
    entry: Entry,
    out: &mut DisplayList,
) {
    let key = node.key.expect("a flattened node was built, and building keys it");
    match &node.paint {
        Paint::None => {}
        Paint::Fill { finish, radius, border } => {
            let invisible = finish.is_invisible() && border.is_none();
            if !invisible {
                out.cmds.push(Cmd::Rect {
                    rect,
                    radius: radius.clamped_to(rect.size()),
                    finish: *finish,
                    border: *border,
                    physical,
                    cuts,
                    id: node.id,
                    key,
                    motion,
                    entry,
                });
            }
        }
        Paint::Text { spec, finish } => {
            if !spec.text.is_empty() && !finish.is_invisible() {
                out.cmds.push(Cmd::Text {
                    rect,
                    spec: spec.clone(),
                    finish: *finish,
                    physical,
                    id: node.id,
                    key,
                    motion,
                    entry,
                });
            }
        }
        Paint::Path { cmds, fill, stroke } => {
            let fill = fill.filter(|f| !f.is_invisible());
            let stroke = stroke.filter(|s| !s.finish.is_invisible());
            if !cmds.is_empty() && (fill.is_some() || stroke.is_some()) {
                out.cmds.push(Cmd::Path {
                    rect,
                    cmds: cmds.clone(),
                    fill,
                    stroke,
                    physical,
                    id: node.id,
                    key,
                    motion,
                    entry,
                });
            }
        }
        Paint::Lines { lines, tints, font, align, height, top, finish } => {
            if lines.is_empty() || finish.is_invisible() {
                return;
            }
            out.cmds.push(Cmd::PushClip(rect));
            for (i, line) in lines.iter().enumerate() {
                if line.is_empty() {
                    continue;
                }
                let y = rect.y + top + i as f32 * height;
                out.cmds.push(Cmd::Text {
                    rect: Rect::new(rect.x, y, rect.w, *height),
                    spec: TextSpec {
                        text: line.clone(),
                        font: font.clone(),
                        align: *align,
                        tints: tints.get(i).cloned().unwrap_or_default(),
                        ..Default::default()
                    },
                    finish: *finish,
                    physical,
                    id: node.id,
                    key,
                    motion,
                    entry,
                });
            }
            out.cmds.push(Cmd::PopClip);
        }
        Paint::Columns { values, finish } => {
            if !values.is_empty() && !finish.is_invisible() {
                out.cmds.push(Cmd::Columns {
                    rect,
                    values: values.clone(),
                    finish: *finish,
                    physical,
                    id: node.id,
                    key,
                    motion,
                    entry,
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
    use crate::text::{FixedMetrics, Font, Str, TextAlign, Tint};

    fn run(build: impl FnOnce(&mut Builder), root: Node, w: f32, h: f32) -> DisplayList {
        let mut b = Builder::new();
        let tree = b.build(root, build);
        let mut m = FixedMetrics::default();
        let l = solve(tree, Size::new(w, h), &mut m);
        flatten(tree, &l)
    }

    #[test]
    fn motion_is_inherited_unless_a_node_says_otherwise() {
        use crate::motion::{Motion, Spring};
        let spring = Motion::Spring(Spring::new(0.15, 0.0));
        let dl = run(
            |b| {
                b.child(Node::fill(Style::inset_fill(0.0), Color::WHITE).motion(spring), |b| {
                    b.leaf(Node::fill(Style::inset_fill(0.0), Color::BLACK));
                    b.leaf(Node::fill(Style::inset_fill(0.0), Color::BLACK).motion(Motion::Still));
                });
            },
            Node::fill(Style::new(L::Stack).fill(), Color::BLACK),
            50.0,
            50.0,
        );
        let motions: Vec<Motion> = dl.cmds.iter().filter_map(|c| c.motion()).collect();
        assert_eq!(motions, vec![Motion::Still, spring, spring, Motion::Still]);
    }

    #[test]
    fn a_subtree_comes_and_goes_about_the_node_that_says_how() {
        use crate::motion::{Appear, Entry};
        let dl = run(
            |b| {
                b.child(
                    Node::fill(Style::stack().at(10.0, 10.0).size(20.0, 20.0), Color::WHITE)
                        .elevation(3.0)
                        .appear(Appear::Rise),
                    |b| {
                        b.leaf(Node::fill(Style::inset_fill(2.0), Color::BLACK).elevation(1.0));
                    },
                );
                b.leaf(Node::fill(Style::stack().at(40.0, 10.0).size(20.0, 20.0), Color::WHITE).appear(Appear::Grow));
            },
            Node::fill(Style::new(L::Stack).fill(), Color::BLACK),
            100.0,
            50.0,
        );
        let entries: Vec<Entry> = dl.cmds.iter().filter_map(|c| c.entry()).collect();
        // The child rises by its parent's elevation, not its own.
        assert_eq!(entries[..3], [Entry::None, Entry::Rise(3.0), Entry::Rise(3.0)]);
        assert_eq!(entries[3], Entry::Grow(crate::geom::Point::new(50.0, 20.0)));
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

    /// A shape is a ramp between two heights, and both of them are recorded.
    ///
    /// The second one was not, so a profile could only be scaled from zero:
    /// the parent's plane was multiplied by the shape along with the child's
    /// own relief, and a shape's edge fell to the backdrop however high the
    /// thing it was sitting on. What made it invisible is that the two agree
    /// exactly when the parent is flat, which every test and every standalone
    /// example was.
    #[test]
    fn a_profile_is_shaped_from_the_plane_it_sits_on() {
        let dl = run(
            |b| {
                b.child(
                    Node::fill(Style::inset_fill(0.0), Color::WHITE).elevation(1.0),
                    |b| {
                        // The case that was flat: a delta that cancels its
                        // parent. Its own relief is -1 and it is sitting on +1.
                        b.leaf(Node::fill(Style::inset_fill(0.0), Color::BLACK).elevation(-1.0));
                    },
                );
            },
            Node::fill(Style::new(L::Stack).fill(), Color::BLACK),
            50.0,
            50.0,
        );
        let heights: Vec<(f32, f32)> = dl
            .cmds
            .iter()
            .filter_map(|c| match c {
                Cmd::Rect { physical, .. } => Some((physical.plane, physical.elevation)),
                _ => None,
            })
            .collect();
        assert_eq!(
            heights,
            vec![(0.0, 0.0), (0.0, 1.0), (1.0, 0.0)],
            "(plane, elevation) per rect"
        );

        // Which is the whole point: the last one's own relief is the
        // difference, and it is -1 rather than the 0 its absolute height
        // suggests.
        let (plane, elevation) = heights[2];
        assert_eq!(elevation - plane, -1.0);
    }

    #[test]
    fn material_does_not_inherit() {
        // It is a property of one drawn surface, so it neither accumulates
        // like elevation nor passes to a child the way a parent's dim does.
        let mut table = crate::material::MaterialTable::new();
        let metal = table.push(crate::material::Material { name: "metal".into(), ..Default::default() });
        let dl = run(
            |b| {
                b.leaf(Node::fill(Style::inset_fill(0.0), Color::WHITE));
            },
            Node::fill(Style::stack().fill(), Color::BLACK).material(metal),
            50.0,
            50.0,
        );
        let mats: Vec<MaterialId> = dl
            .cmds
            .iter()
            .filter_map(|c| match c {
                Cmd::Rect { finish, .. } => Some(finish.material),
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

    /// A carve is resolved against a node drawn after it, by that node's
    /// rect and radius grown by the gap; a node that draws nothing cuts its
    /// box, its corners rounded by the gap alone.
    #[test]
    fn a_carve_is_the_named_outline_grown_by_its_gap() {
        let (knob, plain) = (Id::new("knob"), Id::new("plain"));
        let dl = run(
            |b| {
                b.leaf(Node::fill(Style::stack().at(0.0, 0.0).size(40.0, 40.0), Color::WHITE).carve([
                    Carve { by: knob, gap: 2.0, edge: None, fillet: 0.0 },
                    Carve { by: plain, gap: 1.0, edge: None, fillet: 0.0 },
                ]));
                b.leaf(Node::rounded(Style::stack().at(30.0, 30.0).size(20.0, 20.0), Color::WHITE, 10.0).id(knob));
                b.leaf(Node::new(Style::stack().at(0.0, 30.0).size(5.0, 5.0)).id(plain));
            },
            Node::new(Style::stack().fill()),
            60.0,
            60.0,
        );
        let Cmd::Rect { cuts, .. } = &dl.cmds[0] else { panic!("a rect first") };
        assert_eq!(cuts.len(), 2);
        assert_eq!(cuts[0].rect, Rect::new(28.0, 28.0, 24.0, 24.0));
        assert_eq!(cuts[0].radius, Corners::uniform(12.0));
        assert_eq!(cuts[1].rect, Rect::new(-1.0, 29.0, 7.0, 7.0));
        assert_eq!(cuts[1].radius, Corners::uniform(1.0));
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
        assert_eq!(Finish::default().emission, Color::BLACK);
        assert!(!Finish::new(Color::WHITE).emits());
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
                        .emission(Color::WHITE.scale(6.0)),
                );
            },
            Node::new(Style::stack().fill()),
            10.0,
            10.0,
        );

        let finish_of = |c: &Cmd| match c {
            Cmd::Rect { finish, .. } => *finish,
            _ => panic!("expected a rect"),
        };

        // Consumer A: no lighting, no tone curve, no notion of dynamic range.
        let fin = finish_of(&dl.cmds[0]);
        let flat = fin.solid();
        assert!(!flat.is_over_white());

        // Consumer B: the same command, lit.
        let lit = crate::lighting::shade_flat(
            flat,
            &crate::material::Material::default(),
            fin.emission,
            &crate::lighting::Lighting::STUDIO,
        );
        assert!(lit.is_over_white(), "the lit reading should exceed white: {lit:?}");
        assert!(lit.luminance() > flat.luminance());
    }

    fn series(values: &[Column], w: f32, h: f32) -> DisplayList {
        let vals: Vec<Column> = values.to_vec();
        run(
            move |b| {
                b.leaf(Node::columns(Style::inset_fill(0.0), vals, Color::WHITE));
            },
            Node::new(Style::stack().fill()),
            w,
            h,
        )
    }

    /// The rects a series draws as, which is what a consumer sees.
    fn cols(values: &[Column], w: f32, h: f32) -> Vec<Rect> {
        let dl = series(values, w, h);
        dl.cmds
            .iter()
            .flat_map(|c| match c {
                Cmd::Columns { rect, values, .. } => column_rects(*rect, values).collect(),
                _ => vec![],
            })
            .collect()
    }

    #[test]
    fn a_column_series_tiles_its_box_exactly() {
        let v: Vec<Column> = (0..4).map(|_| Column::new(0.25, 0.75)).collect();
        let r = cols(&v, 100.0, 40.0);
        assert_eq!(r.len(), 4);
        for (i, c) in r.iter().enumerate() {
            assert_eq!(c.x, i as f32 * 25.0);
            assert_eq!(c.w, 25.0);
            assert_eq!((c.y, c.h), (10.0, 20.0));
        }
        // No gap and no overlap: the last column ends exactly at the edge.
        assert_eq!(r[3].x + r[3].w, 100.0);
    }

    #[test]
    fn columns_are_normalized_to_whatever_box_layout_gave_them() {
        // The whole reason this is a paint and not a pile of nodes: the widget
        // does not know its width, so the same data has to work at any size.
        let v = vec![Column::new(0.0, 1.0), Column::new(0.5, 0.5)];
        for (w, h) in [(20.0, 10.0), (200.0, 100.0), (37.0, 63.0)] {
            let r = cols(&v, w, h);
            assert_eq!(r.len(), 2);
            assert_eq!(r[0].h, h, "a full-span column should fill the height at {w}x{h}");
            // Within half a pixel of an even split rather than exactly one:
            // the shared boundary is snapped to the pixel grid, so at 37 wide
            // the two come out 19 and 18. They still tile the box.
            assert!((r[0].w - w / 2.0).abs() <= 0.5, "{w}x{h} split as {}", r[0].w);
            assert_eq!(r[0].x + r[0].w, r[1].x, "a gap opened between the columns");
            assert_eq!(r[1].x + r[1].w, w, "the series did not reach the edge");
        }
    }

    #[test]
    fn columns_tile_the_box_at_any_width_without_gap_or_overlap() {
        // The property the snapped boundaries have to preserve. Fractional box
        // widths are the point: at whole numbers the snapping does nothing, so
        // a test that only uses those cannot see it go wrong.
        for w in [1.5f32, 7.0, 20.3, 37.0, 63.4, 100.0, 200.7, 512.9] {
            for count in [1usize, 2, 25, 40, 64, 500] {
                let v: Vec<Column> = (0..count).map(|_| Column::new(0.0, 1.0)).collect();
                let r = cols(&v, w, 40.0);
                assert!(!r.is_empty(), "{w} x {count} drew nothing");
                assert_eq!(r[0].x, 0.0, "{w} x {count} did not start at the edge");
                let last = r.last().unwrap();
                assert_eq!(last.x + last.w, w, "{w} x {count} did not reach the edge");
                for (i, c) in r.iter().enumerate() {
                    assert!(c.w > 0.0, "{w} x {count}: column {i} has width {}", c.w);
                    if i + 1 < r.len() {
                        assert_eq!(
                            c.x + c.w,
                            r[i + 1].x,
                            "{w} x {count}: a gap or overlap after column {i}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_box_at_a_fractional_offset_still_starts_exactly_where_it_is() {
        // The outer edges belong to the box, not to the pixel grid. Snapping
        // the first one moves the whole series by up to half a pixel and puts
        // a gap or an overlap where it meets whatever is drawn beside it --
        // and every other test here starts at zero, where rounding is a no-op
        // and could not tell.
        let v: Vec<Column> = (0..16).map(|_| Column::new(0.0, 1.0)).collect();
        for x in [0.3f32, 0.5, 7.8] {
            let r: Vec<Rect> = column_rects(Rect::new(x, 0.0, 40.0, 20.0), &v).collect();
            assert_eq!(r[0].x, x, "the series moved off its box at x = {x}");
            let last = r.last().unwrap();
            assert_eq!(last.x + last.w, x + 40.0, "the series did not reach the far edge");
        }
    }

    #[test]
    fn every_shared_boundary_lands_on_a_whole_pixel() {
        // Which is what stops two antialiased edges compositing to three
        // quarters of a pixel's coverage. Only the shared ones: the outer two
        // stay where the box is, so the series still tiles it exactly.
        for w in [20.3f32, 63.4, 200.7] {
            let v: Vec<Column> = (0..40).map(|_| Column::new(0.0, 1.0)).collect();
            let r = cols(&v, w, 40.0);
            for c in r.iter().skip(1) {
                assert_eq!(c.x, c.x.round(), "a shared boundary sat at {} in a {w} box", c.x);
            }
        }
    }

    #[test]
    fn more_data_than_pixels_decimates_to_the_width() {
        // 4096 samples in a 200px box is 200 columns, not twenty to a pixel.
        // Only flatten can know this, which is the argument for the primitive.
        let v: Vec<Column> = (0..4096).map(|i| Column::new(i as f32 / 8192.0, 1.0)).collect();
        assert_eq!(cols(&v, 200.0, 50.0).len(), 200);
        assert_eq!(cols(&v, 40.0, 50.0).len(), 40);
        // Cost is bounded by the box, so a longer buffer displays for free.
        let longer: Vec<Column> = (0..40_000).map(|_| Column::new(0.4, 0.6)).collect();
        assert_eq!(cols(&longer, 200.0, 50.0).len(), 200);
    }

    #[test]
    fn decimation_reduces_by_extremes_rather_than_averaging() {
        // A waveform exists to show its peaks. Four samples into two columns:
        // the second group holds the outlier and must keep it.
        let v = vec![
            Column::new(0.4, 0.6),
            Column::new(0.45, 0.55),
            Column::new(0.0, 1.0),
            Column::new(0.49, 0.51),
        ];
        let r = cols(&v, 2.0, 100.0);
        assert_eq!(r.len(), 2);
        assert!((r[0].y - 40.0).abs() < 0.01 && (r[0].h - 20.0).abs() < 0.01, "{:?}", r[0]);
        assert_eq!((r[1].y, r[1].h), (0.0, 100.0), "the peak was averaged away");
    }

    #[test]
    fn fewer_columns_than_pixels_are_not_upsampled() {
        let v = vec![Column::new(0.0, 1.0); 3];
        let r = cols(&v, 90.0, 10.0);
        assert_eq!(r.len(), 3);
        assert_eq!(r[0].w, 30.0);
    }

    #[test]
    fn silence_draws_a_line_rather_than_nothing() {
        let v = vec![Column::new(0.5, 0.5); 2];
        let r = cols(&v, 10.0, 100.0);
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].h, MIN_COLUMN_SPAN);
        // Centred on where the span was, not hanging off it.
        assert_eq!(r[0].y + r[0].h / 2.0, 50.0);
    }

    #[test]
    fn an_empty_or_invisible_series_draws_nothing() {
        assert!(cols(&[], 100.0, 20.0).is_empty());
        let dl = run(
            |b| {
                b.leaf(Node::columns(
                    Style::inset_fill(0.0),
                    vec![Column::new(0.0, 1.0)],
                    Color::TRANSPARENT,
                ));
            },
            Node::new(Style::stack().fill()),
            50.0,
            50.0,
        );
        assert!(dl.is_empty());
    }

    #[test]
    fn a_zoomed_series_gains_columns_rather_than_widening_them() {
        // The reason the series stays a command instead of being expanded at
        // flatten time. Every other primitive is resolution independent under
        // the fit -- glyph outlines are placed after it, paths are flattened
        // after it and subdivide further -- and a series has to be too, or a 2x
        // display shows half the detail the panel could.
        let v: Vec<Column> = (0..400).map(|i| Column::new(i as f32 / 800.0, 1.0)).collect();
        assert_eq!(cols(&v, 100.0, 20.0).len(), 100);

        let zoomed = series(&v, 100.0, 20.0)
            .fitted(crate::fit::Fit::contain(Size::new(100.0, 20.0), crate::window::DeviceSize::new(200.0, 40.0)));
        let drawn: Vec<Rect> = zoomed
            .cmds
            .iter()
            .flat_map(|c| match c {
                Cmd::Columns { rect, values, .. } => column_rects(*rect, values).collect(),
                _ => vec![],
            })
            .collect();

        assert_eq!(drawn.len(), 200, "twice the pixels should buy twice the columns");
        // And they are still one device pixel wide, not two.
        assert!((drawn[0].w - 1.0).abs() < 0.01, "{:?}", drawn[0]);
        assert!((drawn.last().unwrap().x + drawn.last().unwrap().w - 200.0).abs() < 0.01);
    }

    #[test]
    fn a_series_snapshots_as_data_rather_than_as_eight_hundred_rectangles() {
        // The other reason it stays a command. A frame's real content must not
        // be buried under near-identical lines, and a scene file should carry
        // the series rather than its geometry.
        let v: Vec<Column> = (0..4096).map(|_| Column::new(0.25, 0.75)).collect();
        let snap = series(&v, 200.0, 20.0).snapshot();
        assert_eq!(snap.lines().count(), 2, "{snap}");
        assert!(snap.contains("n=4096 drawn=200"), "{snap}");
    }

    #[test]
    fn a_series_carries_the_nodes_surface_and_id() {
        let dl = run(
            |b| {
                b.leaf(
                    Node::columns(Style::inset_fill(0.0), vec![Column::new(0.2, 0.8); 2], Color::WHITE)
                        .id(Id::new("wave"))
                        .elevation(3.0),
                );
            },
            Node::new(Style::stack().fill()),
            20.0,
            20.0,
        );
        assert_eq!(dl.cmds.len(), 1, "a series is one command whatever its length");
        let Cmd::Columns { physical, id, rect, .. } = &dl.cmds[0] else { panic!("expected a series") };
        assert_eq!(physical.elevation, 3.0);
        assert_eq!(*id, Some(Id::new("wave")));
        // The rect is the box, so bounds and hit-testing see one control.
        assert_eq!(*rect, Rect::new(0.0, 0.0, 20.0, 20.0));
    }

    #[test]
    fn lines_are_a_text_each_one_under_another_clipped_to_their_box() {
        let lines: Arc<[Str]> = [Str::from("one"), Str::from(""), Str::from("three")].into();
        let red: Arc<[Tint]> = [Tint { start: 1, end: 2, color: Color::hex(0xff0000) }].into();
        let dl = run(
            |b| {
                b.leaf(Node {
                    style: Style::stack().at(10.0, 20.0).size(100.0, 30.0),
                    paint: Paint::Lines {
                        lines,
                        tints: [red.clone()].into(),
                        font: Font::new(10.0),
                        align: TextAlign::Right,
                        height: 12.0,
                        top: -4.0,
                        finish: Color::WHITE.into(),
                    },
                    ..Default::default()
                });
            },
            Node::new(Style::stack().fill()),
            200.0,
            200.0,
        );
        let boxed = Rect::new(10.0, 20.0, 100.0, 30.0);
        let texts: Vec<_> = dl
            .cmds
            .iter()
            .filter_map(|c| match c {
                Cmd::Text { rect, spec, .. } => Some((*rect, spec.text.to_string(), spec.align, spec.tints.clone())),
                _ => None,
            })
            .collect();
        // An empty line draws nothing, and keeps its place, and a line with
        // no tints given is drawn in the finish alone.
        assert_eq!(
            texts,
            [
                (Rect::new(10.0, 16.0, 100.0, 12.0), "one".to_string(), TextAlign::Right, red),
                (Rect::new(10.0, 40.0, 100.0, 12.0), "three".to_string(), TextAlign::Right, Arc::from([])),
            ]
        );
        assert_eq!(dl.cmds.first(), Some(&Cmd::PushClip(boxed)));
        assert_eq!(dl.cmds.last(), Some(&Cmd::PopClip));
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

    #[test]
    fn each_surface_snapshots_its_own_light() {
        // The snapshot is per surface because the model is: a panel that glows
        // behind a border that does not is one line, and reading it has to
        // show which half is which.
        let lamp = Color::hex(0x4fc3f7).scale(2.0);
        let dl = run(
            |b| {
                b.leaf(
                    Node::fill(Style::stack().at(2.0, 2.0).size(6.0, 6.0), Color::hex(0x202020))
                        .emission(lamp)
                        .bordered(Border::new(1.0, Color::hex(0x4a4a4a))),
                );
                b.leaf(Node::path(
                    Style::stack().at(10.0, 2.0).size(6.0, 6.0),
                    [PathCmd::MoveTo(0.0, 0.0), PathCmd::LineTo(1.0, 1.0)].as_slice(),
                    Stroke::new(Color::hex(0xaaaaaa), 1.5).with_emission(lamp),
                ));
            },
            Node::new(Style::stack().fill()),
            20.0,
            20.0,
        );
        let snap = dl.snapshot();
        // The panel glows and its unlit border says nothing.
        assert!(snap.contains("#202020 emit=(0.16 1.09 1.86)"), "{snap}");
        assert!(snap.contains("border=1.00/#4a4a4a\n"), "{snap}");
        // And the stroke carries the light its node does not.
        assert!(snap.contains("stroke=1.50/#aaaaaa emit=(0.16 1.09 1.86)"), "{snap}");
    }

    const ROW: Id = Id::new("row");

    fn row(h: f32, i: usize) -> Node {
        let mut style = Style::stack();
        style.height = crate::node::Dim::Px(h);
        Node::fill(style, Color::WHITE)
            .id(ROW.indexed(i))
            .semantics(Semantics::new(Role::Button).actions(Actions::ACTIVATE))
    }

    /// `n` rows `h` tall, in a column as wide as what holds it.
    fn rows(b: &mut Builder, n: usize, h: f32) {
        let mut column = Style::column();
        column.width = crate::node::Dim::Pct(1.0);
        b.child(Node::new(column), |b| {
            for i in 0..n {
                b.leaf(row(h, i));
            }
        });
    }

    /// Five rows of 20 in a box 50 tall at the top of the scene.
    fn list() -> DisplayList {
        run(
            |b| {
                let style = Style::stack().at(0.0, 0.0).size(100.0, 50.0).scroll(ScrollAxis::Vertical);
                b.child(Node::fill(style, Color::BLACK), |b| rows(b, 5, 20.0));
            },
            Node::new(Style::stack().fill()),
            100.0,
            100.0,
        )
    }

    fn hit(list: &DisplayList, y: f32) -> Option<Id> {
        crate::hit::hit_test(list, Point::new(50.0, y)).map(|h| h.id)
    }

    #[test]
    fn a_scrolled_node_keeps_its_size_and_draws_all_its_content() {
        let dl = list();
        let [r] = dl.scrolls.as_slice() else { panic!("one region: {:?}", dl.scrolls) };
        assert_eq!(r.rect, Rect::new(0.0, 0.0, 100.0, 50.0));
        assert_eq!(r.extent, Size::new(100.0, 100.0));
        assert_eq!(r.max(), 50.0);
        let drawn = dl.cmds.iter().filter(|c| c.id().is_some_and(|id| (0..5).any(|i| id == ROW.indexed(i)))).count();
        assert_eq!(drawn, 5, "what is out of the box is drawn, since a scroll may bring it in");
        let snap = dl.snapshot();
        assert!(snap.contains("scroll vertical 100.00x100.00"), "{snap}");
    }

    #[test]
    fn in_a_line_a_scrolled_node_does_not_grow_to_its_content() {
        let dl = run(
            |b| {
                let style = Style::column().grow(1.0).scroll(ScrollAxis::Vertical);
                b.child(Node::new(style), |b| {
                    for i in 0..5 {
                        b.leaf(row(40.0, i));
                    }
                });
            },
            Node::new(Style::column().fill()),
            100.0,
            100.0,
        );
        assert_eq!(dl.scrolls[0].rect.h, 100.0);
        assert_eq!(dl.scrolls[0].extent.h, 200.0);
    }

    #[test]
    fn scrolling_moves_the_content_and_what_can_be_hit() {
        let dl = list();
        assert_eq!(hit(&dl, 5.0), Some(ROW.indexed(0)));
        assert_eq!(hit(&dl, 70.0), None, "below the box, where the fourth row is clipped");

        let moved = dl.scrolled(|_| 30.0);
        assert_eq!(hit(&moved, 5.0), Some(ROW.indexed(1)));
        assert_eq!(hit(&moved, 45.0), Some(ROW.indexed(3)));
        let row0 = moved.cmds.iter().find(|c| c.id() == Some(ROW.indexed(0))).unwrap();
        assert_eq!(row0.rect(), Some(Rect::new(0.0, -30.0, 100.0, 20.0)));
        let the_box = moved.cmds.iter().find_map(|c| match c {
            Cmd::Rect { rect, id: None, .. } => Some(*rect),
            _ => None,
        });
        assert_eq!(the_box, Some(Rect::new(0.0, 0.0, 100.0, 50.0)), "the box stays");

        let far = dl.scrolled(|_| 1000.0);
        assert_eq!(hit(&far, 45.0), Some(ROW.indexed(4)), "as far as the content goes, and no further");
        assert!(matches!(dl.scrolled(|_| -10.0), Cow::Borrowed(_)), "and not back past the start");
    }

    #[test]
    fn a_region_inside_another_moves_with_it_and_is_clipped_by_both() {
        let spacer = |h: f32| {
            let mut s = Style::stack();
            s.height = crate::node::Dim::Px(h);
            Node::new(s)
        };
        let dl = run(
            |b| {
                let outer = Style::column().at(0.0, 0.0).size(100.0, 100.0).scroll(ScrollAxis::Vertical);
                b.child(Node::new(outer), |b| {
                    b.leaf(spacer(50.0));
                    let mut inner = Style::stack().scroll(ScrollAxis::Vertical);
                    inner.height = crate::node::Dim::Px(50.0);
                    b.child(Node::new(inner), |b| rows(b, 5, 20.0));
                    b.leaf(spacer(100.0));
                });
            },
            Node::new(Style::stack().fill()),
            100.0,
            100.0,
        );
        assert_eq!(dl.scrolls.len(), 2);
        assert_eq!(dl.scrolls[1].parent, Some(0));
        let moved = dl.scrolled(|r| if r.parent.is_none() { 20.0 } else { 40.0 });
        // The inner box is drawn from 30 to 80, and its rows 60 up from
        // where they were built: the third is at 30.
        assert_eq!(moved.scrolls[1].rect, Rect::new(0.0, 30.0, 100.0, 50.0));
        assert_eq!(hit(&moved, 35.0), Some(ROW.indexed(2)));
        assert_eq!(hit(&moved, 20.0), None, "the second, above the inner box");
        assert_eq!(hit(&moved, 75.0), Some(ROW.indexed(4)));
    }
}
