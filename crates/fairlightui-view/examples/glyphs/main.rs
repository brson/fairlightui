//! The two bundled glyph libraries: Lucide's icons and Twemoji's emoji.
//!
//!     cargo run --release -p fairlightui-view --example glyphs
//!     cargo run --release -p fairlightui-view --example glyphs -- --png /tmp/g.png
//!
//! `glyphs.fui` is all of what is drawn. A document cannot list a library,
//! so the document's own controller reads which tab, page and pick its
//! controls have chosen and writes back the page on show -- seventy names,
//! or seventy emoji and their code points -- with how many there are, which
//! page this is, and the picked one's name and what it is made of: when it
//! starts, and after each intent.
//!
//! `GLYPHS_TAB=emoji`, `GLYPHS_PAGE=3`, `GLYPHS_PICK=rocket` (an icon's name,
//! or an emoji's code point in hex) and `GLYPHS_FINISH=2` choose the starting
//! state, which is what lets `--png` capture any of it without a display. The
//! document is reloaded when it is saved, and keeps its settings.

use std::path::PathBuf;
use std::sync::Arc;

use fairlightui_core::ui::Action;
use fairlightui_lang::{Controller, Document, Hosted, Scope, Value};
use fairlightui_view::document::DocumentApp;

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
    fn show(&self, model: &mut Scope<'_>) {
        let tab = num(model, "tab") as usize;
        let pages = self.pages(tab);
        let at = list(model, "at")[tab].as_num().expect("a page position is a number");
        let page = ((at * (pages - 1) as f32).round() as usize).min(pages - 1);
        let first = page * PER_PAGE;
        let on_page = (self.len(tab) - first).min(PER_PAGE);
        let pick = (list(model, "pick")[tab].as_num().expect("a pick is a number") as usize).min(self.len(tab) - 1);

        model.set("count", Value::int(self.len(tab) as i64));
        model.set("pages", Value::int(pages as i64));
        model.set("page", Value::int(page as i64));
        model.set("first", Value::int(first as i64));
        model.set("on_page", Value::int(on_page as i64));
        model.set("items", Value::List((first..first + on_page).map(|i| self.item(tab, i)).collect()));
        let picked = self.item(tab, pick);
        for (slot, field) in [("picked_name", "name"), ("picked_char", "char"), ("picked_label", "label")] {
            model.set(slot, picked.field(field).expect("an item has all three"));
        }
        model.set("detail", Value::Str(self.detail(tab, pick).into()));
    }

    /// The starting state the environment asks for, written over the
    /// document's. `var` is the environment, passed in for a test's sake.
    fn start(&self, model: &mut Scope<'_>, var: impl Fn(&str) -> Option<String>) {
        let tab = usize::from(var("GLYPHS_TAB").as_deref() == Some("emoji"));
        model.set("tab", Value::int(tab as i64));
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
            model.set("finish", Value::int(f as i64));
        }
        let at = |t: usize| Value::num(page[t] as f32 / (self.pages(t) - 1).max(1) as f32);
        model.set("at", Value::List(Arc::from([at(0), at(1)])));
        model.set("pick", Value::List(Arc::from([Value::int(pick[0] as i64), Value::int(pick[1] as i64)])));
    }
}

fn num(model: &Scope<'_>, slot: &str) -> f32 {
    model.get(slot).as_num().unwrap_or_else(|| panic!("`{slot}` is a number"))
}

fn list(model: &Scope<'_>, slot: &str) -> Arc<[Value]> {
    match model.get(slot) {
        Value::List(xs) => xs.clone(),
        _ => panic!("`{slot}` is a list"),
    }
}

fn record<const N: usize>(fields: [(&str, Value); N]) -> Value {
    Value::Record(fields.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
}

/// The environment, which says what to start on: `std::env::var`, or a
/// test's.
type Env = Box<dyn Fn(&str) -> Option<String>>;

/// The document's own controller: the libraries, and the starting state the
/// environment asks for, which only its first start writes, so a reload
/// keeps the place.
struct Shown {
    libraries: Libraries,
    var: Option<Env>,
}

impl Controller for Shown {
    fn start(&mut self, scope: &mut Scope<'_>) {
        if let Some(var) = self.var.take() {
            self.libraries.start(scope, var);
        }
        self.libraries.show(scope);
    }

    fn apply(&mut self, scope: &mut Scope<'_>, _action: Action) {
        self.libraries.show(scope);
    }
}

/// `doc` with the libraries behind it, starting as `var`, the environment,
/// says.
fn glyphs(doc: Document, var: impl Fn(&str) -> Option<String> + 'static) -> DocumentApp {
    let mut var: Option<Env> = Some(Box::new(var));
    let mut hosted = Hosted::new(doc);
    hosted.control_root(move |_| Box::new(Shown { libraries: Libraries::new(), var: var.take() }));
    DocumentApp::hosting(hosted).titled("fairlightui glyphs").carrying()
}

fn open(path: PathBuf) -> Document {
    Document::open(&path).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(1);
    })
}

