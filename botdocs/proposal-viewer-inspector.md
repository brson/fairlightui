> **The sidebar is a document now.** `crates/fairlightui-view/src/inspector.fui`
> draws it, built from the uilib controls, and `sidebar.rs` writes `Inspector`'s
> state into its model and turns a click back into the `Action` that
> `Inspector::apply` already answered. `Metrics` is gone: the sidebar's width
> and shortest height are what the document declares. Step 4 of
> `botdocs/proposal-everything-in-fui.md`. What follows is the design as it was
> built in Rust.

> **Built**, in the five stages §12 stages, and what it turned out to be is in
> `fairlightui-progress.md` under "The viewer has a control surface". Four
> things this document got wrong or left out, recorded here rather than edited
> away: **every size it gives the sidebar (§2, §4.1, §5.4, §7) is too small by
> half** -- they were taken from `fairlightui-widgets`, which is to say from
> the compressor, and a plugin panel packed to fit is not a tool's chrome (the
> sidebar is 320 wide, `Metrics::w` in `inspector.rs`, there is a `--ui-scale`
> on top of it, and neither `SIDEBAR_W` nor `MIN_H` exists: the minimum height
> is derived from the tallest page, `Metrics::min_h`, rather than declared); a
> stack does not size to its children, so every panel in the sidebar has to
> state its height; the `--layers`/`--rig` overrides needed a value of their
> own (`RigFlags`) because the headless path has no sidebar to hold state in,
> which §9 assumed away; and the design did not notice that `Compose::Over`'s
> answer about premultiplication was already a live bug in `view::composited`
> until the code was written. §13's open questions are still open.
>
> Checked against the code again in November, and four more, recorded the same
> way. §1.1 and §2 count thirteen rig fields, and `Lighting` has twelve: the
> thirteenth name in a `lighting` block is `normalize`, which §2 goes on to
> call a button. §1.3 was wrong when it was written, since `DocumentApp`
> already hosted a document's `model` and applied intents to it; only
> `SceneFile` is a picture. §8's `switch` takes a `Switch` spec, with a
> `scale`, rather than five positional arguments, the shape the crate's other
> multi-argument widgets have. And §11 is the plan rather than the suite:
> `the_stored_rig_follows_the_scene_until_the_source_is_the_viewer` and
> `touching_a_slider_adopts_the_rig` are its third `fairlightui-view` test,
> `going_back_to_the_scenes_rig_keeps_the_edits_for_the_way_back` its fourth,
> and `the_rig_flag_reads_back_what_print_wrote` its last, while
> `rendering_twice_into_one_target_reuses_its_attachments` and
> `crossing_the_boundary_clears_the_hover_behind_it` -- the test §10 promises
> the boundary's `PointerLeave` -- were never written.

The viewer shows a scene and offers no opinion about it. Everything that makes
the toolkit interesting — where the key is, how hard the creases darken, what
is left when relief is switched off — is fixed at whatever the scene declared,
and the one place any of it can be *moved* is a row of six buttons welded into
`examples/showcase.rs`.

This proposal moves that row into the viewer, gives it the other twelve knobs
the rig actually has, and puts a zoom control beside it:

1. **A sidebar of controls, drawn in fairlightui**, as a scene of its own with
   its own rig, composited over the scene being viewed through the alpha the
   renderer already writes.
2. **The rig becomes editable for every scene** — the demo, a `.fui`, a
   `.flui` — rather than for the one example that hard-coded switches.
3. **Zoom becomes a control rather than a consequence of the window size.**

Three crates gain something small (`Fit::within`, `Renderer::render_over`, two
widgets) and `fairlightui-view` gains a module. Nothing in `fairlightui-core`'s
model changes.

---

## 1. What is wrong now

### 1.1 The best control surface in the tree is locked inside one example

`showcase.rs` builds `LAYERS`, six flags, and a `rig()` that zeroes the fields
they name:

```rust
fn rig(&self) -> Lighting {
    let on = |i: usize, v: f32| if self.layers[i] { v } else { 0.0 };
    let base = Lighting::STUDIO;
    Lighting { key_intensity: on(0, base.key_intensity), /* ... */ ..base }
}
```

