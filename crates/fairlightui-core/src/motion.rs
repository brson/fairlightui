//! Transitions: how a command moves from what it was to what it is.
//!
//! A node declares a [`Motion`] and the display list carries it on every
//! command, inherited down the tree as `dim` is. Nothing here changes what is
//! built: the list is still the truth, and the router hit-tests it. An
//! [`Animator`] stands between the list and the renderer and draws, for each
//! command it has seen before, a value on its way to the one the list asks
//! for.
//!
//! A command is treated as a vector of numbers -- its rect, its elevation and
//! plane and dim, the colours of every surface it draws, its corner radii and
//! line widths -- and each number gets a spring of its own. Matching is by
//! [`Key`], which is what that type is for. A command seen for the first time,
//! or one whose shape changed (a border appeared, a solid colour became a
//! gradient), is drawn as it is.
//!
//! Each number is in one of the [`Animates`] groups -- where the command is
//! and how big, its shape, its elevation, its dim, its finish -- and a spring
//! moves only the groups it says. The rest change at once. A button that
//! eases its press says `elevation` and `finish`, so when the layout moves it
//! it is where it now is at once, as it would be with no spring at all.
//!
//! Motion is inherited because a command's values are absolute: a child's
//! elevation is its parent's plus its own. Were only the parent to spring, the
//! child would arrive at once and the parent catch up. Springs are linear, so
//! a parent and child given the same spring and retargeted on the same frame
//! move as one.
//!
//! # Coming and going
//!
//! A node may also say how it [`Appear`]s. A command with one, seen for the
//! first time, sets off from an [`Entry`] -- transparent, and sunk or shrunk
//! as well -- instead of being drawn where it is. One that vanishes is kept
//! as a ghost: its last command, springing towards the same state, drawn back
//! into the list after whatever came before it and inside the clips it was
//! in, until it gets there. A ghost is only pixels. The list as built does not
//! have it, so nothing hit-tests it or announces it, and the layout has
//! already closed the space it left.
//!
//! The first list an animator is given, and any after [`Animator::snap_next`],
//! is drawn as it is: a document opening, or reloaded with every key moved,
//! is not a page of things arriving.
//!
//! # Resizing
//!
//! A list laid out at another size than the last is a change no spring
//! animates: what the room moved is where it now is at once, and what was
//! already moving carries on from there. Nothing arrives or leaves with it
//! either. A window or a panel being dragged to a new size moves everything
//! in it every frame, and nothing should trail the edge.

use std::borrow::Cow;
use rmx::rustc_hash::FxHashMap;

use crate::color::{Brush, Color};
use crate::display::{Cmd, DisplayList};
use crate::finish::Finish;
use crate::geom::{Point, Rect, Size};
use crate::node::Key;

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// How a node comes and goes, as written.
///
/// Every way in fades; `Rise` also comes up out of the surface the node sits
/// on, by its own elevation, and `Grow` from half its size about its centre.
/// Leaving is the same, the other way. Timed by the node's [`Motion`], so a
/// node that is `Still` appears at once whatever this says.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Appear {
    #[default]
    None,
    Fade,
    Rise,
    Grow,
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// An [`Appear`] resolved for one command: what it is drawn as on its way in,
/// and on its way out.
///
/// Resolved at the node that wrote it and handed down unchanged, so a
/// subtree rises by its root's elevation and grows about its root's centre
/// and stays together doing it.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Entry {
    #[default]
    None,
    Fade,
    /// Sunk by this many logical pixels.
    Rise(f32),
    /// Half size, about this point.
    Grow(Point),
}

impl Entry {
    /// `cmd` as it is drawn before it has arrived, or once it has left.
    fn away(self, cmd: &mut Cmd) {
        if self == Entry::None {
            return;
        }
        for_each_paint(cmd, &mut |c| c.a = 0.0);
        match self {
            Entry::None | Entry::Fade => {}
            Entry::Rise(depth) => {
                if let Some(p) = physical_of(cmd) {
                    p.elevation -= depth;
                    p.plane -= depth;
                }
            }
            Entry::Grow(c) => {
                if let Some(r) = rect_of(cmd) {
                    *r = Rect::new(c.x + (r.x - c.x) * 0.5, c.y + (r.y - c.y) * 0.5, r.w * 0.5, r.h * 0.5);
                }
            }
        }
    }
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// How a node's values move when they change.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Motion {
    /// At once.
    #[default]
    Still,
    Spring(Spring),
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// A spring, said the way a designer says one: how long it takes, and how
/// much it overshoots.
///
/// `duration` is the period of the undamped spring, in seconds, which is
/// roughly how long a move takes to look finished. `bounce` is 0 for a
/// critically damped spring, which arrives as fast as it can without passing
/// its target, and towards 1 for one that rings. The parametrisation is
/// SwiftUI's: stiffness `(2 pi / duration)^2` and damping ratio `1 - bounce`,
/// at unit mass.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spring {
    pub duration: f32,
    pub bounce: f32,
    /// Which of a command's numbers it moves; the rest change at once.
    pub animates: Animates,
}

impl Spring {
    /// The largest `bounce` taken: at 1 a spring never settles.
    pub const MAX_BOUNCE: f32 = 0.95;

