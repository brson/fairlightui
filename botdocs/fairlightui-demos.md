# fairlightui — Writing a Demo App

How to put your own UI in front of the toolkit and drive it. For colour,
material and relief see `botdocs/fairlightui-authoring.md`; for why the design
is shaped this way, `botdocs/fairlightui-design.md`.

---

## 1. The short version

A demo app is a state struct, a function from it to a scene, and a match on
intents. `fairlightui-view` is a library as well as a binary, and everything
around those three things -- arguments, window, swapchain, fit, glyph atlas,
event routing, teardown -- comes from `run`.

```rust
// crates/fairlightui-view/examples/mine.rs
use fairlightui_core::prelude::*;
use fairlightui_core::text::TextMeasure;
use fairlightui_widgets::{theme, Knob};

#[derive(Default)]
struct Mine { gain: f32 }

impl fairlightui_view::App for Mine {
    fn scene(&self, _t: f32, metrics: &mut dyn TextMeasure) -> fairlightui_io::Scene {
        let size = Size::new(200.0, 200.0);
        let mut b = Builder::new();
        let tree = b.build(Node::fill(Style::stack().fill(), theme::BG), |b| {
            fairlightui_widgets::knob(b, Knob {
                id: Id::new("gain"), label: "GAIN".into(),
                accent: theme::indicator(theme::ACCENT_INPUT),
                value: self.gain, size: 100.0, min_db: -36.0, max_db: 36.0,
            });
        });
        let layout = layout::solve(tree, size, metrics);
        fairlightui_io::Scene::new(
            display::flatten(tree, &layout),
            theme::standard_materials(),
            Lighting::STUDIO,
        )
    }

    fn apply(&mut self, action: Action) {
        if let Action::SetValue { normalized, .. } = action {
            self.gain = normalized;
        }
    }
}

fn main() { fairlightui_view::run(Mine::default()) }
```

```sh
cargo run -p fairlightui-view --example mine
cargo run -p fairlightui-view --example mine -- --zoom 3
cargo run -p fairlightui-view --example mine -- --png /tmp/mine.png   # no display needed
cargo run -p fairlightui-view --example mine -- --frames 30           # exits on its own
```

Put it in `crates/fairlightui-view/examples/`: that is the one place where
core, widgets, text, gpu and io are all in scope with no new manifest. A demo
that outgrows an example becomes its own crate depending on `fairlightui-view`,
and nothing about it changes.

Three worked examples:

- **`examples/showcase.rs`** -- every capability the toolkit has, on four tabbed
  pages: shapes, surface, layout, controls. Written to be read as much as run,
  and arranged so each rule is *visible* rather than described: an elided cell
  beside a fixed column, a dimmed row beside the same row undimmed, 2048
  samples as a column series beside the same data as a stroked path.
  A SHADING row switches each layer of the chain -- key, ambient, specular,
  relief, occlusion, bloom -- off on its own, so what each contributes can be
  seen rather than argued about. Its MATERIAL cell also shows how a demo
  extends a theme: `demo_material` clones `standard_materials` and pushes the
  two grain strengths the theme has no reason to carry, which is all a material
  table is. `SHOWCASE_PAGE=2` picks the starting page and
  `SHOWCASE_LAYERS=111011` the switches, so `--png` can capture any state
  without a display.
- **`examples/mixer.rs`** -- four channel strips and a master bus, with the
  meters driven by the model rather than by the clock.
- **`examples/nonogram/`** -- a 10x10 or 5x5 nonogram with a generated puzzle
  per game, and the third shape a demo can take: Rust for what a document
  cannot say, a `.fui` for everything drawn. `pattern.rs` draws grids of the
  chosen picture (random cells, shapes, noise blobs, smoothed caves, Truchet
  tiles, a mirror image with a few cells changed, or pipes and circuits drawn
  by wave function collapse, `wfc.rs`, from small ASCII samples; mazes and
  Life-like automata were tried and dropped), and
  `puzzle.rs` keeps one whose solve, which proves the answer unique, grades at
  the chosen level: easy needs only sliding runs within a line, medium every
  placement of a line's runs, hard a few suppositions refuted by line logic,
  and expert four or more at 10x10 (two at 5x5). A picture offers only the
  levels it reaches in at least one draw in two thousand, and the rest are
  drawn dim. The board is a component, `board.fui`, and the game is its
  controller, `Board` in `main.rs`: it writes the clues, the cells and which
  lines are satisfied into the board's slots, reads back what a click wrote,
  and hears NEW, CLEAR and the options through the slots `nonogram.fui`
  passes the board (`in fresh`, `in clear`, `n`, `level`, `pattern`) -- the
  first demo of controllers talking through slots. The documents reload on
  save and the game keeps its place, because the state is the Rust side's.
  Settings live on an OPTIONS screen, which is an `if` on a slot only the
  document reads. The rest is components too: the buttons are
  `uilib/button.fui`, and `setting.fui`, `choice.fui` and `clue.fui` are the
  settings rows, their choices and the clues, each of which opens in the
  viewer on its own. `NONOGRAM_SEED=7` fixes the puzzle and
  `NONOGRAM_SIZE=5`, `NONOGRAM_LEVEL=hard` and `NONOGRAM_PICTURE=pipes` the
  starting size, level and picture. Its unit tests run with the suite
  (`test = true` in the manifest), and play a game through the real router.