Its own doc comment makes the argument for why this belongs everywhere: "Every
one of them is a field of the rig rather than something this demo invented, so
the row is a control surface for the renderer and not a set of hooks put in for
a screenshot." That is exactly right, and it is the reason the row should not
be in a demo. Open `compressor.fui` in the viewer and there is no way to ask
what relief is contributing to it.

It is also only six switches. The rig has thirteen fields and the switches
reach six of them, on or off, at the studio value. Nothing anywhere can ask
what the panel looks like with the key low and raking.

### 1.2 Zoom is decided by the window

`run_with` fits the scene to the window every frame:

```rust
let fit = Fit::contain(self.natural, target);
```

So the scale is whatever the window happens to be, `--zoom` is only an opening
size, and the way to look closely at a knob is to resize the window and accept
whatever number falls out. There is no 1:1, no way to hold a zoom while
changing the window, and no way to say "twice, exactly".

### 1.3 A scene file is a picture, and there is nothing to ask it

`SceneFile` and `DocumentApp` have no model, so the router hit-tests them and
nothing happens. That is correct and is not what is being fixed. What is
missing is that the *viewer* has no controls either — the window is a frame
around a picture with no instruments on it.

---

## 2. The shape

One window, two scenes, two rigs, two routers, one surface.

```
+--------------------------------------------+-------------------------+
|                                            | fairlightui-view        |
|                                            | RIG   [SCENE] [VIEWER]  |
|                                            +-------------------------+
|                                            | [SHADING  ] [KEY      ] |
|          the scene, at the zoom the        | [FILL &   ] [OCCLUSION ]|
|          sidebar says, centred in          | [TONE     ] [& BLOOM  ] |
|          what is left                      +-------------------------+
|                                            | KEY AZIMUTH      -25deg |
|                                            | ----------O------------ |
|                                            | KEY ELEVATION     55deg |
|                                            | -------------O--------- |
|                                            | KEY INTENSITY      1.05 |
|                                            | ----------O------------ |
|                                            +-------------------------+
|                                            | ZOOM   [-]  100%  [+]   |
|                                            | [  FIT  ] [  1:1  ]     |
|                                            | [RESET RIG] [PRINT RIG] |
+--------------------------------------------+-------------------------+
   canvas: alpha 0 in the chrome scene           SIDEBAR_W = 248 logical px
```

- The **canvas** is everything left of the sidebar. In the chrome scene it is
  not drawn at all, so the renderer leaves alpha at zero there and the scene
  underneath shows through. Nothing is clipped and nothing is masked; the hole
  is the absence of geometry.
- The **chrome** is an ordinary fairlightui scene, laid out at the window's
  logical size, lit by `Lighting::STUDIO` whatever the scene's rig is doing.
  This is the point of a separate rig: switch every layer off and the sidebar
  is still legible enough to switch them back on.
- The **scene** is drawn first, into the whole window, placed by a `Fit` that
  centres it in the canvas at the chosen zoom.

The four tabs, and the thirteen fields they cover:

| Tab | Contents |
| --- | --- |
| SHADING | six switches — KEY, AMB, SPEC, RELIEF, AO, BLOOM — plus ALL/NONE and the caption saying what is missing |
| KEY | `key_azimuth`, `key_elevation`, `key_intensity` |
| FILL & TONE | `ambient`, `exposure`, `specular`, `relief`, and NORMALIZE |
| OCCLUSION & BLOOM | `ao_strength`, `ao_radius`, `bloom_strength`, `bloom_threshold`, `bloom_radius` |

Twelve sliders across three tabs, which is every numeric field of `Lighting`,
and a button for `normalize` — which is not a field but the
`Lighting::normalized()` the language's `lighting` block already offers. §4.3
holds all four of them to that list by a test.

---

## 3. Compositing two scenes

### 3.1 `render_over`, and the alpha convention the shader already has

`Renderer::render` clears its target and its output pipeline declares `blend:
None` (lib.rs:1683, 2172). Both are right for the only caller there has ever
been. The addition is one sibling:

