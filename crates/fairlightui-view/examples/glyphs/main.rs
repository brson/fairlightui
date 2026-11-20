//! The two bundled glyph libraries: Lucide's icons and Twemoji's emoji.
//!
//!     cargo run --release -p fairlightui-view --example glyphs
//!     cargo run --release -p fairlightui-view --example glyphs -- --png /tmp/g.png
//!
//! `glyphs.fui` is all of what is drawn. A document cannot list a library,
//! so before each frame this reads which tab, page and pick the document's
//! controls have chosen and writes back the page on show -- seventy names, or
//! seventy emoji and their code points -- with how many there are, which page
//! this is, and the picked one's name and what it is made of.
//!
//! `GLYPHS_TAB=emoji`, `GLYPHS_PAGE=3`, `GLYPHS_PICK=rocket` (an icon's name,
//! or an emoji's code point in hex) and `GLYPHS_FINISH=2` choose the starting
//! state, which is what lets `--png` capture any of it without a display. The
//! document is reloaded when it is saved, and keeps its settings.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use fairlightui_core::node::Id;
use fairlightui_core::text::TextMeasure;
use fairlightui_core::ui::Action;
use fairlightui_lang::{Document, Hosted, Model, Value};

const PER_PAGE: usize = 70;
const FINISHES: usize = 4;

/// What the two tabs list.
struct Libraries {
    /// Every colour emoji the face maps, in code point order.
    emoji: Vec<char>,
}

impl Libraries {
    fn new() -> Libraries {
        let font = fairlightui_text::bundled::emoji();
        let tables = fairlightui_text::bundled::emoji_tables();
        // Only the colour glyphs: the face also maps the digits, `#`, the
        // joiner and the selectors, which are pieces of sequences rather than
        // pictures of their own.
        let emoji = font.mappings().into_iter().filter(|(_, g)| tables.layers(*g).is_some()).map(|(c, _)| c).collect();
        Libraries { emoji }
    }

    fn len(&self, tab: usize) -> usize {
        match tab {
            0 => fairlightui_icons::all().len(),
            _ => self.emoji.len(),
        }
    }

    fn pages(&self, tab: usize) -> usize {
        self.len(tab).div_ceil(PER_PAGE)
    }

    /// Item `i` of a tab, as the document draws one: `{ name, char, label }`.
    fn item(&self, tab: usize, i: usize) -> Value {
        let (name, ch, label) = match tab {
            0 => {
                let name = fairlightui_icons::all()[i].name;
                (name.to_string(), String::new(), name.to_string())
            }
            _ => {
                let c = self.emoji[i];
                (String::new(), c.to_string(), format!("U+{:04X}", c as u32))
            }
        };
        record([("name", Value::Str(name.into())), ("char", Value::Str(ch.into())), ("label", Value::Str(label.into()))])
    }

    /// What item `i` of a tab is made of.
    fn detail(&self, tab: usize, i: usize) -> String {
        match tab {
            0 => {
                let icon = &fairlightui_icons::all()[i];
                let cmds = icon.stroke.len() + icon.fill.as_ref().map_or(0, |f| f.len());
                format!("{cmds} path commands{}", if icon.fill.is_some() { ", some filled" } else { "" })
            }
            _ => {
                let gid = fairlightui_text::bundled::emoji().glyph_for(self.emoji[i]).expect("listed from the charmap");
                let layers = fairlightui_text::bundled::emoji_tables().layers(gid).map_or(0, <[_]>::len);
                format!("{layers} colour layers")
            }
        }
    }

    /// Where item `name` is in a tab: an icon's name, or an emoji's code
    /// point in hex.
    fn find(&self, tab: usize, name: &str) -> Option<usize> {
        match tab {
            0 => fairlightui_icons::all().iter().position(|i| i.name == name),
            _ => u32::from_str_radix(name, 16).ok().and_then(char::from_u32).and_then(|c| self.emoji.iter().position(|e| *e == c)),
        }
    }

    /// Read the tab, page and pick the controls chose, and write the page on
    /// show and the picked item.
    fn show(&self, model: &mut Model) {
        let tab = num(model, "tab") as usize;
        let pages = self.pages(tab);
        let at = list(model, "at")[tab].as_num().expect("a page position is a number");
        let page = ((at * (pages - 1) as f32).round() as usize).min(pages - 1);
        let first = page * PER_PAGE;
        let on_page = (self.len(tab) - first).min(PER_PAGE);
        let pick = (list(model, "pick")[tab].as_num().expect("a pick is a number") as usize).min(self.len(tab) - 1);

        model.set("count", Value::num(self.len(tab) as f32));
        model.set("pages", Value::num(pages as f32));
        model.set("page", Value::num(page as f32));
        model.set("first", Value::num(first as f32));
        model.set("on_page", Value::num(on_page as f32));
        model.set("items", Value::List((first..first + on_page).map(|i| self.item(tab, i)).collect()));
        let picked = self.item(tab, pick);
        for (slot, field) in [("picked_name", "name"), ("picked_char", "char"), ("picked_label", "label")] {
            model.set(slot, picked.field(field).expect("an item has all three"));
        }
        model.set("detail", Value::Str(self.detail(tab, pick).into()));
    }