    /// A spring that moves everything.
    pub fn new(duration: f32, bounce: f32) -> Self {
        Spring { duration, bounce, animates: Animates::ALL }
    }

    /// The same spring, moving only `animates`.
    pub fn animating(self, animates: Animates) -> Self {
        Spring { animates, ..self }
    }

    /// Where a value is and how fast it is moving, `dt` seconds after it was
    /// `u0` from its target and moving at `v0`. Both are relative to the
    /// target, which is where the spring is at rest.
    ///
    /// Closed form, so a frame that comes late is as right as one on time,
    /// and the same numbers a shader could evaluate.
    pub fn at(self, u0: f64, v0: f64, dt: f64) -> (f64, f64) {
        let w = std::f64::consts::TAU / f64::from(self.duration.max(1e-3));
        let zeta = 1.0 - f64::from(self.bounce.clamp(0.0, Self::MAX_BOUNCE));
        let decay = (-zeta * w * dt).exp();
        if zeta >= 1.0 {
            let b = v0 + w * u0;
            let u = (u0 + b * dt) * decay;
            let v = (b - w * (u0 + b * dt)) * decay;
            (u, v)
        } else {
            let wd = w * (1.0 - zeta * zeta).sqrt();
            let b = (v0 + zeta * w * u0) / wd;
            let (s, c) = (wd * dt).sin_cos();
            let u = (u0 * c + b * s) * decay;
            let v = ((b * wd - zeta * w * u0) * c - (u0 * wd + zeta * w * b) * s) * decay;
            (u, v)
        }
    }
}

#[cfg_attr(feature = "serde", derive(rmx::serde::Serialize, rmx::serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(crate = "rmx::serde"))]
/// Which groups of a command's numbers a spring moves.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Animates(u8);

impl Animates {
    pub const NONE: Animates = Animates(0);
    /// Where it is and how big: its rect, and the rects cut from it.
    pub const LAYOUT: Animates = Animates(1 << 0);
    /// Its corner radii and line widths.
    pub const SHAPE: Animates = Animates(1 << 1);
    /// Its elevation, and the plane it rises from.
    pub const ELEVATION: Animates = Animates(1 << 2);
    pub const DIM: Animates = Animates(1 << 3);
    /// The colours of every surface it draws: paint, light and coverage.
    pub const FINISH: Animates = Animates(1 << 4);
    pub const ALL: Animates = Animates(0b1_1111);

    /// Every group, as a document names it.
    pub const NAMED: [(&'static str, Animates); 5] = [
        ("layout", Animates::LAYOUT),
        ("shape", Animates::SHAPE),
        ("elevation", Animates::ELEVATION),
        ("dim", Animates::DIM),
        ("finish", Animates::FINISH),
    ];

    pub const fn contains(self, other: Animates) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn union(self, other: Animates) -> Animates {
        Animates(self.0 | other.0)
    }
}

/// How near its target a value has to be, and how slowly moving, to be drawn
/// there and stop asking for frames.
///
/// In the units of whatever the value is: a thousandth of a pixel, or of full
/// white. Neither is visible.
const AT_REST: f64 = 1e-3;
const STILL_ENOUGH: f64 = 1e-2;

/// One number of one command, on its way somewhere.
#[derive(Clone, Copy, Debug)]
struct Channel {
    target: f32,
    /// When the spring last set off, and from how far and how fast.
    since: f64,
    u0: f64,
    v0: f64,
}

impl Channel {
    fn at_rest(target: f32) -> Self {
        Channel { target, since: 0.0, u0: 0.0, v0: 0.0 }
    }

    fn state(&self, spring: Spring, now: f64) -> (f64, f64) {
        if self.u0 == 0.0 && self.v0 == 0.0 {
            return (0.0, 0.0);
        }
        spring.at(self.u0, self.v0, (now - self.since).max(0.0))
    }

    fn settled(u: f64, v: f64) -> bool {
        u.abs() < AT_REST && v.abs() < STILL_ENOUGH
    }
}

/// What a command was last asked to be, and how each of its numbers is moving.
struct Track {
    spring: Spring,
    /// Which kind of command and how many numbers, so a change of shape is a
    /// new track rather than a mismatched one.
    shape: (u8, usize),
    channels: Vec<Channel>,
    /// How it leaves, as it was last drawn.
    entry: Entry,
    /// What it was last asked to be, kept for drawing it once it has gone.
    last: Option<Cmd>,
    /// Where it was in the list: the key drawn before it, the clips it was
    /// inside, and its place, which orders ghosts among themselves.
    after: Option<Key>,
    clips: Vec<Rect>,
    order: usize,
    /// Gone from the list, and on its way out.
    leaving: bool,
}

impl Track {
    fn at_rest(spring: Spring, shape: (u8, usize), numbers: &[f32]) -> Self {
        Track {
            spring,
            shape,
            channels: numbers.iter().map(|x| Channel::at_rest(*x)).collect(),
            entry: Entry::None,
            last: None,
            after: None,
            clips: Vec::new(),
            order: 0,
            leaving: false,
        }
    }