```rust
/// Whether a render replaces what is in the target or composites over it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Compose {
    /// Clear, then write. Every caller before the viewer's sidebar.
    #[default]
    Replace,
    /// Source-over onto what is already there, for a second scene drawn on
    /// top of a first.
    Over,
}

pub fn render(&mut self, frame: &Frame<'_>, target: &TextureView, ...) {
    self.render_composed(frame, target, format, width, height, Compose::Replace)
}

pub fn render_over(&mut self, frame: &Frame<'_>, target: &TextureView, ...) {
    self.render_composed(frame, target, format, width, height, Compose::Over)
}
```

`render_composed` is today's `render` with two differences: the output pass
loads instead of clearing, and `output_pipeline` is keyed by `(format,
compose)` rather than by format alone, because `Over` needs a blend state.

**The blend state is premultiplied**, and the shader says why. `deferred_fs`
ends:

```wgsl
// Premultiplied: the surface was shaded at full strength, so the coverage
// is applied here, once.
return vec4<f32>(lit * coverage, coverage);
```

and `output_fs` carries that alpha through untouched. So the blend factors are
`wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING` — `One` over
`OneMinusSrcAlpha` on both colour and alpha — and *not* `ALPHA_BLENDING`, which
would attenuate the colour a second time and make every antialiased edge of the
sidebar half as bright as it should be.

> **A side finding, from asking that question.** `view::composited`, which
> flattens the renderer's coverage onto the letterbox for a PNG, does a
> *straight*-alpha composite: `px * a + LETTERBOX * (255 - a)`. Against
> premultiplied pixels that multiplies by coverage twice, so the outline of a
> fitted scene is drawn at `a²` rather than `a`. It has never been noticed
> because `LETTERBOX` is black and the only partly covered pixels in a PNG are
> the scene's outer boundary against it. The fix is to drop the multiply and
> keep only the background term; it belongs in this change because it is the
> same question answered in the same place, and answering it two ways would be
> worse than either.

### 3.2 The chrome is composited in display light, on purpose

Each scene goes through its own output transform and lands in the surface;
the blend then happens in whatever the surface's blending does, which is linear
light on an `*Srgb` format (the GPU decodes, blends, re-encodes) and linear on
an extended-linear float one. So the composite is linear in display light, and
the sidebar's tone does not depend on what is behind it. That is the right
answer for chrome: a control surface that got darker because the scene behind
it was bright would be a worse instrument.

The approximation this accepts is that the tone curve ran per layer rather than
over the sum, so a partly covered chrome pixel over a bright scene is a few
percent off. Every pixel of the sidebar's interior has `a == 1`, where the curve
is exact; the error lives on one straight, pixel-aligned boundary.

### 3.3 Nothing has to be clipped

The scene is drawn into the *whole* window, not into the canvas. At a zoom
large enough to overflow, the part that runs under the sidebar is simply
covered by it a moment later, because the sidebar is opaque. There is no
scissor rect, no second viewport, and no clip node — which matters, since a
scissor would have to be threaded through five passes and a bloom chain to be
correct.

The consequence to keep in mind: **the sidebar must stay opaque**. A
translucent sidebar would show the scene's overflow sliding underneath it. If
that is ever wanted, it needs the scissor after all, and the trigger is written
down here.

---

## 4. The rig the sidebar edits

### 4.1 SCENE or VIEWER, and why not per field

A `.fui` document can declare a `lighting` block, and the rig is evaluated per
frame like everything else — so a document can *animate* its rig. Any design
where the sidebar simply owns the rig would silently stop a document from doing
that as soon as the viewer opened it.

So the sidebar has two states, chosen by the pair of buttons in its header:

- **SCENE** (the default). The scene's own rig is what is drawn. The sliders
  show it, live — so a document animating its key azimuth moves the slider, and
  the sidebar is a rig monitor for free.
- **VIEWER.** The sidebar's stored rig is what is drawn, and the scene's is
  ignored.

The rule that makes this seamless is one line:

> While following, the stored rig is overwritten with the scene's every frame.
> While overriding, it is not.

Flipping to VIEWER therefore starts at exactly what was on screen, with nothing
to jump. And dragging a slider while following needs no special case at all:
`Ui` grabs relative to the value the widget declared (`Grab::origin`), that
value is the scene's, and `apply` flips the mode to VIEWER on the first
`SetValue`. Touching a control adopts the rig; that is the whole interaction.