    /// The starting state the environment asks for, written over the
    /// document's. `var` is the environment, passed in for a test's sake.
    fn start(&self, model: &mut Model, var: impl Fn(&str) -> Option<String>) {
        let tab = usize::from(var("GLYPHS_TAB").as_deref() == Some("emoji"));
        model.set("tab", Value::num(tab as f32));
        let mut pick = [self.find(0, "audio-waveform").unwrap_or(0), 0];
        let mut page = [0, 0];
        if let Some(name) = var("GLYPHS_PICK") {
            let found = self.find(tab, &name).unwrap_or_else(|| panic!("GLYPHS_PICK: nothing called {name:?} here"));
            pick[tab] = found;
            page[tab] = found / PER_PAGE;
        }
        if let Some(p) = var("GLYPHS_PAGE").and_then(|v| v.parse::<usize>().ok()) {
            page[tab] = p.min(self.pages(tab) - 1);
        }
        if let Some(f) = var("GLYPHS_FINISH").and_then(|v| v.parse::<usize>().ok()).filter(|f| *f < FINISHES) {
            model.set("finish", Value::num(f as f32));
        }
        let at = |t: usize| Value::num(page[t] as f32 / (self.pages(t) - 1).max(1) as f32);
        model.set("at", Value::List(Arc::from([at(0), at(1)])));
        model.set("pick", Value::List(Arc::from([Value::num(pick[0] as f32), Value::num(pick[1] as f32)])));
    }
}

fn num(model: &Model, slot: &str) -> f32 {
    model.get(slot).and_then(Value::as_num).unwrap_or_else(|| panic!("`{slot}` is a number"))
}

fn list(model: &Model, slot: &str) -> Arc<[Value]> {
    match model.get(slot) {
        Some(Value::List(xs)) => xs.clone(),
        _ => panic!("`{slot}` is a list"),
    }
}

