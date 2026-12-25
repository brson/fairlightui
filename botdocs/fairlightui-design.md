# fairlightui — Design

A GPU-accelerated UI toolkit where every drawing primitive carries physical
surface metadata (elevation, material, emission) alongside its colour, so
that depth and lighting are computed by a deferred pass rather than
hand-painted by an artist. Output is HDR wherever the display allows it.

This document is about why the toolkit is shaped the way it is. **Building a
UI on it?** Read [fairlightui-authoring.md](fairlightui-authoring.md) instead.
The rest of the set: [fairlightui-language.md](fairlightui-language.md) and
[fairlightui-language-primer.md](fairlightui-language-primer.md) (the `.fui`
document language, which is how a UI is written, §3.6),
[fairlightui-progress.md](fairlightui-progress.md) (what is built, what is
not, and the measurements behind it),
[fairlightui-bibliography.md](fairlightui-bibliography.md) (the reading),
[hdr-primer.md](hdr-primer.md), and the two reports that led here,
[report-slint-material-metadata.md](report-slint-material-metadata.md) (why
extending Slint does not get there) and
[report-custom-ui-toolkit.md](report-custom-ui-toolkit.md) (the measured
feature surface and the licensing case for owning the stack).

The toolkit was begun inside synth4 to replace Slint in its plugins, and
synth4 remains its first consumer. The dependency runs one way: nothing here
may depend on a synth4 crate. Where this document names one, it is naming the
consumer.

**Contents**