Switching back to SCENE keeps the stored rig rather than discarding it, so the
pair of buttons is an A/B between the authored look and yours. `RESET RIG`
re-adopts the scene's, which is the only way to throw edits away.

The alternative considered and rejected was a per-field tri-state — each slider
either following or overridden. It is more expressive and it needs a third
visual state on twelve controls to say which is which, in a 228-pixel column.
Two states for the whole rig is legible; twelve independent ones are not.

### 4.2 The layer switches are multipliers, not values

The six switches apply *after* the mode is resolved, and they zero whatever is
in force rather than what `STUDIO` holds:

```rust
/// `rig` with the switched-off layers zeroed.
///
/// Zero rather than a flag, because every one of these is already a
/// magnitude — which is what `showcase.rs` found, and the reason the
/// renderer needs nothing added to make them switchable.
fn switched(&self, rig: Lighting) -> Lighting {
    let on = |i: usize, v: f32| if self.layers[i] { v } else { 0.0 };
    Lighting {
        key_intensity: on(KEY, rig.key_intensity),
        ambient: on(AMB, rig.ambient),
        // ... spec, relief, ao_strength, bloom_strength
        ..rig
    }
}
```

Because they multiply rather than set, they compose with SCENE mode: switching
AO off on a document that asked for `ao_strength = 0.3` gives zero, and
switching it back gives 0.3 rather than the studio 0.7. So the shading
switches work without adopting the rig at all, which is the common case — most
of the time the question is "what is relief doing here", not "what would
another rig look like".

### 4.3 One table, four readers

```rust
/// One numeric field of the rig, as a control and as a name.
///
/// The table is the only declaration. The sidebar's sliders, `--rig`'s
/// spelling, what PRINT writes and the tab a field appears on all read it,
/// so a field cannot be adjustable and unnameable, or named two ways.
struct Param {
    /// As the `.fui` `lighting` block spells it, so what PRINT emits can be
    /// pasted into a document unedited.
    name: &'static str,
    label: &'static str,
    unit: &'static str,
    tab: Tab,
    /// The ends of the slider. Wider than the plausible range in both
    /// directions on purpose: a rig control that cannot be pushed past what
    /// is sensible cannot show what sensible was protecting against.
    min: f32,
    max: f32,
    get: fn(&Lighting) -> f32,
    set: fn(&mut Lighting, f32),
}

const PARAMS: [Param; 12] = [ /* key_azimuth .. bloom_radius */ ];
```

Plain function pointers rather than a macro: the table stays a table, and the
two accessors are three tokens each.

The ranges, and why each end is where it is:

| Field | Range | Note |
| --- | --- | --- |
| `key_azimuth` | -180..180 deg | the full circle; the studio -25 is off-axis for the reason `Lighting::STUDIO` documents |
| `key_elevation` | 0..90 deg | 90 is head-on and flattens every bevel, which is a thing worth seeing |
| `key_intensity` | 0..4 | |
| `ambient` | 0..1 | past 1 the fill exceeds the key and nothing reads as lit |
| `exposure` | 0..4 | |
| `specular` | 0..2 | 1 is the material's own; above it is a diagnostic, not a look |
| `relief` | 0..2 | 0 is the toolkit's central claim switched off |
| `ao_strength` | 0..2 | |
| `ao_radius` | 0..12 px | |
| `bloom_strength` | 0..1 | |
| `bloom_threshold` | 0..4 | 1 is where no ordinary albedo can reach; below it, paint blooms |
| `bloom_radius` | 0..64 px | |

The test that keeps this honest is cheap, because `fairlightui-view` already
depends on `fairlightui-lang`:

```rust
#[test]
fn every_field_of_the_rig_is_reachable_and_spelled_as_the_language_spells_it() {
    let ours: Vec<&str> = PARAMS.iter().map(|p| p.name).collect();
    let theirs: Vec<&str> = schema::LIGHTING
        .iter()
        .map(|p| p.name.name())
        .filter(|n| *n != "normalize")   // a one-shot, and a button
        .collect();
    assert_eq!(ours, theirs);
}
```