    /// Take `numbers`, in `groups`, as what each number is to be: those in
    /// `animated` spring there from wherever they have got to, and the rest
    /// are there at once, carrying on with whatever moving they were already
    /// doing.
    fn retarget(&mut self, numbers: &[f32], groups: &[Animates], animated: Animates, now: f64) {
        for ((c, want), group) in self.channels.iter_mut().zip(numbers).zip(groups) {
            if c.target == *want {
                continue;
            }
            let (u, v) = c.state(self.spring, now);
            *c = match animated.contains(*group) {
                true => {
                    let x = f64::from(c.target) + u;
                    Channel { target: *want, since: now, u0: x - f64::from(*want), v0: v }
                }
                false if u == 0.0 && v == 0.0 => Channel::at_rest(*want),
                false => Channel { target: *want, since: now, u0: u, v0: v },
            };
        }
    }

    /// Write where each number has got to into `cmd`, and say whether any
    /// is still on its way.
    fn draw(&mut self, cmd: &mut Cmd, now: f64) -> bool {
        let mut i = 0;
        let mut moving = false;
        let spring = self.spring;
        each_number(cmd, &mut |_, x| {
            let c = &mut self.channels[i];
            i += 1;
            let (u, v) = c.state(spring, now);
            if Channel::settled(u, v) {
                *c = Channel::at_rest(c.target);
                *x = c.target;
            } else {
                moving = true;
                *x = (f64::from(c.target) + u) as f32;
            }
        });
        moving
    }
}

/// Draws a display list as it is on its way to being.
///
/// Hand it every list built, with the time it will be shown at, and draw what
/// it returns. It holds what it needs between frames and nothing else; a list
/// with no motion in it comes back as it went in.
#[derive(Default)]
pub struct Animator {
    tracks: FxHashMap<Key, Track>,
    moving: bool,
    /// Whether it has drawn anything yet, and whether the next list is to be
    /// drawn as it is.
    started: bool,
    snap: bool,
    /// The viewport of the last list drawn.
    viewport: Size,
    /// Scratch, reused frame to frame.
    seen: Vec<Key>,
    numbers: Vec<f32>,
    groups: Vec<Animates>,
}

impl Animator {
    pub fn new() -> Self {
        Animator::default()
    }

    /// Whether anything the last call drew is still on its way, which is a
    /// host's cue to draw again at the next refresh.
    pub fn moving(&self) -> bool {
        self.moving
    }

    /// Draw the next list as it is: nothing arrives, nothing leaves, and
    /// nothing already moving carries on.
    ///
    /// For a list that is not a change of the last one but a new start -- a
    /// document reloaded, where an edit can move every key.
    pub fn snap_next(&mut self) {
        self.snap = true;
    }

    /// `list` as it should be drawn at `now`, in seconds on the clock the
    /// host keeps.
    ///
    /// A list laid out at another size than the last is a change nothing
    /// animates; see the module's note on resizing.
    pub fn present<'a>(&mut self, list: &'a DisplayList, now: f64) -> Cow<'a, DisplayList> {
        self.moving = false;
        let resized = self.started && list.viewport != self.viewport;
        self.viewport = list.viewport;
        let snap = self.snap || !self.started;
        self.started = true;
        self.snap = false;
        if snap {
            self.tracks.clear();
        }
        if self.tracks.is_empty() && !list.cmds.iter().any(|c| matches!(c.motion(), Some(Motion::Spring(_)))) {
            return Cow::Borrowed(list);
        }
        let mut out = list.clone();
        self.seen.clear();
        let mut after = None;
        let mut clips: Vec<Rect> = Vec::new();
        for (order, cmd) in out.cmds.iter_mut().enumerate() {
            match cmd {
                Cmd::PushClip(r) => clips.push(*r),
                Cmd::PopClip => {
                    clips.pop();
                }
                _ => {}
            }
            let (Some(key), Some(motion), Some(entry)) = (cmd.key(), cmd.motion(), cmd.entry()) else { continue };
            let previous = after.replace(key);
            let Motion::Spring(spring) = motion else { continue };
            self.seen.push(key);
            self.numbers.clear();
            self.groups.clear();
            each_number(cmd, &mut |g, x| {
                self.numbers.push(*x);
                self.groups.push(g);
            });
            let shape = (kind(cmd), self.numbers.len());

            // New, or a different shape under an old key: from where it comes
            // in, if it comes in any way, and otherwise where it is.
            if self.tracks.get(&key).is_none_or(|t| t.shape != shape) {
                let mut track = Track::at_rest(spring, shape, &self.numbers);
                if !snap && !resized && entry != Entry::None {
                    let mut from = cmd.clone();
                    entry.away(&mut from);
                    let mut start = Vec::with_capacity(self.numbers.len());
                    each_number(&mut from, &mut |_, x| start.push(*x));
                    for (c, (x, want)) in track.channels.iter_mut().zip(start.iter().zip(&self.numbers)) {
                        *c = Channel { target: *want, since: now, u0: f64::from(*x - *want), v0: 0.0 };
                    }
                }
                self.tracks.insert(key, track);
            }
            let track = self.tracks.get_mut(&key).expect("just made");
            // A changed spring takes over from where the old one has got to.
            if track.spring != spring {
                for c in &mut track.channels {
                    let (u, v) = c.state(track.spring, now);
                    *c = Channel { target: c.target, since: now, u0: u, v0: v };
                }
                track.spring = spring;
            }
            // Back before it had finished leaving: it turns round, as an
            // arrival does, whatever its spring moves.
            let animated = match (resized, track.leaving) {
                (true, _) => Animates::NONE,
                (false, true) => Animates::ALL,
                (false, false) => spring.animates,
            };
            track.leaving = false;
            track.retarget(&self.numbers, &self.groups, animated, now);
            track.entry = entry;
            track.after = previous;
            track.clips.clone_from(&clips);
            track.order = order;
            track.last = (entry != Entry::None).then(|| cmd.clone());
            self.moving |= track.draw(cmd, now);
        }