fn record<const N: usize>(fields: [(&str, Value); N]) -> Value {
    Value::Record(fields.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

struct Glyphs {
    path: PathBuf,
    libraries: Libraries,
    hosted: RefCell<Hosted>,
    /// When each file the document was read from was last saved.
    stamp: RefCell<Vec<Option<SystemTime>>>,
}

impl Glyphs {
    fn new(path: PathBuf, var: impl Fn(&str) -> Option<String>) -> Glyphs {
        let mut doc = Document::open(&path).unwrap_or_else(|e| {
            eprintln!("{e}");
            std::process::exit(1);
        });
        let libraries = Libraries::new();
        libraries.start(&mut doc.model, var);
        let stamp = RefCell::new(doc.stamp());
        Glyphs { path, libraries, hosted: RefCell::new(Hosted::new(doc)), stamp }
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

impl fairlightui_view::App for Glyphs {
    fn scene(&self, t: f64, metrics: &mut dyn TextMeasure) -> fairlightui_io::Scene {
        self.reload_if_changed();
        let mut hosted = self.hosted.borrow_mut();
        self.libraries.show(&mut hosted.doc.model);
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
        "fairlightui glyphs"
    }
}

fn path() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/glyphs/glyphs.fui"))
}

fn main() {
    fairlightui_view::run(Glyphs::new(path(), |k| std::env::var(k).ok()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use fairlightui_core::geom::Point;
    use fairlightui_core::interact::Event;
    use fairlightui_core::ui::Ui;
    use fairlightui_view::App as _;

    fn glyphs() -> Glyphs {
        Glyphs::new(path(), |_| None)
    }

    fn frame(g: &Glyphs) -> fairlightui_io::Scene {
        g.scene(0.0, &mut fairlightui_text::bundled::shaper())
    }

    fn num_of(g: &Glyphs, slot: &str) -> f32 {
        num(&g.hosted.borrow().doc.model, slot)
    }

    fn text_of(g: &Glyphs, slot: &str) -> String {
        match g.hosted.borrow().doc.model.get(slot) {
            Some(Value::Str(s)) => s.as_str().to_string(),
            other => panic!("`{slot}` holds {other:?}"),
        }
    }

    fn rect_of(g: &Glyphs, id: Id) -> fairlightui_core::geom::Rect {
        let s = frame(g);
        s.display.semantics.iter().find(|e| e.id == Some(id)).unwrap_or_else(|| panic!("{id:?} is not drawn")).rect
    }

    /// Run events through the real router, drawing a frame before each.
    fn gesture(g: &mut Glyphs, ui: &mut Ui, events: &[Event]) {
        for ev in events {
            let s = frame(g);
            for a in ui.event(*ev, &s.display) {
                g.apply(a);
            }
        }
    }

    fn click(g: &mut Glyphs, ui: &mut Ui, id: Id) {
        let r = rect_of(g, id);
        let p = Point::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
        gesture(g, ui, &[Event::down(p, 0.0), Event::up(p, 0.1)]);
    }

    #[test]
    fn every_tab_and_finish_draws_without_a_complaint() {
        let mut doc = Document::open_strict(path()).unwrap_or_else(|e| panic!("{e}"));
        let libraries = Libraries::new();
        libraries.start(&mut doc.model, |_| None);
        for tab in [0.0, 1.0] {
            for finish in 0..FINISHES {
                doc.model.set("tab", Value::num(tab));
                doc.model.set("finish", Value::num(finish as f32));
                libraries.show(&mut doc.model);
                doc.scene(0.0, &mut fairlightui_text::bundled::shaper()).unwrap_or_else(|e| panic!("tab {tab}, finish {finish}: {e}"));
            }
        }
    }

    #[test]
    fn the_page_slider_stops_on_pages_from_the_first_to_the_last() {
        let mut g = glyphs();
        let track = rect_of(&g, Id::new("page/hit"));
        assert!(track.w > 100.0, "the page slider's travel is {}px wide", track.w);
        let y = track.y + track.h / 2.0;
        let mut ui = Ui::new();

        // A third of the way along is a page, not a third of one.
        let (from, third) = (Point::new(track.x, y), Point::new(track.x + track.w / 3.0, y));
        gesture(&mut g, &mut ui, &[Event::down(from, 0.0), Event::moved(third, 0.1), Event::up(third, 0.2)]);
        frame(&g);
        let pages = num_of(&g, "pages");
        let at = list(&g.hosted.borrow().doc.model, "at")[0].as_num().unwrap();
        assert_eq!(at * (pages - 1.0), (at * (pages - 1.0)).round(), "the slider rests between pages, at {at}");

        let to = Point::new(track.x + track.w, y);
        gesture(&mut g, &mut ui, &[Event::down(third, 0.3), Event::moved(to, 0.4), Event::up(to, 0.5)]);
        frame(&g);
        assert_eq!(num_of(&g, "page"), pages - 1.0);
    }

    #[test]
    fn prev_and_next_turn_the_page_and_stop_at_the_ends() {
        let mut g = glyphs();
        let mut ui = Ui::new();
        frame(&g);
        click(&mut g, &mut ui, Id::new("prev/hit"));
        frame(&g);
        assert_eq!(num_of(&g, "page"), 0.0, "PREV on the first page stays there");
        click(&mut g, &mut ui, Id::new("next/hit"));
        click(&mut g, &mut ui, Id::new("next/hit"));
        frame(&g);
        assert_eq!(num_of(&g, "page"), 2.0);
        assert_eq!(num_of(&g, "first"), 140.0);
    }

    #[test]
    fn clicking_a_cell_picks_its_glyph_and_each_tab_keeps_its_place() {
        let mut g = glyphs();
        let mut ui = Ui::new();
        frame(&g);
        click(&mut g, &mut ui, Id::new("next/hit"));
        click(&mut g, &mut ui, Id::new("cell").indexed(5));
        frame(&g);
        assert_eq!(text_of(&g, "picked_name"), fairlightui_icons::all()[75].name);

        click(&mut g, &mut ui, Id::new("tab[1]/hit"));
        frame(&g);
        assert_eq!(num_of(&g, "page"), 0.0, "the emoji tab starts on its own first page");
        assert!(text_of(&g, "picked_label").starts_with("U+"), "the emoji tab picks an emoji");

        click(&mut g, &mut ui, Id::new("tab[0]/hit"));
        frame(&g);
        assert_eq!(num_of(&g, "page"), 1.0, "back on the icons, the page that was left");
    }

    #[test]
    fn the_environment_picks_the_tab_the_glyph_and_its_page() {
        let g = Glyphs::new(path(), |k| match k {
            "GLYPHS_TAB" => Some("emoji".into()),
            "GLYPHS_PICK" => Some("1f680".into()),
            "GLYPHS_FINISH" => Some("2".into()),
            _ => None,
        });
        frame(&g);
        assert_eq!(num_of(&g, "tab"), 1.0);
        assert_eq!(num_of(&g, "finish"), 2.0);
        assert_eq!(text_of(&g, "picked_label"), "U+1F680");
    }
}