A field added to `Lighting` and to the language, and forgotten here, fails.
A field renamed in one place and not the other fails. That is the property
worth having: the sidebar cannot drift from the rig it is a control surface
for.

`PRINT RIG` walks the same table and writes a `lighting { }` block to stdout,
ready to paste into a `.fui`:

```
lighting {
    key_azimuth = -62deg
    key_elevation = 18deg
    key_intensity = 1.6
    ...
}
```

Which is the thing this whole sidebar is *for*: dial a look in front of the
scene it is for, and take it away as text.

---

## 5. Zoom, pan and the canvas

### 5.1 A ladder, not a slider

```rust
const ZOOMS: [f32; 11] =
    [0.25, 0.33, 0.5, 0.67, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0];
```

`[-]` and `[+]` step it, and the readout says `100%`. A continuous slider was
the obvious thing and is the wrong one: the zooms that matter are exact — 1:1
because it is the size the scene was authored at, 2:1 and 4:1 because they are
the ones where a glyph's outline and a bevel's ramp can be counted in pixels.
A slider reaches 0.98 and 2.03 and never says so.

`FIT` sets the zoom to `Fit::contain(natural, canvas).scale` — today's
behaviour, now something you ask for rather than something that happens to you.
It is deliberately *not* on the ladder: it lands wherever it lands, and a `[+]`
from there goes to the next rung above.

`1:1` sets 1.0. `--zoom N` sets the opening zoom to anything, ladder or not.

### 5.2 The fit is into a rectangle

`Fit::centred` centres a scene in a `Size`. The canvas is a `Rect` that does
not start at the origin, so core gains its sibling:

```rust
/// A given scale, centred inside `area` rather than inside the whole target.
///
/// `centred` is this with `area` at the origin. The viewer's canvas is not:
/// it has a sidebar beside it, and a fit that ignored the offset would place
/// the scene under the controls.
pub fn within(natural: Size, area: Rect, scale: f32) -> Fit {
    let f = Fit::centred(natural, Size::new(area.w, area.h), scale);
    Fit { dx: f.dx + area.x, dy: f.dy + area.y, ..f }
}
```

Six lines and one test, in the module that owns the arithmetic and proves it
without a GPU.

### 5.3 Pan, and how little of it there is

At any zoom above the fit the scene is larger than the canvas and the parts
outside it are unreachable, which is a hole rather than a design. The smallest
thing that closes it: **middle-button drag pans**, `FIT` and `1:1` reset the
pan to zero, and the offset is clamped so the scene's box and the canvas always
overlap by at least a quarter of the canvas — you cannot fling it away and lose
it.

Middle button rather than left because left-drag on a scene's empty background
is a gesture the scene may want, and rather than space-drag because the viewer
has no keyboard focus model to hang a modifier state on.

### 5.4 The chrome is logical, and today's viewer is accidentally right

Nothing in the host mentions the scale factor, and it works: the window opens
at a `LogicalSize`, the target is `config.width/height` in physical pixels, and
`Fit::contain(natural, physical)` scales the scene up to fill it. On a 2x
display the scene is drawn at 2x and looks correct.

Once there is a sidebar, that accident stops covering us. A 248-pixel sidebar
laid out against the *physical* size is 124 logical pixels on a 2x display —
half the size it was designed at, with 7-point labels at 3.5 points. So the
host must now know the scale factor:

```rust
let scale = window.scale_factor() as f32;         // physical per logical
let logical = Size::new(w as f32 / scale, h as f32 / scale);
let canvas = inspector.canvas(logical);           // logical
// The chrome is laid out logical and drawn physical; that is all a fit is.
let chrome_fit = Fit { scale, dx: 0.0, dy: 0.0 };
// The canvas in physical pixels, and the pan with it, because a fit's dx is
// in the space it maps into.
let area = chrome_fit.rect(canvas);
let (px, py) = (pan.x * scale, pan.y * scale);
let f = Fit::within(natural, area, zoom * scale);
let scene_fit = Fit { dx: f.dx + px, dy: f.dy + py, ..f };
```

Which also settles what zoom means: **1:1 is one scene pixel per logical
pixel**, the same physical size on any display, consistent with what the viewer
does today. Inspecting *physical* pixels is what `--zoom 4` is for.

