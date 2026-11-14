//! What a 1920x1080 scene on a 30px tile module costs: 64 x 36, 2304 cells.
//!
//!     cargo run --release -p fairlightui-view --example tiles
//!
//! `scale.rs` asks where rebuild-per-frame runs out using a widget as the
//! unit. This asks the same question with the cheapest possible node -- a
//! filled rectangle -- because a tile grid is the shape that reaches a few
//! thousand nodes without reaching a few thousand widgets, and because the
//! answer decides whether a fixed module needs track sizing or only
//! arithmetic.
//!
//! The last row is the same grid written as a document, which is the number
//! that matters for anything authored in `.fui` rather than in Rust.

use fairlightui_core::prelude::*;

/// The prelude's `bg_panel` and `bg`: a tile and the floor it sits on.
const TILE_PAINT: Albedo = Albedo::hex(0x3f3f3f);
const FLOOR: Albedo = Albedo::hex(0x343434);

const COLS: usize = 64;
const ROWS: usize = 36;
const TILE: f32 = 30.0;

/// Nested flex: a column of rows, each row a run of fixed-size cells.
fn nested(b: &mut Builder) {
    b.child(Node::new(Style::column().pin(0.0)), |b| {
        for _ in 0..ROWS {
            b.child(Node::new(Style::row()), |b| {
                for _ in 0..COLS {
                    b.leaf(Node::fill(Style::stack().size(TILE, TILE), TILE_PAINT));
                }
            });
        }
    });
}

/// One wrapping row of 2304 cells, which is the `Style::wrap()` idiom.
fn wrapped(b: &mut Builder) {
    b.child(Node::new(Style::row().wrap().pin(0.0)), |b| {
        for _ in 0..ROWS * COLS {
            b.leaf(Node::fill(Style::stack().size(TILE, TILE), TILE_PAINT));
        }
    });
}

/// Every cell absolutely placed at a computed offset: no flex reflow at all,
/// and the only one of the three that can express a cell spanning tiles.
fn absolute(b: &mut Builder) {
    b.child(Node::new(Style::stack().fill()), |b| {
        for r in 0..ROWS {
            for c in 0..COLS {
                b.leaf(Node::fill(
                    Style::stack().at(c as f32 * TILE, r as f32 * TILE).size(TILE, TILE),
                    TILE_PAINT,
                ));
            }
        }
    });
}

fn frame(body: fn(&mut Builder), metrics: &mut dyn TextMeasure) -> DisplayList {
    let mut b = Builder::new();
    let tree = b.build(Node::fill(Style::stack().fill(), FLOOR), body);
    let layout = layout::solve(tree, Size::new(1920.0, 1080.0), metrics);
    display::flatten(tree, &layout)
}

fn time(reps: u32, mut f: impl FnMut() -> usize) -> (f64, usize) {
    for _ in 0..5 {
        f();
    }
    let t0 = std::time::Instant::now();
    let mut cmds = 0;
    for _ in 0..reps {
        cmds = f();
    }
    (t0.elapsed().as_secs_f64() * 1e6 / reps as f64, cmds)
}

fn main() {
    let mut m = fairlightui_text::bundled::shaper();
    println!("{:>12}  {:>8}  {:>10}  {:>9}", "shape", "commands", "us/frame", "of 16.7ms");

    let report = |name: &str, us: f64, cmds: usize| {
        println!("{name:>12}  {cmds:>8}  {us:>10.0}  {:>8.1}%", us / 16_700.0 * 100.0);
    };

    for (name, body) in [
        ("nested", nested as fn(&mut Builder)),
        ("wrapped", wrapped),
        ("absolute", absolute),
    ] {
        let (us, cmds) = time(40, || std::hint::black_box(frame(body, &mut m)).len());
        report(name, us, cmds);
    }

    // The same grid as a document, which adds evaluation to the same layout.
    let path = format!("{}/../fairlightui-lang/examples/tiles.fui", env!("CARGO_MANIFEST_DIR"));
    let doc = fairlightui_lang::Document::open(&path).unwrap_or_else(|e| panic!("{e}"));
    let (us, cmds) =
        time(40, || std::hint::black_box(doc.scene(0.0, &mut m).unwrap()).display.len());
    report("document", us, cmds);
}
