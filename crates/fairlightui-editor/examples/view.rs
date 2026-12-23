//! An editor of a long file: the lines in view, a gutter and a
//! scrollbar, carets, selections and the system's clipboard.
//!
//!     cargo run --release -p fairlightui-editor --example view
//!     EDITOR_FILE=src/lib.rs cargo run --release -p fairlightui-editor --example view
//!     cargo run --release -p fairlightui-editor --example view -- --png /tmp/view.png
//!
//! With no `EDITOR_FILE` it shows a million lines of this workspace's own
//! code, repeated. `EDITOR_LINE=500000` starts it at a line, so `--png` can
//! show the middle of the file. A `.fui` file is coloured by the language's
//! own highlighter, on a thread of its own as it is edited.

use std::cell::RefCell;
use std::ops::Range;

use fairlightui_buffer::{Buffer, Rope};
use fairlightui_core::prelude::*;
use fairlightui_core::ui::{Clipboard, LocalClipboard};
use fairlightui_editor::{Colourer, Colouring, Colours, Look, View};
use fairlightui_host::{App, Message, NextFrame, Scheme};
use fairlightui_lang::highlight::{Class, highlight};

const SOURCE: &str = include_str!("../../fairlightui-core/src/ui.rs");
const LINES: usize = 1_000_000;

/// A million lines of code, from `SOURCE` over and over.
fn million() -> String {
    let lines: Vec<&str> = SOURCE.lines().collect();
    let mut out = String::new();
    for i in 0..LINES {
        out.push_str(lines[i % lines.len()]);
        out.push('\n');
    }
    out
}

/// The system's clipboard, where there is one to reach.
struct System(arboard::Clipboard);

impl Clipboard for System {
    fn get(&mut self) -> Option<String> {
        self.0.get_text().ok()
    }

    fn set(&mut self, text: &str) {
        if let Err(e) = self.0.set_text(text) {
            eprintln!("the clipboard: {e}");
        }
    }
}

/// `.fui`, coloured by its classes.
struct Fui;

impl Colouring for Fui {
    fn colour(&self, text: &Rope) -> Vec<(Range<usize>, Color)> {
        let src = text.to_string();
        highlight(&src)
            .into_iter()
            .map(|h| {
                let color = match h.class {
                    Class::Comment => Color::hex(0x7a7a88),
                    Class::String => Color::hex(0xa8d08a),
                    Class::Interpolation => Color::hex(0xe0c080),
                    Class::Number | Class::Unit | Class::Constant | Class::Color => Color::hex(0xe0a070),
                    Class::Keyword => Color::hex(0xc896e0),
                    Class::Element => Color::hex(0x78b4f0),
                    Class::Property => Color::hex(0x80d0d0),
                    Class::Function | Class::Builtin => Color::hex(0xf0d878),
                };
                (h.span, color)
            })
            .collect()
    }
}

struct Viewer {
    clipboard: Box<dyn Clipboard>,
    /// The text, until the view is made.
    text: RefCell<Option<Buffer>>,
    /// Made with the first scene, which is when there are metrics to
    /// measure its font by.
    view: RefCell<Option<View>>,
    size: Size,
    line: Option<usize>,
    /// What colours the text as it is edited, until the view is made.
    colourer: RefCell<Option<Colourer>>,
}

impl App for Viewer {
    fn scene(&self, _t: f64, metrics: &mut dyn TextMeasure) -> Scene {
        let mut view = self.view.borrow_mut();
        let view = view.get_or_insert_with(|| {
            let look = Look::new(Font::new(13.0).face(Face::Mono), metrics);
            let mut view = View::new(self.text.take().expect("the text, once"), look, Id::new("code"));
            view.resize(self.size);
            if let Some(line) = self.line {
                view.scroll_by(line.saturating_sub(1) as f64 * f64::from(view.look().line));
            }
            // Coloured here once, so the first frame is: a `.fui` file is
            // small enough not to keep it waiting long.
            if let Some(colourer) = self.colourer.take() {
                view.set_colours(Colours::of(&Fui, view.buffer()));
                view.colour_by(colourer);
            }
            view
        });
        let mut b = Builder::new();
        let tree = b.build(Node::new(Style::stack().fill()), |b| view.build(b));
        let layout = layout::solve(tree, self.size, metrics);
        Scene::new(display::flatten(tree, &layout), MaterialTable::new(), Lighting::STUDIO)
    }

    fn apply(&mut self, action: Action) {
        if let Some(view) = self.view.get_mut() {
            view.apply(&action, &mut *self.clipboard);
        }
    }

    fn message(&mut self, message: Message) -> bool {
        let colours = message.downcast::<Colours>().expect("only colours are sent");
        let view = self.view.get_mut().as_mut().expect("asked for colours by the view");
        view.set_colours(*colours);
        true
    }

    fn scheme(&mut self, _scheme: Scheme) {}

    fn text_scale(&mut self, _scale: f32) {}

    fn window(&mut self, window: Option<Size>) {
        self.size = window.unwrap_or(Size::new(900.0, 600.0));
        if let Some(view) = self.view.get_mut() {
            view.resize(self.size);
        }
    }

    fn next_frame(&self, _t: f64) -> NextFrame {
        NextFrame::Idle
    }

    fn title(&self) -> &str {
        "code editor"
    }
}

fn main() {
    let text = match std::env::var("EDITOR_FILE") {
        Ok(path) => std::fs::read_to_string(&path).unwrap_or_else(|e| {
            eprintln!("{path}: {e}");
            std::process::exit(1);
        }),
        Err(_) => million(),
    };
    let line = std::env::var("EDITOR_LINE").ok().and_then(|v| v.parse().ok());
    let fui = std::env::var("EDITOR_FILE").is_ok_and(|p| p.ends_with(".fui"));
    let text = Buffer::new(&text);
    fairlightui_desktop::run(move |link| Viewer {
        // A picture has no clipboard to reach, nor needs one.
        clipboard: match arboard::Clipboard::new() {
            Ok(c) => Box::new(System(c)),
            Err(_) => Box::new(LocalClipboard::default()),
        },
        text: RefCell::new(Some(text)),
        view: RefCell::new(None),
        size: Size::new(900.0, 600.0),
        line,
        colourer: RefCell::new(fui.then(|| {
            Colourer::new(Fui, move |colours| {
                link.send(Box::new(colours));
            })
        })),
    });
}