- [1. Thesis](#1-thesis)
- [2. What the papers changed](#2-what-the-papers-changed)
  - [2.1 Slug — text with no atlas](#21-slug--text-with-no-atlas)
  - [2.2 Rebuild-per-frame is right, and virtualization is why](#22-rebuild-per-frame-is-right-and-virtualization-is-why)
  - [2.2a Where the time goes, and what is cheaper than incrementality](#22a-where-the-time-goes-and-what-is-cheaper-than-incrementality)
  - [2.2b Parallelism outlook](#22b-parallelism-outlook)
  - [2.3 Interactions are objects, not callbacks](#23-interactions-are-objects-not-callbacks)
  - [2.4 Semantics as a declared plane, not a scraped tree](#24-semantics-as-a-declared-plane-not-a-scraped-tree)
  - [2.5 Read but deliberately not adopted](#25-read-but-deliberately-not-adopted)
- [3. Architecture](#3-architecture)
  - [3.1 Core data model](#31-core-data-model)
  - [3.2 Display list](#32-display-list)
  - [3.3 GPU passes](#33-gpu-passes)
  - [3.3a GPU resources, and where a material lives](#33a-gpu-resources-and-where-a-material-lives)
  - [3.3b Procedural texture](#33b-procedural-texture)
  - [3.4 Interaction](#34-interaction)
  - [3.5 Application state and the intent model](#35-application-state-and-the-intent-model)
  - [3.6 The UI is a document; Rust is mechanism](#36-the-ui-is-a-document-rust-is-mechanism)
  - [3.7 The viewer's chrome, and whose rig is in force](#37-the-viewers-chrome-and-whose-rig-is-in-force)
- [3A. HDR](#3a-hdr)
  - [3A.1 Two separable things](#3a1-two-separable-things)
  - [3A.2 Platform reality for output](#3a2-platform-reality-for-output)
  - [3A.3 Why wgpu, not OpenGL](#3a3-why-wgpu-not-opengl)
  - [3A.4 Working space and encoding](#3a4-working-space-and-encoding)
  - [3A.5 Output transforms](#3a5-output-transforms)
  - [3A.6 What HDR does not change](#3a6-what-hdr-does-not-change)
- [4. Dependencies](#4-dependencies)
- [5. Crate layout](#5-crate-layout)
- [6. Testing](#6-testing)
- [7. Risks](#7-risks)
- [Appendix A — Slug implementation essentials](#appendix-a--slug-implementation-essentials)
- [Sources](#sources)

---

## 1. Thesis

Three claims, each measured rather than assumed:

1. **The scene should be data.** Slint's one genuinely valuable idea is that
   renderers see primitives, not widgets. We keep that and make the boundary
   a flat display list instead of a 22-method trait, so a single tree walk can
   feed a colour pass, a material pass, hit-testing, accessibility, and tests.

2. **The surface we must own is small.** Across every `.slint` file in synth4
   — a CLAP plugin, a wavetable editor, and a sample browser, 3200 lines —
   there are **twelve** builtin element types, eleven gradients (all `180deg`,
   all two-stop), four stroke-only paths, one image, and one text input. This
   is the only reason writing a toolkit is defensible.

3. **Physical metadata belongs on the primitive.** The Slint compressor knob
   is six nested inset circles faking rim light with baked `180deg` gradients,
   and 14 of the 24 colours in its theme exist only to sustain that forgery.
   They cannot respond to the light-angle slider, because they are painted.

A surface measurement is only as durable as the set of UIs it was taken over.
Claim 2's "four stroke-only paths" expired once the other UIs were read: they
want waveforms, EQ curves and envelopes, which are many-point paths, and that
is what produced [report-gpu-stroking.md](report-gpu-stroking.md) and the
column series.

---

## 2. What the papers changed

Four decisions came out of the reading, recorded because the rest of this
document reads as arbitrary otherwise. Full citations are in
[fairlightui-bibliography.md](fairlightui-bibliography.md); what the design
depends on is reproduced here and in Appendix A.

### 2.1 Slug — text with no atlas

Lengyel, *GPU-Centered Font Rendering Directly from Glyph Outlines*, JCGT
6(2), 31–47, 2017 renders antialiased glyphs directly from quadratic Bézier
outlines in a fragment shader, computing winding numbers analytically. No
texture atlas, no SDF, no cache. The contribution over Loop-Blinn (SIGGRAPH
2005) is a robust classification of the eight equivalence classes of a
quadratic's y-coordinate signs, which eliminates the sparkle and streak
artifacts that killed earlier direct-evaluation methods.

It replaced a planned glyph atlas, for three reasons:

- **The UI scales continuously.** A scene is fitted to its window, so font
  sizes are arbitrary, fractional, and never repeat between window sizes. An
  atlas either blurs (bilinear magnification) or thrashes (re-rasterize per
  size). Slug is resolution-independent by construction.
- **Analytic coverage in the fragment shader** means the material pass gets
  exact per-glyph coverage for free, so text writes the G-buffer like any
  surface: engraved and embossed text are real, and a label wears its
  material's texture.
- The paper's §6 notes that inflating the pixel footprint and applying a
  wider filter yields glow and drop shadows from the same machinery.

**Licensing, which is the point of owning the stack:** Slug was patented
(US 10,373,352) until Lengyel dedicated the patent to the public domain by
terminal disclaimer effective **2026-03-17**, with reference shaders under
MIT. It is unencumbered for any purpose.

As built, in WGSL, ported by hand: rays are cast along both axes and the
coverages averaged (horizontal alone dropped the bottom bar of an L at 6 px),
and there is no band acceleration — every fragment loops over its glyph's
curves. The paper itself says the band *split* hurts at small sizes; at our
6-14 px text the bands themselves have not been needed. Storage is modest for
Latin (the paper's Arial is 1.5 MB processed) and large for CJK (52 MB for
JhengHei).

### 2.2 Rebuild-per-frame is right, and virtualization is why

Kirisame, Wang & Panchekha, *Spineless Traversal for Layout Invalidation*,
PLDI 2025, gives the number that settles this. A Chrome trace of YouTube:
2301-node layout tree, **23 nodes actually dirty, 2.1 ms** — and that frame
drops. Even highly tuned incremental layout is expensive at web scale, and
most of the cost is cache misses walking auxiliary nodes to *find* the dirty
ones.

Our trees are a few hundred nodes of flexbox. So: no incremental layout, no
reactive property graph, no dirty bits. The scene is rebuilt from the model
whenever it is built at all.

**Measured.** A frame of the compressor document — evaluating it as well as
building, laying out and flattening what it says — is **357 us for 78
commands, 2.1% of a 60 Hz frame** (`crates/fairlightui-desktop/examples/bench.rs`,
2026-11-16). `examples/scale.rs` finds the cliff, with a grid of
`uilib/slider.fui` instances (release, shared container, +/-20%):

| sliders | commands | us/frame | of 16.7 ms |
| --- | --- | --- | --- |
| 32 | 129 | 824 | 4.9% |
| 128 | 513 | 2882 | 17.3% |
| 512 | 2049 | 16060 | 96.2% |
| 1024 | 2561 | 35186 | 210.7% |

So a frame's budget goes at roughly **500 document sliders**; the same grid
built directly in Rust went at roughly 2000. The difference is the document's
own evaluation, which is about four fifths of a slider's cost and the price of
§3.6. Past 512 the grid overflows the viewport and clipped rows emit no
commands while still costing their nodes, so the honest independent variable
is **nodes, not commands**.

If a screen ever reaches thousands of nodes — a sample browser with 10k rows
— rebuild-per-frame stops being free. The answer is **bound the tree, don't
incrementalize the traversal**: virtualize so only visible rows are built.
That keeps one simple invariant instead of importing an incremental layout
engine, and retention would not save us there either: every toolkit
virtualizes long lists, retained or not.

### 2.2a Where the time goes, and what is cheaper than incrementality

`examples/stages.rs` times the stages of a frame built directly in Rust (no
document) at 512 sliders: build 204 us, **layout 2885 us**, flatten 109 us,
and layout with no font work 2540 us (2026-11-16). Layout is taffy plus a
little; the two stages that would parallelise trivially are a tenth of it.
Text measurement was half of layout until font tables were parsed once per
run and measurements memoized (layout asked 3072 times for 101 distinct
answers). In a document frame the evaluator, not layout, is most of the time,
so it is the first thing to measure.

Most frames do no building at all, which matters more than making a build
cheap:

- **Idle frames are skipped.** An application answers `next_frame` with when
  it next needs drawing (`NextFrame`, in `fairlightui-core::ui`). A plugin
  whose meters rest answers `Idle`; a document that does not read `t` sleeps
  until a file it came from is saved.
- **A drawn frame is not always built.** The viewer keeps the scene it last
  built and builds again only for an intent, a hover or press, the scheme, or
  a frame the application asked for. A pan, zoom, resize, relit sidebar or
  running transition is compose-only, and a pointer moving over nothing draws
  nothing.

What remains, cheapest first, none needing an architectural change:

1. **Retain taffy's tree and `mark_dirty`.** Done: `layout::Retained`, kept
   by the document from frame to frame, matches this frame's nodes to the
   last's by `Key` and sets on taffy only the styles, children and texts that
   changed, so taffy marks dirty only those and their ancestors and answers
   the rest from its cache. A measurer's `TextMeasure::identity` says when
   kept text sizes are not this measurer's, and the tree starts over. On
   generated documents of 4000 and 16000 elements a frame after a drag, or
   with nothing changed, is about 40% cheaper; a document's first frame
   costs what it did. taffy's own work is then a few percent of a frame, and
   the diff that finds what changed is most of what layout costs: the
   frame is now mostly the evaluator's (`botdocs/document-generator.md`).
2. **Virtualize long lists.**
3. Diff the display list and patch GPU buffers.
4. Damage rectangles — the worst fit, since deferred lighting means a rig
   change touches every pixel. Probably never.

**Incrementality beats parallelism when the delta is small**, which for a UI it
almost always is: memoising gets ~100x on a typical frame; parallelism gets Nx
on every frame including the ones that should not have been computed.

### 2.2b Parallelism outlook

Prospects are decent and it is the wrong next lever. Recorded so the question
is not re-litigated from scratch.

Intents rather than callbacks mean **no user code runs mid-traversal**, so a
traversal is a pure map; stages share no mutable state; and ids and keys are
content-derived hashes, not sequence counters, so parallel construction needs
no coordination to establish identity. In order of payoff:

- **Parallel text pre-measure**: measurement is keyed by `(text, font,
  size)`, an embarrassingly parallel map that can run before layout.
- **Parallel flatten**, by segmented writes into pre-assigned ranges. Only
  worth it above ~10k commands.
- **Parallel layout** is the hard one: measure is bottom-up, arrange is
  top-down, and taffy is `&mut TaffyTree`. Meyerovich & Bodik (WWW 2010) got
  ~5x on 6 cores for CSS layout, but Servo is the cautionary half — parallel
  style shipped in Firefox and won; parallel layout was much harder to keep
  correct.

**Hard constraint: determinism.** Confidence here is snapshot-based, so any
parallel stage must be byte-identical regardless of scheduling. Segmented
writes preserve that; unordered accumulation would break snapshots
intermittently, the worst failure mode available.

If rebuild is ever wrong, the modern technique is Spineless Traversal's
dirty-node priority queue with order maintenance, which beats the browsers'
Double Dirty Bit on 83% of 2216 benchmarks (mean 1.80x). Noted; not built.

### 2.3 Interactions are objects, not callbacks

Blouin & Jézéquel, *Interacto* (arXiv:2105.13428) reifies user interactions
as first-class state machines, separate from commands, with bindings
connecting them. Its motivating example — a drag hand-assembled from listeners
with manual state — is what the Slint compressor did three times over (`Knob`,
`ResponseSlider`, `ConfigSlider`, each "on down record anchor; on moved if
pressed compute delta").

Here no control holds one: the router, `Ui` in `fairlightui-core`, runs the
`Click`, `Drag` and `Scroll` machines for every control, and a control only
declares how it is driven (§3.4). Two payoffs beyond deduplication:

- **Tests drive the machine, not synthetic events.** No event synthesis, no
  timing.
- **CLAP parameter gestures.** synth4's plugin never brackets parameter drags
  in `begin_gesture`/`end_gesture`, so hosts record automation as unrelated
  point events. An interaction has exactly the right lifecycle: `Start` →
  `begin_gesture`, `Update` → `set_param`, `End` → `end_gesture`, which the
  intents carry as `Begin`, `SetValue` and `End` (§3.5). The CLAP adapter
  that consumes them is not written yet.

### 2.4 Semantics as a declared plane, not a scraped tree

Qiu et al., *CI4A* (arXiv:2601.14790) argues that consumers should not
reconstruct intent from a raw element tree; the component library should
*declare* semantic operations (`setValue`, `activate`) as first-class
primitives. Zhang et al. (Apple), *Screen Recognition* (arXiv:2101.04893) is
the inverse case — the heroic effort required when a framework declares
nothing and the metadata must be recovered from pixels.

So every node carries **two parallel metadata planes**:

- physical: a `Finish` per drawn surface — albedo, material, emission — and a
  `Relief` for the box: elevation, profile, dim.
- `Semantics` — meaning: role, label, value, available actions, and how a
  gesture drives it.

One tree walk; different consumers read different planes. The renderer reads
the physical one; the router (§3.4) and the UX audit read `Semantics`, and an
AccessKit backend or host automation would. Adding it early cost a struct
field; retrofitting it would have cost a rewrite of every control. A document
declares it with `role`, `label`, `readout` and `bind` on the element that is
the control.

### 2.5 Read but deliberately not adopted

- **Czaplicki & Chong, *Asynchronous FRP for GUIs*, PLDI 2013** (Elm) — we
  take the pure view function and composable rectangular elements and drop
  the signal graph. Elm's async cut-points solve long computations blocking
  the UI, which a plugin with a separate audio thread solves differently.
- ***Signal-First Architectures*, arXiv:2506.13815** — signals beat
  observables and store diffing, but the reported wins are at web-scale
  dependency graphs. At a few hundred nodes the correct amount of reactivity
  is none.
- **Wörister et al., *Lazy Incremental Computation for Efficient Scene Graph
  Rendering*, VRVis 2013** — validates the display list as the cache unit.
  Per-subtree display-list caches keyed by content hash are the natural later
  optimisation; not built.
- **Levien & Uguray, *GPU-friendly Stroke Expansion*** and **Kilgard, *Polar
  Stroking*** — read against our pipeline in
  [report-gpu-stroking.md](report-gpu-stroking.md). What shipped is CPU
  flattening plus min-distance in the fragment shader, banded, with no
  tessellator; an analytic stroke would not fix the `area × segments` cost
  that is the actual failure mode.
- **Badros, Borning & Stuckey, *Cassowary*, ACM TOCHI 2001** — constraint
  layout is more expressive than flexbox and much harder to make fast.
  Nothing in the measured surface needs it.

---

## 3. Architecture

```
  .fui document               evaluated against its model, scheme and clock
  (or Rust, through Builder)
        |  build into arena, when something changed
        v
  Node arena ............  Style + Paint + Relief + Semantics + Id + Key
        |  taffy  (text shaped by HarfRust)
        v
  Laid-out arena ........  absolute rects
        |  flatten
        v
  Display list ..........  flat, ordered, absolute coords   <-- THE BOUNDARY
        |          |           |            |            |
        v          v           v            v            v
     Animator   hit-test   interaction   semantics    snapshot
        |                    (Ui)       (audit, a11y)   tests
        v
   wgpu passes: G-buffer -> deferred lighting -> output transform
```

### 3.1 Core data model

```rust
pub struct Node {
    pub style:     Style,             // taffy subset
    pub paint:     Paint,
    pub relief:    Relief,
    pub semantics: Semantics,
    pub id:        Option<Id>,        // a control, chosen by its author
    pub seed:      Option<u32>,       // which variant of a texture it wears
    pub key:       Option<Key>,       // which node, from frame to frame
    pub motion:    Option<Motion>,    // how it moves when it changes
    pub appear:    Option<Appear>,    // how it comes and goes
    pub carve:     Arc<[Carve]>,      // other nodes' outlines cut out of this one
}

pub enum Paint {
    None,
    Fill    { finish: Finish, radius: Corners, border: Option<Border> },
    Text    { spec: TextSpec, finish: Finish },
    Path    { cmds: Arc<[PathCmd]>, fill: Option<Finish>, stroke: Option<Stroke> },
    Columns { values: Arc<[Column]>, finish: Finish },   // a waveform is one box
}

pub enum Brush { Solid(Color), Linear { angle_deg: f32, from: Color, to: Color } }

// What one drawn surface is. A node draws two whenever it has a border or a
// stroke, and they are independent: a lit ring on an unlit panel, a brushed
// rim on a plastic face. `Border` and `Stroke` each carry one.
pub struct Finish {
    pub albedo:   Brush,       // what it returns
    pub material: MaterialId,  // index into the frame's MaterialTable
    pub emission: Color,       // light it makes, black for an ordinary surface
}

// What the node's *box* is: what composes down the tree, and the shape.
pub struct Relief {
    pub elevation: f32,        // logical px, relative to the parent plane
    pub profile:   Profile,    // how elevation varies across the shape
    pub dim:       f32,        // radiance multiplier, 1.0 for full brightness
}

// A dome's or cylinder's angle is where the rim meets the plane; `None` is a
// half-ellipsoid or half-cylinder, whose rim is vertical.
pub enum Profile { Flat, Dome(Option<f32>), Bevel(f32), Groove(f32),
                   Cylinder(Axis, Option<f32>),
                   Edge([Option<Edge>; 4]) }   // per side, design-soft-edges.md

// How a surface *responds* to light. Emission is light it makes, and sits
// beside the material in a `Finish` rather than inside it.
pub struct Material {
    pub name:       Str,
    pub roughness:  f32,    // 0 mirror, 1 diffuse
    pub metallic:   f32,    // 0 or 1; changes what the albedo means
    pub specular:   f32,    // dielectric reflectance, 0.5 is the usual 4%
    pub anisotropy: f32,    // how much of the highlight runs along the grain
    pub grain:      Grain,  // Linear(radians) or Radial
    pub clearcoat:  f32,    // 0 none, 1 a full gloss coat over the base
    pub clearcoat_roughness: f32,
    pub sheen:      f32,    // fibres over everything, brightest at grazing
    pub sheen_roughness: f32,
    pub texture:    Texture,       // procedural variation across the face, §3.3b
}

pub struct Semantics {
    pub role:    Role,          // descriptive: Knob, Slider, Button, Meter, ...
    pub label:   Option<Str>,
    pub value:   Option<Value>, // normalized + display string
    pub actions: Actions,       // bitset: ACTIVATE, SET_VALUE, INCREMENT, ...
    pub control: Control,       // how a gesture drives it
    pub field:   Option<TextField>, // what a typed-into field holds
    pub cursor:  Cursor,        // the pointer's shape over it
}

// Declared, never inferred. `Extent::Own` is the length only the layout knows.
pub struct Control { pub travel: Travel, pub wheel: f32, pub stroke: bool }
pub enum Travel { None, Vertical(Extent), Horizontal(Extent) }
pub enum Extent { Px(f32), Own }
```

`Profile` is what collapses the knob: six nested gradient circles become one
circle with `Profile::Dome`, lit.

**A profile ramps between two heights.** `elevation` is where a shape arrives
(a dome's summit, a bevel's tabletop) and the parent's plane is where it
starts, so the shader ramps `plane + (elevation - plane) * shape(t)`. Scaling
the whole accumulated height by the shape instead agrees only for a root: a
dome on a raised panel cut a moat to the backdrop, and a dish whose delta
cancelled its parent's came out flat.

**Shape steepness is aspect, and the rig has a terminator.** The key sits 55°
up, so a surface tilted further than that from it gets ambient only — a flat
dark value. Plain `Dome` is a half-ellipsoid, whose rim is vertical *whatever
its height*, so it always ends in that dark wall; a 4px knob on a 50px radius
never shows it, a 10px dome on 14 does. `Dome(Some(angle))` sets the rim angle
exactly, as `1 - (r/R)^n` with `n = tan(angle) * R / rise` (a cone at 1, a
paraboloid at 2, a rolled edge above; never below 1, which would be a spike).
Plain `Dome` stays the ellipsoid deliberately: a spherical cap was built and
took the bright edge line off the shallow knob that makes it read as round.

**`Groove` is not an inverted bevel.** It is a bevel sunk so its rim is twice
as deep as its floor, and its ramp rises inward as a raised bevel's does, so at
a size where the ramp shows it shades raised while occlusion reads it as sunk.
What the eye reads as a recess is a lit top edge, which is a `Bevel` with a
negative elevation. Groove survives because every use is a one-pixel track
line, where only the undercut's dark line shows.

**Colour is reflectance, not pixels.** A surface's colour is albedo, and what
reaches a display is `albedo * irradiance + emission`, encoded by the output
transform. Two terms, added: a surface reflects and emits independently, so a
dark window with a bright lamp behind it is one surface rather than a
contradiction. Authoring finished pixels instead would mean the deferred pass
adds occlusion and specular on top of something already drawn as lit, the
light-angle control cannot move a painted highlight, and there is no
principled difference between a surface that is pale and one that is glowing
— which is the distinction the HDR requirement is about.

The authoring types say which quantity a number is: `Albedo` refuses more
than 0.9 (nothing returns more light than fell on it) and `Emission` is a hue
and a strength in multiples of diffuse white. A document gets the same rule
at load. Both reduce to a `Finish`.

The rig is normalized so a flat front-facing surface returns its albedo
unchanged, so a palette is still picked by eye. It is the `lighting` block of
`uilib/prelude.fui`; `Lighting::STUDIO` is the same numbers in Rust, for code
with no document, and a test holds the two equal.

**Arena, not `Vec<Node>` children.** The tree is
`{ nodes: Vec<Node>, kids: Vec<NodeId> }` built through a `Builder` whose
buffers are cleared and reused. Rebuild-per-frame is only cheap if it is not
also allocate-per-frame.

### 3.2 Display list

```rust
pub enum Cmd {
    Rect    { rect, radius, finish, border: Option<Border>, physical, cuts,
              id, key, motion, entry },
    Text    { rect, spec: TextSpec, finish, physical, id, key, motion, entry },
    Path    { rect, cmds, fill: Option<Finish>, stroke: Option<Stroke>,
              physical, id, key, motion, entry },
    Columns { rect, values, finish, physical, id, key, motion, entry },
    PushClip(Rect),
    PopClip,
    Scroll(u32),        // what follows is DisplayList::scrolls[i]'s content
    EndScroll,
}

// A `Relief` with the tree walked: elevation absolute, `plane` the parent's
// elevation the profile rises from, dim multiplied down, and the texture seed.
pub struct Physical { elevation, plane, profile, dim, seed }
```

Ordered back-to-front, absolute coordinates, no transforms to resolve. It is
`DisplayList { cmds, semantics, scrolls, viewport, scale }` and it is the API that
everything downstream consumes. A column series and a path stay data down to
the renderer, because how finely to resolve them depends on the device pixels
they land on, and the list is fitted to the window after it is built.

**The layering line.** Nothing in the display list names a tone curve, a
headroom, a nit, a colour space or a transfer function; `display.rs` depends
on neither `lighting` nor `output`. Two commitments are real, and neither is
about HDR. Colour is **unbounded linear light**, which any renderer doing
arithmetic wants anyway. And colour is **albedo**, so lighting is expected: a
renderer that never multiplies by irradiance produces a flat image whose
intended near-blacks sit at mid grey, because darkness is meant to come from
dim light rather than dark paint. So the model is **dynamic-range agnostic but
not lighting agnostic**. `lighting` and `output` live in `fairlightui-core`
for testability: `shade_flat` is a CPU reference for the flat case, so the
chain from palette to encoded pixel is tested with no GPU.

**Two identities, for two jobs.** An `Id` is chosen by whoever builds a node
and means "this is a control": the router hit-tests it and keys interaction
state by it. A `Key` is on every command and means only "this is the same
node as last frame", which is what anything carried across frames attaches
to. A `Builder` keys a node from its parent's key and its place among its
siblings, or from a scope it is given (`Builder::keyed`). A document keys each
element by where it is written — its place in its block, its `if` arm, its
component instance, its `for` repetition or that repetition's `key` — so a
node an `if` adds before another does not move it. The same path picks the
texture seed (§3.3b).

**Motion is declared in the list and run on the compose side.** A node says
how it moves when it changes (`Node::motion`, `transition` in a document);
flatten hands it down the tree as it hands down `dim`, and every command
carries one. Inherited rather than per node because a command's numbers are
absolute: a parent that sprang alone would leave its children to arrive
first. Springs are linear, so a parent and child on one spring move as one.

An `Animator` (`fairlightui_core::motion`) matches each command to last
frame's by `Key`, treats it as a vector of numbers — rect, elevation, plane,
dim, radii, widths, the colour and light of each surface — and runs a
closed-form spring on each towards what the list says. The list stays the
truth: a frame while something moves is compose-only, and the router
hit-tests the list as built, which is where things are going. Being
closed-form, a spring is as right on a late frame as on time, and is the same
arithmetic a shader could do if composing on the CPU is ever the cost (it is
a tenth of a millisecond now).

**What a spring moves, and why.** Each number is in a group -- layout, shape,
elevation, dim, finish -- and a spring carries the groups it moves
(`Spring::animates`, written `animates = [...]`); a number outside them takes
its new value at once, carrying on with whatever it was already doing. And a
change has a cause: a list laid out at another size than the last is a resize,
and nothing animates what it moves, while what was in flight carries on from
its new place and nothing comes or goes with it. These are CSS's
`transition-property` and SwiftUI's transactions: a button that eased every
number slid behind a sidebar's edge while it was dragged, because the layout
moving it was a change like its press. Arriving and leaving move everything.

**Coming and going** is the same mechanism with a starting point. Flatten
resolves a node's `Appear` into an `Entry` on each command — `Fade`,
`Rise(depth)` or `Grow(centre)`, the depth and centre the declaring node's, so
a subtree moves about its root — and a command the animator has not seen
springs in from it. One that vanishes becomes a ghost: its last command,
springing out, put back after the key that preceded it and inside the clips it
was in, until it settles. Alpha is coverage and every G-buffer attachment is
blended by it, so a fade takes a surface's paint, light and height down
together. A ghost is invisible to the router, and the layout has already
closed its space. The first list, and the first after `App::generation`
changes (a reload, which can move every key), snaps.

**Building and composing are on different threads.** The list is the
boundary between them, so it is where the hosts cut. `fairlightui_host::Front`
puts the app on a thread of its own, where it is told the intents, pointer,
focus, scheme and window, keeps its own `next_frame` and `wake` timers, and
evaluates, lays out and flattens. The window's thread keeps the router, the
animator, the scroll offsets and the glyphs, takes the newest scene before
each frame, and draws. A build publishes one scene and builds no other until
it is taken, so a scene asked for every frame is built while the one before
it is drawn, and a 15 ms build costs a frame of latency rather than a
dropped frame of a transition or a scroll. What still waits on a build is
anything the app draws: a hover, a press, a dragged value, typed text, and a
document animated by its clock rather than by `transition`. The viewer, the
plugin window and Android are built this way; the web page, which has no
threads, keeps both halves on one in `Editor`.

An app can draw several **views** (`App::views`): scenes of its own, each
with its own anchor and router, all built on the app's one thread from its
one state. `Front::try_spawn_views` makes a front for each, sharing the
thread, the channel and the slot, which a host places, routes to and draws
as it would fronts of separate apps. Input carries its view
(`App::view_apply`, `view_pointer`, `view_focus`), and each view's scene
comes from `App::view_scene` and goes where `App::view_anchor` says; an app
of one view has the plain methods, to which these default. The views built
in one turn are published together, and `Front::reached` holds out while
another view has a scene untaken, so they are drawn in one frame. Every
view is asked whenever anything of the app's might have changed it, and a
view that returns the `Arc` it returned last is not published again.

The viewer's overlay -- the sidebar with the element page's picker, the top
bar, the browser, and the browser's selection mark -- is one app like any
other, on fronts of its own, drawn as four views since its parts go to four places
(`fairlightui-inspector/src/overlay.rs`). Asynchrony is worth its cost
between the overlay and the viewed app, which is arbitrary and may be slow,
and not between parts of the overlay, which share one purpose: what one
part shows of another is a field. The window holds the views as a list of
layers over the viewed app (`fairlightui_host::layers`), which it places,
draws bottom first and routes the pointer to from the top down -- a grab
first, then a control under the pointer, then the canvas, then the strip
of the window a docked layer takes -- without knowing which is which. The
overlay uses only what any app can: the window tells it what is its own by
`App::message` (the inspector, the zoom), it asks the window for things by
`App::outbox` (a command for the inspector, whether the browser is open),
and it reloads its documents when saved by `App::next_frame` and
`App::wake`, as a document app does. What it has of the viewed app is
below. A `Message` is a `Box<dyn Any + Send>`:
what two apps say to each other is theirs, not the toolkit's. The window's
thread keeps the inspector's zoom, pan and rig, which place the scene every
frame and which a drag or a key changes at once.

Apps reach each other only by **capabilities** the host grants when it makes
them, and then directly, build thread to build thread, without passing
through the window's: a `Link` (`Front::link`) is the right to send an app
messages, a `Rewriter` (`Front::rewriter`) only the right to edit its source,
`Front::watch` grants a link's holder every scene an app builds, as
`Watched`, of which one behind hears only the newest waiting, and `Front::capture` the clicks on an app's scene, which the
holder takes while it says so and is sent as `Clicked`, in that scene's
units, in place of the app's router. The viewer grants the overlay the
viewed app's scenes, a capture of its clicks, which it takes while the
element page or the browser is picking, and a `Rewriter` for its source,
which the element page's sliders edit. An app holds no other way to reach
another. A message sent with
`Link::ask`, and every edit, asks the receiver's host to hold the frame
until it is answered (`Front::asked`), so what the sender drew of it and the
answer are drawn together. Messages sent by link count towards the
receiver's fences like the host's own, and a front stops its app with a
message of its own rather than by closing the channel, which links keep
open.

Each scene says where it goes by `App::anchor` (`fairlightui-host/src/
layout.rs`): **docked** against an edge of the window, with the width it was
laid out across and how much of the canvas it takes, or over the **canvas**
in the units of the scene the canvas shows, drawn with whatever fit the
canvas has that frame. The window places every scene, and leaves the canvas
what the docks leave, from those at its size that frame. So a resize moves
the sidebar in the frame the window changes, while a change in what a panel
shows -- a hover, a sash dragged wider, a tab -- arrives a frame late with
the panel and the canvas moving together, as an app's content does. The
mark (`fairlightui-inspector/src/mark.fui`) is anchored to the canvas, so it pans
and zooms in the frame the scene does without the window knowing what it
is; it is told only how many scene units make a logical pixel, for the
outline's width.

A frame is held only for an answer: when one scene asks another for
something, the window takes a **fence** (`Front::fence`) in what was sent
the scene that answers, keeps it in a `fairlightui_host::hold::Hold`, and
holds the frame -- skips it, with the event loop
still taking input -- until every fence is reached or 16 ms pass. A fence is
reached when the scene taken was built after the app heard everything sent
before it, or the app has heard it all and found nothing to build; the build
thread wakes the window when it is. A finish slider's edit, which asks to be
answered, fences the viewed app, so the scene changes in the frame the slider
moves, as a click picked in the viewed scene fences the overlay, so the
browser's line and the mark move with it; a sidebar control that changes
the inspector fences the overlay, so the control moves with what it
changed. A pan, a key or a resize fences nothing. The first frame, which
shows the window and so cannot be woken, waits outright instead
(`Front::settle`) for a scene of each view built after everything it was
told. Where this is heading is in [the
unprivileged panels plan](plan-panels.md).

Consequences worth naming:

- **Damage tracking is a diff.** Compare frames; the union of changed
  instances is the damage region, and the lighting's reach widens it (§3.3c).
  Slint spends 33k lines (`partial_renderer.rs`) achieving this against a
  live property graph.
- **Snapshot tests are trivial and GPU-free** (§6).
- **A scene is a file.** The viewer serializes a `Scene` -- a list with its
  materials and rig -- as a `.flui`, so producing a scene and rendering one are
  separate programs, and the router can hit-test a file with no app code.

### 3.3 GPU passes

`fairlightui-gpu`, on wgpu, at the downlevel limits. Each pass knows one
thing: the geometry passes know shapes and nothing about light, the deferred
pass knows light and nothing about shapes, and the output pass knows the
display and nothing about either. That is why a scene carries no display
capability and the same scene shows on an SDR panel and an HDR one without
being re-authored.

**Geometry.** 53 of ~140 elements in the Slint UIs were rounded rects and
every gradient a vertical two-stop, so one instanced rect shader draws most of
a UI. Text (Slug, §2.1), fills and strokes have instanced pipelines of their
own writing the same attachments. A column series is one rect instance over
its whole box, its columns in the curve texture, so a gradient, texture or
profile lies over the series rather than restarting in every column. A series
draws at most one column per device pixel, and its *interior* column
boundaries snap to whole pixels: antialiasing each column independently made
two half-covered edges composite to three quarters, so a solid series was full
of holes as its boundaries drifted through the pixel grid. The outer edges
stay exact and antialiased.

Every primitive of a kind is one instanced draw, in a fixed order — rects
(columns included), fills, glyphs, strokes — so a frame issues the same
handful of draws however long its list. Within a kind, the list's order is the
draw order.

**Everything in the G-buffer must average to something true.** The whole
buffer is alpha-blended by coverage, which is how antialiasing comes out of
the shapes' distance fields with no MSAA, so an edge pixel holds the
coverage-weighted mean of what overlaps it. Each attribute is written straight
and the blender does the one multiply. Three consequences:

- **A material's numbers, not its id.** A material LUT indexed by id was built
  and removed: an edge between rubber (id 6) and plastic (id 2) blended to id
  5, bare aluminium, and a metal reads the dark rubber albedo as specular
  reflectance, so every rubber dome wore a black ring. Roughness, metallic and
  specular each interpolate to something true; an index never does.
- **A grain is stored at double angle**, as a vector whose length is its
  strength. A grain is an orientation, not a heading: at plain angle two
  identically brushed panels at 0 and π would average to a perpendicular
  grain. Doubled they coincide, and two grains at right angles average to no
  grain, which is what crossed brushing looks like. Linear or radial is
  resolved in the forward pass, per fragment about the primitive's own rect,
  so only a resolved direction blends.
- **Nothing can be bit-packed.** The blender works on the stored number, so
  two values packed in one channel mix into each other at every edge, and
  integer formats do not blend at all. Every attachment also spends its alpha
  on coverage.

Four attachments are the downlevel limit, and so is 32 bytes a sample, with an
8-bit RGBA target counted as 8 bytes. The main pass uses all four and every
channel; the 8-bit formats saved bandwidth (24 bytes a pixel actually moved,
not 32), not room:

| attachment | format | R | G | B | A |
| --- | --- | --- | --- | --- | --- |
| `albedo` | `Rgba8UnormSrgb` | albedo r | g | b | coverage |
| `gbuffer` | `Rgba16Float` | elevation | roughness | dim | coverage |
| `material` | `Rgba8Unorm` | metallic | specular | clearcoat | coverage |
| `emission` | `Rgba16Float` | emission r | g | b | coverage |
| `aniso` (layers pass) | `Rgba16Float` | grain vector x | y | spare | coverage |
| `layers` (layers pass) | `Rgba16Float` | coat roughness | sheen | sheen roughness | coverage |

Albedo is at most 0.9 and sRGB-encoded eight bits keep the darks a palette is
mostly made of; the material terms are fractions. Elevation and emission are
not, and keep half floats. Every layer a pixel is covered by writes and blends
all four, so these bytes are most of what the geometry and deferred passes
cost; narrowing to 24 made the geometry pass 11-20% cheaper. `dim` has a
channel rather than being folded into the albedo because it multiplies
radiance, specular and emission included (`Relief::dim` has the measurement:
scaling the paint leaves a dark panel 49% too bright).

The last two attachments are written by a second pass over the same
instances, the **layers pass**, skipped whole when no material in the frame
has anisotropy, a clearcoat or a sheen; the deferred pass then binds a 1x1
zero texel in their place. A frame of plain materials pays nothing for them.
The pass shares the main pass's coverage functions, and the two must agree on
alpha to the bit, since the deferred pass unmixes the grain by the albedo
target's coverage. The one channel left is `aniso`'s blue; past that, a third
attachment on the layers pass still fits — price it with
`examples/target_cost.rs` first.

**Deferred pass.** Reconstructs normals from the elevation, and applies GGX
specular (anisotropic where there is grain) lit from the nearest point of the
key's disc, fresnel with energy compensation, the reflection of an analytic
studio through a split-sum table integrated from the same model (smeared along
the grain by a bent normal), a clearcoat lobe of the coat's own roughness, a
Charlie sheen, the key's shadow and ambient occlusion. The key has a colour
(`key_color`), read at unit luminance so `key_intensity` stays the brightness
and a normalized rig still returns a grey surface's albedo; the ambient and
studio stay neutral, so a warm key gives warm lit faces over neutral shadows.
Anisotropy spends the lobe's width rather than adding any (Burley's split of
alpha keeps `ax * ay` constant), so brushing streaks a highlight without
brightening it.

**Occlusion and shadow attenuate light, not the pixel.** Both read the
elevation pyramid, one mipmapped `Rg16Float` texture of up to 9 levels, R the
mean height of a block and G the highest; a blurred level is the average
height around a point at that radius. They are two things, coupled to the rig
differently:

- **The shadow is the key being blocked.** It marches from each point towards
  the light, through a cone as wide as the key's disc (`key_softness`), so a
  shadow's edge is crisp at its foot and softens with distance, and a taller
  step casts a longer, softer one. **Azimuth points the shadow and elevation
  sets how far it reaches.** Before marching, it reads the pyramid's maxima
  over everything the march could reach and skips it where nothing there can
  block the cone, which is exact. It attenuates only the key's terms.
- **Occlusion is the sky being blocked**, so it ignores the key entirely and is
  not directional. A point is darkened by how far it sits below the mean
  height around it, at five radii doubling from `ao_radius`, as a slope, the
  steepest taken (a mean let the wide radii dilute the one that sees a small
  step best). It attenuates only the ambient terms.
- **Emission is never occluded**: a lamp in a crease is still a lamp. And a
  flat surface has no slope around it, so occlusion is exactly zero there and
  the rig's normalization survives.

The pyramid is skipped when neither is on. The march is the costliest thing in
a frame — half the deferred pass, before the early-out — which is what the
maxima channel is for. A half-resolution shadow was tried and was no faster:
its texels' samples are twice as far apart, which the texture cache serves
worse than the pixels saved.

**Emission is granted before bloom, and bloom spends the rest.**
`grant_emission` caps an emitter at what the display can show, and on SDR
that is 1.3 however hard it is driven, so a 6x indicator and a 12x alarm come
out the same. The G-buffer therefore carries the emission *asked for*; the
deferred pass grants it, and the bloom cut adds back what was refused
(`asked - granted`), so a display with no headroom spends it on area and still
says which is brighter. Granting on the peak channel keeps a hue from
desaturating as it is turned down.

**Bloom** cuts what exceeds `bloom_threshold` (diffuse white in the prelude:
since albedo cannot exceed 0.9, only emitters and specular glints pass it),
halves down a chain of up to six levels and tents back up it, adding each
level into the one above. One blur at one width gives a halo that stops dead
at the kernel's edge, which on a tall meter reads as streaks; summing blurs at
doubling widths has no edge and approximates the power law a lens scatters
by. A hairline has light only in the broad levels, so it needs more emission
than a solid shape for a matching halo. The output pass adds the chain's top
level as it reads the lit image, applies the output transform (§3A.5) and
encodes, so bloom is light tone-mapped with everything else rather than
screen-blended after.

**Rig lengths scale with the fit.** `ao_radius`, `bloom_radius` and the like
are scene pixels that travel outside the display list, so the host applies
`Lighting::scaled` beside `fitted`; otherwise a zoomed render is not the same
picture.

### 3.3a GPU resources, and where a material lives

All of it is in `crates/fairlightui-gpu/src/lib.rs`; the attachment layouts
are commented where `shaders.wgsl` declares them (`RectTargets`,
`GrainTargets`).

**No material table on the GPU.** A `MaterialId` stops at the instance
builders (`build_instances`, `build_glyphs`, `build_strokes`), which look it
up in the frame's `MaterialTable` and write the numbers into each instance:
roughness, metallic and specular, and the grain packed as `(strength, angle,
centre)`, the sign of the strength selecting radial. So the number of
materials costs nothing, editing one is a different instance buffer next
frame, and a host that patches a scene's materials (as the finish editor
does) needs no GPU call. A bordered rect is one instance carrying two of
everything, the face's terms and the band's.

**A brush is on the instance, on every primitive**, and the shader's
`brush_at` lays the gradient over the command's box. The rect instance is at
the downlevel limit on what a vertex stage may pass a fragment stage (15
vec4s), so its colours travel as packed half-floats.

**What lies over a surface is looked up, by slot.** A coat's two numbers and a
sheen's two, for each of two surfaces, had nowhere to ride, so the builders
dedupe each drawn material's layers and texture into the frame's `Layers`, up
to 256 slots, uploaded as a uniform array (`layer_table`; uniform because the
downlevel limits do not promise a fragment stage storage buffers). An entry is
three vec4 rows: the layers, then the texture as `(kind, cell, relief, tone)`
and `(gloss, stretch, detail, seed)`, lengths in device pixels. That is 12 KB
of a promised 16 KB, so **a fourth row would fit and a fifth would not**
without fewer slots. An instance carries one slot per surface; the fragment
shader writes the *numbers* it looks up, never the slot, so the G-buffer still
blends. The slot is found by the numbers rather than the id, so an instance
changes only when what it draws does. **A new per-surface term goes here.**

**Allocated once**, in `Renderer::new`: the pipelines, the `globals` and
`layers` uniform buffers (rewritten each frame), a sampler, and one 32x32
`Rgba32Float` of lookup tables integrated on the CPU — the split sum's scale
and bias (`lighting::dfg()`) and the sheen's directional albedo
(`lighting::sheen_table()`), read with `textureLoad` as the CPU preview reads
them. Output pipelines are built on first use per target format.

**Per viewport size**, pooled in `Targets` (the two most recent sizes): the
six attachments, `lit`, the elevation pyramid, the bloom chain (kept even when
the rig does not bloom, since the rig can change at the same size), the zero
texel, and the full-screen passes' bind groups, per whether the frame is
layered. Allocating these every frame once cost more than the rest of the
frame.

**Per frame**: three instance buffers (rects; fills then strokes; glyphs),
grown to the next power of two and never shrunk. The curve texture
(`Rgba32Float`, 1024 wide, two texels per glyph curve, column or path
segment) is kept and grown by doubling, and only its used rows are written;
paths are re-flattened into it every frame, which is the one cost that grows
with content detail rather than primitive count. Glyph outlines and set runs
are kept across frames by `fairlightui_text::atlas::TextCache`.

**Measuring.** `Renderer::measure` sums where each render's time goes —
instances, geometry, recording, submit, and the GPU — and, where the device
has `TIMESTAMP_QUERY`, each pass's own GPU time by label (`Timing::passes`).
The viewer prints it with `--timing`, and
`crates/fairlightui-view/examples/motion_cost.rs` draws the viewer's frames
offscreen on the best adapter. The GPU is most of a frame and grows with the
pixels; the deferred pass is the largest, and the key's shadow march most of
that. Commands outside the viewport are dropped by `flatten`, so the list is
bounded by the screen. Current numbers are in
[fairlightui-progress.md](fairlightui-progress.md).

### 3.3c Drawing only what was drawn, and only what changed

All of it is in `crates/fairlightui-gpu/src/damage.rs`.

**Every full-screen pass is scissored.** A frame's passes run over a
`Plan`: a region for the G-buffer, one per level of the pyramid and of the
bloom chain, one for `lit` and one for the output. Outside them each pass
would write what its target already holds. A frame drawn whole starts from
targets cleared, which are the last frame of a scene with nothing in it,
so its regions are what differs from that: everything drawn, and as far as
bloom spreads it. A layer of chrome over the window therefore costs the
pixels it covers, and an empty one costs nothing. The deferred pass also
returns early where nothing covers a pixel.

**A retained frame draws again only what changed.** Pixel mode
(`render_magnified`), which is how every host draws its scene -- the
viewer's window, and the plugin, phone and web hosts through
`Pane::draw_sdr` -- keeps its 1:1 frame, and with it a `Retained`: attachments of its own and everything
the last frame was drawn from (`Drawing`). The next frame is compared with
it:

- **Anything frame-wide differs** -- the globals, which hold the whole rig and
  the size, the format, the table of layers, or whether the layers pass runs
  -- and the frame is drawn whole. So is the first, and any after the
  texture is made again (`Retained::forget`).
- **Otherwise the instances are compared**, each kind as a sequence,
  aligned from both ends and pairwise where the middle is the same length.
  An instance is the same if its bytes are, with its indices into the curve
  texture taken out, and so are the entries those indices read: an entry
  that moved draws the same, and one rewritten in place (a path re-flattened,
  a meter's columns) does not. The quads of the ones that differ, old and new,
  are the region of the G-buffer to clear and draw again.
- **Each pass's region follows from what it reads**, never a margin set by
  eye. The pyramid's levels halve the region as a texel reads three by three
  above it. `lit` grows by `light_reach`: the normal's neighbours, the
  widest texel occlusion reads (twice its size: a bilinear tap reaches a
  texel and a half, and odd levels are not quite halved), and the longest
  shadow march. It is then cut to what any surface covers in either frame,
  since a pixel nothing covers is written as nothing. Bloom goes down the
  chain by the same halving and back up by the tent's reach, and since a down
  pass reads the level above in place, that level is drawn again wherever it
  is read. The output takes `lit`'s region and the top bloom level's.
- **Nothing changed is no pass at all**: the kept frame already holds it.

A swapchain's image holds nothing of the last frame, which is why the frame
is kept in a texture of the renderer's and copied to it: a full-window copy
every frame, a read and a write of four bytes a pixel, against a redraw of
what changed rather than of the window. A renderer keeps one such frame, so
one drawing several panes into the same size draws each against the
other's last; correct, since the comparison is with what the texture holds,
but whole.

`a_retained_frame_redrawn_in_part_is_the_frame_drawn_whole` steps a scene
through edits of every kind under rigs with and without each long-reaching
term and holds every frame to the one drawn whole, bit for bit. Halving the
occlusion term's reach fails it; so does dropping bloom's climb up the chain.

**What it costs.** Occlusion's reach is the large one: the prelude's
`ao_radius` reads the pyramid out to about 320 device pixels at 2x, so a
control that changes relights some 500 px round it, and bloom's coarse
levels spread further still. At 3840x2160 a nudged control costs about a
third of a whole frame; a still frame costs nothing.

**Shading only what is seen.** Rects are drawn back to front and blended,
so a fragment a later opaque rect covers was shaded for nothing, and a
procedural texture makes that expensive: in `swatches/stress.fui`, a
textured backdrop almost all under tiles cost about 7.5 ms of a 4K frame.
Before the rects pass, a depth-only pass draws each rect that can hide
anything, `occluder_vs`, over where it covers whole, at depth its index
times 2^-24, keeping the greatest. The rects pass and the layers pass draw
each rect at its own index, testing `GreaterEqual` without writing, so a
fragment survives only where no later rect covers it; the GPU tests depth
before shading. Fills, glyphs, strokes and the clears test `Always`.

It is exact because a fragment at alpha one in every target is written
whole by alpha blending, which keeps nothing of what was under it. Every
target's alpha is the brush's times the coverage, so a rect hides only
where both are one: both of the face's colours opaque, and the band's if
it has one (`brush_at` gives exactly the shared alpha between two equal
ones, which `mix` need not); coverage one, which is everywhere a pixel and
a half inside the box and clear of its corners, so the occluder is a cross
of two quads, each inset by the largest corner along one axis (a single
quad inset by the corner on both sides left 41% of a 62 by 68 tile with
6 px corners uncovered); inside its clip by a
pixel; and not carved, nor a column series, whose outlines are not the
box's. `what_a_later_rect_hides_is_not_shaded_and_the_frame_is_the_same`
draws every kind of cover both ways and holds them to the bit; loosening
any one of those conditions fails it. On the 780M at 4K the prepass costs
0.15 to 0.25 ms, and the rects pass went from about 20 to 11 ms on
`stress` and 3.5 to 2.4 on `library`. `Renderer::set_occlusion(false)`
shades everything, for tests and for measuring.

**The key's shadow at half resolution.** The key's march is most of the
deferred pass, and a soft shadow changes slowly across what it falls on.
At display scale 2 and up, `shadow_fs` marches once per block of two by
two, from the block's mean height, into a half-size RGBA16F target holding
the visibility and that height, and the deferred pass reads it in the
glow's bind slot, which it otherwise leaves unread. `key_visibility_here`
weights each of the four texels around a pixel bilinearly and by
`1 / (1 + dh^2)`, `dh` its height's distance from the pixel's in pixels, so
a lit edge does not take the shadow of the floor beside it: a bar
narrower than a texel came out 10 levels dark along its top with plain
bilinear. The lowest height rather than the mean darkened bevels facing
away from the key by a band. At 1x a texel is two logical pixels, wider
than a control's contact shadows, and it blended them away, so 1x marches
every pixel; the rule is in `Renderer::set_half_shadows`, which also
forces it either way for tests. On the 780M at 4K, deferred plus the new
pass went from 20.7 to 14.7 ms on `stress` and 10.9 to 8.8 on `library`;
against the march at every pixel, 1.5% of `stress`'s pixels move by more
than 2 levels and 0.08% of `library`'s.
`a_shadow_marched_at_half_resolution_is_nearly_the_one_marched_whole`
bounds it. Kept frames run the pass over the blocks of `lit` and a texel
more, for the upsample's reach past a block.

### 3.3b Procedural texture

A material's `texture` varies three things the G-buffer already carries —
albedo, roughness and elevation — in the main pass's fragment shaders
(`textured` in `shaders.wgsl`, `Texture::field` in `fairlightui-core`). It
needs no attachment and no pass: the deferred pass takes its normal from the
elevation, so relief added there is lit, coated, occluded and shadowed like
any profile.

- **The pattern** is gradient noise (PCG hash, quintic fade) over up to five
  octaves, each half the size of the last and weighted by `detail`.
  `Streaks` squeezes one axis by `stretch` along the grain, linear or around
  a radial grain's centre (the lattice made periodic in the angle so it meets
  itself). `Dimples` and `Pebbles` make the largest octave Worley cells: a
  dimple is `F1^2`, a bowl meeting its neighbours at ridges; a pebble is a
  smoothstep of `F2 - F1`, a plateau parted by grooves. Finer octaves are
  noise over them.
- **Band-limited by construction.** A UI has no perspective, so an octave's
  size in device pixels is known. Tone and gloss fade out from a 2px cell to
  1px (`TONE_FINEST`); relief from 4px to 2px (`RELIEF_FINEST`), since the
  normal is differenced over two pixels. What is finer is not drawn, so a
  texture never shimmers.
- **What is not drawn becomes roughness.** Each octave's slope is known
  statistically (`NOISE_SLOPE`, `DIMPLE_SLOPE`, `PEBBLE_SLOPE`, pinned by
  `the_slopes_are_what_the_fold_assumes`), so the faded relief is folded into
  the roughness as `alpha^2 + 2 sigma^2` (`Texture::fold`). Seen small, a
  textured surface is rougher rather than glossier, and zooming moves detail
  between the picture and the roughness.
- **Units and anchoring.** Lengths are scene pixels, scaled by
  `DisplayList::scale`. A rect's pattern is anchored at its corner; a glyph's,
  fill's or stroke's at its command's corner, so a pattern moves with what
  wears it and every glyph of a label shares one.
- **Seeds.** Each command carries `Physical::seed` (24 bits, exact as an
  `f32`), added to the material's seed, so two surfaces of one material
  differ. A document seeds an element by where it is written, the same path
  that keys it (§3.2), so a seed survives frames, reloads, state changes,
  scrolling and an `if` drawing something before it. A written `seed = n`
  restarts it, and on an instance starts its whole subtree from `n`, so two
  instances given one seed match. From Rust: `Node::seed`, or the builder's,
  or the `Id`'s, or 0.
- **Parity.** Integer hash and plain f32 arithmetic on both sides, so
  `the_cpu_preview_predicts_a_textured_surface` compares every pixel of a
  textured rect, every pattern and the fold, with `shade_flat`.

Cost is about 0.25 ms per octave per 1080p screenful of textured pixels on a
Radeon 780M (2026-11-18); a 3px texture evaluates two octaves, a 24px one five,
and a cell octave costs a little more than a noise one. Untextured surfaces
branch past it.

### 3.4 Interaction

```rust
pub trait Interaction {
    type Data;
    fn step(&mut self, ev: &Event) -> Phase<Self::Data>;
    fn is_active(&self) -> bool;
}
pub enum Phase<T> { Idle, Start(T), Update(T), End(T), Cancel }
```

`Click`, `Drag` and `Scroll`. Events carry their own timestamps, so a gesture
is data and a test is a list of them.

Hit-testing walks the display list front-to-back honouring the clip stack and
returns the topmost `Id` whose `Semantics::actions` accepts pointer input.

There is no per-control binding (`ui.bind(id, Drag, closure)` was sketched and
never built), because the display list *already declares* everything needed:
`Semantics` carries `Actions`, `Value { normalized, display }` and the
`Control` that says how a gesture drives it. So the router, `Ui::event`, runs
the interactions itself and emits generic intents with no registration at
all, and a document's controls are live with no code, since a document
applies an intent to the slot the control is bound to.

**Pixels to normalized, and why it is declared.** `Control::KNOB` is a fixed
200 px of vertical travel (a knob's rect is small but its range is not);
`Control::SLIDER` is `Travel::Horizontal(Extent::Own)`, the rect's own width,
so the thumb follows the pointer, which is what a track promises. Shift is
fine mode. Drag is **grab-relative** — the origin captured from
`Value.normalized` at `Start` — because absolute would make a knob jump to the
cursor. `Extent::Own` is why this is a declaration rather than a constant: a
control cannot name its own travel while building, because only the layout
knows it, so it declares the rule and the router resolves it against the rect
at the press. `stroke` makes a press act at once and a drag carry on to the
neighbouring stroked controls (`StrokeOver`), for grids of cells.

**Feel is not inferred from `Role`.** Switching on the role would make a
closed accessibility vocabulary double as the table of every feel a control
could have: a control that drags differently would have nowhere to say so, an
unrecognised role would silently inherit a knob's feel, and the two jobs pull
the enum in opposite directions (a11y wants it small and stable; behaviour
wants a variant per feel). **Nothing reads `Role` for behaviour** — only the
audit, to pick a size threshold. `Travel::None` with `SET_VALUE` is
meaningful: settable by automation or keyboard, not by dragging.

**Coordinates.** `Ui` holds the `Fit` and takes events in the window's
device pixels. Requiring callers to unfit first is one forgettable line, and
an embedder who forgets gets input silently offset by the letterbox.

**Three kinds of pixel, three sets of types** (`fairlightui_core::window`):

| pixels | types | what is in them |
| --- | --- | --- |
| a scene's | `geom::{Point, Size, Rect}` | a document's `px`, layout, the display list as built, semantics, hit tests |
| a window's device | `DevicePoint`, `DeviceSize`, `DeviceRect` | swapchains, every platform's pointer events, where a `Fit` lands |
| a window's logical | `LogicalPoint`, `LogicalSize`, `LogicalRect` | a host's own furniture (the viewer's sidebar, canvas and pan), CSS pixels, Android dp |

The conversions are the only ways across: a `ScaleFactor` between device and
logical, a `Fit` from scene to device (`point`, `unpoint`, `rect`, `content`),
and `LogicalSize::as_scene` for a scene that fills a window, one scene pixel
to one logical. An `Event` a host makes is an `Event<DevicePoint>`, the
default; the router moves it to an `Event<Point>` before anything hit-tests
it. Two places still hold one space in another's types, each documented
where it is: a list `DisplayList::fitted` made holds device pixels in geom
types, for the renderer, and whole device pixels travel as `(u32, u32)`
through the swapchain and the GPU API. A test that drives a `Ui` with no
fit says so: `Fit::IDENTITY.point(rect.center())`.

### 3.5 Application state and the intent model

The load-bearing decision for interaction. Three kinds of state get conflated
and must not be:

| | example | owner | lifetime |
| --- | --- | --- | --- |
| **Parameter state** | attack = 25 ms | the **app** (model, param store, host) | forever |
| **Interaction state** | "drag on `cfg/0` began at y=112, value 0.31" | the **toolkit** | one gesture |
| **View state** | hover, press, active id | the **toolkit** | one frame or gesture |

Selected tab is parameter state, not view state: it is app-meaningful and
persists.

```
Model  --scene(&Model, t)-->  Tree --layout--> DisplayList(+semantics)
  ^                                                    |
  |                                                    v
apply(&mut Model, Action)  <--  Ui::event(ev) ---------+
```

```rust
pub enum Action {
    Begin { id: Id },                        // CLAP begin_gesture
    SetValue { id: Id, normalized: f32 },    // param change
    End { id: Id },                          // CLAP end_gesture
    Cancel { id: Id },                       // Esc or right-click mid-drag
    Activate { id: Id },                     // button
    AltActivate { id: Id },                  // right click on a button
    StrokeOver { id: Id },                   // a stroke reached another control
    SetText { id: Id, text: Str },           // a text field, typed into
}
```

**The toolkit never mutates app state; it emits intents.** If the UI owned
parameter values it would need two-way sync with the host, and automation
would be a special case fighting the drag. With intents, a host automation
move and a user drag take the *identical* path: both change the model, and
the next build reads it. So a knob's drawn angle comes from the model, never
from the drag, and a host that quantizes a stepped param shows the truth on
the next frame with no reconciliation code.

**Begin and End are separate intents rather than inferred.** "A gesture is in
flight" is information a consumer needs and cannot reconstruct from a stream
of `SetValue`: a host groups a hundred automation points into one undoable
edit, suppresses smoothing, shows a touch indicator, knows when to resume
automation. `Cancel` is not `End`: "abandon and restore" is a different
instruction from "finish here".

**Values are normalized 0..1**, because the intent must be expressible by a
control that does not know the parameter's units or curve. A knob does not
know what dB is. That is also what CLAP and VST automate in.

**Stable ids are what let a rebuilt list carry a multi-frame gesture.**
`Id::new("cfg").indexed(i)` is an FNV hash of a name, so the list can be
thrown away every frame and a drag that began three frames ago still means
something. `Ui` keys interaction state by `Id`, never by index or pointer.

**An intent is data:** no reference, no closure, no lifetime, nothing
borrowed. `Clone + PartialEq + Debug`. The moment one wants a `&mut` inside
it, the model has broken and it is a callback with extra steps.

**Testable headless.** The whole loop runs with no GPU and no window:
synthesize events, assert the actions, apply them, assert the next display
list's `Value.normalized` moved.

#### How this compares

Two axes get run together, and they are orthogonal: whether the tree is kept
between frames, and whether a control changes its value itself or asks the
value's owner to.

| | the control writes the value | the control asks an external store |
| --- | --- | --- |
| **retained tree** | Qt/QML, Slint | JUCE + APVTS |
| **rebuilt view** | Dear ImGui, egui | Elm, Iced, **fairlightui** |

On the left, the control changes the value itself, by a binding the framework
keeps in sync (QML, Slint) or through a `&mut` (egui's
`Slider::new(&mut self.attack, ...)`). The model learns of a change after it
is made, as a bare series of writes. On the right, a store outside the
control owns the value. The control sends it requests and draws whatever the
store holds on the next frame, so a host that quantizes the value is shown
with no reconciliation.

Gesture brackets -- explicit begin and end around a drag, which a host needs
to group an undoable edit or show a touch indicator -- are a further property
of the right column, not the same one. JUCE and fairlightui have them; Elm and
Iced own their values the same way but, as commonly used, a slider sends only
the values.

This is the Elm architecture with IMGUI's interaction core — `Action` is `Msg`,
`apply` is `update`, and active/hover keyed by a hashed id is ImGui by way of
egui. Neither half is unproven. React, Flutter and SwiftUI all **rebuild a
cheap declarative layer and retain the expensive one**: the question is never
rebuild-vs-retain but where the retention boundary sits. Ours sits at zero
because nothing has needed it; §2.2a is the ladder for moving it.

What converges across JUCE (`SliderAttachment`'s
`beginChangeGesture`/`setValueNotifyingHost`/`endChangeGesture`), nih-plug and
CLAP is the **protocol**: gesture-bracketed writes to an external authority,
normalized values, the store as source of truth. Representing the writes as
*data* is our addition, validated by Elm and Iced in general UI but not by
audio prior art; it is justified here by serializable lists, headless testing,
and one mechanism shared with accessibility. Retained trees favour callbacks
for a mechanical reason: intents need a moment where the UI hands something
back, and a rebuild loop provides one every frame.

**The cost.** In Rust, boilerplate — egui's
`ui.add(Slider::new(&mut self.attack, ...))` is one line; an `App` needs an
id, a read in `scene`, and an arm in `apply` — and indirection. For a plugin
toolkit sharing values with a host that is worth paying; for a general desktop
toolkit egui probably wins. A document pays almost none of it: `bind =
model.attack` on the control is the read and the arm at once. And `apply`
growing per parameter, Elm's classic complaint, does not arise where the model
is a parameter table: a document's model already is one.

### 3.6 The UI is a document; Rust is mechanism

A UI is written in `.fui`, a small declarative language
([fairlightui-language.md](fairlightui-language.md)), and evaluated into the
same node arena a Rust `Builder` produces. Everything below the arena —
layout, the display list, rendering, routing, motion — is unchanged by it,
which is the point: the language is a front end, not a second toolkit.

**Rust holds mechanism; documents hold values and controls.**

- **No controls in Rust, and none built into the language.** A knob, a slider,
  a meter, a button are components in `uilib/` (`button`, `switch`, `toggle`,
  `float_switch`, `knob`, `slider`, `stacked_slider`, `response_slider`,
  `meter`, `stereo_meter`, `scrollbar`, `sash`, `panel`, `heading`, `cell`,
  `bar`, `field_row`, `tree_row`), pulled in with `use "…" as alias`. The
  language has only drawing primitives. A control written twice, once in Rust
  and once as a component, had two looks to keep in step, only one of which
  could be edited without a compile; the Rust widgets crate was deleted.
- **The defaults are a file.** `uilib/prelude.fui` holds the standard
  materials, the eight theme roles and the lighting rig, and every document is
  evaluated over it. A theme role exists because a component asks for it, so
  a document's `theme` block may restyle a role but not add one.
- **Light and dark are the document's.** A `theme light { … }` or `dark`
  block counts only under that scheme, and the host says which is in force
  (the viewer follows the window system, or `--scheme`). Light is paint, not
  exposure: a dimmed light panel is still dark-on-light, so polarity lives in
  the albedos.
- **The viewer's own chrome is a document.** Its sidebar is
  `crates/fairlightui-inspector/src/inspector.fui`, with a component for each of
  its pages, built from the same components. It decides nothing: the Rust
  behind each, controllers as an app's are, writes what the viewer keeps
  into it and turns a press on it into an action the inspector answers
  (§3.7).

Why it is affordable is the rest of this document. No callbacks (§3.5) means a
document never holds code; no reactivity (§2.2) means it is simply evaluated
again, with nothing to invalidate. The cost is measured: evaluation is most of
a document frame, and the cliff is about 500 sliders where Rust's was about
2000. What it buys is that a look, a layout or a whole control changes on save
with the program running and its model intact — hot reload came from this,
not from reloading a dylib — and that one theme reaches every control because
every control reads it.

Where Rust is still needed it sits *behind* a document: a controller behind a
component (`fairlightui_lang::Hosted`), reading and writing that instance's
slots, or a host writing the model directly. Building nodes in Rust remains
possible, through `Builder` and an `App`, and is what the renderer's tests
and the stage benchmarks do.

### 3.7 The viewer's chrome, and whose rig is in force

The sidebar is a second scene, drawn over the first with
`Renderer::render_over`, and lit by its own document's rig. That is why it is
a scene rather than more nodes in the first: switch every layer of the
viewed scene's lighting off and the controls that switch them back must not go
dark with it.

**The canvas is a hole, not a clip.** The renderer leaves alpha at zero where
nothing was drawn, so the sidebar simply does not draw the canvas, and no
scissor has to be threaded through every pass and the bloom chain. The cost of
that is that **the sidebar must stay opaque**: a translucent one would show the
scene sliding under it. The deferred pass writes premultiplied colour, so the
composite is `PREMULTIPLIED_ALPHA_BLENDING`; ordinary alpha blending would
apply coverage twice and draw every overlay edge at a quarter where it wanted
a half.

**One rule reconciles two rig sources.** A document's `lighting` block is
evaluated every build, so a document can animate its rig, and the sidebar
cannot simply own it. While following, the sidebar's stored rig is overwritten
from the scene each frame; while overriding, it is not. So the sliders show
what is being drawn, and touching one adopts the rig with no special case:
the drag is relative to the value the slider declared, which is the scene's,
and the first `SetValue` flips the source. Switching back keeps the edits, so
the pair is an A/B between the authored look and yours. The layer switches
(key, ambient, specular, relief, occlusion, bloom) multiply whatever is in
force rather than adopting it, since the common question is "what is relief
doing here", not "what would another rig look like". A per-field tri-state was
the alternative, and a third visual state on a dozen sliders is not legible.

**Three panels, and the sides have the height.** The browser docks against
the window's left, the sidebar against its right, and the top bar against
its top, between the two: the sides keep the window's whole height, and the
bar spans what they leave and grows down, taking the top of the canvas, as
`Edge::Top` in `fairlightui_host::layout` places it. The bar holds what the
viewer does whichever page the sidebar shows -- the drafts' undo, redo,
revert, commit and comparison, the zoom and the scheme -- so the sidebar's
room is its pages'. All three start folded to their switches, the bar's in
the middle of the top, and a panel opened in a window too small for it
grows the window.

---

## 3A. HDR

A hard requirement: emissive elements must genuinely exceed diffuse white, not
merely be the palest thing that fits in 8 bits. [hdr-primer.md](hdr-primer.md)
is the background.

### 3A.1 Two separable things

**An HDR pipeline** means compositing in unbounded linear light at floating
point, running bloom before any tone curve, and applying an output transform
last. This works on every backend and every display, and it is most of the
perceptual win: highlights bloom instead of clipping per channel, and a hue
does not skew as it brightens.

**HDR output** means values above SDR white actually reach the panel. That is
gated by the platform, the display, and — for a plugin — the host.

So **the pipeline is always HDR; the output transform is a swappable last
stage**, and SDR is one output transform among several rather than a
different renderer.

### 3A.2 Platform reality for output

| Platform | Mechanism | Verdict for a plugin |
| --- | --- | --- |
| macOS | EDR, opted into **per `CAMetalLayer`**: `wantsExtendedDynamicRangeContent`, an extended-linear colour space, `rgba16Float`. Detect via `maximumPotentialExtendedDynamicRangeColorComponentValue > 1`. | **Workable.** A child view can set it on its own layer. Caveat: it flips the whole screen's compositor into EDR, changing how the host and other apps composite, and `currentEDRHeadroom` ramps over seconds and moves with brightness. |
| Windows | DXGI **flip-model** swapchain is mandatory. FP16 defaults to scRGB; `R10G10B10A2` needs `SetColorSpace1(G2084_P2020)`. | **Workable but conditional.** `CreateSwapChainForComposition` suits an embedded child. Output is clamped unless the *desktop* is in Advanced Color mode. |
| Linux/X11 | None, and none planned. | **Not available.** |
| Linux/Wayland | `color-management-v1` (wayland-protocols 1.41, 2025), reaching applications through EGL and Vulkan; needs a compositor that implements it and Mesa 25.1+ or NVIDIA 595.58+. | **Emerging.** Opportunistic. |

### 3A.3 Why wgpu, not OpenGL

OpenGL has no standard HDR swapchain: it is deprecated on macOS, where EDR
lives in CoreAnimation and Metal; it has no Advanced Color path on Windows;
and Wayland's colour management reaches applications through EGL and Vulkan,
not GL. wgpu exposes what is needed: `SurfaceConfiguration::color_space`,
capabilities reporting supported spaces,
`SurfaceColorSpace::{ExtendedSrgbLinear, ExtendedSrgb, Bt2100Pq}`, and
`Surface::display_hdr_info` (peak and SDR-white nits, EDR headroom,
primaries).

The most common setup error, worth stating once: **`ExtendedSrgbLinear` is
scRGB and takes linear values; `ExtendedSrgb` is the same range
sRGB-encoded.** Our shaders write linear, so it is the former.

The plugin window follows: `fairlightui-baseview` uses baseview 0.4.2, on
raw-window-handle 0.6, whose handle goes to wgpu's `create_surface` with no
translation, and the toolkit owns its surface rather than drawing into
someone else's framebuffer.

The web host, `fairlightui-web`, is SDR on every browser. A canvas offers no
`*Srgb` format, so it is drawn through an `*Srgb` view of an 8-bit one
(`drawn_format`); and a float canvas's extended range is `ExtendedSrgb`,
encoded, not the linear `ExtendedSrgbLinear` the output pass writes, so
taking it would need an encode step this renderer does not have.

### 3A.4 Working space and encoding

- **Colours are unbounded linear.** `Color` stores linear light; `Color::hex`
  converts sRGB literals through a 256-entry const table so themes stay
  constants. Alpha is coverage, in 0 to 1.
- **`darker`/`brighter` scale light**, so `darker(1.0)` really is half — a
  deliberate break from Slint's HSV-value manipulation.
- **Emission is a multiple of diffuse white**, on the `Finish` rather than the
  material. An indicator's window is its own albedo, a fraction of its hue, so
  an idle indicator is a dark tinted window and a lit one a lamp behind it.
- **Strength is intent, not a promise.** `OutputTransform::grant_emission`
  hands out as much over-white as the display has headroom for, plus a small
  allowance so an SDR indicator still reads as lit. Forcing an authored 6x
  through an SDR tone curve costs saturation — an accent arrives as a pale
  wash — so the display is asked what it can pay.
- **Bloom runs before the tone curve** and thresholds in absolute terms
  rather than on a 0-to-1 luminance.
- **Dither belongs after the output transform**, at output bit depth. The
  output pass dithers an 8-bit target and leaves a float target and an image
  read back undithered (`dither_step`).

### 3A.5 Output transforms

Three, selected at runtime from surface capabilities:

1. **HDR, scRGB or PQ.** Scale by the reference white level, no tone curve for
   in-range content, a gentle rolloff approaching peak. Emissives exceed
   paper white because the display can show it. On Windows scRGB, where 1.0
   is anchored at 80 nits, `Frame::white_scale` lifts diffuse white to the
   user's setting, after the curve.
2. **SDR: Khronos PBR Neutral, without its black toe.** Our case is its stated
   case: sRGB-authored colours that must land exactly, well-exposed,
   greyish lighting. ACES and AgX both lose saturation, and with
   Rec.709-bounded inputs they make bright yellows, greens and blues
   unreachable, so a theme colour would come out wrong. PBR Neutral does not
   compensate for the Abney effect (very bright reds go pink, blues purple);
   AgX does but over-rotates blue toward cyan.

   The published operator subtracts a black offset first — a filmic toe for
   captured content with a real black point. Against a dark synthetic UI it
   is unusable: `#101014` becomes `#010107`. The compression above the knee is
   kept; the toe is not (`pbr_neutral_toe_offset` carries the measurement).
   Diffuse white maps to 0.88 rather than 1.0, deliberately: a UI whose white
   sits at the ceiling has nowhere to put a glow.
3. **Linear/none**, for tests and the snapshot harness.

Khronos suggests splitting transforms per pass — neutral for surfaces, filmic
for HDR effects — and the deferred pass is a natural seam for that if one
transform ever disappoints.

### 3A.6 What HDR does not change

The display list, layout, hit-testing, semantics and the snapshot harness are
unaffected: they carry colours, and colours got a wider range. The snapshot
format prints an sRGB hue plus an explicit `x2.50` factor when a value
exceeds white, so an HDR value can never be mistaken for a clamped one in a
diff.

---

## 4. Dependencies

Small, single-purpose, permissive. No integrated vendor stack.

| Layer | Crate | License | Why |
| --- | --- | --- | --- |
| Layout | **taffy** 0.15 | MIT | Flex row/column, gap, padding, align, grow, %, and absolute position with four-sided inset. Text measured via `compute_layout_with_measure`. |
| Text shaping | **harfrust** 0.16 | MIT | The Rust port of HarfBuzz, on the same read-fonts as skrifa. Shapes each run of one face inside `Shaper`. |
| Line breaking | **unicode-linebreak** | Apache-2.0 | UAX #14 break opportunities; the fit is `fairlightui-text/src/wrap.rs`. |
| Glyph outlines | **skrifa** 0.50 | Apache-2.0/MIT | A flat list of quadratics per glyph, which the Slug shader reads. |
| Glyph rasterization | **Slug**, ported to WGSL | patent public domain; MIT reference shaders | §2.1. |
| GPU | **wgpu** 30 | MIT/Apache-2.0 | §3A.3. |
| Windowing | **winit** 0.30, **baseview** 0.4.2 | Apache-2.0/MIT | winit for the viewer, baseview for a plugin's editor; neither is the toolkit's (§5). |
| Document | **bcts**, **salsa** | Apache-2.0/MIT | The `.fui` parser and its incremental database, in `fairlightui-lang`. |
| Scene file | **postcard** | MIT/Apache-2.0 | `.flui`, in `fairlightui-view`. |
| Everything else | **rmx** (rustmax) | MIT/Apache-2.0 | serde, clap and the rest, through its re-exports (§5). |

**Deferred: parley**, for bidi and `parley::editing`. It pins an older font
stack than this one, and text input was built without it, on
`fairlightui_core::edit::TextEdit` and **unicode-segmentation**
([text-entry.md](text-entry.md)). `Shaper` is the seam.

**Not femtovg.** With Slug for text and the shader doing paths, femtovg's
remaining job is nothing, and it would re-introduce a canvas abstraction
between us and the G-buffer — the exact shape of the problem we left.

**Not lyon.** Flattening is ~300 lines in `fairlightui-core/src/path.rs`, and
the stroke (by distance) and fill (by winding) are fragment-shader work over
the flattened segments, so there is nothing for a tessellator to do.

**Not vello, yet.** The right long-term rasterizer and permissively licensed,
but `vello_hybrid` is `0.0.x` with no stability guarantee. The display-list
boundary lets it swap in later without touching anything above.

**Not egui.** `epaint::Shape` is genuinely a display list, but egui's
immediate-mode core fuses input, layout and paint, with no path to
per-primitive material metadata short of a fork.

---

## 5. Crate layout

```
crates/
  fairlightui-core/      Scene, Node, Finish, Relief, Semantics, build, taffy layout,
                         display list, fit, hit-test, interactions and Ui,
                         motion, lighting, output transforms, textures.
                         No GPU, no windowing, no font.
  fairlightui-text/      HarfRust shaping, line breaking, skrifa outlines for
                         Slug, the text cache, and the bundled faces (Roboto,
                         Roboto Mono, Twemoji).
  fairlightui-icons/     the Lucide icon set, as stroked paths.
  fairlightui-lang/      the .fui language: parser over bcts, schema, check
                         pass, evaluator, components, schemes, highlighter.
  fairlightui-gpu/       wgpu renderer: instanced geometry, G-buffer, deferred
                         lighting, bloom, output transforms, offscreen
                         readback, pass timing.
  fairlightui-host/      what every host shares, with no window library: the
                         App trait, the editor between input and a scene,
                         the Front that builds on a thread of its own, an
                         app's views, and the capabilities apps reach each
                         other by, frame
                         scheduling and holds, layers over a window's app
                         and their layout and routing, the glyph atlas,
                         document hosting and reload.
  fairlightui-view/      the window host and the viewer binary on it:
                         window, PNG output, the .flui scene file, and the
                         viewer's overlay as an app of its own, in four
                         views: the sidebar (§3.7), the top bar, the
                         browser and its mark; the examples.
  fairlightui-baseview/  the plugin host: a wgpu surface on a baseview window
                         the plugin's host owns.
  fairlightui-web/       the web host: WebGPU, or WebGL2, in a page's canvas;
                         `openDocument` for the website's demos.
  fairlightui-android/   the Android host: a NativeActivity's window, and the
                         swatch library as an APK.
  fairlightui-mobile/    a phone-sized test app, swatches/mobile.fui, as an APK.
  fairlightui-system/    what the system says of its reader, asked of each
                         platform: the text size. The hosts' `system`
                         feature, on by default, is how they depend on it.
  fairlightui-test/      snapshot harness, UX audit.
  fairlightui-gen/       .fui documents grown from a seed, for benchmarks and
                         testing the language.
  fairlightui-formal-tests/  the check pass held to the Lean model in formal/.
  fairlightui-cli/       the `fairlightui` binary; `fairlightui docs` builds
                         the website.
  fairlightui/           an empty facade, from the workspace template.

uilib/                   the controls as .fui components, and prelude.fui,
                         the materials, theme and rig every document starts
                         from (§3.6).
swatches/                sheets of the library, the shading and the motion,
                         as documents.
```

Rules, cheap to keep and expensive to recover:

- **No synth4 dependency, in any direction.**
- **Third-party crates come in through `rmx`** where rustmax re-exports them
  (serde, clap, rustc-hash, ...). Every crate of the workspace depends on it,
  with the `rmx-profile-portable` profile, which builds for the web and
  Android as well as the desktop. Crates it does not re-export — taffy,
  skrifa, harfrust, wgpu, winit, baseview, bcts, salsa — are direct. Keep
  that set small: a reusable toolkit wants a modest footprint.
- **Windowing stays outside the toolkit.** The toolkit consumes events and
  produces a display list; it does not own a window or an event loop. The
  hosts, `fairlightui-view`, `fairlightui-baseview`, `fairlightui-web` and
  `fairlightui-android`, do, and share everything but the window through
  `fairlightui-host`.
- **`fairlightui-core` has no GPU dependency**, which is what makes snapshot
  testing trivial and keeps the renderer replaceable.

---

## 6. Testing

The display list makes most of this GPU-free.

- **Snapshots (primary).** `DisplayList::snapshot` serializes a list to text
  and `fairlightui_test` diffs it against a checked-in file. Deterministic, no
  GPU, no window, millisecond-fast; the diff names the element and the number
  that moved rather than showing a changed PNG. Every `uilib/` component is
  snapshotted in its states (`fairlightui-lang/tests/uilib.rs`), and the
  swatch sheets in each scheme.
- **Pixels (secondary).** Offscreen wgpu renders read back and asserted on
  (`fairlightui-gpu/tests/render.rs`, `fairlightui-desktop/tests/fit.rs`), for
  shading, text and the things a display list cannot capture. The CPU's
  flat-shading reference (`shade_flat`) is held to the GPU within a level or
  two, tinted keys and textures included.
- **Interaction.** Feed `Ui::event` timestamped events, apply the intents it
  returns, and assert the next frame changed. No window and no GPU.
- **Documents.** The worked documents are parsed, evaluated, laid out and
  driven by the suite (`fairlightui-lang/tests/`), and the viewer's `--check`
  says whether any one file is fine.
- **UX audit.** `fairlightui_test::Audit` iterates the list, reads
  `Semantics`, and checks touch-target and legend-size thresholds (from
  synth4's UX checklist). No reflection.
- **Benchmarks** are examples, not tests: `bench`, `scale`, `stages` and
  `motion_cost` in `fairlightui-view`, `stage_cost`, `stroke_cost` and
  `target_cost` in `fairlightui-gpu`. Compare within a run; the shared
  machines vary by ±20% between runs.

---

## 7. Risks

- **Nothing ships on it yet.** synth4's plugins still run Slint; the
  compressor is a document the viewer opens. Capability is ahead of
  deployment, and the risk of more capability is finding late that something
  structural fails inside a host. Documents are read from the source tree,
  and the CLAP adapter is unwritten; [fairlightui-progress.md](fairlightui-progress.md) keeps the
  list.
- **The evaluator is the wall.** A document frame is mostly evaluation, and
  the cliff is ~500 sliders. Build-only-when-changed hides it for most frames;
  a screen that changes every frame does not get that, and virtualization
  (§2.2) is not built.
- **Text quality.** HarfRust shapes and Slug rasterizes; the gap between
  "glyphs appear" and "glyphs look right" is subpixel positioning, gamma and
  stem darkening. This is where home-grown toolkits look subtly wrong.
- **HDR is conditional and must degrade silently.** X11 has no path,
  Wayland's is new, Windows needs the desktop in Advanced Color, and macOS EDR
  alters compositing for every app on screen. The SDR transform is the common
  case and has to look right on its own merits.
- **We own the bugs.** That is the deal, and it is a good deal only because
  the surface is bounded (§1). Every menu, dialog, table and tooltip added
  weakens the argument. Revisit deliberately, not by drift.
- **Accessibility.** `Semantics` is declared but no AccessKit backend consumes
  it, and only a text field takes keyboard focus. Decide explicitly whether it is in
  scope; do not let it become "someday".

---

## Appendix A — Slug implementation essentials

From Lengyel, JCGT 6(2), 31–47, 2017 (<http://jcgt.org/published/0006/02/02/>,
open access). A glyph contour is a sequence of quadratic Béziers
`C(t) = (1−t)² p₁ + 2t(1−t) p₂ + t² p₃`, with control points translated so the
pixel being shaded is at the origin.

**A.1 Roots.** For a ray along +x, solve `Cy(t) = 0`:

```
a = y₁ − 2y₂ + y₃    b = y₁ − y₂    c = y₁
t₁ = (b − √(b²−ac)) / a       t₂ = (b + √(b²−ac)) / a
```

If `a ≈ 0`, use `t₁,₂ = c / 2b`. When `b²−ac` has no real roots (classes C and
F), clamp it to zero so `t₁ = t₂ = b/a`; the two contributions then cancel.

**A.2 The robustness trick, which is the paper's contribution.** Do *not*
range-check `t ∈ [0,1)`; that is where the precision failures live. Classify
on the signs of the translated y-coordinates instead:

```
code = ((y₁ > 0) ? 2 : 0) + ((y₂ > 0) ? 4 : 0) + ((y₃ > 0) ? 8 : 0)
bits = 0x2E74 >> code
if (bits & 1) and Cx(t₁) ≥ 0:  winding += 1
if (bits & 2) and Cx(t₂) ≥ 0:  winding −= 1
```

`0x2E74` encodes all eight equivalence classes. A contour tangent to the ray
at a shared control point falls out correctly with no special handling, and
there is no branching, so shader thread groups stay coherent.

**A.3 Antialiasing.** Accumulate fractional coverage rather than an integer
winding: `f = saturate(m · Cx(tᵢ) + ½)` for a ray in +x, where `m` is pixels
per em. Averaging rays along both axes gives acceptable isotropy, and is what
is built.

**A.4 Band acceleration (not built).** Divide each glyph into up to 16
horizontal and vertical bands, store per band the curves crossing it sorted by
maximum coordinate, and break once `max{x₁,x₂,x₃} · m < −½`. The *band split*
— halving bands at the median so far pixels cast in the negative direction —
introduces divergence, and Lengyel makes it opt-in for large text; at our
sizes, skip it.

**A.5 Extensions.** Inflating the pixel footprint with a wider filter gives
glow and drop shadow from the same machinery; band widths must then be
expanded by half the largest pixel size.

**A.6 Licensing.** US 10,373,352 dedicated to the public domain by terminal
disclaimer effective 2026-03-17; the paper is CC BY-ND 3.0; reference shaders
are MIT at <https://github.com/mightycow/Sluggish>.

---

## Sources

Full bibliography: [fairlightui-bibliography.md](fairlightui-bibliography.md).
Papers cited directly by this design:

- Lengyel, *GPU-Centered Font Rendering Directly from Glyph Outlines*, JCGT 6(2), 31–47, 2017 — <http://jcgt.org/published/0006/02/02/>
- Kirisame, Wang & Panchekha, *Spineless Traversal for Layout Invalidation*, PACMPL 9(PLDI) Art. 219, 2025 — doi:10.1145/3729322, arXiv:2411.10659
- Blouin & Jézéquel, *Interacto: A Modern User Interaction Processing Model* — arXiv:2105.13428
- Qiu, Sun, Xia, Zheng & Peng, *CI4A: Semantic Component Interfaces for Agents* — arXiv:2601.14790
- Zhang et al., *Screen Recognition: Creating Accessibility Metadata for Mobile Applications from Pixels* — arXiv:2101.04893
- Wörister, Steinlechner, Maierhofer & Tobler, *Lazy Incremental Computation for Efficient Scene Graph Rendering* (draft), VRVis, 2013
- Czaplicki & Chong, *Asynchronous Functional Reactive Programming for GUIs*, PLDI 2013
- Levien & Uguray, *GPU-friendly Stroke Expansion* — arXiv:2405.00127
- Kilgard, *Polar Stroking* — arXiv:2007.00308
- Meyerovich & Bodik, *Fast and Parallel Webpage Layout*, WWW 2010
- Badros, Borning & Stuckey, *The Cassowary Linear Arithmetic Constraint Solving Algorithm*, ACM TOCHI 8(4), 2001
- *Signal-First Architectures: Rethinking Front-End Reactivity* — arXiv:2506.13815

Non-paper:

- [Slug patent dedicated to the public domain, 2026-03-17](https://terathon.com/blog/decade-slug.html) · [reference shaders, MIT](https://github.com/mightycow/Sluggish) · [`sluggrs`, Rust/WGSL](https://github.com/folknor/sluggrs)
- [`parley::editing` docs](https://docs.rs/parley/latest/parley/editing/index.html)
- [Vello status, Linebender 2026 Q1](https://linebender.org/blog/tmil-25/)
- [slint-ui/slint PR #7106 — reducing the `ItemRenderer` API surface](https://github.com/slint-ui/slint/pull/7106)