`ScaleFactorChanged` already arrives at the host; it needs to do nothing beyond
what it does, since the factor is read per frame.

---

## 6. Where the pointer goes

Two `Ui`s, because a `Ui` is a router over one display list and the two lists
are genuinely separate. Routing is four lines and all of the interesting cases
are in the order:

```rust
// A grab outranks position: a drag that starts on a slider and leaves the
// sidebar must keep the slider, which is the property `Ui` already has
// within one scene and which two routers would otherwise lose between them.
let to = if self.chrome_ui.active().is_some() {
    Target::Chrome
} else if self.scene_ui.active().is_some() {
    Target::Scene
} else if inspector.canvas(logical).contains(cursor_logical) {
    Target::Scene
} else {
    Target::Chrome
};
```

Two details that are bugs if missed:

- **Crossing the boundary sends `PointerLeave` to the side losing the
  pointer**, or its hover stays lit on a control the pointer left. `Ui::leave`
  also cancels a grab, which is why the grab check has to come first.
- **The wheel over the canvas still goes to the scene**, so `showcase`'s
  "wheel over a control" keeps working. **Ctrl+wheel over the canvas zooms.**
  That is the convention everywhere else, and it steals nothing: the router
  passes modifiers through but no control reads ctrl.

---

## 7. The window

The scene still decides. `Args::target(natural)` is unchanged and still answers
"how big is this scene" — the test that pins it stays exactly as written. The
inspector adds its own furniture on top:

```rust
/// Logical pixels of sidebar.
const SIDEBAR_W: f32 = 248.0;
/// Below this the sidebar's own contents do not fit, so the window does
/// not go there.
const MIN_H: f32 = 420.0;

/// The window that holds a scene of this size and the controls beside it.
pub fn window(&self, scene: (u32, u32)) -> (u32, u32) {
    (scene.0 + SIDEBAR_W as u32, scene.1.max(MIN_H as u32))
}
```

For the demo — 840 by 408 — that is a 1088 by 420 window. `--size WxH`
overrides it and means the window, as it does now; the canvas is then whatever
is left.

`MIN_H` also becomes the window's `with_min_inner_size` height, and
`SIDEBAR_W + 160` its width, so the sidebar cannot be squeezed into a shape it
was not laid out for. The sidebar body is additionally built with `.clip()`, so
a window that somehow gets shorter truncates the tab's contents rather than
letting sliders spill over the canvas.

**Resizing no longer rescales.** It changes how much of the scene you can see,
which is what a canvas does and what `--no-inspector` (§9) keeps the old
behaviour of for anything that depended on it.

---

## 8. Two widgets, and one demo that gets shorter

Both belong in `fairlightui-widgets`, not in the viewer: the second one needs
`travelling_thumb`, which is private there, and the first is a thing
`showcase.rs` already wrote because it was not available.

```rust
/// A quieter toolbar button that latches.
///
/// Lifted verbatim from `showcase.rs`, whose comment is the specification: six
/// lit accents in a row is a lot of glare from something that is chrome rather
/// than content. An indicator says "this is happening"; this says "this is
/// switched on", which wants far less light.
///
/// The caller gives the `Style`, because the showcase wants a fixed 58 by 20
/// and the sidebar wants three of them sharing a row.
pub fn switch(b: Build<'_>, id: Id, text: impl Into<Str>, on: bool, style: Style)
    -> NodeId;

/// A `config_slider` with its name and readout on a line of their own.
///
/// `config_slider` gives the label 30 pixels on the same row as the track,
/// which is right in a 250-pixel cell on a showcase page and cannot hold
/// "BLOOM THRESHOLD" anywhere. Stacked, the name gets the full width and the
/// track keeps it.
pub struct StackedSlider { pub id: Id, pub label: Str, pub unit: Str,
                           pub value: f32, pub min: f32, pub max: f32,
                           pub scale: f32 }
pub fn stacked_slider(b: Build<'_>, s: StackedSlider) -> NodeId;
```

`ConfigSlider` is left exactly as it is, and its seven call sites are not
touched — which is the argument against the alternative of adding a `label_w`
field to it, since a struct literal has no `..Default` to hide behind and every
one of the seven would have to say a number it does not care about.
`showcase.rs` deletes its local `toggle` and calls `switch`.

