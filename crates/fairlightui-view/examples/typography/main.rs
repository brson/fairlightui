//! Everything the toolkit does with text, as a document.
//!
//!     cargo run --release -p fairlightui-view --example typography
//!     cargo run --release -p fairlightui-view --example typography -- --png /tmp/t.png
//!
//! `typography.fui` is the whole of what is drawn. This hosts it and answers
//! the one question a document cannot: how the shaper laid out the WRAPPING
//! page's paragraph. After each frame it finds the paragraph the document
//! drew, by its id, measures that very text -- its own lines, the narrowest it
//! can go and the widest it wants -- and writes the answers into the
//! document's `para_*` slots, drawing the frame again if they changed. So the
//! numbers are always about what is on screen, and nothing about the
//! paragraph's font, width, alignment or cap is said twice.
//!
//! `TYPO_PAGE=2` picks the starting page, `TYPO_WEIGHT=650` the specimen's
//! weight, `TYPO_WIDTH=0.3` the paragraph's width (0 to 1), `TYPO_ALIGN=1` its
//! alignment and `TYPO_LINES=1` its cap (all lines, 3, 1), so `--png` can
//! capture any state without a display. The document is reloaded when it is
//! saved, and keeps its settings.

use std::cell::RefCell;
use std::path::PathBuf;
use std::time::SystemTime;

use fairlightui_core::display::Cmd;
use fairlightui_core::node::Id;
use fairlightui_core::text::{Available, TextMeasure, TextSpec};
use fairlightui_core::ui::Action;
use fairlightui_lang::{Document, Hosted, Model, Value};

const PAGES: usize = 4;
const ALIGNS: usize = 3;
const CAPS: usize = 3;

struct Typography {
    path: PathBuf,
    hosted: RefCell<Hosted>,
    /// When each file the document was read from was last saved.
    stamp: RefCell<Vec<Option<SystemTime>>>,
}

impl Typography {
    fn new(path: PathBuf) -> Typography {
        let mut doc = Document::open(&path).unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(1);
        });
        start_from_env(&mut doc.model);
        let stamp = RefCell::new(doc.stamp());
        Typography { path, hosted: RefCell::new(Hosted::new(doc)), stamp }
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
                    // The paragraph is the document's text, not a setting.
                    if name != "paragraph" && doc.model.get(name).is_some() {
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

/// The starting state the environment asks for, written over the document's.
fn start_from_env(model: &mut Model) {
    let env = |k: &str| std::env::var(k).ok();
    let index = |k: &str, n: usize| env(k).and_then(|v| v.parse::<usize>().ok()).filter(|i| *i < n);
    if let Some(i) = index("TYPO_PAGE", PAGES) {
        model.set("page", Value::num(i as f32));
    }
    if let Some(w) = env("TYPO_WEIGHT").and_then(|v| v.parse::<f32>().ok()) {
        model.set("weight", Value::num(((w - 100.0) / 800.0).clamp(0.0, 1.0)));
    }
    if let Some(w) = env("TYPO_WIDTH").and_then(|v| v.parse::<f32>().ok()) {
        model.set("width", Value::num(w.clamp(0.0, 1.0)));
    }
    if let Some(i) = index("TYPO_ALIGN", ALIGNS) {
        model.set("align", Value::num(i as f32));
    }
    if let Some(i) = index("TYPO_LINES", CAPS) {
        model.set("cap", Value::num(i as f32));
    }
}

/// What the shaper says about a paragraph laid out `width` wide.
struct Measure {
    lines: f32,
    w: f32,
    h: f32,
    /// The narrowest it can go: its longest unbreakable run.
    min: f32,
    /// The widest it wants: every line unbroken, and uncapped.
    max: f32,
}

impl Measure {
    fn of(spec: &TextSpec, width: f32, metrics: &mut dyn TextMeasure) -> Measure {
        let size = metrics.measure(spec, Available::Definite(width));
        let line_h = metrics.measure(&TextSpec::new("x", spec.font.clone()), Available::MaxContent).h;
        let min = metrics.measure(spec, Available::MinContent).w;
        let max = metrics.measure(&TextSpec { max_lines: None, ..spec.clone() }, Available::MaxContent).w;
        Measure { lines: (size.h / line_h).round(), w: size.w, h: size.h, min, max }
    }

    /// Write into the document's slots, saying whether anything changed.
    fn write(&self, model: &mut Model) -> bool {
        let mut changed = false;
        for (slot, v) in [
            ("para_lines", self.lines),
            ("para_w", self.w),
            ("para_h", self.h),
            ("para_min", self.min),
            ("para_max", self.max),
        ] {
            if model.get(slot).and_then(Value::as_num) != Some(v) {
                model.set(slot, Value::num(v));
                changed = true;
            }
        }
        changed
    }
}

impl fairlightui_view::App for Typography {
    fn scene(&self, t: f32, metrics: &mut dyn TextMeasure) -> fairlightui_io::Scene {
        self.reload_if_changed();
        let mut hosted = self.hosted.borrow_mut();
        let mut scene = hosted.frame(t, metrics);
        // Only the WRAPPING page draws the paragraph.
        let drawn = scene.display.cmds.iter().find_map(|c| match c {
            Cmd::Text { spec, rect, id: Some(id), .. } if *id == Id::new("paragraph") => Some((spec.clone(), rect.w)),
            _ => None,
        });
        if let Some((spec, width)) = drawn
            && Measure::of(&spec, width, metrics).write(&mut hosted.doc.model)
        {
            scene = hosted.frame(t, metrics);
        }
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
        "fairlightui typography"
    }
}

fn path() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/typography/typography.fui"))
}