        // What was not drawn this frame leaves, if it has a way to, and is
        // forgotten otherwise.
        // What goes because the room changed goes at once; what was already
        // on its way out carries on.
        self.seen.sort_unstable();
        let seen = &self.seen;
        self.tracks.retain(|k, t| {
            seen.binary_search(k).is_ok() || (t.last.is_some() && t.entry != Entry::None && (t.leaving || !resized))
        });
        let mut ghosts: Vec<(usize, Key)> = Vec::new();
        for (key, track) in &mut self.tracks {
            if self.seen.binary_search(key).is_ok() {
                continue;
            }
            let last = track.last.as_ref().expect("kept for leaving");
            if !track.leaving {
                track.leaving = true;
                let mut to = last.clone();
                track.entry.away(&mut to);
                self.numbers.clear();
                self.groups.clear();
                each_number(&mut to, &mut |g, x| {
                    self.numbers.push(*x);
                    self.groups.push(g);
                });
                let (numbers, groups) = (std::mem::take(&mut self.numbers), std::mem::take(&mut self.groups));
                track.retarget(&numbers, &groups, Animates::ALL, now);
                (self.numbers, self.groups) = (numbers, groups);
            }
            ghosts.push((track.order, *key));
        }
        // In the order they were drawn, so a ghost whose anchor is another
        // ghost finds it already back in the list.
        ghosts.sort_unstable();
        let mut gone = Vec::new();
        for (_, key) in ghosts {
            let track = self.tracks.get_mut(&key).expect("a ghost has a track");
            let mut cmd = track.last.clone().expect("kept for leaving");
            if track.draw(&mut cmd, now) {
                self.moving = true;
                insert_ghost(&mut out.cmds, cmd, track.after, &track.clips);
            } else {
                gone.push(key);
            }
        }
        for key in gone {
            self.tracks.remove(&key);
        }
        Cow::Owned(out)
    }
}

/// Put a ghost back into `cmds` after `after`, or first if nothing came before
/// it or what did is gone too, inside clips of its own: nested in whatever the
/// place it lands is inside, a clip it was already in changes nothing, and one
/// that has gone is still honoured.
fn insert_ghost(cmds: &mut Vec<Cmd>, ghost: Cmd, after: Option<Key>, clips: &[Rect]) {
    let mut at = after.and_then(|k| cmds.iter().position(|c| c.key() == Some(k))).map_or(0, |i| i + 1);
    // Not inside a clip that was opened after it and is closing: step out of
    // any that end right here, which it was not in.
    while matches!(cmds.get(at), Some(Cmd::PopClip)) && depth_at(cmds, at) > clips.len() {
        at += 1;
    }
    let mut wrapped = Vec::with_capacity(clips.len() * 2 + 1);
    wrapped.extend(clips.iter().map(|r| Cmd::PushClip(*r)));
    wrapped.push(ghost);
    wrapped.extend(clips.iter().map(|_| Cmd::PopClip));
    cmds.splice(at..at, wrapped);
}

/// How many clips are open just before `cmds[at]`.
fn depth_at(cmds: &[Cmd], at: usize) -> usize {
    cmds[..at].iter().fold(0usize, |d, c| match c {
        Cmd::PushClip(_) => d + 1,
        Cmd::PopClip => d.saturating_sub(1),
        _ => d,
    })
}

fn rect_of(cmd: &mut Cmd) -> Option<&mut Rect> {
    match cmd {
        Cmd::Rect { rect, .. } | Cmd::Text { rect, .. } | Cmd::Path { rect, .. } | Cmd::Columns { rect, .. } => Some(rect),
        Cmd::PushClip(_) | Cmd::PopClip | Cmd::Scroll(_) | Cmd::EndScroll => None,
    }
}

fn physical_of(cmd: &mut Cmd) -> Option<&mut crate::display::Physical> {
    match cmd {
        Cmd::Rect { physical, .. }
        | Cmd::Text { physical, .. }
        | Cmd::Path { physical, .. }
        | Cmd::Columns { physical, .. } => Some(physical),
        Cmd::PushClip(_) | Cmd::PopClip | Cmd::Scroll(_) | Cmd::EndScroll => None,
    }
}

/// Every paint colour `cmd` draws with: what its coverage is.
fn for_each_paint(cmd: &mut Cmd, f: &mut impl FnMut(&mut Color)) {
    let mut brush = |b: &mut Brush| match b {
        Brush::Solid(c) => f(c),
        Brush::Linear { from, to, .. } => {
            f(from);
            f(to);
        }
    };
    match cmd {
        Cmd::Rect { finish, border, .. } => {
            brush(&mut finish.albedo);
            if let Some(b) = border {
                brush(&mut b.finish.albedo);
            }
        }
        Cmd::Text { finish, .. } | Cmd::Columns { finish, .. } => brush(&mut finish.albedo),
        Cmd::Path { fill, stroke, .. } => {
            if let Some(fill) = fill {
                brush(&mut fill.albedo);
            }
            if let Some(s) = stroke {
                brush(&mut s.finish.albedo);
            }
        }
        Cmd::PushClip(_) | Cmd::PopClip | Cmd::Scroll(_) | Cmd::EndScroll => {}
    }
}