The showcase also exists as a document, `fairlightui-lang/examples/showcase.fui`,
which is the same four pages with no Rust at all -- `cargo run -p fairlightui-view
-- crates/fairlightui-lang/examples/showcase.fui`. The SHADING row is in it: a
document's rig is evaluated per frame and a lighting field may read the model,
so the six switches are six buttons and an `if` per rig field. It also has a
fifth page the Rust one does not: RIG, every field of the lighting rig on a
slider, with specimens to watch while they move. What it still
leaves out -- gradients, per-corner radii, elided text -- is listed in §5.1 of
`botdocs/fairlightui-language.md`.

## 2. What the host gives you, and what it does not

**Gives you:** the flags above plus `--size WxH`, `--dump FILE` and `--caps`;
a window opened at the scene's natural size; uniform scaling and letterboxing
on resize; hit-testing that undoes the fit before routing; glyph outlines
placed at the size they are drawn; Escape to exit; and a teardown order that
does not segfault on Wayland.

**Does not:** interpret intents, hold your parameters, animate anything, or
decide what a control means. Those are the application's, which is the point.

Two rules the trait encodes:

- **`scene` takes `&self`.** A frame is a pure function of the model. There is
  no reactive graph and no property bindings, so if a value must change, it
  changes in `apply` and the next frame follows.
- **Measure with the `metrics` you are handed.** Layout is computed from font
  metrics; measuring with one face and drawing with another puts text
  somewhere other than the box reserved for it. The host passes the same face
  it renders with, and it is one long-lived shaper, so its measurement cache
  survives across frames.

## 3. Testing behaviour without a window

Most of what a demo shows you is assertable with no GPU and no display, in
microseconds. The templates already in the tree:

| what | where |
| --- | --- |
| Layout, in checkable numbers | `fairlightui-widgets/tests/compressor.rs` |
| Colour, material, emission through the pipeline | `fairlightui-widgets/tests/swatches.rs` |
| Gestures against the real widgets | `fairlightui-view/tests/input.rs` |
| The host's own plumbing | `fairlightui-view/tests/host.rs` |
| Touch targets and legend sizes | `fairlightui_test::Audit` |
| Pixels, offscreen on a real GPU | `fairlightui-view/tests/fit.rs` |
| A real window | `fairlightui-view/tests/shutdown.rs`, under a virtual X server |

The interaction pattern is worth copying: build the scene, feed `Ui::event` a
`Vec` of events, apply what comes back, and assert that the *next* frame's
snapshot changed. Events carry their own timestamps, so a gesture is data.

```rust
let mut ui = Ui::new();
for ev in [Event::down(p, 0.0), Event::moved(up, 0.1), Event::up(up, 0.2)] {
    for action in ui.event(ev, &app.scene(0.0, &mut metrics).display) {
        app.apply(action);
    }
}
```

Find controls by id through `display.semantics` rather than hardcoding
coordinates, or the test quietly stops testing the control when the layout
moves.

## 4. The other route: a scene file

`fairlightui_io::write` a `Scene` and open it with `fairlightui-view
scene.flui`. The viewer re-reads the file every frame, so regenerating it with
the viewer open is a working hot reload, and a half-written file shows the
last good scene rather than a flicker.

This is a picture, not a program: the router still hit-tests it, but there is
no model for an intent to land in. Use it for a scene generated by something
that is not a Rust binary, or to inspect a dump. `cargo run -p fairlightui-io
--example show scene.flui` prints its display list as text.

## 5. Reference

- `fairlightui_view::App` -- `scene`, `apply`, `title`.
- `fairlightui_view::run(app)` -- parse this process's arguments and host it.
- `fairlightui_view::run_with(args, app)` -- same, arguments already parsed.
  Used by a binary that must inspect `Args::scene` first.
- `fairlightui_view::SceneFile::open(path)` -- an `App` that is a file.
- `fairlightui_view::Args` -- the parsed flags; `FLAGS` is the help text.
- `fairlightui_view::demo` -- the compressor demo, hosted by the bare viewer.

What to draw *inside* the scene, and which primitive to reach for, is
`botdocs/fairlightui-authoring.md` §7. The one non-obvious rule: a waveform is
a `Node::columns` series, not a path.
