//! How much of a generated document's frame the last frame could have given
//! it, by size and by what changed.
//!
//!     cargo run --release -p fairlightui-gen --example reuse [NODES... | FILE...]
//!
//! A number is a size of generated document, and anything else a document
//! file, measured alone.
//!
//! Four frames after a first: `still`, drawn again with nothing changed;
//! `drag`, after a control was moved, as each frame of a drag is; `hover`,
//! after the pointer moved onto a control; and `clock`, a second later. Each
//! column is the share of the frame's nodes under elements whose every read
//! had the answer it had the frame before, which an incremental build would
//! not have built, as the median over the seeds. `opaque` is how many
//! elements of a frame read what cannot be asked again. `DEPTH` sets how
//! deep containers nest, 8 by default.
//!
//! Every frame is checked under `Reuse::Verify` as well, so what would have
//! been kept is built anyway and held to what it built before.

use fairlightui_core::semantics::Actions;
use fairlightui_core::ui::Action;
use fairlightui_gen::{Config, generate};
use fairlightui_lang::{Document, Reuse, ReuseStats};

const SEEDS: u64 = 5;

fn median(mut xs: Vec<f64>) -> f64 {
    xs.sort_by(f64::total_cmp);
    xs[xs.len() / 2]
}

fn kept(s: ReuseStats) -> f64 {
    100.0 * s.kept_nodes as f64 / s.nodes as f64
}

/// What each of the four frames could have kept, in percent of the frame's
/// nodes, with the tree's size and how many elements were opaque.
#[derive(Default)]
struct Shares {
    trees: Vec<f64>,
    stills: Vec<f64>,
    drags: Vec<f64>,
    hovers: Vec<f64>,
    clocks: Vec<f64>,
    opaque: Vec<f64>,
}

impl Shares {
    fn measure(&mut self, mut doc: Document, metrics: &mut dyn fairlightui_core::text::TextMeasure) {
        doc.set_reuse(Reuse::Verify);
        let mut draw = |doc: &Document, t: f64| {
            let s = doc.scene(t, metrics).unwrap_or_else(|e| panic!("{e}"));
            (s, doc.reuse())
        };
        let (first, _) = draw(&doc, 0.0);
        let (_, still) = draw(&doc, 0.0);
        self.trees.push(still.nodes as f64);
        self.stills.push(kept(still));
        self.opaque.push(still.opaque as f64);

        let control = |a: Actions| first.display.semantics.iter().find(|e| e.id.is_some() && e.semantics.actions.contains(a));
        if let Some(id) = control(Actions::SET_VALUE).or(control(Actions::ACTIVATE)).and_then(|e| e.id) {
            doc.apply(Action::SetValue { id, normalized: 0.9 });
            doc.apply(Action::Activate { id });
            self.drags.push(kept(draw(&doc, 0.0).1));
            doc.pointer(Some(id), &[]);
            self.hovers.push(kept(draw(&doc, 0.0).1));
        }
        self.clocks.push(kept(draw(&doc, 1.0).1));
    }

    fn print(self, what: &str) {
        let m = |xs: Vec<f64>| if xs.is_empty() { f64::NAN } else { median(xs) };
        println!(
            "{what:>24}  {:>6.0}  {:>8.1}  {:>8.1}  {:>8.1}  {:>8.1}  {:>6.0}",
            m(self.trees),
            m(self.stills),
            m(self.drags),
            m(self.hovers),
            m(self.clocks),
            m(self.opaque)
        );
    }
}

fn main() {
    let mut metrics = fairlightui_text::bundled::shaper();
    println!(
        "{:>24}  {:>6}  {:>8}  {:>8}  {:>8}  {:>8}  {:>6}",
        "document", "tree", "still %", "drag %", "hover %", "clock %", "opaque"
    );
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args = if args.is_empty() { ["50", "200", "1000", "4000"].map(String::from).to_vec() } else { args };
    let depth = std::env::var("DEPTH").map_or(8, |d| d.parse().expect("DEPTH is a count"));
    for arg in args {
        let mut shares = Shares::default();
        match arg.parse::<usize>() {
            Ok(nodes) => {
                let config = Config { nodes, depth, wild: 0.0, frame: false };
                for seed in 0..SEEDS {
                    let src = generate(seed, &config);
                    let doc = Document::parse("gen.fui", src.as_str()).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
                    shares.measure(doc, &mut metrics);
                }
                shares.print(&format!("{nodes} generated"));
            }
            Err(_) => {
                let doc = Document::open(&arg).unwrap_or_else(|e| panic!("{e}"));
                shares.measure(doc, &mut metrics);
                let name = std::path::Path::new(&arg).file_name().map_or(arg.clone(), |n| n.to_string_lossy().into_owned());
                shares.print(&name);
            }
        }
    }
}
