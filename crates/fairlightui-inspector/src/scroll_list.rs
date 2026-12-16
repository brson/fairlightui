//! The Rust behind `scroll_list.fui`: a list of which only the lines in
//! view are drawn.
//!
//! One [`ScrollList`] is behind each instance, and its state is the
//! instance's slots: how many lines there are and how tall each is, which
//! the caller writes; the first in view, which either may; and how many fit,
//! which this reads from where the list was laid out. The caller writes the
//! lines from `first`, `room` of them, and hears when either moves.

use std::path::PathBuf;

use fairlightui_core::scene::Scene;
use fairlightui_lang::{Controller, Scope, Value};

use crate::panel;

/// How many lines a wheel notch scrolls.
const NOTCH_LINES: f32 = 3.0;

/// Where the component is.
pub fn path() -> PathBuf {
    panel::path("scroll_list.fui")
}

/// The controller behind one list.
pub struct ScrollList;

impl Controller for ScrollList {
    fn start(&mut self, scope: &mut Scope<'_>) {
        write(scope);
    }

    /// The scrollbar or the wheel moved `top`, or the caller moved `first` or
    /// changed the list.
    fn changed(&mut self, scope: &mut Scope<'_>, slot: &str) {
        if slot == "top" {
            let (count, room) = (int(scope, "count"), int(scope, "room"));
            let top = scope.get("top").as_num().expect("a number");
            scope.set("first", Value::int(first_of(top, count, room) as i64));
        }
        write(scope);
    }

    /// How many lines fit in the height the list was given.
    fn laid_out(&mut self, scope: &mut Scope<'_>, scene: &Scene) {
        let id = scope.id("list");
        let h = scene
            .display
            .semantics
            .iter()
            .find(|e| e.id == Some(id))
            .expect("a list drawn is laid out with its instance")
            .rect
            .h;
        let line = scope.get("line").as_num().expect("a number");
        let room = (h / line).floor().max(1.0);
        scope.set("room", Value::int(room as i64));
        scope.set("track", Value::num(h));
        write(scope);
    }
}

fn int(scope: &Scope<'_>, name: &str) -> usize {
    usize::try_from(scope.get(name).as_int().expect("an int")).expect("not below none")
}

/// Keep `first` within the list, and set the scrollbar by it.
fn write(scope: &mut Scope<'_>) {
    let (count, room) = (int(scope, "count"), int(scope, "room"));
    let max = count.saturating_sub(room);
    let first = int(scope, "first").min(max);
    if int(scope, "first") != first {
        scope.set("first", Value::int(first as i64));
    }
    let shown = if count == 0 { 1.0 } else { (room as f32 / count as f32).min(1.0) };
    let wheel = if max == 0 { 0.0 } else { (NOTCH_LINES / max as f32).min(1.0) };
    scope.set("top", Value::num(top(first, count, room)));
    scope.set("shown", Value::num(shown));
    scope.set("wheel", Value::num(wheel));
}

/// Where a list's scrollbar is, 1 at the top, for its first line in view.
fn top(first: usize, count: usize, room: usize) -> f32 {
    let max = count.saturating_sub(room);
    if max == 0 { 1.0 } else { 1.0 - first as f32 / max as f32 }
}

/// The first line in view for a scrollbar at `top`.
fn first_of(top: f32, count: usize, room: usize) -> usize {
    let max = count.saturating_sub(room);
    ((1.0 - top.clamp(0.0, 1.0)) * max as f32).round() as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scrollbar_position_and_the_first_line_are_inverses() {
        for (count, room) in [(100usize, 10), (11, 10), (3, 8)] {
            for first in 0..=count.saturating_sub(room) {
                assert_eq!(first_of(top(first, count, room), count, room), first, "{first} of {count} in {room}");
            }
        }
        // A list that fits is at the top, and stays there.
        assert_eq!(top(0, 3, 8), 1.0);
        assert_eq!(first_of(0.0, 3, 8), 0);
        // Past either end is that end.
        assert_eq!(first_of(-1.0, 100, 10), 90);
        assert_eq!(first_of(2.0, 100, 10), 0);
    }
}
