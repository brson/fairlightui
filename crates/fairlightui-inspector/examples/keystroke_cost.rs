//! What a keystroke in the source panel costs, and where.
//!
//!     cargo run --release -p fairlightui-inspector --example keystroke_cost [doc.fui]
//!
//! The viewed app's side, on its build thread: the edit made in the drafts
//! and the document read again, then the scene built from it, which says
//! the text as drafted. The panel's side, on the overlay's: the edit found
//! and the scene's text taken. Each for a keystroke that leaves the
//! document drawing (typed in a comment) and one that does not (typed into
//! an element's name), since most of typing is the second; and each with
//! every scene saying everything, and saying only its text until the
//! typing pauses, as a `DocumentApp`'s do.

use std::hint::black_box;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use fairlightui_core::source::{Revision, SourceEdit};
use fairlightui_core::text::Str;
use fairlightui_core::ui::Action;
use fairlightui_core::window::LogicalSize;
use fairlightui_host::Link;
use fairlightui_inspector::source::Source;
use fairlightui_lang::{Document, Hosted};

const KEYS: usize = 200;

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn main() {
    let path = std::env::args().nth(1).map_or_else(|| PathBuf::from("swatches/stress.fui"), PathBuf::from);
    let src = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut metrics = fairlightui_text::bundled::shaper();
    println!("{}: {} lines, {} bytes", path.display(), src.lines().count(), src.len());

    // A frame with nothing changed, saying where everything is written and
    // not: what any frame of the document costs.
    for sources in [false, true] {
        let mut hosted = Hosted::new(Document::open(&path).unwrap_or_else(|e| panic!("{e}")));
        hosted.set_sources(sources);
        let times = (0..20)
            .map(|_| {
                let t = Instant::now();
                black_box(hosted.frame(0.0, &mut metrics));
                t.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        println!("{:<24} {:>34.2} ms", format!("no edit, sources {}", if sources { "on" } else { "off" }), median(times));
    }

    for ((name, at), (said, pause)) in [
        ("in a comment, drawing", src.find("//").map(|i| i + 2)),
        ("in a name, not drawing", src.find("stack").map(|i| i + 2)),
    ]
    .into_iter()
    .flat_map(|typed| [(typed, ("all", Duration::ZERO)), (typed, ("text", fairlightui_host::TYPING_PAUSE))])
    {
        let Some(at) = at else {
            println!("{name}: nowhere to type in this document");
            continue;
        };
        let mut hosted = Hosted::new(Document::open(&path).unwrap_or_else(|e| panic!("{e}")));
        hosted.set_sources(true);
        hosted.set_typing_pause(pause);
        let name = format!("{name}, {said}");
        let file = hosted.frame(0.0, &mut metrics).sources.as_ref().unwrap().text.as_ref().unwrap().file.clone();
        let (mut revise, mut frame) = (Vec::new(), Vec::new());
        for i in 0..KEYS {
            let edit = SourceEdit { file: file.clone(), start: (at + i) as u32, end: (at + i) as u32, was: "".into(), now: "x".into() };
            let t = Instant::now();
            let _ = hosted.revise_all([Revision::Edit(edit)]);
            revise.push(t.elapsed().as_secs_f64() * 1e3);
            let t = Instant::now();
            black_box(hosted.frame(0.0, &mut metrics));
            frame.push(t.elapsed().as_secs_f64() * 1e3);
        }
        println!("{name:<30} edit and read again {:>7.2} ms   scene {:>7.2} ms", median(revise), median(frame));
    }

    // The panel: a keystroke typed and its edit found, and a scene's text
    // taken that has caught up.
    let mut hosted = Hosted::new(Document::open(&path).unwrap_or_else(|e| panic!("{e}")));
    hosted.set_sources(true);
    let mut source = Source::new(Link::unheard());
    source.set_open(true);
    let scene = hosted.frame(0.0, &mut metrics);
    source.observe(&scene, 0);
    source.scene(LogicalSize::new(1200.0, 800.0), 1.0, 1.0, 1.0, &mut metrics);
    let id = source.view().unwrap().text_id();
    let mut sent = 0;
    let (mut typed, mut observed, mut built) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..KEYS {
        let t = Instant::now();
        let revisions = source.apply(Action::Type { id, text: Str::from("x") });
        typed.push(t.elapsed().as_secs_f64() * 1e3);
        sent += revisions.len() as u64;
        let _ = hosted.revise_all(revisions);
        let scene = hosted.frame(0.0, &mut metrics);
        let t = Instant::now();
        source.observe(&scene, sent);
        observed.push(t.elapsed().as_secs_f64() * 1e3);
        let t = Instant::now();
        black_box(source.scene(LogicalSize::new(1200.0, 800.0), 1.0, 1.0, 1.0, &mut metrics));
        built.push(t.elapsed().as_secs_f64() * 1e3);
    }
    println!(
        "panel: typed and edit found {:.3} ms, scene's text taken {:.3} ms, panel's scene built {:.3} ms",
        median(typed),
        median(observed),
        median(built)
    );
}