Whether the showcase should then drop its SHADING row entirely in favour of the
viewer's is left for later — §13.

---

## 9. Flags and keys

Added to the shared `Args`, so every host built on `run_with` answers them:

```
  --inspector       open with the control sidebar (default for the viewer)
  --no-inspector    open without it: the whole window is the scene, and
                    resizing scales it, as before
  --layers MASK     six characters, one per shading switch: 100000 is the
                    key light and nothing else
  --rig K=V,...     set rig fields by their `.fui` names, e.g.
                    key_elevation=12,bloom_strength=0.4
```

`--inspector` defaults **on** for the `fairlightui-view` binary and **off** for
every other host, so `run(MyDemo)` opens exactly what it opens today and the
showcase does not grow a second SHADING row without being asked.

`--layers` and `--rig` exist so a look can be captured without a display:
`--png` renders the scene alone — chrome is a live instrument and has no
business in a picture of a panel — but it renders it at the rig the flags
describe. This is `SHOWCASE_LAYERS` generalized, and it closes the loop with
PRINT: dial a rig in a window, print it, reproduce it in CI.

Keys, each one arm of the existing `KeyboardInput` match:

| Key | |
| --- | --- |
| `-` / `=` | zoom down / up one rung |
| `0` | fit |
| `1` | 1:1 |
| `Tab` | next tab |
| `S` | show or hide the sidebar |
| `P` | print the rig |
| `Escape` | exit, as now |

---

## 10. What it costs

**Two renders per frame.** Every pass runs twice — G-buffer, deferred, bloom
chain, output — over the whole window, because the chrome is a full scene.
On any real GPU at these sizes that is nothing; on llvmpipe, which is what a
machine without `/dev/dri` gets, it is close to double the frame time.

Two mitigations exist and neither is being built yet:

- The chrome's rig could run with `bloom_strength: 0.0`, which skips the mip
  chain outright — the sidebar's faces are `reflective` rather than emissive
  precisely because six lit accents in a row is glare. The active tab's halo
  is the only thing lost. **Cheap, reversible, and the first thing to try if
  the frame time is felt.**
- The chrome changes only when its state or the window size changes, so it
  could be rendered once into an offscreen texture and blitted. That needs a
  blit pipeline and a dirty flag, and it should wait for a measurement rather
  than a suspicion.

**Two glyph atlases per frame.** `text::atlas_for` builds a `Shaper` per call
already; the chrome's atlas is a few dozen glyphs against the scene's hundreds.
Its own doc comment says caching belongs there when this stops being cheap
enough, and this does not change that answer.

**A second `Ui` and a second scene build.** Both are per-frame allocations of
the size the viewer already does once. Not measurable next to the renders.

### The honest risks

- **The opaque-sidebar constraint (§3.3) is invisible in the types.** Nothing
  stops someone giving the sidebar a translucent panel, and the symptom would
  be the scene's overflow sliding under it during a pan — which reads as a
  compositing bug rather than as the rule it breaks. It is written here and
  should be written in the module.
- **Two routers can disagree about hover.** The `PointerLeave` on crossing is
  the whole fix and it is one line that is easy to lose in a refactor. It gets
  a test with the boundary in its name.
- **SCENE mode makes the sliders move on their own** for a document that
  animates its rig. That is correct and will look like a bug the first time it
  happens. The mode buttons say which state it is in, which is the most the UI
  can do about it.
- **`--rig` is a second spelling of a `lighting` block.** Two syntaxes for one
  thing is a cost; it is paid because a command line cannot hold braces
  comfortably, and it is bounded by both reading `PARAMS`.

---

## 11. Tests

Named as the tree names them — a sentence that is the claim.

`fairlightui-core`
- `a_fit_within_an_area_starts_at_its_origin`
- `a_fit_within_an_area_centres_what_is_smaller_than_it`

`fairlightui-gpu` (against `render_to_image`, no window)
- `a_scene_composited_over_another_keeps_what_it_did_not_cover` — a full-frame
  red scene, then an overlay that draws one small opaque square: the square is
  the overlay's colour and everything else is still red.