fn main() {
    fairlightui_view::run(Typography::new(path()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::geom::Point;
    use fairlightui_core::interact::Event;
    use fairlightui_core::text::FixedMetrics;
    use fairlightui_core::ui::Ui;
    use fairlightui_view::App as _;

    fn num(t: &Typography, slot: &str) -> f32 {
        t.hosted.borrow().doc.model.get(slot).and_then(Value::as_num).unwrap()
    }

    fn on_page(page: usize) -> Typography {
        let t = Typography::new(path());
        t.hosted.borrow_mut().doc.model.set("page", Value::num(page as f32));
        t
    }

    fn click(t: &mut Typography, ui: &mut Ui, id: &str) {
        let mut m = FixedMetrics::default();
        let s = t.scene(0.0, &mut m);
        let e = s.display.semantics.iter().find(|e| e.id == Some(Id::new(id))).expect("the control is drawn");
        let p = Point::new(e.rect.x + e.rect.w / 2.0, e.rect.y + e.rect.h / 2.0);
        for ev in [Event::down(p, 0.0), Event::up(p, 0.05)] {
            let s = t.scene(0.0, &mut m);
            for a in ui.event(ev, &s.display) {
                t.apply(a);
            }
        }
    }

    #[test]
    fn every_page_draws_without_a_complaint() {
        let mut doc = Document::open_strict(path()).unwrap_or_else(|e| panic!("{e}"));
        for page in 0..PAGES {
            doc.model.set("page", Value::num(page as f32));
            for cap in 0..CAPS {
                doc.model.set("cap", Value::num(cap as f32));
                doc.scene(0.0, &mut FixedMetrics::default()).unwrap_or_else(|e| panic!("page {page}, cap {cap}: {e}"));
            }
        }
    }

    #[test]
    fn the_numbers_are_about_the_paragraph_on_screen() {
        let t = on_page(2);
        let s = t.scene(0.0, &mut FixedMetrics::default());
        let drawn = s
            .display
            .cmds
            .iter()
            .find_map(|c| match c {
                Cmd::Text { rect, id: Some(id), .. } if *id == Id::new("paragraph") => Some(*rect),
                _ => None,
            })
            .expect("the paragraph is drawn");
        assert_eq!(num(&t, "para_h"), drawn.h);
        assert!(num(&t, "para_lines") > 3.0, "uncapped, the paragraph is several lines");
        // It opens narrower than its longest word, which is the emergency
        // break the page is there to show.
        assert!(num(&t, "para_min") > drawn.w, "the box should open narrower than the long word");
        assert!(drawn.w < num(&t, "para_max"));
        // And they are what the document says.
        let said = s.display.cmds.iter().find_map(|c| match c {
            Cmd::Text { spec, .. } if spec.text.as_str().contains("Narrowest it goes") => Some(spec.text.to_string()),
            _ => None,
        });
        let lines = num(&t, "para_lines");
        assert!(said.expect("the numbers are shown").starts_with(&format!("{lines} lines, ")));
    }

    #[test]
    fn a_cap_on_lines_is_heard_by_the_numbers() {
        let mut t = on_page(2);
        let mut ui = Ui::new();
        click(&mut t, &mut ui, "cap[2]/hit");
        assert_eq!(num(&t, "cap"), 2.0);
        t.scene(0.0, &mut FixedMetrics::default());
        assert_eq!(num(&t, "para_lines"), 1.0);
        click(&mut t, &mut ui, "cap[1]/hit");
        t.scene(0.0, &mut FixedMetrics::default());
        assert_eq!(num(&t, "para_lines"), 3.0);
    }

    #[test]
    fn the_readout_keeps_its_width_as_it_changes() {
        let t = on_page(0);
        let readouts: Vec<String> = [0.0, 0.7, 1.9, 3.3]
            .iter()
            .map(|&time| {
                let s = t.scene(time, &mut FixedMetrics::default());
                s.display
                    .cmds
                    .iter()
                    .find_map(|c| match c {
                        Cmd::Text { spec, .. } if spec.text.as_str().ends_with(" dB") => Some(spec.text.to_string()),
                        _ => None,
                    })
                    .expect("the readout is drawn")
            })
            .collect();
        assert!(readouts.iter().all(|r| r.len() == "+012.3 dB".len()), "{readouts:?}");
        assert!(readouts.windows(2).any(|w| w[0] != w[1]), "it should be changing: {readouts:?}");
    }
}
