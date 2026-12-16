//! `--display`: which monitor the window opens on.

use fairlightui_core::window::{LogicalSize, ScaleFactor};
use winit::dpi::PhysicalPosition;
use winit::event_loop::ActiveEventLoop;
use winit::monitor::MonitorHandle;

/// Where `--display` says to open a window.
pub enum Opening {
    /// Nowhere: the spec asked what displays there are, which has been said.
    Listed,
    At(PhysicalPosition<i32>),
    /// Where the system puts it, since the spec matched nothing.
    Anywhere,
}

/// Where a window of `size` opens for the `--display` spec `spec`.
///
/// Asked once the event loop is running, since monitors come from it, which
/// is why listing them is a spec rather than a flag of its own beside
/// `--caps`. A spec that matches nothing warns, lists, and opens where the
/// system wants: not fatal, deliberately, since the usual source of a spec is
/// `FAIRLIGHTUI_DISPLAY`, and a monitor unplugged for the afternoon should
/// not stop the program starting.
pub fn opening(event_loop: &ActiveEventLoop, spec: &str, size: LogicalSize) -> Opening {
    let monitors: Vec<_> = event_loop.available_monitors().collect();
    let names: Vec<_> = monitors.iter().map(|m| m.name()).collect();
    if is_display_query(spec) {
        println!("displays:\n{}", list(&names));
        return Opening::Listed;
    }
    match monitor_for(spec, &names) {
        Some(i) => {
            println!("opening on display {i}: {}", names[i].as_deref().unwrap_or("?"));
            Opening::At(centred_on(&monitors[i], size))
        }
        None => {
            eprintln!("no display matches {spec:?}; opening where the system puts it\n{}", list(&names));
            Opening::Anywhere
        }
    }
}

/// The displays by index and name, a line each.
fn list(names: &[Option<String>]) -> String {
    let lines: Vec<String> =
        names.iter().enumerate().map(|(i, n)| format!("  {i}: {}", n.as_deref().unwrap_or("(unnamed)"))).collect();
    lines.join("\n")
}

/// Whether a `--display` spec is asking what displays exist.
///
/// `list` as well as `?` because `?` is a glob character: a shell that finds a
/// one-character filename next to you will substitute it, and one that finds
/// none will still make you quote it.
fn is_display_query(spec: &str) -> bool {
    matches!(spec, "?" | "list")
}

/// Which monitor a `--display` spec names, by index or by part of its name.
///
/// Names are matched case-insensitively and on a substring, because what the
/// OS calls a monitor is long, punctuated, and not worth typing: on Windows
/// it is the adapter and output rather than anything on the bezel. Index is
/// offered as well because a monitor may report no name at all.
fn monitor_for(spec: &str, names: &[Option<String>]) -> Option<usize> {
    if let Ok(i) = spec.parse::<usize>() {
        return (i < names.len()).then_some(i);
    }
    let want = spec.to_lowercase();
    names.iter().position(|n| n.as_deref().is_some_and(|n| n.to_lowercase().contains(&want)))
}

/// Where to put a window of `size` to centre it on `monitor`.
///
/// Physical, because a monitor's position only exists in physical pixels --
/// logical coordinates are per-monitor once two displays scale differently,
/// which on a mixed desktop they invariably do.
fn centred_on(monitor: &MonitorHandle, size: LogicalSize) -> PhysicalPosition<i32> {
    let want = size.to_device(ScaleFactor(monitor.scale_factor() as f32));
    let room = monitor.size();
    let at = monitor.position();
    let free = |extent: u32, want: f32| ((extent as f32 - want) / 2.0).max(0.0) as i32;
    PhysicalPosition::new(at.x + free(room.width, want.w), at.y + free(room.height, want.h))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<Option<String>> {
        vec![Some(r"\\.\DISPLAY1".into()), Some(r"\\.\DISPLAY2".into()), None]
    }

    #[test]
    fn a_display_is_named_by_index_or_by_part_of_its_name() {
        assert_eq!(monitor_for("1", &names()), Some(1));
        assert_eq!(monitor_for("display2", &names()), Some(1));
        assert_eq!(monitor_for("DISPLAY1", &names()), Some(0));
    }

    #[test]
    fn an_index_past_the_end_matches_nothing() {
        // Rather than the last display, which would silently open somewhere
        // the caller did not ask for after a monitor was unplugged.
        assert_eq!(monitor_for("9", &names()), None);
    }

    #[test]
    fn an_unnamed_display_is_reachable_by_index_only() {
        assert_eq!(monitor_for("2", &names()), Some(2));
        assert_eq!(monitor_for("unnamed", &names()), None);
    }

    #[test]
    fn asking_what_exists_is_not_a_display_name() {
        assert!(is_display_query("?"));
        assert!(is_display_query("list"));
        // Substring matching would otherwise make these creep: a monitor
        // named "...LISTED..." must not be a query, and a query must not be
        // a monitor.
        assert!(!is_display_query("listed"));
        assert!(!is_display_query("DISPLAY1"));
        assert_eq!(monitor_for("?", &names()), None);
    }

    #[test]
    fn the_list_says_which_index_is_which_and_names_the_nameless() {
        assert_eq!(list(&names()), "  0: \\\\.\\DISPLAY1\n  1: \\\\.\\DISPLAY2\n  2: (unnamed)");
    }
}
