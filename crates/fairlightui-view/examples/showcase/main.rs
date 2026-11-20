//! Every capability the toolkit has, on five pages, in one window.
//!
//!     cargo run --release -p fairlightui-view --example showcase
//!     cargo run --release -p fairlightui-view --example showcase -- --zoom 2
//!     cargo run --release -p fairlightui-view --example showcase -- --png /tmp/s.png
//!
//! `showcase.fui` is all of it but the signal. A waveform moving every frame
//! is computed, not drawn, so before each frame this writes 2048 samples of a
//! stand-in signal into the document's `series`, as the envelope the column
//! series draws, and 256 of the same signal into `wave`, as the path drawn
//! beside it. The document reads them like any other slot.
//!
//! `SHOWCASE_PAGE=2` picks the starting page and `SHOWCASE_LAYERS=101010` the
//! shading switches, one character each, which is what lets `--png` capture
//! any state of it without a display: `SHOWCASE_LAYERS=100000` is the key light
//! and nothing else. The document is reloaded when it is saved, and keeps its
//! settings.

use std::cell::RefCell;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use fairlightui_core::node::Id;
use fairlightui_core::text::TextMeasure;
use fairlightui_core::ui::Action;
use fairlightui_lang::{Document, Hosted, Model, Value};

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

/// Write the signal at time `t` into the document's model.
fn signal(model: &mut Model, t: f64) {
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
    model.set("series", Value::List(series));

    let mut wave = String::with_capacity(POINTS * 16);
    for i in 0..POINTS {
        let verb = if i == 0 { 'M' } else { 'L' };
        write!(wave, "{verb} {:.4},{:.4} ", i as f32 / (POINTS - 1) as f32, sample(i, POINTS, t)).expect("a string takes any write");
    }
    model.set("wave", Value::Str(wave.trim_end().to_string().into()));
}

/// The starting state the environment asks for, written over the document's.
///
/// `var` is the environment, passed in so a test need not set the process's.
fn start_from_env(model: &mut Model, var: impl Fn(&str) -> Option<String>) {
    if let Some(page) = var("SHOWCASE_PAGE").and_then(|v| v.parse::<usize>().ok()).filter(|p| *p < PAGES) {
        model.set("page", Value::num(page as f32));
    }
    if let Some(mask) = var("SHOWCASE_LAYERS") {
        for (slot, c) in LAYERS.iter().zip(mask.chars()) {
            model.set(slot, Value::Bool(c != '0'));
        }
    }
}

struct Showcase {
    path: PathBuf,
    hosted: RefCell<Hosted>,
    /// When each file the document was read from was last saved.
    stamp: RefCell<Vec<Option<SystemTime>>>,
}

impl Showcase {
    fn new(path: PathBuf) -> Showcase {
        let mut doc = Document::open(&path).unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(1);
        });
        start_from_env(&mut doc.model, |k| std::env::var(k).ok());
        let stamp = RefCell::new(doc.stamp());
        Showcase { path, hosted: RefCell::new(Hosted::new(doc)), stamp }
    }

    /// Reparse if the document was saved, keeping the settings.
    fn reload_if_changed(&self) {
        let now = self.hosted.borrow().doc.stamp();
        if now == *self.stamp.borrow() {
            return;
        }
        *self.stamp.borrow_mut() = now;
        match Document::open(&self.path) {
            Ok(mut doc) => {
                *self.stamp.borrow_mut() = doc.stamp();
                let mut hosted = self.hosted.borrow_mut();
                let old = &hosted.doc.model;
                for name in old.names() {
                    if doc.model.get(name).is_some() {
                        doc.model.set(name, old.get(name).expect("named by the model").clone());
                    }
                }
                match hosted.reload(doc) {
                    Ok(()) => eprintln!("{}: reloaded", self.path.display()),
                    Err(e) => eprintln!("{}: changed, and will not draw in this scheme\n{e}", self.path.display()),
                }
            }
            Err(e) => eprintln!("{}: changed, and will not parse\n{e}", self.path.display()),
        }
    }
}

impl fairlightui_view::App for Showcase {
    fn scene(&self, t: f64, metrics: &mut dyn TextMeasure) -> fairlightui_io::Scene {
        self.reload_if_changed();
        let mut hosted = self.hosted.borrow_mut();
        signal(&mut hosted.doc.model, t);
        let scene = hosted.frame(t, metrics);
        for w in hosted.doc.take_warnings() {
            eprint!("{w}");
        }
        scene
    }

    fn apply(&mut self, action: Action) {
        self.hosted.borrow_mut().apply(action);
    }

    fn pointer(&mut self, hover: Option<Id>, pressed: Option<Id>) {
        self.hosted.borrow().doc.pointer(hover, pressed);
    }

    fn scheme(&mut self, scheme: fairlightui_view::Scheme) {
        if let Err(e) = self.hosted.borrow_mut().doc.set_scheme(scheme) {
            eprintln!("{}: will not draw {scheme}\n{e}", self.path.display());
        }
    }

    fn title(&self) -> &str {
        "fairlightui — showcase"
    }
}

fn path() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/showcase/showcase.fui"))
}

fn main() {
    fairlightui_view::run(Showcase::new(path()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::display::Cmd;
    use fairlightui_core::text::FixedMetrics;
    use fairlightui_view::App as _;

    fn on_page(page: usize) -> Showcase {
        let s = Showcase::new(path());
        s.hosted.borrow_mut().doc.model.set("page", Value::num(page as f32));
        s
    }

    #[test]
    fn every_page_draws_without_a_complaint() {
        let mut doc = Document::open_strict(path()).unwrap_or_else(|e| panic!("{e}"));
        for page in 0..PAGES {
            doc.model.set("page", Value::num(page as f32));
            signal(&mut doc.model, 1.0);
            doc.scene(1.0, &mut FixedMetrics::default()).unwrap_or_else(|e| panic!("page {page}: {e}"));
        }
    }

    /// The column series and the path, as the first page drew them at `t`.
    fn waveform(s: &Showcase, t: f64) -> (usize, Vec<String>) {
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
