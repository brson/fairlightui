//! A stereo loudness meter in a plugin window.
//!
//! ```sh
//! xvfb-run -a cargo run -p fairlightui-baseview --example meter -- --frames 30
//! cargo run -p fairlightui-baseview --example meter -- --parented
//! ```
//!
//! The scene synth4's loudness plugin wants, the document `examples/meter.fui`,
//! in a baseview window. `--parented` nests it inside another window, which is the
//! configuration a CLAP editor is in.
//!
//! The level comes as a plugin's would, from a thread standing in for the
//! audio thread, which publishes to a `fairlightui_rt` snapshot and wakes
//! no one. The app looks in it every `FEED_POLL`, and builds a scene only
//! when there is a new level: what an app of its own does that a
//! `DocumentApp` does with `listening`.

// The scene is shared with the tests rather than written twice.
#[path = "../tests/common/mod.rs"]
mod common;

use std::cell::RefCell;
use std::time::{Duration, Instant};

use fairlightui_baseview::{FEED_POLL, NextFrame};
use fairlightui_core::geom::Size;
use fairlightui_core::text::TextMeasure;
use fairlightui_rt::{Tap, View, snapshot};

/// What the meter is showing: the level the audio thread last published.
struct Meter {
    level: RefCell<View<f32>>,
}

impl fairlightui_baseview::App for Meter {
    fn scheme(&mut self, _scheme: fairlightui_baseview::Scheme) {}

    fn text_scale(&mut self, _scale: f32) {}

    fn scene(&self, _t: f64, metrics: &mut dyn TextMeasure) -> fairlightui_core::scene::Scene {
        let mut level = self.level.borrow_mut();
        let shown = level.latest().unwrap_or_else(|| level.get());
        common::meter_scene(shown, metrics)
    }

    fn next_frame(&self, _t: f64) -> NextFrame {
        NextFrame::After(FEED_POLL)
    }

    /// A scene only for a new level, so a meter standing still costs a
    /// load a poll and not a frame.
    fn wake(&self) -> bool {
        self.level.borrow().fresh()
    }
}

/// How long a block of the stand-in audio thread is.
const BLOCK: Duration = Duration::from_millis(5);

/// Publish a level that moves, so a live window and a still frame are
/// distinguishable, from a thread of its own until the meter is gone.
fn audio(mut level: Tap<f32>) {
    std::thread::spawn(move || {
        let start = Instant::now();
        while !level.abandoned() {
            let t = start.elapsed().as_secs_f64();
            level.publish(((t * 0.6).sin() * 0.5 + 0.5) as f32);
            std::thread::sleep(BLOCK);
        }
    });
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let parented = args.iter().any(|a| a == "--parented");
    let frames = args
        .iter()
        .position(|a| a == "--frames")
        .and_then(|i| args.get(i + 1))
        .and_then(|n| n.parse().ok());

    let mut options =
        fairlightui_baseview::Options::new(f64::from(common::WIDTH), f64::from(common::HEIGHT))
            .with_natural(Size::new(common::WIDTH, common::HEIGHT))
            .with_title("fairlightui - loudness");
    if let Some(frames) = frames {
        options = options.with_frames(frames);
    }

    let (tap, level) = snapshot(0.5);
    audio(tap);
    let meter = Meter { level: RefCell::new(level) };
    let window = if parented {
        fairlightui_baseview::open_nested_for_test(options, meter)
    } else {
        fairlightui_baseview::open(None::<&Never>, options, meter)
    };

    match window {
        Ok(window) => {
            let _ = window.run_until_closed();
        }
        Err(e) => {
            eprintln!("could not open: {e}");
            std::process::exit(1);
        }
    }
}

/// An uninhabited window type, so `None::<&Never>` picks the unparented path.
enum Never {}

impl raw_window_handle::HasWindowHandle for Never {
    fn window_handle(
        &self,
    ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
        match *self {}
    }
}