- `an_overlay_edge_is_not_attenuated_twice` — a half-covered pixel of the
  overlay against a black scene lands at the overlay's premultiplied value,
  which is what catches `ALPHA_BLENDING` being used by mistake.
- `rendering_twice_into_one_target_reuses_its_attachments` — the second call
  must not reallocate `Targets`, since both are at the window size.

`fairlightui-view`
- `every_field_of_the_rig_is_reachable_and_spelled_as_the_language_spells_it`
  (§4.3)
- `a_layer_switch_zeroes_the_scenes_own_value_rather_than_the_studio_one`
- `the_stored_rig_follows_the_scene_until_a_control_is_touched`
- `switching_back_to_the_scenes_rig_keeps_the_edits_for_the_way_back`
- `the_window_opens_wide_enough_for_the_sidebar_and_the_scene`
- `a_pointer_in_the_sidebar_does_not_reach_the_scene`
- `a_drag_that_leaves_the_sidebar_keeps_the_control_it_started_on`
- `crossing_the_boundary_clears_the_hover_behind_it`
- `the_zoom_ladder_lands_exactly_on_one_to_one`
- `panning_cannot_push_the_scene_out_of_the_canvas`
- `what_print_writes_parses_back_as_the_rig_it_printed` — through
  `fairlightui-lang`, by wrapping the block in a minimal document. The strongest
  test here: it proves the paste actually works.
- `the_rig_flag_and_the_printed_block_name_the_same_fields`

The existing suite is the other half of the argument: `--no-inspector` is the
old path, so `tests/fit.rs`, `tests/host.rs` and `tests/shutdown.rs` keep
passing unchanged, and any of them that fails is a regression in the viewer
rather than a consequence of the sidebar.

---

## 12. Staging

Each stage is a commit that runs.

1. **`Fit::within`, `Compose` and `render_over`**, with the gpu and core tests
   above, and the `composited` fix from §3.1. Nothing uses them yet. This is
   the only stage that touches a crate the whole tree depends on, and it is
   provable on its own.
2. **`switch` and `stacked_slider`** in `fairlightui-widgets`; `showcase.rs`
   drops its local `toggle`. Still nothing new on screen.
3. **The sidebar, drawn but inert**: `inspector.rs` with `PARAMS`, the four
   tabs, the chrome scene, the canvas geometry, the window size, and the
   composite. The controls draw at the scene's rig and do nothing. This is
   where the layout gets looked at, which is worth doing before anything is
   wired to it.
4. **Wired**: the second `Ui`, the routing, SCENE/VIEWER, the layer switches,
   zoom, pan, and the keys. At the end of this stage the feature is the
   feature.
5. **Reproducible**: `--layers`, `--rig`, `PRINT RIG`, the round-trip test, and
   the flag and usage text.

Stages 1 and 2 are independently useful and could land while the rest is still
being argued about.

---

## 13. Still open

- **Should the showcase drop its SHADING row?** It is the same six switches,
  and the page would gain 30 pixels. Against: the showcase is written to be
  *read*, the row is one of the clearest things in it, and the doc comment
  explaining what all six off looks like has nowhere else to live. Leaning
  toward keeping it and letting them coexist — they edit different things now
  anyway, since the demo's row sets `STUDIO` fields and the sidebar multiplies
  whatever the demo produced.
- **Should the sidebar be able to move to the left, or the bottom?** A
  bottom-docked strip suits a wide short scene better than a right-docked
  column does. Everything in §5 is a `Rect`, so it is a layout question and not
  an architecture one — but it doubles the layout to get right, and nothing
  asks for it yet.
- **Should `--png` be able to include the chrome?** It would make a bug report
  one command. It is also a picture of the tool rather than of the panel, and
  there is `--size` plus a screenshot key on every desktop.
- **The scene's materials are not editable**, only its rig. The table is
  per-scene and arbitrary in length, which is a different and much larger
  control surface. Named here so it is clear it was left out rather than
  missed.
- **Hover feedback on the canvas.** The router knows which control the pointer
  is over in the scene, and the sidebar has room to say so — id, role, value,
  rect. That is an inspector in the other sense of the word, it is genuinely
  useful for debugging a `.fui`, and it is a fifth tab rather than part of
  this.
