//! Every capability the toolkit has, on five pages, in one window.
//!
//!     cargo run --release -p fairlightui-view --example showcase
//!     cargo run --release -p fairlightui-view --example showcase -- --zoom 2
//!     cargo run --release -p fairlightui-view --example showcase -- --png /tmp/s.png
//!
//! `showcase.fui` is all of it but the signal. A waveform moving every frame
//! is computed, not drawn, so the document's own controller, [`Signal`],
//! writes 2048 samples of a stand-in signal into its `series` before each
//! frame, as the envelope the column series draws, and 256 of the same
//! signal into `wave`, as the path drawn beside it. The document reads them
//! like any other slot, and `DocumentApp` hosts it as it does any document.
//!
//! `SHOWCASE_PAGE=2` picks the starting page and `SHOWCASE_LAYERS=101010` the
//! shading switches, one character each, which is what lets `--png` capture
//! any state of it without a display: `SHOWCASE_LAYERS=100000` is the key light
//! and nothing else. The document is reloaded when it is saved, and keeps its
//! settings.

use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;

use fairlightui_lang::{Controller, Document, Hosted, Model, Scope, Value};
use fairlightui_view::document::DocumentApp;

const PAGES: usize = 5;

/// The shading switches, in the order `SHOWCASE_LAYERS` gives them.
const LAYERS: [&str; 6] = ["key", "amb", "spec", "relief", "ao", "bloom"];

/// Columns in the series and points on the path.
const SERIES: usize = 2048;
const POINTS: usize = 256;

/// Sample `i` of `n` of the stand-in signal at time `t`, 0 to 1 about 0.5.
///
/// Two sines under a half-sine envelope, so it has detail at every width and
/// falls to nothing at both ends.
fn sample(i: usize, n: usize, t: f64) -> f32 {
    let x = i as f32 / n as f32;
    let env = (x * std::f32::consts::PI).sin();
    // The phases in `f64`, which is what keeps the clock: in `f32` a day's
    // seconds step by eight milliseconds.
    let x64 = f64::from(x);
    let a = ((x64 * 220.0 + t).sin() * 0.6 + (x64 * 37.0 - t * 0.5).sin() * 0.4) as f32;
    0.5 + a * env * 0.45
}

/// The signal at time `t`: the series' columns, and the path through it.
fn signal(t: f64) -> (Value, Value) {
    // Each column spans the sample and its mirror about the centre line, so
    // the series reads as an envelope rather than a one-sided trace.
    let series: Arc<[Value]> = (0..SERIES)
        .map(|i| {
            let a = sample(i, SERIES, t);
            Value::Record(Arc::from([
                ("lo".to_string(), Value::num(a.min(1.0 - a))),
                ("hi".to_string(), Value::num(a.max(1.0 - a))),
            ]))
        })
        .collect();
    let mut wave = String::with_capacity(POINTS * 16);
    for i in 0..POINTS {
        let verb = if i == 0 { 'M' } else { 'L' };
        write!(wave, "{verb} {:.4},{:.4} ", i as f32 / (POINTS - 1) as f32, sample(i, POINTS, t)).expect("a string takes any write");
    }
    (Value::List(series), Value::Str(wave.trim_end().to_string().into()))
}

/// The Rust behind `showcase.fui`: the signal, written before each frame.
struct Signal;