/// Which variant a command is, for telling a change of shape.
fn kind(cmd: &Cmd) -> u8 {
    match cmd {
        Cmd::Rect { .. } => 0,
        Cmd::Text { .. } => 1,
        Cmd::Path { .. } => 2,
        Cmd::Columns { .. } => 3,
        Cmd::PushClip(_) => 4,
        Cmd::PopClip => 5,
        Cmd::Scroll(_) => 6,
        Cmd::EndScroll => 7,
    }
}

/// Every number of `cmd` that moves, with the group it is in, in an order
/// that depends only on its shape.
fn each_number(cmd: &mut Cmd, f: &mut impl FnMut(Animates, &mut f32)) {
    match cmd {
        Cmd::Rect { rect, radius, finish, border, physical, cuts, .. } => {
            placed(rect, physical, f);
            for x in [&mut radius.tl, &mut radius.tr, &mut radius.br, &mut radius.bl] {
                f(Animates::SHAPE, x);
            }
            surface(finish, f);
            if let Some(b) = border {
                f(Animates::SHAPE, &mut b.width);
                surface(&mut b.finish, f);
            }
            // A cut springs with the rect it is cut from, which is not the
            // node it was cut by: the two keep pace only when their motions
            // agree.
            if !cuts.is_empty() {
                let mut moved = cuts.to_vec();
                for c in &mut moved {
                    for x in [&mut c.rect.x, &mut c.rect.y, &mut c.rect.w, &mut c.rect.h] {
                        f(Animates::LAYOUT, x);
                    }
                    for x in [&mut c.radius.tl, &mut c.radius.tr, &mut c.radius.br, &mut c.radius.bl, &mut c.fillet] {
                        f(Animates::SHAPE, x);
                    }
                }
                *cuts = moved.into();
            }
        }
        Cmd::Text { rect, finish, physical, .. } | Cmd::Columns { rect, finish, physical, .. } => {
            placed(rect, physical, f);
            surface(finish, f);
        }
        Cmd::Path { rect, fill, stroke, physical, .. } => {
            placed(rect, physical, f);
            if let Some(fill) = fill {
                surface(fill, f);
            }
            if let Some(s) = stroke {
                f(Animates::SHAPE, &mut s.width);
                surface(&mut s.finish, f);
            }
        }
        Cmd::PushClip(_) | Cmd::PopClip | Cmd::Scroll(_) | Cmd::EndScroll => {}
    }
}

/// Where a command is and how big, and how it sits.
fn placed(rect: &mut Rect, physical: &mut crate::display::Physical, f: &mut impl FnMut(Animates, &mut f32)) {
    for x in [&mut rect.x, &mut rect.y, &mut rect.w, &mut rect.h] {
        f(Animates::LAYOUT, x);
    }
    for x in [&mut physical.elevation, &mut physical.plane] {
        f(Animates::ELEVATION, x);
    }
    f(Animates::DIM, &mut physical.dim);
}

/// A surface's paint and its light. Its material is a choice, not a
/// quantity, and changes at once.
fn surface(finish: &mut Finish, f: &mut impl FnMut(Animates, &mut f32)) {
    match &mut finish.albedo {
        Brush::Solid(c) => colour(c, f),
        Brush::Linear { angle_deg, from, to } => {
            f(Animates::FINISH, angle_deg);
            colour(from, f);
            colour(to, f);
        }
    }
    colour(&mut finish.emission, f);
}

