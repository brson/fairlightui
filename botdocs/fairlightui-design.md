# fairlightui — Design and MVP

A GPU-accelerated UI toolkit where every drawing primitive carries physical
surface metadata (elevation, material, specularity) alongside its color, so
that depth and lighting are computed by a deferred pass rather than
hand-painted by an artist.

Developed in the synth4 tree under `crates/fairlightui-*` and **never
synth4-scoped**: no dependency may point at a synth4 crate. It moved to this
repository once the MVP landed, which is what that rule was for. Where this
document names a synth4 crate below, it is naming a consumer that lives in the
other repository.

**Building a UI on this?** Read `botdocs/fairlightui-authoring.md` instead.
This document is about why the toolkit is shaped the way it is.

Companion documents: `botdocs/fairlightui-language.md` (the `.fui` document
language, which is how a UI is written, §3.6), `botdocs/fairlightui-progress.md`
(status against the milestones), `botdocs/fairlightui-bibliography.md` (the
reading), and the two reports that led here — `botdocs/report-slint-material-metadata.md` (why
extending Slint doesn't get us there) and `botdocs/report-custom-ui-toolkit.md`
(the measured feature surface and the licensing case for owning the stack).

---

## 1. Thesis

Three claims, each measured rather than assumed:

1. **The scene should be data.** Slint's one genuinely valuable idea is that
   renderers see primitives, not widgets. We keep that and make the boundary
   a flat display list instead of a 22-method trait, so a single tree walk can
   feed a color pass, a material pass, hit-testing, accessibility, and tests.

2. **The surface we must own is small.** Across every `.slint` file in the
   workspace — a CLAP plugin, a wavetable editor, and a sample browser, 3200
   lines — there are **twelve** builtin element types, eleven gradients (all
   `180deg`, all two-stop), four stroke-only paths, one image, and one text
   input. This is the only reason writing a toolkit is defensible.

3. **Physical metadata belongs on the primitive.** The compressor knob is six
   nested inset circles faking rim light with baked `180deg` gradients, and
   14 of the 24 colors in its theme exist only to sustain that forgery. They
   cannot respond to the light-angle slider, because they are painted.

Claim 2's count — "four stroke-only paths, one image" — was taken across the
whole workspace and is the reason the path renderer was built for two-segment
knob pointers. It is also the count that expired: the *other* UIs want waveforms,
EQ curves and envelopes, which are many-point paths, and reading them is what
produced `report-gpu-stroking.md`. A surface measurement is only as durable as
the set of UIs it was taken over.

---

## 2. What the papers changed

Four decisions came out of the reading. Recording which, because the rest of
this document reads as arbitrary otherwise. Full citations are in
`botdocs/fairlightui-bibliography.md`; the technical detail this design
actually depends on is reproduced here and in Appendix A, so nothing needs
refetching to start work.

### 2.1 Slug — text with no atlas (decision reversed)

Lengyel, *GPU-Centered Font Rendering Directly from Glyph Outlines*, JCGT
6(2), 31–47, 2017 — <http://jcgt.org/published/0006/02/02/> (open access,
CC BY-ND 3.0) — renders antialiased glyphs directly from quadratic Bézier
outlines in a fragment shader, computing winding numbers analytically. No
texture atlas, no SDF, no cache. The contribution over Loop-Blinn (SIGGRAPH
2005) is a robust classification of the eight equivalence classes of a
quadratic's y-coordinate signs, which eliminates the sparkle and streak
artifacts that killed earlier direct-evaluation methods.

I had planned a swash glyph atlas. Three things make Slug clearly better here:

- **Our UI scales continuously.** `compressor.slint:944` computes
  `scale = min(window/reference)` and every font size in the file is
  `Npx * root.scale`. Font sizes are therefore arbitrary, fractional, and
  never repeat between window sizes. An atlas either blurs (bilinear
  magnification) or thrashes (re-rasterize per size). Slug is
  resolution-independent by construction.
- **Analytic coverage in the fragment shader** means the material pass gets
  *exact per-glyph coverage* for free. Both prior reports concluded that text
  would have to stay flat in the height buffer because femtovg's glyph
  rendering is unreachable. Owning this removes the compromise: engraved and
  embossed text become real.
- The paper's §6 notes that inflating the pixel footprint and applying a
  wider filter yields glow and drop shadows from the same machinery — which
  is the machinery we already want.

