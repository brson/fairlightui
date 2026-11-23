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

// The scene is shared with the tests rather than written twice.
#[path = "../tests/common/mod.rs"]
mod common;

use fairlightui_core::geom::Size;
use fairlightui_core::text::TextMeasure;

/// What the meter is showing. In the plugin this comes from `MeterState`.
struct Meter;

impl fairlightui_baseview::App for Meter {
    fn scheme(&mut self, _scheme: fairlightui_baseview::Scheme) {}

    fn scene(&self, t: f64, metrics: &mut dyn TextMeasure) -> fairlightui_core::scene::Scene {
        // Standing in for a reading: something that moves, so a live window
        // and a still frame are distinguishable.
        common::meter_scene(((t * 0.6).sin() * 0.5 + 0.5) as f32, metrics)
    }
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

    let window = if parented {
        fairlightui_baseview::open_nested_for_test(options, Meter)
    } else {
        fairlightui_baseview::open(None::<&Never>, options, Meter)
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
