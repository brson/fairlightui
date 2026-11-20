# fairlightui — Writing a Demo App

How to put your own UI in front of the toolkit and drive it. For colour,
material and relief see `botdocs/fairlightui-authoring.md`; for why the design
is shaped this way, `botdocs/fairlightui-design.md`.

---

## 1. The short version

A demo app is a state struct, a function from it to a scene, and a match on
intents. `fairlightui-view` is a library as well as a binary, and everything
around those three things -- arguments, window, swapchain, fit, glyph atlas,
event routing, teardown -- comes from `run`. Pointer state for drawing a
control hovered or held arrives through a fourth method, `pointer`, whose
default ignores it (§2).

There are no controls in Rust: a knob, a slider or a button is a component in
`uilib/`, and a UI with them in it is a document, which the viewer hosts as it
is (`fairlightui-view mine.fui`) and a program of your own hosts with
`DocumentApp`. An `App` that builds its scene in Rust builds it from core's
nodes, and a control is a node with an id and semantics:

```rust
// crates/fairlightui-view/examples/mine.rs
use fairlightui_core::prelude::*;
use fairlightui_core::text::TextMeasure;

#[derive(Default)]
struct Mine { gain: f32 }

impl fairlightui_view::App for Mine {
    fn scene(&self, _t: f64, metrics: &mut dyn TextMeasure) -> fairlightui_io::Scene {
        let size = Size::new(200.0, 200.0);
        let mut b = Builder::new();
        let tree = b.build(Node::fill(Style::stack().fill(), Albedo::hex(0x343434)), |b| {
            // A knob: a dome that rises as the pointer drags up it.
            b.leaf(
                Node::rounded(Style::stack().at(50.0, 50.0).size(100.0, 100.0), Albedo::hex(0x424648), 50.0)
                    .id(Id::new("gain"))
                    .relief(Relief::dome(4.0))
                    .semantics(
                        Semantics::new(Role::Knob)
                            .label("GAIN")
                            .value(self.gain, format!("{:.2}", self.gain))
                            .actions(Actions::ADJUSTABLE)
                            .control(Control::KNOB),
                    ),
            );
        });
        let layout = layout::solve(tree, size, metrics);
        fairlightui_io::Scene::new(display::flatten(tree, &layout), MaterialTable::new(), Lighting::STUDIO)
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
core, lang, text, gpu and io are all in scope with no new manifest. A demo
that outgrows an example becomes its own crate depending on `fairlightui-view`,
and nothing about it changes.

Six worked examples:

- **`examples/showcase/`** -- every capability the toolkit has, on five tabbed
  pages: shapes, surface, layout, controls and the rig. Written to be read as much as run,
  and arranged so each rule is *visible* rather than described: an elided cell
  beside a fixed column, a dimmed row beside the same row undimmed, 2048
  samples as a column series beside the same data as a stroked path.
  A SHADING row switches each layer of the chain -- key, ambient, specular,
  relief, occlusion, bloom -- off on its own, so what each contributes can be
  seen rather than argued about, and the RIG page puts every field of the rig
  on a slider. Its MATERIAL cell also shows how a document extends a theme: a
  `materials` block adds the two grain strengths the theme has no reason to
  carry. `showcase.fui` is all of it but the waveform, which `main.rs` writes
  into the model before each frame. `SHOWCASE_PAGE=2` picks the starting page
  and `SHOWCASE_LAYERS=111011` the switches, so `--png` can capture any state
  without a display. Its unit tests run with the suite.
- **`examples/finish/`** -- the finish editor: one finish worn by every kind
  of surface the toolkit draws -- a large dome, plates flat, raised, sunk and
  grooved, a rod, a stroked ring, a border band, text and a column series --
  and a sidebar in the viewer's style with a page each for the albedo (one
  colour or a two-stop gradient, as hue, saturation and value of the sRGB
  literal), the material (roughness, metallic, specular, anisotropy and a
  grain linear at an angle or radial, with every material in the table but
  the edited one offered as a preset: paints and metals under gloss and
  satin coats, velvet, soft-touch), the layers over it (a clearcoat and its
  roughness, a sheen and its roughness, each roughness shown only with its
  layer) and the emission (a hue, a saturation and a strength in multiples
  of diffuse white). The viewer's rig sidebar is
  on by default, on the other side, so the light is as adjustable as the
  finish; `--no-inspector` turns it off. Under the sliders it spells the
  finish as a `.fui` would and says what about it cannot exist: an albedo
  past the ceiling (drawn as the nearest that is not), a metal darker than
  any metal, a material that is part metal. PRINT FINISH writes a `materials`
  and a `palette` entry, which a test parses back through the real parser.
  The material half is the host's: a document's table cannot read its model,
  so `main.rs` replaces the `edited` entry in each frame's table with what the
  sliders say, and writes the finish itself into `model.finish`. Its sidebar
  is part of the scene, so unlike the viewer's it is lit by the rig being
  edited and zooms with the swatch. Six pages, their tabs in two rows: ALBEDO, MATERIAL, LAYERS (coat and
  sheen), TEXTURE (the pattern, its scale, relief, tone, gloss, stretch,
  detail and seed), EMISSION, and PRESETS, a page of its own since the
  presets outgrew the bottom of MATERIAL. Presets include `brushed` and `turned` with tool-mark streaks,
  `cast` and `powder` with relief, `hammered` (dimples) and `leather`
  (pebbles), `velvet`, `soft_touch` and the coats.
  `FINISH_PAGE=3` (0 to 5) and `FINISH_PRESET=turned` set the starting state for
  `--png`. Its unit tests
  run with the suite.
- **`examples/typography/`** -- everything the toolkit does with text, on
  four pages. TYPE: the faces, sizes, the weight axis with a slider, tracking,
  and an animated readout whose digits hold still. SHAPING: kerning,
  ligatures and stacked combining marks, each beside the same characters set
  one node per character, which is what text was before shaping, plus other
  scripts and emoji sequences. WRAPPING: a paragraph in a box with sliders
  and switches for its width, alignment and line cap, reporting its line
  count and min- and max-content widths, beside a single line clipped and
  elided. SURFACE: text painted, lit, gold, engraved and embossed.
  `TYPO_PAGE`, `TYPO_WEIGHT`, `TYPO_WIDTH`, `TYPO_ALIGN` and `TYPO_LINES` set
  the starting state for `--png`. `typography.fui` draws all of it, with
  `uilib/bar.fui` and `uilib/button.fui` for the tabs, `uilib/switch.fui` for
  the choices and `uilib/cell.fui` for the captioned groups; `main.rs` hosts it and,
  after each frame, measures the paragraph the document drew -- found by its
  id, so its font, width and cap are said once -- and writes the line count
  and widths into the document's model. Its unit tests run with the suite.
- **`examples/glyphs/`** -- the two bundled glyph libraries: every Lucide
  icon (`fairlightui-icons`) and every Twemoji emoji (the emoji face in
  `fairlightui-text`) in a paged grid, with the selected one drawn large, at
  12 to 48 pixels, and in four finishes -- paint, lit, gold, engraved -- plus
  a line of running text with flags, skin tones and joined sequences in it,
  and both text faces at every hundred of the weight axis.
  Icons take a stroke weight in grid units or in pixels. `GLYPHS_TAB=emoji`,
  `GLYPHS_PAGE=3`, `GLYPHS_PICK=settings` (or a code point in hex, `1f680`)
  and `GLYPHS_FINISH=3` pick the starting state for `--png`. Why these two
  libraries is `botdocs/report-icons-and-emoji.md`. `glyphs.fui` draws it,
  with the `icon` element for the icons and a `glyph.fui` of its own that is
  an icon or an emoji; `main.rs` lists the libraries, writing the page on show
  and the picked glyph into the model before each frame. Its page slider has
  `steps`, so it stops on pages. Its unit tests run with the suite.
- **`examples/mixer/`** -- four channel strips and a master bus, with the
  meters driven by the model rather than by the clock. `mixer.fui` is the
  whole of the UI, with `uilib/button.fui` for its buttons, and owns the
  controls' state; `main.rs` hosts it and is the
  stand-in audio engine, reading the faders, pans and mutes from the
  document's model before each frame and writing back the channel and bus
  levels and whether the bus clips. It has no controller: a host may write a
  document's model directly, which is the simplest shape for a value that
  changes every frame rather than in answer to a slot. A saved document
  reloads with the settings kept, by copying the old model's slots into the
  new one. Its unit tests run with the suite.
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

Documents with no Rust behind them open in the viewer as they are, and are
the quickest way to see a control or a look:

```sh
just view crates/fairlightui-lang/examples/compressor.fui   # the compressor front panel
just view crates/fairlightui-lang/examples/swatches.fui     # the materials and lighting sheet
just view swatches/library.fui                              # every uilib component, and the prelude
just view swatches/motion.fui                               # transitions: things moving
just view swatches/appear.fui                               # things coming and going, where a UI needs it
just view uilib/knob.fui                                    # any one component, alone
```

`swatches/controls.fui` (buttons and switches under a rig written out in
full), `swatches/elevation.fui` (plates raised and sunk) and
`swatches/cylinders.fui` (cylinders on both axes, every kind of corner, rim
angles, and sunk) are three more sheets. `swatches/motion.fui` is the
transitions, flipping itself about every two seconds while AUTO is on, or by
hand with FLIP: the same slide on three bounces and three durations, plates
of each profile rising and relit as they go, lamps fading up, a square turning
into a disc beside a bar that pushes its neighbour along, a cascade of
staggered springs, and a panel dimming. `swatches/appear.fui` is `appear`
where a UI needs it, a cell for each: tab pages crossing over, a disclosure
whose rows rise out of the panel, notifications stacking with the oldest
sinking away, a keyed channel list gaining and losing strips, a CLIP badge
growing in past -1 dB, a dialog growing over dimmed content, an empty state
giving way to a staggered grid, and a tooltip on hover. AUTO drives them all
from the clock on periods of their own; off, each cell's own control does.
What rises there is matte, since a lit surface glows the same at any height
and hides the relief that `rise` is for. Both have to be watched rather than
looked at, since `--png` draws the first frame only. And
`crates/fairlightui-lang/examples/tiles.fui` is the tile grid that
`examples/tiles.rs` times.

The rest of `crates/fairlightui-view/examples/` is measurement rather than
demonstration, each with its numbers and reasoning in its header, and each
meant for `--release`: `bench` (a frame of the compressor document on the
CPU), `scale` (a growing grid of `uilib/slider.fui`), `stages` (which stage of
a frame the time goes to) and `tiles` (a 1920x1080 tile grid, as nodes and as
a document). `fairlightui-gpu` has three more on the GPU side, `target_cost`,
`stage_cost` and `stroke_cost`.

The plugin window has its own: `just meter` opens
`crates/fairlightui-baseview/examples/meter.fui` in a baseview window, and
`just meter --parented` nests it in another window, as a DAW does;
`cargo run -p fairlightui-baseview --example png -- meter.png` renders the
same scene with no display.


## 2. What the host gives you, and what it does not

**Gives you:** the flags above plus `--size WxH`, `--dump FILE`, `--check` and
`--caps`, and the rest of `FLAGS` (`crates/fairlightui-view/src/flags.txt`) --
`--sdr`, `--gamma`, `--display`, `--pixels`, and the viewer's sidebar flags
`--inspector`, `--ui-scale`, `--layers` and `--rig` (the sidebar is on for the
`fairlightui-view` binary and off for every other host unless `--inspector`
asks for it); a window opened at the scene's natural size; without the
sidebar, uniform scaling and letterboxing on resize, and with it, a zoom that
is a control rather than a consequence of the window; hit-testing that undoes
the fit before routing; glyph outlines placed at the size they are drawn;
Escape to exit; and a teardown order that does not segfault on Wayland.

**Does not:** interpret intents, hold your parameters, animate anything, or
decide what a control means. Those are the application's, which is the point.

Four rules the trait encodes:

- **`scene` takes `&self`.** A frame is a pure function of the model. There is
  no reactive graph and no property bindings, so if a value must change, it
  changes in `apply` and the next frame follows.
- **Hover and press are handed to you, not kept by you.** Before each frame
  the host calls `pointer(hover, pressed)` with what the router knows --
  `Ui::hover()` and `Ui::pressed()`, the control held down while the pointer
  is over it, or the one being dragged wherever the pointer is. It takes
  `&mut self` because `scene` cannot write, so an app that wants a control
  to sink keeps `pressed` and lowers that node's elevation while
  `pressed == Some(id)`. A document host passes both to
  `Document::pointer`, which is what a document's `pressed` and `hovered`
  read: `uilib/button.fui` sits at -0.5px while held. The default ignores
  both.
- **A right click is an intent of its own.** A secondary press and release on
  a control that takes `Activate` is `Action::AltActivate`, and what it means
  is the application's; ignoring it is what a plain button should do. A
  control that declares `Control::stroke` acts on the press and reports each
  further stroked control a drag reaches as `Action::StrokeOver`.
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
| What a control draws and announces | `fairlightui-lang/tests/uilib.rs` |
| Colour, material, emission through the pipeline | `fairlightui-lang/tests/swatches.rs` |
| Gestures against the real controls, in the compressor document | `fairlightui-view/tests/input.rs` |
| The host's own plumbing | `fairlightui-view/tests/host.rs` |
| Touch targets and legend sizes | `fairlightui_test::Audit` |
| A document and the controllers behind it | `fairlightui-lang/tests/components.rs`, and the nonogram's own tests |
| A scene through a file and back | `fairlightui-view/tests/roundtrip.rs` |
| The sidebar composited over a scene | `fairlightui-view/tests/inspector.rs` |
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

## 4. A document with Rust behind it

The nonogram's shape: the scene is a `.fui`, and the Rust is a *controller*
behind one component of it. A `fairlightui_lang::Hosted` holds the
`Document`, and `Hosted::control(file, make)` puts a controller behind every
instance of the component in `file`, matched to the documents' `use`s by
where the file is on disk -- so it must exist, or `control` panics. `make` is
given each instance's path and is called when an instance with an `id` is
first drawn; the controller then lives as long as the document is hosted, so
an instance behind an `if` that goes and comes back finds the one it had.

```rust
let doc = Document::open(&path).unwrap_or_else(|e| panic!("{e}"));
let mut hosted = Hosted::new(doc);
hosted.control(path.with_file_name("board.fui"), move |_path| {
    Box::new(Board::new(seed))
});
```

A controller hears of its instance three ways, all through a `Scope`:

- **`start`** writes what the instance shows, before its first frame and again
  after a reload, which starts the model over.
- **`apply`** is an intent on a control inside the instance, after the
  document has applied the control's binding. A control in a nested instance
  with no controller of its own comes here too, so a board hears the buttons
  it is built with.
- **`changed`** says a slot the instance reads holds something new that this
  controller did not write. That is how instances talk to each other: NEW
  writes `model.fresh`, which `nonogram.fui` passes the board, and the board's
  controller is told. Only a change is heard, so a button meaning "again"
  counts its presses (`value = model.fresh + 1`), and an `out` slot is never
  heard, since the controller is what writes it. Controllers answering each
  other are run round by round until nothing changes, and panic after 32
  rounds rather than loop.

A `Scope` is the instance's part of the model by the names its component
declares: `get` and `set` a slot, `id("hit")` or `id("cells").indexed(i)` for
the id of a control inside it, `path()` for where it is. Both `get` and `set`
panic on a name the component does not declare, and `set` on an `in` slot,
which is the caller's to write.

The `App` around it is three delegations: `scene` is `hosted.frame(t,
metrics)`, `apply` is `hosted.apply(action)`, and `pointer` is
`hosted.doc.pointer(hover, pressed)`, which is what a document's `pressed` and
`hovered` read. Reloading is the host's: compare `hosted.doc.stamp()` with the
last one, `Document::open` again, and `hosted.reload(doc)`, which keeps the
controllers and has them write their state into the fresh model -- which is
why the nonogram keeps its place across a save. `Nonogram` in
`examples/nonogram/main.rs` is all of this in about seventy lines, and
`fairlightui_view::document::DocumentApp`, which the viewer opens a `.fui`
with, is the same loop with no controllers.

For a test, `Hosted::controller::<T>(path)` hands back the controller of the
instance at `path`, which is how the nonogram's tests look at the game behind
`board`.

## 5. The other route: a scene file

`fairlightui_io::write` a `Scene` and open it with `fairlightui-view
scene.flui`. The viewer re-reads the file every frame, so regenerating it with
the viewer open is a working hot reload, and a half-written file shows the
last good scene rather than a flicker.

This is a picture, not a program: the router still hit-tests it, but there is
no model for an intent to land in. Use it for a scene generated by something
that is not a Rust binary, or to inspect a dump. `cargo run -p fairlightui-io
--example show scene.flui` prints its display list as text.

## 6. Reference

- `fairlightui_view::App` -- `scene`, `apply`, `pointer`, `title`.
- `fairlightui_view::run(app)` -- parse this process's arguments and host it.
- `fairlightui_view::run_with(args, app)` -- same, arguments already parsed.
  Used by a binary that must inspect `Args::scene` first.
- `fairlightui_view::SceneFile::open(path)` -- an `App` that is a file.
- `fairlightui_view::Args` -- the parsed flags; `FLAGS` is the help text.
- `fairlightui_view::document::DocumentApp::open(path)` -- an `App` that is a
  `.fui`, reloaded when it or a component it uses is saved.
- `fairlightui_view::compressor` -- where the compressor document is, for the
  bench and the tests: `app()`, `document()`, `scene(t)` and its size.
- `fairlightui_lang::{Hosted, Controller, Scope}` -- a document with Rust
  behind its components (§4).
- `fairlightui_baseview::PluginApp` and `fairlightui_baseview::open` -- the
  same `scene` and `apply` hosted in a window the plugin does not own, the
  child a CLAP host hands over. No winit, so no `App`: `PluginApp` has no
  `title` and no `pointer`, and adds `next_frame`, which says when the
  editor next needs drawing.

What to draw *inside* the scene, and which primitive to reach for, is
`botdocs/fairlightui-authoring.md` §9. The one non-obvious rule: a waveform is
a `Node::columns` series, not a path.