impl Controller for Signal {
    fn start(&mut self, _: &mut Scope<'_>) {}

    fn frame(&mut self, scope: &mut Scope<'_>, t: f64) {
        let (series, wave) = signal(t);
        scope.set("series", series);
        scope.set("wave", wave);
    }

    /// The signal moves with the clock.
    fn ticking(&self) -> bool {
        true
    }
}

/// The starting state the environment asks for, written over the document's.
///
/// `var` is the environment, passed in so a test need not set the process's.
fn start_from_env(model: &mut Model, var: impl Fn(&str) -> Option<String>) {
    if let Some(page) = var("SHOWCASE_PAGE").and_then(|v| v.parse::<usize>().ok()).filter(|p| *p < PAGES) {
        model.set("page", Value::int(page as i64));
    }
    if let Some(mask) = var("SHOWCASE_LAYERS") {
        for (slot, c) in LAYERS.iter().zip(mask.chars()) {
            model.set(slot, Value::Bool(c != '0'));
        }
    }
}

/// The showcase, starting as the environment asks, and keeping its settings
/// when the document is saved.
fn showcase(path: PathBuf) -> DocumentApp {
    let mut doc = Document::open(&path).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1);
    });
    start_from_env(&mut doc.model, |k| std::env::var(k).ok());
    let mut hosted = Hosted::new(doc);
    hosted.control_root(|_| Box::new(Signal));
    DocumentApp::hosting(hosted).titled("fairlightui — showcase").carrying()
}

fn path() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/showcase/showcase.fui"))
}

fn main() {
    fairlightui_view::run(|_| showcase(path()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::display::Cmd;
    use fairlightui_core::text::FixedMetrics;
    use fairlightui_view::App as _;

    fn on_page(page: usize) -> DocumentApp {
        let mut s = showcase(path());
        s.hosted_mut().doc.model.set("page", Value::int(page as i64));
        s
    }

    #[test]
    fn every_page_draws_without_a_complaint() {
        let mut doc = Document::open_strict(path()).unwrap_or_else(|e| panic!("{e}"));
        for page in 0..PAGES {
            doc.model.set("page", Value::int(page as i64));
            let (series, wave) = signal(1.0);
            doc.model.set("series", series);
            doc.model.set("wave", wave);
            doc.scene(1.0, &mut FixedMetrics::default()).unwrap_or_else(|e| panic!("page {page}: {e}"));
        }
    }

    /// The column series and the path, as the first page drew them at `t`.
    fn waveform(s: &DocumentApp, t: f64) -> (usize, Vec<String>) {
        let scene = s.scene(t, &mut FixedMetrics::default());
        let columns = scene
            .display
            .cmds
            .iter()
            .find_map(|c| match c {
                Cmd::Columns { values, .. } => Some(values.len()),
                _ => None,
            })
            .expect("the series is drawn");
        let paths = scene
            .display
            .cmds
            .iter()
            .filter_map(|c| match c {
                Cmd::Path { cmds, .. } => Some(format!("{cmds:?}")),
                _ => None,
            })
            .collect();
        (columns, paths)
    }

    #[test]
    fn the_waveform_is_the_signal_and_moves_with_the_clock() {
        let s = on_page(0);
        let (columns, at_one) = waveform(&s, 1.0);
        assert!(columns > 1, "the series has the signal in it, not the flat line it opens on");
        let (_, at_two) = waveform(&s, 2.0);
        // The four shapes in PATHS hold still; the waveform beside the series
        // is the one that moves.
        let moved = at_one.iter().zip(&at_two).filter(|(a, b)| a != b).count();
        assert_eq!(moved, 1, "only the waveform's path should change");
    }

    #[test]
    fn the_environment_picks_the_page_and_the_switches() {
        let mut doc = Document::open(path()).unwrap_or_else(|e| panic!("{e}"));
        start_from_env(&mut doc.model, |k| match k {
            "SHOWCASE_PAGE" => Some("4".into()),
            "SHOWCASE_LAYERS" => Some("100000".into()),
            _ => None,
        });
        assert_eq!(doc.model.get("page").and_then(Value::as_num), Some(4.0));
        let on: Vec<bool> = LAYERS.iter().map(|s| doc.model.get(s).and_then(Value::as_bool).unwrap()).collect();
        assert_eq!(on, [true, false, false, false, false, false]);
        // Past the last page is no page, and is left alone.
        start_from_env(&mut doc.model, |k| (k == "SHOWCASE_PAGE").then(|| "9".into()));
        assert_eq!(doc.model.get("page").and_then(Value::as_num), Some(4.0));
    }
}