fn colour(c: &mut Color, f: &mut impl FnMut(Animates, &mut f32)) {
    for x in [&mut c.r, &mut c.g, &mut c.b, &mut c.a] {
        f(Animates::FINISH, x);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::Physical;
    use crate::geom::{Corners, Rect};

    const SPRING: Spring = Spring { duration: 0.2, bounce: 0.0, animates: Animates::ALL };

    fn rect(key: u64, x: f32, motion: Motion) -> Cmd {
        comes(key, x, motion, Entry::None)
    }

    fn comes(key: u64, x: f32, motion: Motion, entry: Entry) -> Cmd {
        Cmd::Rect {
            rect: Rect::new(x, 0.0, 10.0, 10.0),
            radius: Corners::ZERO,
            finish: Finish::new(Color::linear(0.5, 0.5, 0.5, 1.0)),
            border: None,
            physical: Physical::default(),
            cuts: Default::default(),
            id: None,
            key: Key(key),
            motion,
            entry,
        }
    }

    const FADES: Motion = Motion::Spring(SPRING);

    fn alpha(list: &DisplayList, key: u64) -> Option<f32> {
        list.cmds.iter().find_map(|c| match c {
            Cmd::Rect { finish, key: k, .. } if *k == Key(key) => Some(finish.solid().a),
            _ => None,
        })
    }

    fn keys(list: &DisplayList) -> Vec<Option<u64>> {
        list.cmds.iter().map(|c| c.key().map(|k| k.0)).collect()
    }

    fn list(cmds: Vec<Cmd>) -> DisplayList {
        DisplayList { cmds, ..Default::default() }
    }

    fn x_of(list: &DisplayList, i: usize) -> f32 {
        list.cmds[i].rect().expect("a rect").x
    }

    #[test]
    fn a_critically_damped_spring_arrives_without_passing_its_target() {
        let mut last = 1.0;
        for i in 1..200 {
            let (u, _) = SPRING.at(1.0, 0.0, f64::from(i) * 0.005);
            assert!(u >= -1e-9, "passed the target at {i}: {u}");
            assert!(u <= last, "turned back at {i}");
            last = u;
        }
        assert!(SPRING.at(1.0, 0.0, 0.4).0 < 0.01, "not there after twice its duration");
    }

    #[test]
    fn a_bouncy_spring_overshoots_and_settles() {
        let s = Spring::new(0.2, 0.5);
        let lowest = (1..400).map(|i| s.at(1.0, 0.0, f64::from(i) * 0.002).0).fold(f64::MAX, f64::min);
        assert!(lowest < -0.05, "never overshot: {lowest}");
        assert!(s.at(1.0, 0.0, 2.0).0.abs() < 1e-3);
    }

    #[test]
    fn velocity_is_the_slope_of_position() {
        for s in [SPRING, Spring::new(0.3, 0.4)] {
            for t in [0.0, 0.05, 0.13] {
                let h = 1e-6;
                let slope = (s.at(1.0, 2.0, t + h).0 - s.at(1.0, 2.0, t - h).0) / (2.0 * h);
                let (_, v) = s.at(1.0, 2.0, t);
                assert!((slope - v).abs() < 1e-3, "{s:?} at {t}: {slope} against {v}");
            }
        }
    }

    #[test]
    fn something_seen_for_the_first_time_is_drawn_where_it_is() {
        let mut a = Animator::new();
        let l = list(vec![rect(1, 50.0, Motion::Spring(SPRING))]);
        assert_eq!(x_of(&a.present(&l, 0.0), 0), 50.0);
        assert!(!a.moving());
    }

    #[test]
    fn a_change_is_drawn_on_its_way_and_then_arrives() {
        let mut a = Animator::new();
        a.present(&list(vec![rect(1, 0.0, Motion::Spring(SPRING))]), 0.0);
        let to = list(vec![rect(1, 100.0, Motion::Spring(SPRING))]);
        assert_eq!(x_of(&a.present(&to, 1.0), 0), 0.0, "it starts from where it was");
        assert!(a.moving());
        let mid = x_of(&a.present(&to, 1.05), 0);
        assert!(mid > 0.0 && mid < 100.0, "{mid}");
        assert_eq!(x_of(&a.present(&to, 3.0), 0), 100.0);
        assert!(!a.moving());
    }

    #[test]
    fn a_change_mid_flight_sets_off_from_where_it_had_got_to() {
        let mut a = Animator::new();
        a.present(&list(vec![rect(1, 0.0, Motion::Spring(SPRING))]), 0.0);
        let there = list(vec![rect(1, 100.0, Motion::Spring(SPRING))]);
        a.present(&there, 1.0);
        let was = x_of(&a.present(&there, 1.05), 0);
        let back = list(vec![rect(1, 0.0, Motion::Spring(SPRING))]);
        let now = x_of(&a.present(&back, 1.05), 0);
        assert!((now - was).abs() < 1e-3, "jumped from {was} to {now}");
        // Still moving away, since it was: a spring keeps its velocity.
        assert!(x_of(&a.present(&back, 1.06), 0) > now);
    }

    #[test]
    fn what_is_still_changes_at_once() {
        let mut a = Animator::new();
        a.present(&list(vec![rect(1, 0.0, Motion::Still)]), 0.0);
        let l = list(vec![rect(1, 100.0, Motion::Still)]);
        assert!(matches!(a.present(&l, 1.0), Cow::Borrowed(_)), "a list with no motion is not copied");
        assert!(!a.moving());
    }

    #[test]
    fn something_gone_and_back_arrives_where_it_is() {
        let mut a = Animator::new();
        a.present(&list(vec![rect(1, 0.0, Motion::Spring(SPRING))]), 0.0);
        a.present(&list(vec![]), 1.0);
        let l = list(vec![rect(1, 100.0, Motion::Spring(SPRING))]);
        assert_eq!(x_of(&a.present(&l, 2.0), 0), 100.0);
    }

    #[test]
    fn a_colour_moves_as_a_position_does() {
        let mut a = Animator::new();
        let grey = |v: f32| {
            let mut c = rect(1, 0.0, Motion::Spring(SPRING));
            if let Cmd::Rect { finish, .. } = &mut c {
                *finish = Finish::new(Color::linear(v, v, v, 1.0));
            }
            list(vec![c])
        };
        a.present(&grey(0.0), 0.0);
        a.present(&grey(0.8), 1.0);
        let l = grey(0.8);
        let drawn = a.present(&l, 1.04);
        let Cmd::Rect { finish, .. } = &drawn.cmds[0] else { panic!() };
        let r = finish.solid().r;
        assert!(r > 0.0 && r < 0.8, "{r}");
    }

    #[test]
    fn something_arriving_fades_in_and_the_first_frame_does_not() {
        let mut a = Animator::new();
        let one = list(vec![comes(1, 0.0, FADES, Entry::Fade)]);
        assert_eq!(alpha(&a.present(&one, 0.0), 1), Some(1.0), "a document opening is not a page arriving");
        assert!(!a.moving());
        let two = list(vec![comes(1, 0.0, FADES, Entry::Fade), comes(2, 20.0, FADES, Entry::Fade)]);
        assert_eq!(alpha(&a.present(&two, 1.0), 2), Some(0.0));
        assert!(a.moving());
        let mid = alpha(&a.present(&two, 1.05), 2).unwrap();
        assert!(mid > 0.0 && mid < 1.0, "{mid}");
        assert_eq!(alpha(&a.present(&two, 3.0), 2), Some(1.0));
        assert!(!a.moving());
    }

    #[test]
    fn a_list_at_another_size_is_drawn_where_it_is() {
        let at = |w: f32, x: f32| DisplayList { viewport: Size::new(w, 100.0), ..list(vec![rect(1, x, Motion::Spring(SPRING))]) };
        let mut a = Animator::new();
        a.present(&at(200.0, 0.0), 0.0);
        // The room changed: what moved with it is there at once.
        assert_eq!(x_of(&a.present(&at(300.0, 100.0), 1.0), 0), 100.0);
        assert!(!a.moving());
        // And a change after it, at that size, moves as one does.
        assert_eq!(x_of(&a.present(&at(300.0, 0.0), 2.0), 0), 100.0);
        assert!(a.moving());
    }

    fn elevation_of(list: &DisplayList, i: usize) -> f32 {
        list.cmds[i].physical().expect("a command").elevation
    }

    fn raised(key: u64, x: f32, elevation: f32, motion: Motion) -> Cmd {
        let mut c = rect(key, x, motion);
        if let Cmd::Rect { physical, .. } = &mut c {
            physical.elevation = elevation;
        }
        c
    }

    #[test]
    fn a_spring_moves_only_what_it_animates() {
        let press = Motion::Spring(SPRING.animating(Animates::ELEVATION.union(Animates::FINISH)));
        let mut a = Animator::new();
        a.present(&list(vec![raised(1, 0.0, 1.0, press)]), 0.0);
        // The layout moved it and a press sank it, on the same frame.
        let to = list(vec![raised(1, 100.0, -0.5, press)]);
        let drawn = a.present(&to, 1.0);
        assert_eq!(x_of(&drawn, 0), 100.0, "where it is, at once");
        assert_eq!(elevation_of(&drawn, 0), 1.0, "and sinking from where it was");
        assert!(a.moving());
        let later = a.present(&to, 1.05);
        assert_eq!(x_of(&later, 0), 100.0);
        assert!(elevation_of(&later, 0) < 1.0 && elevation_of(&later, 0) > -0.5);
    }

    #[test]
    fn what_was_moving_carries_on_through_a_resize() {
        let at = |w: f32, cmds: Vec<Cmd>| DisplayList { viewport: Size::new(w, 100.0), ..list(cmds) };
        let mut a = Animator::new();
        a.present(&at(200.0, vec![raised(1, 0.0, 0.0, Motion::Spring(SPRING))]), 0.0);
        // A press sinks it, and the spring sets off.
        a.present(&at(200.0, vec![raised(1, 0.0, -4.0, Motion::Spring(SPRING))]), 1.0);
        let sunk = elevation_of(&a.present(&at(200.0, vec![raised(1, 0.0, -4.0, Motion::Spring(SPRING))]), 1.05), 0);
        assert!(sunk < 0.0 && sunk > -4.0, "{sunk}");
        // Then the room changes and moves it: it is there at once, and still
        // sinking.
        let wider = at(300.0, vec![raised(1, 50.0, -4.0, Motion::Spring(SPRING))]);
        let resized = a.present(&wider, 1.05);
        assert_eq!(x_of(&resized, 0), 50.0);
        assert_eq!(elevation_of(&resized, 0), sunk, "the press carries on from where it had got to");
        assert!(a.moving());
        let later = elevation_of(&a.present(&at(300.0, vec![raised(1, 50.0, -4.0, Motion::Spring(SPRING))]), 1.1), 0);
        assert!(later < sunk, "{later} after {sunk}");
    }

    #[test]
    fn nothing_arrives_or_leaves_because_the_room_changed() {
        let at = |w: f32, cmds: Vec<Cmd>| DisplayList { viewport: Size::new(w, 100.0), ..list(cmds) };
        let mut a = Animator::new();
        a.present(&at(200.0, vec![comes(1, 0.0, FADES, Entry::Fade)]), 0.0);
        // One goes and another comes, as a narrower room makes them.
        let l = at(100.0, vec![comes(2, 0.0, FADES, Entry::Fade)]);
        let drawn = a.present(&l, 1.0);
        assert_eq!(alpha(&drawn, 2), Some(1.0), "no fading in");
        assert_eq!(alpha(&drawn, 1), None, "no fading out");
        assert!(!a.moving());

        // But one already leaving keeps leaving.
        let mut a = Animator::new();
        a.present(&at(200.0, vec![comes(1, 0.0, FADES, Entry::Fade)]), 0.0);
        a.present(&at(200.0, vec![]), 1.0);
        let fading = alpha(&a.present(&at(300.0, vec![]), 1.05), 1).expect("still on its way out");
        assert!(fading > 0.0 && fading < 1.0, "{fading}");
    }

    #[test]
    fn after_a_snap_nothing_arrives() {
        let mut a = Animator::new();
        a.present(&list(vec![comes(1, 0.0, FADES, Entry::Fade)]), 0.0);
        a.snap_next();
        let l = list(vec![comes(2, 0.0, FADES, Entry::Fade)]);
        assert_eq!(alpha(&a.present(&l, 1.0), 2), Some(1.0));
        assert!(!a.moving(), "and nothing left either");
    }

    #[test]
    fn something_gone_fades_out_where_it_was_and_then_is_gone() {
        let mut a = Animator::new();
        let all = list(vec![rect(1, 0.0, FADES), comes(2, 10.0, FADES, Entry::Fade), rect(3, 20.0, FADES)]);
        a.present(&all, 0.0);
        let without = list(vec![rect(1, 0.0, FADES), rect(3, 20.0, FADES)]);
        let drawn = a.present(&without, 1.0);
        assert_eq!(keys(&drawn), vec![Some(1), Some(2), Some(3)], "drawn back where it was");
        assert_eq!(alpha(&drawn, 2), Some(1.0), "and from where it was");
        assert!(a.moving());
        let mid = alpha(&a.present(&without, 1.05), 2).unwrap();
        assert!(mid > 0.0 && mid < 1.0, "{mid}");
        let after = a.present(&without, 3.0);
        assert_eq!(keys(&after), vec![Some(1), Some(3)]);
        assert!(!a.moving());
    }

    #[test]
    fn something_without_a_way_out_is_gone_at_once() {
        let mut a = Animator::new();
        a.present(&list(vec![rect(1, 0.0, FADES), rect(2, 10.0, FADES)]), 0.0);
        let after = list(vec![rect(1, 0.0, FADES)]);
        let drawn = a.present(&after, 1.0);
        assert_eq!(keys(&drawn), vec![Some(1)]);
    }

    #[test]
    fn a_ghost_keeps_the_clip_it_was_in_after_the_clip_has_gone() {
        let mut a = Animator::new();
        let clip = Rect::new(0.0, 0.0, 5.0, 5.0);
        let before = list(vec![
            rect(1, 0.0, FADES),
            Cmd::PushClip(clip),
            comes(2, 10.0, FADES, Entry::Fade),
            Cmd::PopClip,
            rect(3, 20.0, FADES),
        ]);
        a.present(&before, 0.0);
        let after = list(vec![rect(1, 0.0, FADES), rect(3, 20.0, FADES)]);
        let drawn = a.present(&after, 1.0);
        assert_eq!(keys(&drawn), vec![Some(1), None, Some(2), None, Some(3)]);
        assert!(matches!(drawn.cmds[1], Cmd::PushClip(r) if r == clip));
        assert!(matches!(drawn.cmds[3], Cmd::PopClip));
    }

    #[test]
    fn a_subtree_leaves_in_the_order_it_was_drawn() {
        let mut a = Animator::new();
        let before = list(vec![
            rect(1, 0.0, FADES),
            comes(2, 10.0, FADES, Entry::Fade),
            comes(3, 12.0, FADES, Entry::Fade),
            rect(4, 20.0, FADES),
        ]);
        a.present(&before, 0.0);
        let after = list(vec![rect(1, 0.0, FADES), rect(4, 20.0, FADES)]);
        let drawn = a.present(&after, 1.0);
        assert_eq!(keys(&drawn), vec![Some(1), Some(2), Some(3), Some(4)]);
    }

    #[test]
    fn something_back_before_it_had_gone_turns_round_from_where_it_was() {
        let mut a = Animator::new();
        let with = list(vec![comes(1, 0.0, FADES, Entry::Fade)]);
        a.present(&with, 0.0);
        let empty = list(vec![]);
        a.present(&empty, 1.0);
        let leaving = alpha(&a.present(&empty, 1.05), 1).unwrap();
        let back = alpha(&a.present(&with, 1.05), 1).unwrap();
        assert!((back - leaving).abs() < 1e-4, "jumped from {leaving} to {back}");
        assert_eq!(alpha(&a.present(&with, 3.0), 1), Some(1.0));
    }

    #[test]
    fn rising_starts_sunk_and_growing_starts_half_size_about_the_centre() {
        let mut rising = comes(1, 0.0, FADES, Entry::Rise(4.0));
        Entry::Rise(4.0).away(&mut rising);
        let Cmd::Rect { physical, .. } = &rising else { panic!() };
        assert_eq!((physical.elevation, physical.plane), (-4.0, -4.0));

        let mut growing = comes(1, 0.0, FADES, Entry::Grow(Point::new(5.0, 5.0)));
        Entry::Grow(Point::new(5.0, 5.0)).away(&mut growing);
        assert_eq!(growing.rect(), Some(Rect::new(2.5, 2.5, 5.0, 5.0)));
    }
}