fn path() -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/glyphs/glyphs.fui"))
}

fn main() {
    fairlightui_view::run(|_| glyphs(open(path()), |k| std::env::var(k).ok()));
}

#[cfg(test)]
mod tests {
    use super::*;
    // The router has no fit, so the window's pixels are the scene's.
    use fairlightui_core::window::DevicePoint;
    use fairlightui_core::interact::Event;
    use fairlightui_core::node::Id;
    use fairlightui_lang::Model;
    use fairlightui_core::ui::Ui;
    use fairlightui_view::App as _;

    type Glyphs = DocumentApp;

    fn opened() -> Glyphs {
        glyphs(open(path()), |_| None)
    }

    fn frame(g: &Glyphs) -> fairlightui_core::scene::Scene {
        g.scene(0.0, &mut fairlightui_text::bundled::shaper())
    }

    fn model(g: &Glyphs) -> std::cell::Ref<'_, Model> {
        std::cell::Ref::map(g.hosted(), |h| &h.doc.model)
    }

    fn num_of(g: &Glyphs, slot: &str) -> f32 {
        model(g).get(slot).and_then(Value::as_num).unwrap_or_else(|| panic!("`{slot}` is a number"))
    }

    fn text_of(g: &Glyphs, slot: &str) -> String {
        match model(g).get(slot) {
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
        let p = DevicePoint::new(r.x + r.w / 2.0, r.y + r.h / 2.0);
        gesture(g, ui, &[Event::down(p, 0.0), Event::up(p, 0.1)]);
    }

    /// Every tab and finish draws without a complaint, and the document is
    /// complete: everything in it has a type known at load, and the libraries
    /// write `items` the type it says.
    #[test]
    fn every_tab_and_finish_draws_without_a_complaint() {
        for tab in ["icons", "emoji"] {
            for finish in 0..FINISHES {
                let doc = Document::open_complete(path()).unwrap_or_else(|e| panic!("{e}"));
                let g = glyphs(doc, move |k| match k {
                    "GLYPHS_TAB" => Some(tab.into()),
                    "GLYPHS_FINISH" => Some(finish.to_string()),
                    _ => None,
                });
                frame(&g);
                assert_eq!(g.hosted().error(), None, "tab {tab}, finish {finish}");
                assert_eq!(num_of(&g, "finish"), finish as f32);
            }
        }
    }

    /// Nothing in it moves, so it asks for a frame only to see whether the
    /// file was saved, not at every refresh.
    #[test]
    fn standing_still_it_waits() {
        let g = opened();
        frame(&g);
        assert!(matches!(g.next_frame(0.0), fairlightui_view::NextFrame::After(_)));
    }

    #[test]
    fn the_page_slider_stops_on_pages_from_the_first_to_the_last() {
        let mut g = opened();
        let track = rect_of(&g, Id::new("page/hit"));
        assert!(track.w > 100.0, "the page slider's travel is {}px wide", track.w);
        let y = track.y + track.h / 2.0;
        let mut ui = Ui::new();

        // A third of the way along is a page, not a third of one.
        let (from, third) = (DevicePoint::new(track.x, y), DevicePoint::new(track.x + track.w / 3.0, y));
        gesture(&mut g, &mut ui, &[Event::down(from, 0.0), Event::moved(third, 0.1), Event::up(third, 0.2)]);
        frame(&g);
        let pages = num_of(&g, "pages");
        let at = match model(&g).get("at") {
            Some(Value::List(at)) => at[0].as_num().unwrap(),
            other => panic!("`at` holds {other:?}"),
        };
        assert_eq!(at * (pages - 1.0), (at * (pages - 1.0)).round(), "the slider rests between pages, at {at}");

        let to = DevicePoint::new(track.x + track.w, y);
        gesture(&mut g, &mut ui, &[Event::down(third, 0.3), Event::moved(to, 0.4), Event::up(to, 0.5)]);
        frame(&g);
        assert_eq!(num_of(&g, "page"), pages - 1.0);
    }

    #[test]
    fn prev_and_next_turn_the_page_and_stop_at_the_ends() {
        let mut g = opened();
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
        let mut g = opened();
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
        let g = glyphs(open(path()), |k| match k {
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