**Licensing, which is the whole point of this project:** Slug was patented
(US 10,373,352) and commercially licensed by Terathon until Lengyel dedicated
the patent to the public domain via a terminal disclaimer effective
**2026-03-17**, with reference vertex/fragment shaders released under MIT. It
is now unencumbered for any purpose. There is Rust prior art in
[`sluggrs`](https://github.com/folknor/sluggrs) (MIT/Apache/Zlib), a WGSL and
wgpu implementation over `skrifa` and `cosmic-text`. §3A.3 moves the backend
to wgpu for unrelated reasons, which makes that port directly relevant rather
than merely indicative.

Storage is modest for Latin: the paper measures Arial (3223 glyphs, 894 KB
`.ttf`) at a 4096×11 curve texture plus a 4096×55 band texture, 1549 KB of
processed data. Times is 4096×16 / 4096×85. CJK is another matter — JhengHei
(29,386 glyphs) needs 4096×507 / 4096×2350 and 52 MB.

The algorithm's implementation essentials are reproduced in **Appendix A** so
work can start without the paper in hand.

### 2.2 Rebuild-per-frame is right, and virtualization is why

Kirisame, Wang & Panchekha, *Spineless Traversal for Layout Invalidation*,
PACMPL 9(PLDI) Article 219, June 2025 (doi:10.1145/3729322, arXiv:2411.10659)
gives the number that settles this. A Chrome trace of YouTube:
2301-node layout tree, **23 nodes actually dirty, 2.1 ms** — and that frame
drops. Even highly-tuned incremental layout is expensive at web scale, and
most of the cost is cache misses walking auxiliary nodes to *find* the dirty
ones.

Our trees are ~200 nodes of trivial flexbox. So: no incremental layout, no
reactive property graph, no dirty bits.

**Measured.** The compressor is a document, and a frame of it -- evaluating
the document as well as building, laying out and flattening what it says -- is
**357 us for 78 commands, 2.1% of a 60 Hz frame**
(`crates/fairlightui-view/examples/bench.rs`, measured 2026-11-16). That is one
order of magnitude below Chrome's 2.1 ms, not two, and the decision stands
comfortably on it.

`examples/scale.rs` measures where the cliff is: a grid of `uilib/slider.fui`
instances, as a document would use them. Measured 2026-11-16, release build,
on a shared container where run-to-run variance is about +/-20%:

| sliders | commands | us/frame | of 16.7 ms |
| --- | --- | --- | --- |
| 32 | 129 | 824 | 4.9% |
| 128 | 513 | 2882 | 17.3% |
| 512 | 2049 | 16060 | 96.2% |
| 1024 | 2561 | 35186 | 210.7% |

So a frame's budget goes at roughly **500 document sliders**. When the same
grid was the Rust `config_slider` it went at roughly 2000, and 512 was a fifth
of a frame: the document's own evaluation, every frame, is about four
fifths of what a slider costs now, and that is the price of §3.6. Note the
caveat in `scale.rs`: past 512 sliders the grid overflows the test viewport and
clipped rows emit no commands, so the command count undercounts the work while
the frame still pays for every node. That is why us/cmd appears to climb rather
than holding flat; it is the denominator, not superlinearity. **The honest
independent variable is nodes, not commands.**

That is still a comfortable margin for a plugin UI -- the compressor is a
fiftieth of a frame -- but the wall is four times nearer than it was, and it is
the evaluator's rather than layout's (§2.2a).

The paper also marks that cliff. If a fairlightui screen ever reaches thousands
of nodes — a sample browser with 10k rows — rebuild-per-frame stops being
free. The answer is **bound the tree, don't incrementalize the traversal**:
virtualize so only visible rows are built. That keeps one simple invariant
forever instead of importing an incremental layout engine. Note that retention
would not save us there either; every toolkit virtualizes long lists, retained
or not.

### 2.2a Where the time actually goes

`examples/stages.rs`, at 512 sliders / 2049 commands, as first measured
(the stages of a frame built directly in Rust, so no document is evaluated):

| stage | cost | share |
| --- | --- | --- |
| build (view -> tree) | 262 us | 4% |
| **layout (taffy + text)** | **6179 us** | **94%** |
| flatten (tree -> display list) | 123 us | 2% |

and re-running layout with metrics that do no font work gave 3268 us, so
**about half of layout was text measurement**.

This contradicts the obvious guess and is the reason to keep the benches. The
two stages that would parallelise trivially are, together, 6% of the frame.

**Since fixed** (see the ladder's item 1, now done). Re-measured 2026-11-16:
build 204 us, layout 2885 us, flatten 109 us, and layout with no font work
2540 us, so text measurement is about a tenth of layout and the frame is taffy
plus a little. Note the machine is a shared container and run-to-run variance
is +/-20%, so only *within-run* comparisons of `layout` against `nofont` are
trustworthy.

**What this table does not show is a document.** These ~3.2 ms are the stages
of a frame built directly from nodes; the same 512 sliders as `.fui`
instances cost ~16 ms (§2.2), so in a document frame the evaluator, not layout,
is now most of the time. That makes the evaluator the first thing to measure
before reaching for the ladder below.

The optimisation ladder, cheapest first, none of which needs an architectural
change:

Font tables are parsed once per run and text measurements are memoized,
since layout asks 3072 times for 101 distinct answers; together that took
~20x off text measurement. Idle frames are skipped: an application answers
`next_frame` with when it next needs drawing (`NextFrame`, in
`fairlightui-core::ui`). A plugin editor whose meters rest answers `Idle`,
and a document that does not read `t` answers a quarter-second wake that
draws only if a file it came from was saved. A frame that is drawn is not
always built: the viewer keeps the scene it last built and builds again only
when something the application can see has changed -- an intent, the hover or
press, the scheme, or a frame it asked for -- so a pan, a zoom, a resize or a
relit sidebar is compose-only, and a pointer moving over nothing draws
nothing. What remains:

1. **Retain taffy's tree and `mark_dirty`.** taffy is built for this; we throw
   its cached measurements away every frame.
2. **Virtualize long lists.**
3. Diff the display list and patch GPU buffers.
4. Damage rectangles — the worst fit here, since deferred lighting means a rig
   change touches every pixel. Probably never.

**Incrementality beats parallelism when the delta is small**, which for a UI it
almost always is. Memoising gets ~100x on a typical frame; parallelism gets Nx
on every frame including the ones that should not have been computed. See
§2.2b.

### 2.2b Parallelism outlook

Prospects are decent and it is the wrong next lever. Recorded so the question
does not get re-litigated from scratch.

What the architecture already gets right: intents rather than callbacks mean
**no user code runs mid-traversal**, so a traversal is a pure map — a
callback-based toolkit cannot safely parallelise traversal at all. Stages are
pure, there is no shared mutable state, and ids are content-derived (FNV of a
name, not a sequence counter) so parallel construction needs no coordination
to establish identity.

Where it would go, in order of payoff:

- **Parallel text pre-measure** is the one clean win: measurement is keyed by
  `(text, font, size)`, so it is an embarrassingly parallel map that can run
  *before* layout, lifting shaping out of the critical traversal without
  touching taffy.
- **Parallel flatten** — segmented writes into pre-assigned ranges. Only worth
  it above ~10k commands.
- **Parallel layout** is the hard one. Measure is bottom-up, arrange is
  top-down, and taffy is `&mut TaffyTree` today. Meyerovich & Bodik, *Fast and
  Parallel Webpage Layout* (WWW 2010), got ~5x on 6 cores for CSS layout, but
  Servo's experience is the cautionary half: parallel *style* (Stylo) shipped
  into Firefox and won big, parallel *layout* was much harder to keep correct
  with more situational wins.

**Hard constraint: determinism.** This project's confidence is snapshot-based,
so any parallel stage must be byte-identical regardless of scheduling.
Segmented writes preserve that; unordered accumulation would break snapshots
intermittently, which is the worst failure mode available.

If we are ever wrong about that, the modern technique is Spineless Traversal's
dirty-node priority queue with order maintenance — nodes carry timestamps, an
order-maintenance structure keeps relative order as nodes come and go, and the
queue jumps directly between dirty nodes. It beats the Double Dirty Bit scheme
browsers use (summary bits that still require a root-down walk, touching
"auxiliary" nodes and eating cache misses) on 83.0% of 2216 benchmarks, mean
speedup 1.80×, concentrated in the latency-critical interactions. Noted for
the future; not built.

### 2.3 Interactions are objects, not callbacks

Blouin & Jézéquel, *Interacto: A Modern User Interaction Processing Model*
(arXiv:2105.13428) reifies *user interactions* as first-class FSMs, separate
from *commands*, with bindings connecting them. Its motivating example — a
drag-lock hand-assembled
from `dblclick` + `mousemove` listeners with manual registration — is exactly
what `compressor.slint` does three times over: `Knob` (`:209-243`),
`ResponseSlider` (`:545-564`) and `ConfigSlider` (`:654-670`) each hand-roll
"on down record anchor; on moved if pressed compute delta".

As built, the controls themselves no longer hold one: `fairlightui-core`'s
router, `Ui`, runs the `Drag`, `Click` and `Scroll` FSMs for every control,
and a control only declares how it is driven (§3.5). Two payoffs beyond
deduplication:

- **Tests drive the FSM, not synthetic events.** No event synthesis, no
  timing.
- **CLAP parameter gestures.** `rg -n "gesture|begin_change|param_gesture"`
  across `synth4-clap` and `synth4-effects` returns **nothing** — the plugin
  never brackets parameter drags in `begin_gesture`/`end_gesture`, so hosts
  record automation as unrelated point events. An interaction FSM has exactly
  the right lifecycle: `Start` → `begin_gesture`, `Update` → `set_param`,
  `End` → `end_gesture`. The architecture fixes a real bug rather than
  restating one.

### 2.4 Semantics as a declared plane, not a scraped tree

Qiu et al., *CI4A: Semantic Component Interfaces for Agents* (arXiv:2601.14790)
argues that consumers should not reconstruct intent from a raw element tree;
the component library should *declare* semantic operations (`setValue`,
`activate`) as first-class primitives. They instrument 23 Ant Design component
categories this way, collapsing fragile multi-step DOM manipulation chains
into single deterministic invocations. Zhang et al. (Apple), *Screen
Recognition: Creating Accessibility Metadata for Mobile Applications from
Pixels* (arXiv:2101.04893) is the inverse case — the heroic effort required
when a framework declares nothing and the metadata must be recovered from
rendered pixels.

So every node carries **two parallel metadata planes**:

- physical: a `Finish` per drawn surface — albedo, material, emission — and a
  `Relief` for the box: elevation, profile, dim.
- `Semantics` — meaning: role, value, available actions.

One tree walk; different consumers read different planes. The renderer and
material pass read the physical one; AccessKit, the UX-audit harness, and host
automation read `Semantics`. Adding `Semantics` early cost a struct field;
retrofitting it would have cost a rewrite of every control. As built, the
router reads it too (§3.4), and no AccessKit backend does yet. A document
declares it with `role`, `label`, `readout` and `bind` on the element that is
the control.

### 2.5 Read but deliberately not adopted

- **Czaplicki & Chong, *Asynchronous FRP for GUIs*, PLDI 2013** (the Elm
  paper) — we take Elm's pure view function and its composable rectangular
  `Element`s, where every element occupies a rectangle and composition is
  `flow`/`container`. We drop the FRP signal graph. Elm's async cut-points
  solve long computations blocking the UI, which a plugin editor with a
  separate audio thread already solves differently.
- ***Signal-First Architectures*, arXiv:2506.13815** — signals beat
  observables and store diffing, but all the reported wins are at web-scale
  dependency graphs. At 200 nodes the correct amount of reactivity is none.
- **Wörister et al., *Lazy Incremental Computation for Efficient Scene Graph
  Rendering*, VRVis 2013 (draft)** — validates the display list as the cache
  unit, and documents that WPF's visual tree and Open Inventor both rebuild a
  node's entire instruction cache on any change. Their in-place incremental
  cache update via a synthesized dependency graph is the natural *later*
  optimization: per-subtree display-list caches keyed by content hash. Not
  MVP.
- **Levien & Uguray, *GPU-friendly Stroke Expansion*, arXiv:2405.00127** and
  **Kilgard, *Polar Stroking*, arXiv:2007.00308** — read against our pipeline
  in `botdocs/report-gpu-stroking.md`. What shipped is CPU flattening plus
  min-distance in the fragment shader, with no tessellator; the analytic
  stroke `path.rs` names as its upgrade does not fix the `area × segments`
  cost that is the actual failure mode.
- **Badros, Borning & Stuckey, *Cassowary*, ACM TOCHI 8(4), 2001** —
  constraint layout is more expressive than flexbox and much harder to make
  fast. Nothing in the measured surface needs it.

---

## 3. Architecture

```
  .fui document               evaluated against its model and the clock
  (or Rust, through Builder)
        |  build into arena, per frame
        v
  Node arena ............  Style + Paint + Relief + Semantics + Id
        |  taffy  (text shaped by HarfRust)
        v
  Laid-out arena ........  absolute rects
        |  flatten
        v
  Display list ..........  flat, ordered, absolute coords   <-- THE BOUNDARY
        |         |          |          |           |
        v         v          v          v           v
    GL passes  hit-test  interaction  semantics   snapshot
   (color+mat)            bindings    (a11y/audit)  tests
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
}

pub enum Paint {
    None,
    Fill    { finish: Finish, radius: Corners, border: Option<Border> },
    Text    { spec: TextSpec, finish: Finish },
    Path    { cmds: Arc<[PathCmd]>, fill: Option<Finish>, stroke: Option<Stroke> },
    Columns { values: Arc<[Column]>, finish: Finish },   // a waveform is one box
}

pub enum Brush { Solid(Color), Linear { angle_deg: f32, from: Color, to: Color } }

// Reflectance and emission are different quantities, and the types say which
// one a number is: `Albedo::hex` will not compile above 0.9, because nothing
// returns more light than fell on it. A document gets the same rule at load,
// as a warning that draws the colour at the ceiling. Authoring types -- what
// reaches a primitive is a `Finish`. See botdocs/fairlightui-authoring.md.
pub struct Albedo(Color);                                  // up to 0.9
pub struct Emission { chroma: Color, strength: f32 }        // multiples of white

// What one drawn surface is. A node draws two whenever it has a border or a
// stroke, and those are independent: a lit ring on an unlit panel, a brushed
// rim on a plastic face. `Border` and `Stroke` each carry one.
pub struct Finish {
    pub albedo:   Brush,       // what it returns
    pub material: MaterialId,  // index into the material LUT
    pub emission: Color,       // light it makes, black for an ordinary surface
}

// What the node's *box* is: the fields that compose down the tree, plus the
// one that shapes the whole shape. Paint, material and emission were here
// while emission was a scalar on the node's one colour; they describe a
// surface rather than a box, so they left, and the name went with them.
pub struct Relief {
    pub elevation: f32,        // logical px, relative to the parent plane
    pub profile:   Profile,    // how elevation varies across the shape
    pub dim:       f32,        // radiance multiplier, 1.0 for full brightness
}

// `Dome(Some(angle))` sets the angle the rim meets the plane at; `None` is a
// half-ellipsoid, whose rim is vertical.
pub enum Profile { Flat, Dome(Option<f32>), Bevel(f32), Groove(f32) }

// How a surface *responds* to light. Emission is not here: that is light the
// surface makes. The two sit side by side in a `Finish` rather than one inside
// the other, which is also what lets one lens serve every brightness.
pub struct Material {
    pub name:       Str,
    pub roughness:  f32,    // 0 mirror, 1 diffuse
    pub metallic:   f32,    // 0 or 1; changes what the base colour means
    pub specular:   f32,    // dielectric reflectance, 0.5 is the usual 4%
    pub anisotropy: f32,    // how much of the highlight runs along the grain
    pub grain:      Grain,  // Linear(radians) or Radial
    pub clearcoat:  f32,    // 0 none, 1 a full gloss coat over the base
    pub clearcoat_roughness: f32,  // the coat's own, 0.08 a polished lacquer
    pub sheen:      f32,    // fibres over everything, brightest at grazing
    pub sheen_roughness: f32,      // from a thin rim to a haze
    pub texture:    Texture,       // procedural variation across the face
}

// What varies across a surface: a pattern (None, Noise, Streaks along the
// grain, or the cells Dimples and Pebbles) at a scale in logical px, scaling the albedo by `tone`, moving the
// roughness by `gloss` and adding `relief` px to the elevation. See
// `fairlightui_core::texture` and §3.3b.
pub struct Texture {
    pub pattern: Pattern, pub scale: f32, pub relief: f32, pub tone: f32,
    pub gloss: f32, pub stretch: f32, pub detail: f32, pub seed: u32,
}

pub struct Semantics {
    pub role:    Role,          // Knob, Slider, Button, Label, Meter, Group, None
    pub label:   Option<Str>,
    pub value:   Option<Value>, // normalized + display string
    pub actions: Actions,       // bitset: Activate, SetValue, Increment, ...
    pub control: Control,       // how a gesture drives it
}

// Declared, never inferred. `Extent::Own` is the length only the layout knows.
pub struct Control { pub travel: Travel, pub wheel: f32, pub stroke: bool }
pub enum Travel { None, Vertical(Extent), Horizontal(Extent) }
pub enum Extent { Px(f32), Own }
```

`Role` is descriptive and nothing routes by it — see the last paragraph of §3.5.

`Profile` is what collapses the knob. synth4's `heightmap.rs` had a dome
shader for ellipses; generalizing it to a per-node profile is what lets six
nested gradient circles become one circle with `Profile::Dome`.

**Colour is reflectance, not pixels.** A node's colour is albedo, and what
reaches a display is `albedo * irradiance + emission`, encoded by the output
transform. Two terms, added: a surface reflects and emits independently, so a
dark window with a bright lamp behind it is one surface rather than a
contradiction. Authoring finished pixels instead would mean the deferred
pass adds occlusion and specular on top of something already drawn as lit, the
light-angle control cannot move a highlight that was painted in, and there is
no principled difference between a surface that is pale and one that is
glowing — which is the distinction the HDR requirement is about.

The rig is normalized so a flat front-facing surface returns its albedo
unchanged, so a palette is still picked by eye. It is the `lighting` block of
`uilib/prelude.fui`; `Lighting::STUDIO` is the same numbers in Rust, for code
with no document, and a test holds the two equal.

**Arena, not `Vec<Node>` children.** The tree is
`{ nodes: Vec<Node>, kids: Vec<NodeId> }` built through a `Builder` whose
buffers are cleared and reused every frame. Rebuild-per-frame is only cheap if
it is not also allocate-per-frame; this is the detail that makes §2.2 hold in
practice.

### 3.2 Display list

The layering line, since it is easy to assume the wrong one. A command is a
`Finish` per surface it draws and a `Physical`, and nothing in the display list
names a tone curve, a headroom, a nit, a colour space or a transfer function —
`display.rs` depends on neither `lighting` nor `output`. A renderer may light
in HDR and tone map, light in low dynamic range and clamp, or ignore `Physical`
entirely and blit flat colours.

Two commitments are real, and neither is about HDR. Colour is **unbounded
linear light** rather than an encoded value, which any renderer doing
arithmetic wants anyway. And colour is **albedo**, so lighting is expected to
happen: a renderer that never multiplies by irradiance produces a flat,
contrastless image whose intended near-blacks sit at mid grey, because the
darkness is meant to come from dim light rather than dark paint. `emission`
has the same character — multiples of diffuse white presuppose a reference
white.

So the model is **dynamic-range agnostic but not lighting agnostic**. How
bright a display goes is a property of the display; whether surfaces are lit
is a property of the design.

`lighting` and `output` live in this crate for testability rather than because
they are part of the model: `shade_flat` is a reference implementation of the
flat case so the whole chain from palette to encoded pixel can be tested with
no GPU, and the real thing runs on normals in the deferred pass. Nothing the
model emits references either module, so the layering holds; if the crate
boundary ever needs to advertise that, they split out.


```rust
pub enum Cmd {
    Rect    { rect: Rect, radius: Corners, finish: Finish,
              border: Option<Border>, physical: Physical, id: Option<Id>, key: Key },
    Text    { rect: Rect, spec: TextSpec, finish: Finish,
              physical: Physical, id: Option<Id>, key: Key },
    Path    { rect: Rect, cmds: Arc<[PathCmd]>, fill: Option<Finish>,
              stroke: Option<Stroke>, physical: Physical, id: Option<Id>, key: Key },
    Columns { rect: Rect, values: Arc<[Column]>, finish: Finish,
              physical: Physical, id: Option<Id>, key: Key },
    PushClip(Rect),
    PopClip,
}

// `Physical` is a `Relief` with the tree already walked: elevation absolute
// rather than a delta, dim multiplied down.
```

**Two identities, for two jobs.** An `Id` is chosen by whoever builds a node
and means "this is a control": the router hit-tests it and keys interaction
state by it. A `Key` is on every command and means only "this is the same
node as last frame", which is what anything carried across frames -- an
animation, a fade on the way out -- attaches to. A `Builder` keys a node from
its parent's key and its place among its siblings, or from a scope it is
given (`Builder::keyed`). A document gives each element a scope from where it
is written -- its place in its block, its `if` arm, its component instance,
its `for` repetition or that repetition's `key` -- so a node an `if` adds
before it does not move it. The same path picks the texture `seed`, and the
two differ only where a written `seed` restarts the seed: two elements given
one seed look alike and are still two.

**Motion is a renderer's business, declared in the list.** A node says how it
moves when it changes (`Node::motion`, `transition` in a document), flatten
hands it down the tree as it hands down `dim`, and every command carries one.
Inherited rather than per node because a command's numbers are absolute: a
child's elevation is its parent's plus its own, so a parent that sprang alone
would leave its children to arrive first. Springs are linear, so a parent and
child on one spring, retargeted on one frame, move as one.

The list stays the truth. An `Animator` (`fairlightui_core::motion`) sits on
the compose side of a host, matches each command to last frame's by `Key`,
treats it as a vector of numbers -- rect, elevation, plane, dim, radii, widths,
the colour and light of each surface -- and runs a closed-form spring on each,
from where it is towards what the list says. A frame while something moves is
compose-only: nothing is evaluated or laid out, and the router hit-tests the
list as built, which is where things are going. Being closed-form, a spring is
as right on a late frame as on time, and is the same arithmetic a shader could
do, which is where it goes if composing on the CPU is ever the cost.

Coming and going is the same mechanism with a starting point. A node's
`Appear` is resolved by flatten into an `Entry` on each command -- `Fade`,
`Rise(depth)` or `Grow(centre)`, the depth and centre the declaring node's, so
a subtree moves about its root -- and a command the animator has not seen
springs in from that entry instead of being drawn where it is. One that
vanishes becomes a ghost: its last command, springing out to the same state,
put back into the list after the key that preceded it and wrapped in the
clips it was in, until it settles. Alpha is coverage, and every G-buffer
attachment is blended by it, so a fade takes a surface's paint, light and
height down together. A ghost is not in the list as built: the router never
sees it, and the layout has closed its space already. The first list, and the
first after an `App::generation` changes (a reload), snaps, since a reload can
move every key.

Ordered back-to-front, absolute coordinates, no transforms to resolve. It is
`Vec<Cmd>` and it is the API that everything downstream consumes.

Consequences worth naming:

- **Damage tracking is a diff.** Compare frames; the union of changed rects is
  the damage region. Slint spends 33k lines (`partial_renderer.rs`) achieving
  this against a live property graph.
- **Snapshot tests are trivial and GPU-free.** See §6.

### 3.3 GPU passes

The geometry passes write a G-buffer of four `Rgba16Float` attachments --
albedo; elevation, roughness and dim; the rest of the material; and emission
-- and a fifth, the grain direction, in a pass of its own that is skipped
whenever nothing in the frame is brushed. The G-buffer carries a material's
numbers rather than an index into a table: the planned LUT indexed by a
material id was built and then removed, because an index cannot be
alpha-blended at an antialiased edge.

53 of ~140 elements in the Slint UIs were rounded rects and every gradient a
vertical two-stop, so one instanced rect shader draws most of a UI. Text
(Slug, §2.1) and paths have instanced pipelines of their own writing the same
attachments. A column series is one rect instance over its whole box, with its
columns in the curve texture (`seed.zw` on the instance says where), so a
gradient, a texture, a radial grain and a profile lie over the series rather
than restarting in every column. Every primitive of a kind is one instanced draw,
in a fixed order -- rects (columns included), then fills, then glyphs, then
strokes -- so a frame issues the same handful of draws however long its list
is. Within a kind, the list's order is the draw order.

Then the deferred pass -- descended from synth4's `postfx.rs`, including its
ambient occlusion, which is horizon marching over the same elevation field --
reconstructs normals from the elevation, and applies GGX specular (anisotropic
where there is grain) lit from the nearest point of the key's disc, fresnel
with energy compensation, the reflection of an analytic studio through a
split-sum table integrated from the same model (smeared along the grain by a
bent normal), a clearcoat lobe of the material's own roughness where it has
one, a Charlie sheen over everything where it has that, the key's soft
shadow, AO and bloom. Then the
output pass tone maps for the display (§3A.5). The old `PostFxConfig`
uniforms survived as the *lighting rig*; what moved into the G-buffer is the
*surface description*. Its vignette, film grain and dither did not come
across.

### 3.3a GPU resources, and where a material lives

All of it is in `fairlightui-gpu/src/lib.rs`, and the attachment layouts are
commented where the shader declares them (`RectTargets`, `GrainTargets` in
`shaders.wgsl`).

**There is no material table on the GPU, indexed by id.** A `MaterialId`
stops at the instance builders (`build_instances`, `build_glyphs`,
`build_strokes`), which look it up in the frame's `MaterialTable` and write
the numbers into each instance: `material_of` gives roughness, metallic and
specular, and `grain_of` packs anisotropy and grain as `(strength, angle,
centre)`, the sign of the strength selecting radial. So the number of
materials costs nothing, editing one is a different instance buffer next
frame, and a host that patches `scene.materials` (as the finish editor does)
needs no GPU call. A bordered rect is one instance carrying two of
everything: the face's terms and the band's (`border_material`,
`border_emission`, and its brush in `border_color`, `border_to` and the angle
in `seed.y`). The id cannot reach the G-buffer anyway, because an index
cannot be blended at an antialiased edge.

**A brush is on the instance, on every primitive.** A glyph, fill or stroke
carries `color`, `color_b` and `grad`, the direction and the command's size,
and the shader's `brush_at` lays the gradient over the command's box from the
corner the texture is anchored at. The rect had no varying to spare for the
band's, so its face's two colours travel as flat half-floats in one varying
and the band's second colour and direction in another; an albedo is at most
0.9, which a half holds to a part in two thousand.

**What lies over a surface is looked up, by slot.** The rect instance is at
the downlevel limit on what a vertex stage may pass a fragment stage (15
vec4s), so a coat's two numbers and a sheen's two, for each of two surfaces,
had nowhere to ride. Instead the builders dedupe each drawn material's
`(clearcoat, clearcoat_roughness, sheen, sheen_roughness)` and its texture
into the frame's `Layers`, up to 256 of them, uploaded as a uniform array
(`layer_table`, group 0 binding 1; a uniform because the downlevel limits do
not promise a fragment stage storage buffers). An entry is three vec4 rows
(`LayerEntry`): the layers, then the texture as `(kind, cell, relief, tone)`
and `(gloss, stretch, detail, seed)` with its lengths already in device pixels.
That is 12 KB, and the binding is promised 16 KB, so **a fourth row would
fit and a fifth would not** without fewer slots. An instance carries one slot per surface: the face's
in `emission.w` and the band's in `grad.z` on a rect, `material.z` on a glyph,
fill or stroke. The fragment shader looks its slot up and writes the
*numbers*, never the slot, so the G-buffer still blends. The slot is found by
the numbers rather than the id, so an instance still changes only when what it
draws does. **A new per-surface term goes here**: another lane in the table
costs nothing per instance. The texture is read by the *main* pass, which
writes what it does to the albedo, roughness and elevation; the layers pass
does not look at it, and a textured frame does not make that pass run.

**The G-buffer** is `Rgba16Float` throughout, each attachment's alpha spent on
coverage because the whole buffer is alpha-blended:

| attachment | R | G | B | A |
| --- | --- | --- | --- | --- |
| `albedo` | albedo r | g | b | coverage |
| `gbuffer` | elevation | roughness | dim | coverage |
| `material` | metallic | specular | clearcoat | coverage |
| `emission` | emission r | g | b | coverage |
| `aniso` (layers pass) | grain vector x | y | spare | coverage |
| `layers` (layers pass) | coat roughness | sheen | sheen roughness | coverage |

Four attachments of eight bytes is the 32-byte downlevel limit, and the main
pass's four are full. The last two are written by a second pass over the same
instances, the *layers pass*, for that reason; it is skipped whole when no
material in the frame has anisotropy, a clearcoat or a sheen, and the deferred
pass then binds a 1x1 zero texel for both instead of the stale pooled targets.
A frame of plain materials pays nothing for either. The one channel left is
`aniso`'s blue; a term past that is a third attachment on the layers pass,
which still fits the limit -- price it with `examples/target_cost.rs`, since a
full-resolution attachment is paid in bandwidth by every pixel of every frame
that runs the pass.

**Allocated once**, in `Renderer::new`: the pipelines (four geometry kinds,
each with a layers variant; height, deferred, the four bloom stages), the
`globals` and `layers` uniform buffers (both rewritten each frame), a
linear-clamp sampler, and one 32x32 `Rgba32Float` of lookup tables, all
integrated on the CPU on first use: the split sum's scale and bias
(`lighting::dfg()`) and the sheen's directional albedo
(`lighting::sheen_table()`). It is read with `textureLoad` (not every adapter
filters `f32`), which is also how the CPU preview reads it. Output
pipelines are built on first use per target format and composition, and kept.

**Per viewport size**, pooled in `Targets` (`TARGET_SIZES` = 2, most recent
first, rebuilt only when the size moves): the six attachments above, `lit`
(the deferred output), the elevation pyramid (one mipmapped texture, up to 9
levels, for AO and shadows), the bloom chain (up to six halvings, kept even
when the rig does not bloom), and the zero texel the layers pass's skip binds. Allocating these every frame
used to cost more than the rest of the frame put together.

**Per frame**: three instance buffers -- rects, fills-then-strokes in one, and
glyphs -- each grown to the next power of two when outgrown and never shrunk,
and filled with `write_buffer`. The curve texture is *created* every frame:
`Rgba32Float`, 1024 texels wide, two texels per glyph curve or path segment,
with its bind group; paths are re-flattened and re-banded to fill it. So is the
bind group the deferred and bloom passes read the attachments through.

**What a frame costs**, measured on a Radeon 780M at 1920x1080 (2026-11-17,
with a benchmark since discarded): a fixed 2.5-4 ms for the full-screen
passes; about 0.07 us of CPU per rect, 0.5 us per short label and 45 ns per
path segment; and on the GPU, about 0.27 ms per screenful of covered pixels.
A screen tiled with 14,400 small domes was 8 ms all told. Commands entirely
outside the viewport are dropped by `flatten`, so the list is bounded by the
screen. The one cost that grows with content detail rather than primitive
count is the per-frame curve texture and path re-flattening above: 1000
paths of 256 segments was 12 ms of CPU.

### 3.3b Procedural texture

A material's `texture` varies three things the G-buffer already carries --
albedo, roughness and elevation -- in the fragment shaders of the main pass
(`textured` in `shaders.wgsl`, `Texture::field` in `fairlightui-core`). It
needs no attachment and no pass: the deferred pass takes its normal from the
elevation's differences, so relief added there is lit, coated, sheened,
occluded and shadowed like any profile.

- **The pattern** is gradient noise (PCG hash, quintic fade) over up to five
  octaves, each half the size of the one before and weighted by `detail`.
  `Streaks` squeezes one axis by `stretch` along the grain: along a linear
  grain's angle, or around a radial grain's centre, where the lattice is made
  periodic in the angle (`RADIAL_CELLS / stretch` cells round, rounded) so it
  meets itself. `Dimples` and `Pebbles` make the largest octave Worley cells
  (one jittered point per cell, nine cells searched): a dimple is `F1^2`, a
  bowl meeting its neighbours at ridges; a pebble is a smoothstep of `F2 - F1`
  over `PEBBLE_GROOVE` of a cell, a plateau parted by grooves. Each is
  centred and scaled by measured constants to weigh what a noise octave does,
  and the finer octaves are noise over it. A pebble's octave fades by its
  groove rather than its cell, since that is its finest feature.
- **Band-limited by construction.** A UI has no perspective, so an octave's
  size in device pixels is known from the fit. Tone and gloss fade out from a
  2px cell to a 1px one (`TONE_FINEST`); relief from 4px to 2px
  (`RELIEF_FINEST`), since the normal is differenced over two pixels. What is
  finer is not drawn, so a texture never aliases into shimmer, and a scale
  under 1 device pixel is no texture.
- **What is not drawn becomes roughness.** Each octave's slope is known
  statistically (`NOISE_SLOPE`, `DIMPLE_SLOPE`, `PEBBLE_SLOPE`, rms per cell,
  pinned by `the_slopes_are_what_the_fold_assumes`), so the part of the relief
  faded out is summed as slope variance and folded into the roughness as
  `alpha^2 + 2 sigma^2` (`Texture::fold`), scaled by the rig's `relief`. Seen
  small, a textured surface is rougher rather than glossier, and zooming moves
  detail between the picture and the roughness.
- **Units.** Its lengths are logical pixels, but the material table is not
  fitted, so `DisplayList::scale` records how much `fitted` scaled the list
  and `Layers` multiplies by it.
- **Anchoring.** A rect's pattern is anchored at its corner and turns about
  its centre; a glyph's, fill's or stroke's at its command's corner, carried in
  the spare `w` lanes of `surface` and `material`, with the radial centre from
  `grain.zw`. So a pattern moves with what wears it, and every glyph of a
  label shares one (`text_wears_the_texture_a_rect_does`).
- **Seeds.** Each command carries `Physical::seed` (24 bits, exact as an
  `f32`), added to the material's `texture_seed` in the hash, so two surfaces
  of one material differ. A document seeds each element by *where it is
  written*: `Env::path` steps by the item's index in its block, the `for`
  repetition, the `if` arm and the component instance (whose own body and the
  caller's `children` step apart), and the `Builder` gives the element's
  nodes that seed. It is stable across frames, reloads, state changes,
  scrolling and resizing; an `if` that starts drawing something does not
  reseed what follows it (`a_seed_survives_what_appears_before_it`). An edit
  to the document reseeds only what comes after it in the same block. A
  `seed = n` property overrides it, and on an instance starts its whole
  subtree from `n`, so two instances given one seed match. Built from Rust, a
  node takes `Node::seed`, or the builder's, or its `Id`'s, or 0. The rect
  carries it in `seed.x`, and made room among the varyings by packing
  `local` and `size` into one `frame`; glyphs and paths in their emission's
  spare lane.
- **Parity.** Integer hash and plain f32 arithmetic on both sides, so
  `the_cpu_preview_predicts_a_textured_surface` compares every pixel of a flat
  textured rect -- every pattern, and the fold -- with `shade_flat` at the
  field's value there (within 2 levels,
  under 1% of pixels off by more than 1).

**Cost** (Radeon 780M, 3840x2160, a screen-filling dome, 2026-11-18): about
0.9 ms per octave evaluated, plus a little, per 4K screenful -- roughly 0.25 ms
per octave per 1080p screenful of textured pixels. A 3px texture evaluates two
octaves; a 24px one all five. Radial streaks cost the same as noise once the
lattice's wrap was made a compare rather than an integer remainder (which had
doubled it). A cell octave costs a little more than a noise octave: at 12px,
4K, noise was +5.4 ms and dimples or pebbles +6.0. Untextured surfaces branch
past it on the slot's kind.

### 3.4 Interaction

```rust
pub trait Interaction {
    type Data;
    fn step(&mut self, ev: &Event) -> Phase<Self::Data>;
    fn is_active(&self) -> bool;
}
pub enum Phase<T> { Idle, Start(T), Update(T), End(T), Cancel }
```

Built: `Click`, `Drag` and `Scroll`. Events carry their own timestamps, so a
gesture is data and a test is a list of them.

Hit-testing walks the display list front-to-back honoring the clip stack and
returns the topmost `Id` whose `Semantics::actions` accepts pointer input.

The design first sketched a binding per control -- `ui.bind(id, Drag, closure)`
-- and it was never built, because the display list *already declares*
everything needed. `Semantics` carries `Actions` (`SET_VALUE`, `ACTIVATE`,
...), `Value { normalized, display }` and the `Control` that says how a
gesture drives it, and `hit_test` returns them. So the router, `Ui::event`,
runs the interactions itself and emits generic intents with no per-control
registration at all: a `.flui` file is hit-tested with no app code, and a
document's controls are live with no code at all, since a document applies an
intent to the slot the control is bound to. See §3.5. The plugin adapter
maps the `Begin`/`End` intents onto `begin_gesture`/`end_gesture` -- see
§2.3.

---

### 3.5 Application state and the intent model

The load-bearing decision for interaction. Three kinds of state get conflated
and must not be:

| | example | owner | lifetime |
| --- | --- | --- | --- |
| **Parameter state** | attack = 25 ms | the **app** (param store / host) | forever |
| **Interaction state** | "drag on `cfg/0` began at y=112, value 0.31" | the **toolkit** | one gesture |
| **View state** | hover, focus, active id | the **toolkit** | one frame or gesture |

Selected tab is parameter state, not view state: it is app-meaningful and
persists.

```
Model  --view(&Model, t)-->  Tree --layout--> DisplayList(+semantics)
  ^                                                   |
  |                                                   v
apply(&mut Model, Action)  <--  Ui::event(ev) --------+
```

```rust
pub enum Action {
    Begin { id: Id },                        // CLAP begin_gesture
    SetValue { id: Id, normalized: f32 },    // param change
    End { id: Id },                          // CLAP end_gesture
    Cancel { id: Id },                       // Esc or right-click mid-drag
    Activate { id: Id },                     // button
    AltActivate { id: Id },                  // right click on a button
    StrokeOver { id: Id },                   // a drag from a stroked button reached another
}
```

**The toolkit never mutates app state; it emits intents.** If the UI owned
parameter values you would need two-way sync with the host, and automation
would be a special case fighting the drag. Emitting intents means a host
automation move and a user drag take the *identical* path: both change the
model, and the next frame reads it. Rebuild-per-frame is what makes
that free.

So the knob's drawn angle comes from the model, never from the drag FSM. A
host that quantizes a stepped param shows the truth on the next frame with no
reconciliation code.

**Why Begin and End are separate intents rather than inferred.** "A gesture is
in flight" is information a consumer needs and cannot reconstruct from a
stream of `SetValue`. A host uses it to group a hundred automation points into
one undoable edit, to suppress smoothing, to show a touch indicator, and to
know when to resume automation. `Cancel` is likewise not `End`: "abandon and
restore" is a different instruction from "finish here".

**Values are normalized 0..1**, because the intent must be expressible by a
control that does not know the parameter's units or curve. A knob does not know
what dB is. That is also what CLAP and VST use for automation, and what
`Semantics::Value.normalized` already stores.

**Stable ids are what make a rebuilt list support a multi-frame gesture.**
`Id::new("cfg").indexed(i)` is an FNV hash of a name, stable by construction,
so the toolkit can throw the display list away 60 times a second and a drag
that began three frames ago still means something. `Ui` keys interaction state
by `Id`, never by index or pointer.

**Rules that keep an intent an intent:** no reference, no closure, no lifetime,
nothing borrowed. `Clone + PartialEq + Debug`, ideally serializable. The moment
one wants a `&mut` inside it, the model has broken and it is a callback with
extra steps.

**Pixels to normalized, and why it is declared.** A control says how it is driven
in `Semantics::control` (in a document, `travel` and `wheel` on the element): `Control::KNOB` is a fixed 200 px of vertical travel (a
knob's rect is small but its range is not), `Control::SLIDER` is
`Travel::Horizontal(Extent::Own)`, meaning the rect's own width — the thumb
follows the pointer, which is what a track's appearance promises. Shift is fine
mode. Drag is **grab-relative** — capture the origin from `Value.normalized` at
`Start`, then `origin + delta * sensitivity` — because absolute would make the
knob jump to the cursor on grab.

`Extent::Own` is the whole reason this is a declaration rather than a constant:
a control cannot name its own travel while building, because only the layout
knows it. So the control declares the *rule* and the router resolves it against
the rect at the press.

**Feel is not inferred from `Role`.** Switching on the role enum would make a
closed accessibility vocabulary double as the table of every feel a control
could have, with three consequences: a control that drags differently would
have nowhere to say so, an unrecognised role would silently inherit a knob's
feel, and the two jobs would pull the enum in opposite directions (a11y wants
it small and stable; behaviour wants a variant per feel). Keeping them apart
is what lets a component declare a novel feel while still announcing itself as
a knob. **Nothing reads `Role` for behaviour** — only the audit reads it, to
pick a size threshold, which is a genuine description. Note `Travel::None` with
`SET_VALUE` is meaningful rather than a bug: settable by automation or keyboard,
not by dragging.

**Coordinates.** `Ui` holds the `Fit` and takes events in *window* space,
unpointing internally. Requiring callers to unpoint first is one line and
forgettable, and an embedder who forgets gets input silently offset by the
letterbox.

**Testable headless.** The whole loop runs with no GPU and no window:
synthesize events, assert the actions, apply them, assert the next display
list's `Value.normalized` moved.

#### How this compares

Two axes get run together, and they are orthogonal:

| | two-way binding / direct write | brackets to an external store |
| --- | --- | --- |
| **retained tree** | Qt/QML, Slint | JUCE + APVTS |
| **rebuilt view** | Dear ImGui, egui | Elm, Iced, **fairlightui** |

This is the Elm architecture with IMGUI's interaction core — `Action` is `Msg`,
`apply` is `update`, and active/hover keyed by a hashed id is ImGui by way of
egui. Neither half is unproven.

Note what the big toolkits actually do: React, Flutter and SwiftUI all
**rebuild a cheap declarative layer and retain the expensive one**. The
question is never rebuild-vs-retain, it is where the retention boundary sits.
Ours sits at zero because nothing has needed it yet; §2.2a is the ladder for
moving it.

**Be precise about what converges.** JUCE is retained *and* brackets its writes
— but via callbacks and a mediator, not intents. `SliderAttachment` is a
`Slider::Listener` calling `beginChangeGesture()` / `setValueNotifyingHost()` /
`endChangeGesture()`, with `dontSendNotification` on the way back to break the
feedback loop that two-way observer wiring creates. nih-plug's `ParamSetter` is
likewise method calls. So what is proven across JUCE, nih-plug and CLAP is the
**protocol**: gesture-bracketed writes to an external authority, normalized
values, the store as source of truth. Representing them as *data* is our
addition, validated by Elm and Iced in general UI but not by prior art in
audio. Its justification here is local — serializable display lists, headless
testing, and one mechanism shared with accessibility.

There is a mechanical reason retained trees favour callbacks: intents-as-data
need a moment where the UI hands something back to a caller, and a rebuild
loop provides one every frame. A retained tree has no such moment, so the only
way information gets out is if a widget *holds* something to call.

**The cost, honestly.** Boilerplate — egui's
`ui.add(Slider::new(&mut self.attack, ...))` is one line and does everything;
a Rust `App` needs an id, a read in `scene`, and an arm in `apply`. And
indirection: you cannot read a control and see what it does. For a plugin
toolkit that must coexist with a host writing the same values, that is worth
paying. For a general desktop app toolkit it probably is not, and egui wins.

A document pays almost none of it: `bind = model.attack` on the control is the
read and the arm at once, because the document is the `App` and applies an
intent to the slot the control names. What a host adds is only what the
document cannot say -- a controller behind a component, or a host writing the
model directly, as the mixer's stand-in audio engine does.

The `apply` match growing per parameter is Elm's classic scaling complaint. The
mitigation is what plugins already do: a plugin's model *is* a parameter table,
so `apply` is `params.by_id(id).set(v)`, a lookup rather than a written match.
A document's model is that table already.

### 3.6 The UI is a document; Rust is mechanism

A UI is written in `.fui`, a small declarative language
(`botdocs/fairlightui-language.md`), and evaluated every frame into the same
node arena a Rust builder would produce. Everything below the arena -- layout,
the display list, rendering, routing -- is unchanged by it, which is the point:
the language is a front end, not a second toolkit.

The split it draws is that **Rust holds mechanism and documents hold values and
controls**:

- **No controls in Rust, and none built into the language.** A knob, a slider,
  a meter, a button are components in `uilib/` -- `button`, `switch`, `knob`,
  `slider`, `stacked_slider`, `response_slider`, `meter`, `stereo_meter`,
  `panel`, `heading`, `cell`, `bar` -- pulled in with `use "…" as alias`. The
  language has only drawing primitives (`row`, `column`, `stack`, `text`,
  `path`, `columns`, `icon`). A `fairlightui-widgets` crate held the controls
  and the theme until it was deleted; a control written twice, once in Rust and
  once as a component, had two looks to keep in step and only one of them
  could be edited without a compile.
- **The defaults are a file.** `uilib/prelude.fui` holds the standard
  materials, the eight theme roles (`bg_backdrop`, `bg_inset`, `bg_panel`,
  `knob_surface`, `knob_pointer`, `text_label`, `text_on_lit`, `accent`) and the lighting rig,
  and every document is evaluated over it. A theme role exists because a
  component asks for it and for no other reason, so a document's `theme`
  block may restyle a role but not add one. `Lighting::STUDIO` survives in
  core as the same rig for code with no document, held equal to the prelude
  by test.
- **The viewer's own chrome is a document.** The sidebar is
  `crates/fairlightui-view/src/inspector.fui`, built from the same
  components. It decides nothing: the host writes its model from the viewer's
  `Inspector` before each frame and turns a click on it into an action the
  inspector answers.

Why it is affordable is the rest of this document. No callbacks (§3.5) means a
document never needs to hold code, and no reactivity (§2.2) means it is simply
re-evaluated every frame, with nothing to invalidate. The cost is measured
rather than assumed: evaluation is most of a document frame, and the cliff is
about 500 sliders where Rust's was about 2000 (§2.2). What it buys is that a
look, a layout or a whole control changes on save with the program running,
and that one theme reaches every control because every control reads it.

Where Rust is still needed it sits *behind* a document, not beside it: a
controller behind a component (`fairlightui_lang::Hosted`), reading and writing
that instance's slots, or a host writing the model directly. Building nodes in
Rust remains possible, through `Builder` and an `App`, and is what the
renderer's tests and the stage benchmarks do.

---

## 3A. HDR

A hard requirement: emissive elements must genuinely exceed diffuse white, not
merely be the palest thing that still fits in 8 bits. This has consequences at
every layer, and one of them invalidates a backend choice made in §4.

### 3A.1 Two separable things

**An HDR pipeline** means compositing in unbounded linear light at floating
point, running bloom before any tone curve, and applying an output transform
last. This works on every backend and on every display, and it is most of the
perceptual win: highlights bloom correctly instead of clipping per channel,
and a hue does not skew as it brightens.

**HDR output** means values above SDR white actually reach the panel. That is
gated by the platform, the display, and — for a plugin — the host.

Design accordingly: **the pipeline is always HDR; the output transform is a
swappable last stage.** SDR is then one output transform among several rather
than a different renderer.

### 3A.2 Platform reality for output

| Platform | Mechanism | Verdict for a plugin |
| --- | --- | --- |
| macOS | EDR, opted into **per `CAMetalLayer`**: `wantsExtendedDynamicRangeContent = true`, an extended-linear colorspace, and an `rgba16Float` pixel format. Detect via `NSScreen.maximumPotentialExtendedDynamicRangeColorComponentValue > 1`. | **Workable.** A child view can set it on its own backing layer. Caveat: enabling it on any on-screen layer flips the whole screen's compositor into EDR, changing how the *host* and other apps composite. `currentEDRHeadroom` ramps over seconds and depends on brightness at layer creation, so re-evaluate on brightness and screen changes. |
| Windows | DXGI **flip-model** swapchain is mandatory; bitblt goes through a redirection surface and loses the range. FP16 defaults to `RGB_FULL_G10_NONE_P709` (scRGB); `R10G10B10A2` needs an explicit `SetColorSpace1(G2084_P2020)`. | **Workable but conditional.** `CreateSwapChainForComposition` decouples from the parent's redirection surface and is the robust route for an embedded child. Output is clamped unless the *desktop* is in Advanced Color mode — the host's own SDR-ness matters less than the system state. WDDM 2.7+ / 3.0+. |
| Linux/X11 | None, and none planned. | **Not available.** |
| Linux/Wayland | `color-management-v1`, merged Feb 2025 in wayland-protocols 1.41, still formally in testing. Reaches applications through EGL and Vulkan. Needs a compositor that implements it plus Mesa 25.1+ or NVIDIA 595.58.03+. | **Emerging.** Treat as opportunistic. |

### 3A.3 This kills OpenGL

§4 chose glow and OpenGL because they were already in the tree. OpenGL has no
standard HDR swapchain: it is deprecated on macOS where EDR lives in
CoreAnimation and Metal, has no Advanced Color presentation path on Windows,
and on Wayland the color-management work reaches applications through EGL and
Vulkan rather than GL.

**M1 targets wgpu instead.** wgpu now exposes exactly what is needed:
`SurfaceConfiguration::color_space`, `SurfaceCapabilities` reporting supported
spaces, `SurfaceColorSpace::{ExtendedSrgbLinear, ExtendedSrgb, Bt2100Pq}` with
`is_hdr()`, and `Surface::display_hdr_info` returning peak nits, SDR-white
nits, EDR headroom and primaries. `Bt2100Pq` works on Vulkan, DX12 and Metal;
encoded extended sRGB on Vulkan, Metal and WebGPU but not DX12. There is a
`03_hdr_surface` example that prints capabilities and draws a luminance ramp.

Note the most common setup error, worth stating once: **`ExtendedSrgbLinear`
is scRGB and takes linear values; `ExtendedSrgb` is the same range
sRGB-encoded.** Our shaders write linear, so it is the former.

Consequences of the switch:

- **Slug becomes easier, not harder.** The port target is WGSL rather than
  GLSL 130, and [`sluggrs`](https://github.com/folknor/sluggrs) is already a
  WGSL/wgpu Slug implementation over `skrifa` and `cosmic-text`, triple
  licensed MIT/Apache/Zlib. It goes from "proves the port is tractable" to
  "possibly usable directly".
- **baseview must move.** It is pinned at `237d323` with raw-window-handle
  0.5; wgpu needs 0.6. Commit `2436a6d` deliberately deferred that upgrade
  because it also renames `WindowHandle`, `WindowOpenOptions` and
  `open_parented`, and replaces `WindowScalePolicy` with
  `fallback_scale_factor`. HDR makes that upgrade a prerequisite rather than
  a nicety. It is also the right moment to revisit the `ScaleFactor(1.0)` pin
  forced by the Mesa viewport bug, since the GL path causing it is going away.

  > As built: the upgrade happened before this repository needed it.
  > `fairlightui-baseview` depends on baseview 0.4.2 from crates.io, which is
  > on raw-window-handle 0.6, and its handle goes to wgpu's `create_surface`
  > with no translation and no unsafe. See "The editor opens in a window the plugin
  > does not own" in `botdocs/fairlightui-progress.md`.

- The FBO-redirect hack disappears either way, since we own the surface.

### 3A.4 Working space and encoding

- **Colors are unbounded linear.** `Color` stores linear light; `Color::hex`
  converts sRGB literals on the way in through a 256-entry const table so
  themes stay constants. Nothing downstream sees a non-linear value. Alpha is
  coverage, so it stays in 0 to 1.
- **Colours are typed by meaning.** In Rust, `Albedo` is checked against the
  physical range for a surface at compile time, and `Emission` carries a hue
  and a strength in multiples of diffuse white. A document says the same with
  a finish's `albedo` and `emission` fields, checked at load.
  `botdocs/fairlightui-authoring.md` is the guide for using them.
- **`darker`/`brighter` scale light**, so `darker(1.0)` really is half. This
  is a deliberate break from Slint's HSV-value manipulation.
- **Emission is a multiple of diffuse white**, and lives on the `Finish`
  rather than the material: a material says how a surface responds to light,
  and emission is light it makes. An indicator's window is its own albedo,
  a fraction of its hue, so an idle indicator is a dark tinted window.
- **Strength is intent, not a promise.** `OutputTransform::grant_emission`
  hands out as much over-white as the display has headroom for, plus a small
  allowance so an SDR indicator still reads as lit. Forcing an authored 6x
  through an SDR tone curve costs saturation — an accent arrives as a pale
  wash — so the display is asked what it can pay.
- **Render targets** are `Rgba16Float` throughout, not `Rgba8`; §3.3 lists
  the G-buffer.
- **Bloom runs before the tone curve** and thresholds in absolute terms
  rather than on a 0-to-1 luminance. synth4's `postfx.rs` screen-blended
  bloom onto encoded values, which is wrong twice over.
- **Dither belongs after the output transform**, at output bit depth, where
  it is meaningful. None is applied yet.

### 3A.5 Output transforms

Three, selected at runtime from surface capabilities:

1. **HDR, scRGB or PQ.** Scale by the reference white level, no tone curve for
   in-range content, a gentle rolloff approaching peak luminance. Emissives
   exceed paper white because the display can show it.
2. **SDR.** **Khronos PBR Neutral, without its black toe.** Our case is its
   stated case: sRGB-authored colors that must land exactly, well-exposed,
   grayscale-ish lighting. ACES and AgX both lose saturation, and because our
   inputs are Rec.709-bounded, they make bright yellows, greens and blues
   unreachable — a theme color would come out wrong. PBR Neutral does not
   compensate for the Abney effect, so very bright reds go pink and blues
   purple; AgX does compensate but over-rotates blue toward cyan even when
   nothing is desaturating.

   The published operator subtracts a black offset before compressing, which
   is a filmic toe meant for captured content with a real black point.
   Measured against a dark synthetic UI it is unusable: `#101014` becomes
   `#010107` and `#262626` becomes `#080808`. The compression above the knee
   is what the operator was chosen for and is kept; the toe is not, and
   `pbr_neutral_toe_offset` carries the measurement. Note that diffuse white
   maps to 0.88 rather than 1.0, deliberately: white is the brightest
   *diffuse* surface, and a UI whose white already sits at the ceiling has
   nowhere to put a glow.
3. **Linear/none**, for tests and for the snapshot harness.

Khronos' own guidance suggests splitting transforms per pass — neutral for
surfaces, filmic for HDR effects — and the deferred pass is already a natural
seam for that if the single-transform result disappoints.

### 3A.6 What HDR does not change

The display list, the layout engine, hit-testing, semantics and the snapshot
harness are all unaffected: they carry colors, and colors got a wider range.
The snapshot format prints an sRGB hue plus an explicit `x2.50` factor when a
value exceeds white, so an HDR value can never be mistaken for a clamped one
in a diff.


---

## 4. Dependencies

Small, single-purpose, permissive. No integrated vendor stack.

| Layer | Crate | License | Why |
| --- | --- | --- | --- |
| Layout | **taffy** 0.15 | MIT | Already in our `Cargo.lock` (Slint pulls it in). Covers flex row/column, gap, padding, align, grow, %, and `position: absolute` with 4-sided inset — which is exactly the `x: inset; width: parent.width - inset*2` idiom throughout the knob and panel rims. Text measured via `compute_layout_with_measure`. |
| Text shaping | **HarfRust** | MIT | The Rust port of HarfBuzz, on the same read-fonts as skrifa. Shapes each run of one face inside `Shaper`; see `fairlightui-progress.md` for why not parley. |
| Line breaking | **unicode-linebreak** | Apache-2.0 | UAX #14 break opportunities; the fit itself is `fairlightui-text/src/wrap.rs`. |
| Text layout/editing | **parley**, deferred | Apache-2.0/MIT | Bidi and `parley::editing`. Not yet a dependency: parley 0.12 pins an older font stack than this one. Needed for text input. |
| Glyph outlines | **skrifa** | Apache-2.0/MIT | Outline extraction: a flat list of quadratics per glyph, which the Slug shader reads. |
| Glyph rasterization | **Slug**, ported to WGSL | patent public domain 2026-03-17; MIT reference shaders | §2.1. Ported by hand; `sluggrs` is an existing WGSL/wgpu port that was not needed. |
| Path tessellation | ~~**lyon**~~ **none** | — | Never used. `fairlightui-core/src/path.rs` flattens curves in about 300 lines; the shader does the rest, by distance for a stroke and by winding for a fill. See `report-gpu-stroking.md`. |
| GPU | **wgpu** 30 | MIT/Apache-2.0 | Not glow: OpenGL has no HDR swapchain on any of our targets. See §3A.3. |
| Windowing | **winit**, **baseview** | Apache-2.0/MIT | winit for the viewer, baseview for a plugin's editor window; neither is the toolkit's (§5). |
| Document parsing | **bcts**, **salsa** | Apache-2.0/MIT | The `.fui` parser and its incremental database, in `fairlightui-lang`. |
| Scene file | **postcard** | MIT/Apache-2.0 | `.flui`, the serialized display list, in `fairlightui-io`. |

**Not femtovg.** The earlier report proposed it as a bootstrap. With Slug for
text and the shader doing paths directly, femtovg's remaining job is nothing,
and pulling it in would re-introduce a canvas abstraction between us and the
G-buffer that we would then have to fight — which is the exact shape of the
problem we are leaving. Instanced rects are a day of shader work.

**And not lyon either, in the end.** It was in this table for "four stroke-only
polylines" and was never added. Flattening is ~300 lines in `path.rs`, and both
the stroke and the fill are fragment-shader work over the flattened segments, so
there was nothing left for a tessellator to do.

**Not vello, yet.** The right long-term rasterizer and permissively licensed,
but as of 2026 `vello_hybrid` is `0.0.x` with no API stability guarantees and
the unified "Vello API" effort was abandoned. The display-list boundary lets
it swap in later without touching anything above.

**Not egui.** `epaint::Shape` is genuinely a display list, but egui's
immediate-mode core fuses input, layout and paint, and there is no path to
per-primitive material metadata without forking it.

---

## 5. Crate layout

```
crates/
  fairlightui-core/      Node, Finish, Relief, Semantics, display list, taffy,
                         hit-test, interactions, lighting, output transforms.
                         No GPU, no windowing, no font.
  fairlightui-io/        the scene file: display list, materials, rig.
  fairlightui-lang/      the .fui document language: parser over bcts,
                         schema, check pass, evaluator, components.
  fairlightui-gpu/       wgpu backend: instanced rects, text, paths and
                         columns, MRT G-buffer, deferred lighting, output
                         transforms, and offscreen readback so it can be
                         tested without a display.
  fairlightui-icons/     the Lucide icon set, as stroked paths.
  fairlightui-test/      snapshot harness, UX audit.
  fairlightui-view/      the application host: window, PNG output, scene
                         dump, document hosting and reload, the control
                         sidebar, and the viewer binary on top of it.

  fairlightui-text/      HarfRust shaping, line breaking, skrifa outlines
                         for Slug, and the bundled faces, Twemoji included.
  fairlightui-baseview/  plugin windowing: a wgpu surface on a baseview
                         window the host owns.                        (M4a)

  fairlightui/           placeholders from the workspace template: an
  fairlightui-cli/       empty facade and a hello-world binary.

uilib/                   the controls, as .fui components, and prelude.fui,
                         the materials, theme and rig every document starts
                         from (§3.6).
swatches/                sheets of the library and the shading, as documents.
```

Rules from day one, because they are cheap now and expensive later:

- **No synth4 dependency, in any direction, ever.** This has moved out.
- **Third-party crates come in through `rmx`.** The workspace reaches rustmax's
  re-exports rather than depending on the underlying crates directly, and
  fairlightui follows that convention like everything else. Crates rustmax does
  not re-export -- taffy, skrifa, harfrust, wgpu, winit, baseview, bcts and
  salsa among them -- stay direct dependencies. Keep
  the set small anyway: a reusable UI toolkit wants a modest dependency
  footprint, and `rmx` is one crate but not a light one.
- **Windowing stays outside the toolkit.** fairlightui consumes events and
  produces a display list. It does not own a window, an event loop, or a GL
  context.
- `fairlightui-core` has no GPU dependency, which is what makes snapshot
  testing trivial and keeps a wgpu backend possible later.

---

## 6. Testing

The display list makes this better than what we have, not merely equivalent.

- **Snapshot tests (primary).** Serialize `Vec<Cmd>` to text and diff against
  a checked-in file. Deterministic, no GPU, no `Platform` impl, no
  thread-local window, millisecond-fast. Catches every layout regression
  precisely, and the diff names the element and the pixel delta rather than
  showing a changed PNG.
- **Pixels (secondary).** Offscreen wgpu renders read back and asserted on
  directly (`fairlightui-gpu/tests/render.rs`, `fairlightui-view/tests/fit.rs`),
  for shading and text quality — the things a display list cannot capture. The
  CPU's flat-shading reference is held to the GPU within a level.
- **UX audit.** Iterate the display list, read `Semantics`, check touch-target
  and legend-size thresholds from synth4's `botdocs/ux-design-checklist.md`
  (`fairlightui_test::Audit`). No `ElementHandle` reflection.
- **Interaction tests.** Feed `Ui::event` timestamped events, apply the intents
  it returns, and assert the next frame changed. No window and no GPU.
- **Documents.** The worked documents are parsed, evaluated, laid out and
  driven by the suite, the components are snapshotted
  (`fairlightui-lang/tests/uilib.rs`), and the viewer's `--check` says whether
  any one file is fine.

---

## 7. MVP

**The compressor plugin, running on fairlightui, at visual parity, with the
material pass live and the fake rims deleted.** Nothing else.

### In scope

- `fairlightui-core`: node arena, taffy, display list, hit-test, interactions,
  lighting rig, output transforms
- `fairlightui-io`: the scene file, so producing and rendering a scene are
  separate programs
- `fairlightui-gpu`: instanced rounded rects with MRT G-buffer, clip stack,
  Slug text, stroked paths, deferred lighting, HDR and SDR output transforms
- `fairlightui-view`: the application host and the viewer built on it, which
  is also how the renderer gets looked at
- `fairlightui-text`: text layout, skrifa outlines, Slug data prep
- the controls: knob, meter bar, stereo meter, response slider, config
  slider, panel, button, label, path. These were a `fairlightui-widgets`
  crate; they are `.fui` components in `uilib/` now (§3.6), and the
  compressor is a document that uses them
- `fairlightui-test`: snapshot harness, pixel tests, UX audit
- `Semantics` in the data model (declared by the controls; read by the router
  and the audit, with no AccessKit consumer yet)
- CLAP parameter gestures via interaction lifecycle
- Hot reload, which came from documents: the viewer reloads a `.fui` on save

### Explicitly out of scope

Scrolling, virtualized lists, images, text input, focus and keyboard routing,
an AccessKit backend, animations, multi-window and popups. All are post-MVP
and all are needed before `synth4-wt-app` can move.

Three things ended up in scope that this list did not anticipate, all from
reading the other UIs in the repo rather than from the compressor: **filled
paths**, **bands on the stroke shader**, and a **column series primitive**. The
first is a capability the MVP genuinely did not need; the other two are what
make many-point paths affordable, and were built once measurement showed the
stroke shader cost `area x segments`. Recorded in
`botdocs/report-gpu-stroking.md` and not charged to the MVP schedule.

(An earlier revision of this list also said "wgpu", from when the backend was
meant to be glow. §3A.3 reversed that: wgpu *is* the backend, because OpenGL
cannot deliver HDR output on any target we care about.)

### Deletions the MVP earns

- `compositor.rs:29-84` — the `glBindFramebuffer` intercept, which exists only
  because femtovg-under-Slint insists on drawing to framebuffer 0
- `meters.rs` (176 lines) and the 14 `out property <float> *-bar-*` exports at
  `compressor.slint:839-853`
- `window_adapter.rs` (93 lines)
- All `HeightEntry` plumbing: 52 lines of `compressor.slint` and
  `compressor.rs:246-315`
- The `visible:`-instead-of-`if` workaround at `compressor.slint:966-967`
- ~14 of 24 `Theme` colors, once rims are computed rather than painted

### Milestones

| # | Content | Est. | Exit criterion |
| --- | --- | --- | --- |
| M0 | Core data model, taffy, display-list flattening, snapshot harness. No GPU. | 2 wk | **Done.** Compressor layout reproduced as a snapshot, checked by hand against the source arithmetic. |
| M1a | Scene file: display list, materials, rig. | 0.5 wk | **Done.** Byte-identical render after a round trip. |
| M1b | Viewer: window, PNG output, scene dump. | 0.5 wk | **Done.** Window confirmed on hardware; the PNG path needs no display. |
| M1c | Renderer: instanced rounded rects, MRT G-buffer, deferred lighting, output transforms. | 2 wk | **Done.** Rects, glyphs, stroked and filled paths, column series. Verified by offscreen render and pixel assertions. |
| M1d | Viewer as a tool: file watch and hot reload, rig controls, G-buffer inspector. | 0.5 wk | **Met, but for the G-buffer inspector.** A palette or rig change is visible without a rebuild: documents reload on save and the sidebar edits the rig. |
| M2 | Text: glyph outlines, Slug shader in WGSL. | 2-3 wk | **Done.** Labels render at arbitrary fractional scale from outlines, no atlas; verified at 12.0/23.7/47.3 px and by a counter staying hollow. |
| M3 | Interactions, hit-test, intents, CLAP gestures, paths. | 1-2 wk | **Input and paths done**, CLAP adapter outstanding. Knob, sliders and tabs are live, the knob has its pointer, and the whole input loop is tested with no window and no GPU. |
| M4a | Get a wgpu surface out of the baseview window the plugin already parents to its host. | ? | **Done.** `fairlightui-baseview`; baseview's handle was already on `raw-window-handle` 0.6, and the window has run inside Bitwig. See the progress file. |
| M4 | Controls (now the `uilib/` components), port the compressor, delete the list above, ship. | 1-2 wk | Plugin runs on fairlightui; Slint removed from `synth4-effects`. |

**9-12 weeks to MVP.** M0 through M1c, M2, M3's input half, M4a and all of M1d
but the G-buffer inspector are done, and the renderer has since gone beyond its
M1c exit criterion — banded strokes, filled paths and a column series, none of
which the MVP asked for, all of which came out of reading the other UIs in the
repo. See `botdocs/report-gpu-stroking.md`.

What is *not* done is shipping any of it. `synth4-effects` still depends on
Slint. The schedule was expected to be dominated by pixel alignment, drag feel
and text quality; the remaining risk turned out to be narrower than that and sat
almost entirely in M4a, which is done.

Parity with Slint was dropped as a goal partway through, so M0's original exit
criterion — matching Slint's geometry within a pixel — was retired in favour of
checking the layout against the source arithmetic by hand.

### Sequencing notes

- **Hot reload came from the document language, not a dylib.** The plan was a
  `libloading` reload of a pure `view()`, driving scripted states to avoid the
  Rust ABI problem. It was never built: a `.fui` is re-read on save and the
  model survives it, so the reload preserves live state, which the dylib plan
  had given up on.
- **M2 was the risk, and it landed.** Porting Slug's fragment shader to WGSL
  was the one genuinely novel piece and it works; the atlas fallback was never
  needed and is not built. Two simplifications were taken deliberately and are
  recorded where they live. One has since been reversed: horizontal rays alone
  dropped the bottom bar of an L at 6 px, so both axes are cast and averaged
  after all. The other stands -- no bands, an acceleration structure whose
  split variant the paper says hurts at small sizes.
- **parley is deferred, not rejected.** M2 shipped one-line layout over skrifa
  advances. Text *input* is out of MVP scope, so parley's editor buys nothing
  yet, and the novel risk was the shader rather than the layout. `Shaper` was
  the seam, and shaping has since gone into it as HarfRust rather than parley,
  and line breaking as `unicode-linebreak`; bidi and editing are still
  parley's to bring.
- **Do not port `synth4-wt-app` during the MVP.** It stays on Slint. Two
  toolkits coexisting for one quarter is acceptable; scope creep into
  `ScrollView`/`ListView`/`TextInput` before the plugin ships is not.

---

## 8. Risks

- **Text quality.** HarfRust handles shaping; Slug handles rasterization; the
  gap between "glyphs appear" and "glyphs look right" is subpixel positioning,
  gamma, and stem darkening. This is where home-grown toolkits look subtly
  wrong. Get the golden contact sheet running in M0.
- **Slug port.** See M2 mitigation. Note the paper answers one of the scoping
  questions itself: the *band split* optimization (§A.4) "can have a negative
  performance impact at small font sizes" because of pixel-shader divergence,
  and Lengyel makes it opt-in for text known to be large. Our text is 6-14 px
  before scale, so skip the split. As built, the bands were skipped too (see
  the M2 sequencing note): every fragment loops over its glyph's curves.
- **HiDPI.** The current pipeline is pinned to `ScaleFactor(1.0)` by the
  Mesa/DRI3 viewport bug (synth4's `botdocs/gldebug.md`). Moving off GL removes the
  cause, and the baseview upgrade §3A.3 forces replaces `WindowScalePolicy`
  with `fallback_scale_factor`, which means something different. Handle scale
  properly in M1 rather than inheriting the pin.
- **HDR is conditional and must degrade silently.** X11 has no path at all,
  Wayland's is new and compositor-dependent, Windows needs the desktop in
  Advanced Color mode, and macOS EDR alters compositing for every app on the
  screen. The SDR output transform is the common case and has to look right on
  its own merits, not as a fallback that looks broken.
- **We own the bugs.** That is the deal, and it is only a good deal because
  §1.2 is bounded. Every menu, dialog, table and tooltip added later weakens
  the argument. Revisit deliberately, not by drift.
- **Accessibility.** `Semantics` is in the data model but no backend consumes
  it in the MVP. Decide explicitly whether AccessKit is post-MVP scope or out
  of scope; do not let it become "someday".

---

---

## Appendix A — Slug implementation essentials

Reproduced from Lengyel, JCGT 6(2), 31–47, 2017
(<http://jcgt.org/published/0006/02/02/>, open access) so M2 can start without
the paper in hand. Notation: a glyph contour is a sequence of quadratic Béziers
`C(t) = (1−t)² p₁ + 2t(1−t) p₂ + t² p₃`, with control points translated so the
pixel being shaded is at the origin.

**A.1 Roots.** For a ray along +x, solve `Cy(t) = 0`:

```
a = y₁ − 2y₂ + y₃    b = y₁ − y₂    c = y₁
t₁ = (b − √(b²−ac)) / a       t₂ = (b + √(b²−ac)) / a
```

If `a ≈ 0`, use `t₁,₂ = c / 2b`. When `b²−ac` has no real roots (possible in
classes C and F), clamp it to zero so `t₁ = t₂ = b/a`; the two contributions
then cancel exactly.

**A.2 The robustness trick — this is the paper's contribution.** Do *not*
range-check `t ∈ [0,1)`; that is where the precision failures live. Instead
classify on the signs of the translated y-coordinates. The three bits form an
index into a constant shift table:

```
code = ((y₁ > 0) ? 2 : 0) + ((y₂ > 0) ? 4 : 0) + ((y₃ > 0) ? 8 : 0)
bits = 0x2E74 >> code
if (bits & 1) and Cx(t₁) ≥ 0:  winding += 1
if (bits & 2) and Cx(t₂) ≥ 0:  winding −= 1
```

The magic constant `0x2E74` encodes all eight equivalence classes. Classes A
and H (all-negative, all-positive) contribute nothing. The historically hard
case — a contour tangent to the ray at a control point shared by two curves —
falls out correctly with no special handling: either it lands in class A, or
two equal and opposite contributions cancel. No branching, so pixel-shader
thread groups stay coherent.

**A.3 Antialiasing.** Rather than an integer winding number, accumulate
fractional coverage:

```
f = saturate(m · Cx(tᵢ) + ½)          // ray in +x
f = saturate(½ − m · Cx(tᵢ))          // ray in −x (band-split case)
```

where `m` is pixels per em, i.e. the font size. Adding and subtracting these
antialiases along the ray direction. Averaging coverage from rays along both
axes gives acceptable isotropy; more directions cost more. Supersampling comes
cheap because moving the ray origin perpendicular to the ray leaves `a` and
`b` invariant, so root computation is shared across samples.

**A.4 Band acceleration.** Divide each glyph into equal-width horizontal and
vertical bands — count proportional to the glyph's curve count, capped at 16
per direction. Per band, store the curves intersecting it, sorted descending
by maximum coordinate along the band direction. When shading, find the band,
loop its curves, and break as soon as `max{x₁,x₂,x₃} · m < −½`, since Eq. A.3
yields zero from there on. Repeat for the vertical band with a +y ray.

The *band split* — halving each band at the curve median so pixels on the far
side fire rays in the negative direction, with the sort order and early-out
inverted (`min{x₁,x₂,x₃} · m > ½`) — reduces work for pixels near the left and
bottom edges, but introduces shader divergence. **Lengyel makes it opt-in for
text known to be rendered large; at our sizes, skip it.**

**A.5 Extensions relevant to us.** §6 notes that inflating the pixel footprint
and applying a wider filter, with sample positions on a line perpendicular to
the ray, yields glow and drop shadow from the same machinery. This is the same
machinery the material pass wants for embossed text. Note the caveat: band
widths must be expanded by half the largest pixel size (the reciprocal of the
smallest font size) or the per-band curve lists become invalid for some sample
positions.

**A.6 Licensing.** US patent 10,373,352 was dedicated to the public domain by
terminal disclaimer effective 2026-03-17; the paper is CC BY-ND 3.0; reference
vertex/fragment shaders (a stated improvement on the paper's code, with
dynamic dilation in the vertex shader) are MIT at
<https://github.com/mightycow/Sluggish>.

---

## Sources

Full bibliography: **`botdocs/fairlightui-bibliography.md`**. Papers cited
directly by this design:

- Lengyel, *GPU-Centered Font Rendering Directly from Glyph Outlines*, JCGT 6(2), 31–47, 2017 — <http://jcgt.org/published/0006/02/02/>
- Kirisame, Wang & Panchekha, *Spineless Traversal for Layout Invalidation*, PACMPL 9(PLDI) Art. 219, 2025 — doi:10.1145/3729322, arXiv:2411.10659
- Blouin & Jézéquel, *Interacto: A Modern User Interaction Processing Model* — arXiv:2105.13428
- Qiu, Sun, Xia, Zheng & Peng, *CI4A: Semantic Component Interfaces for Agents* — arXiv:2601.14790
- Zhang et al., *Screen Recognition: Creating Accessibility Metadata for Mobile Applications from Pixels* — arXiv:2101.04893
- Wörister, Steinlechner, Maierhofer & Tobler, *Lazy Incremental Computation for Efficient Scene Graph Rendering* (draft), VRVis, 2013
- Czaplicki & Chong, *Asynchronous Functional Reactive Programming for GUIs*, PLDI 2013
- Levien & Uguray, *GPU-friendly Stroke Expansion* — arXiv:2405.00127
- Badros, Borning & Stuckey, *The Cassowary Linear Arithmetic Constraint Solving Algorithm*, ACM TOCHI 8(4), 2001
- *Signal-First Architectures: Rethinking Front-End Reactivity* — arXiv:2506.13815

Non-paper:

- [Slug patent US 10,373,352 dedicated to the public domain, 2026-03-17](https://terathon.com/blog/decade-slug.html) · [reference shaders, MIT](https://github.com/mightycow/Sluggish) · [`sluggrs`, Rust/WGSL](https://github.com/folknor/sluggrs)
- [`parley::editing` docs](https://docs.rs/parley/latest/parley/editing/index.html)
- [Vello status, Linebender 2026 Q1](https://linebender.org/blog/tmil-25/)
- [slint-ui/slint PR #7106 — reducing the `ItemRenderer` API surface](https://github.com/slint-ui/slint/pull/7106) · [discussion #5222](https://github.com/slint-ui/slint/discussions/5222) · [#5315](https://github.com/slint-ui/slint/discussions/5315)
