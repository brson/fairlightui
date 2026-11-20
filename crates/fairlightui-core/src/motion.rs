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
//! Motion is inherited because a command's values are absolute: a child's
//! elevation is its parent's plus its own. Were only the parent to spring, the
//! child would arrive at once and the parent catch up. Springs are linear, so
//! a parent and child given the same spring and retargeted on the same frame
//! move as one.

use std::borrow::Cow;
use std::collections::HashMap;

use crate::color::{Brush, Color};
use crate::display::{Cmd, DisplayList};
use crate::finish::Finish;
use crate::node::Key;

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
}

impl Spring {
    /// The largest `bounce` taken: at 1 a spring never settles.
    pub const MAX_BOUNCE: f32 = 0.95;

    pub fn new(duration: f32, bounce: f32) -> Self {
        Spring { duration, bounce }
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
}

/// Draws a display list as it is on its way to being.
///
/// Hand it every list built, with the time it will be shown at, and draw what
/// it returns. It holds what it needs between frames and nothing else; a list
/// with no motion in it comes back as it went in.
#[derive(Default)]
pub struct Animator {
    tracks: HashMap<Key, Track>,
    moving: bool,
    /// Scratch, reused frame to frame.
    seen: Vec<Key>,
    numbers: Vec<f32>,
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

    /// `list` as it should be drawn at `now`, in seconds on the clock the
    /// host keeps.
    pub fn present<'a>(&mut self, list: &'a DisplayList, now: f64) -> Cow<'a, DisplayList> {
        self.moving = false;
        if self.tracks.is_empty() && !list.cmds.iter().any(|c| matches!(c.motion(), Some(Motion::Spring(_)))) {
            return Cow::Borrowed(list);
        }
        let mut out = list.clone();
        self.seen.clear();
        for cmd in &mut out.cmds {
            let (Some(key), Some(Motion::Spring(spring))) = (cmd.key(), cmd.motion()) else { continue };
            self.seen.push(key);
            self.numbers.clear();
            each_number(cmd, &mut |x| self.numbers.push(*x));
            let shape = (kind(cmd), self.numbers.len());

            let track = self.tracks.entry(key).or_insert_with(|| Track {
                spring,
                shape,
                channels: Vec::new(),
            });
            if track.shape != shape || track.channels.is_empty() {
                track.shape = shape;
                track.spring = spring;
                track.channels = self.numbers.iter().map(|x| Channel::at_rest(*x)).collect();
                continue;
            }
            // A changed spring takes over from where the old one has got to.
            if track.spring != spring {
                for c in &mut track.channels {
                    let (u, v) = c.state(track.spring, now);
                    *c = Channel { target: c.target, since: now, u0: u, v0: v };
                }
                track.spring = spring;
            }
            for (c, want) in track.channels.iter_mut().zip(&self.numbers) {
                if c.target != *want {
                    let (u, v) = c.state(spring, now);
                    let x = f64::from(c.target) + u;
                    *c = Channel { target: *want, since: now, u0: x - f64::from(*want), v0: v };
                }
            }
            let mut i = 0;
            let mut moving = false;
            each_number(cmd, &mut |x| {
                let c = &mut track.channels[i];
                i += 1;
                let (u, v) = c.state(spring, now);
                if Channel::settled(u, v) {
                    *c = Channel::at_rest(c.target);
                } else {
                    moving = true;
                    *x = (f64::from(c.target) + u) as f32;
                }
            });
            self.moving |= moving;
        }
        // What was not drawn this frame is gone, and so is what stopped moving.
        self.seen.sort_unstable();
        let seen = &self.seen;
        self.tracks.retain(|k, _| seen.binary_search(k).is_ok());
        Cow::Owned(out)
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
    }
}

/// Every number of `cmd` that moves, in an order that depends only on its
/// shape.
fn each_number(cmd: &mut Cmd, f: &mut impl FnMut(&mut f32)) {
    match cmd {
        Cmd::Rect { rect, radius, finish, border, physical, .. } => {
            for x in [&mut rect.x, &mut rect.y, &mut rect.w, &mut rect.h] {
                f(x);
            }
            for x in [&mut physical.elevation, &mut physical.plane, &mut physical.dim] {
                f(x);
            }
            for x in [&mut radius.tl, &mut radius.tr, &mut radius.br, &mut radius.bl] {
                f(x);
            }
            surface(finish, f);
            if let Some(b) = border {
                f(&mut b.width);
                surface(&mut b.finish, f);
            }
        }
        Cmd::Text { rect, finish, physical, .. } | Cmd::Columns { rect, finish, physical, .. } => {
            for x in [&mut rect.x, &mut rect.y, &mut rect.w, &mut rect.h] {
                f(x);
            }
            for x in [&mut physical.elevation, &mut physical.plane, &mut physical.dim] {
                f(x);
            }
            surface(finish, f);
        }
        Cmd::Path { rect, fill, stroke, physical, .. } => {
            for x in [&mut rect.x, &mut rect.y, &mut rect.w, &mut rect.h] {
                f(x);
            }
            for x in [&mut physical.elevation, &mut physical.plane, &mut physical.dim] {
                f(x);
            }
            if let Some(fill) = fill {
                surface(fill, f);
            }
            if let Some(s) = stroke {
                f(&mut s.width);
                surface(&mut s.finish, f);
            }
        }
        Cmd::PushClip(_) | Cmd::PopClip => {}
    }
}

/// A surface's paint and its light. Its material is a choice, not a
/// quantity, and changes at once.
fn surface(finish: &mut Finish, f: &mut impl FnMut(&mut f32)) {
    match &mut finish.albedo {
        Brush::Solid(c) => colour(c, f),
        Brush::Linear { angle_deg, from, to } => {
            f(angle_deg);
            colour(from, f);
            colour(to, f);
        }
    }
    colour(&mut finish.emission, f);
}

fn colour(c: &mut Color, f: &mut impl FnMut(&mut f32)) {
    for x in [&mut c.r, &mut c.g, &mut c.b, &mut c.a] {
        f(x);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::Physical;
    use crate::geom::{Corners, Rect};

    const SPRING: Spring = Spring { duration: 0.2, bounce: 0.0 };

    fn rect(key: u64, x: f32, motion: Motion) -> Cmd {
        Cmd::Rect {
            rect: Rect::new(x, 0.0, 10.0, 10.0),
            radius: Corners::ZERO,
            finish: Finish::new(Color::linear(0.5, 0.5, 0.5, 1.0)),
            border: None,
            physical: Physical::default(),
            id: None,
            key: Key(key),
            motion,
        }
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
}
