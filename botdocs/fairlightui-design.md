# fairlightui — Design and MVP

A GPU-accelerated UI toolkit where every drawing primitive carries physical
surface metadata (elevation, material, specularity) alongside its color, so
that depth and lighting are computed by a deferred pass rather than
hand-painted by an artist.

Developed in-tree under `crates/fairlightui-*`, but **not synth4-scoped**: no
dependency may point at a synth4 crate, and the tree moves to its own
repository once the MVP lands.

Background: `botdocs/report-slint-material-metadata.md` (why extending Slint
doesn't get us there) and `botdocs/report-custom-ui-toolkit.md` (the measured
feature surface and the licensing case for owning the stack).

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
[`sluggrs`](https://github.com/folknor/sluggrs) (MIT/Apache/Zlib) — WGSL and
wgpu-only, so not directly usable against our glow/OpenGL stack, but it
confirms the port is tractable and that `skrifa` is the right crate for
outline extraction.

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

Our trees are ~200 nodes of trivial flexbox. Full rebuild plus taffy will sit
two orders of magnitude below that. So: no incremental layout, no reactive
property graph, no dirty bits.

The paper also marks the cliff. If a fairlightui screen ever reaches thousands
of nodes — a sample browser with 10k rows — rebuild-per-frame stops being
free. The answer is **bound the tree, don't incrementalize the traversal**:
virtualize so only visible rows are built. That keeps one simple invariant
forever instead of importing an incremental layout engine.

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

Two payoffs beyond deduplication:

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

- `Surface` — physical: elevation, profile, material.
- `Semantics` — meaning: role, value, available actions.

One tree walk; different consumers read different planes. The renderer and
material pass read `Surface`; AccessKit, the UX-audit harness, and host
automation read `Semantics`. Adding `Semantics` now costs a struct field.
Retrofitting it costs a rewrite of every widget. It is in the MVP data model
even though no MVP consumer reads it.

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
  **Kilgard, *Polar Stroking*, arXiv:2007.00308** — the correct answer if
  paths ever matter. We have four, all stroke-only polylines. lyon on the CPU
  is sufficient indefinitely.
- **Badros, Borning & Stuckey, *Cassowary*, ACM TOCHI 8(4), 2001** —
  constraint layout is more expressive than flexbox and much harder to make
  fast. Nothing in the measured surface needs it.

---

## 3. Architecture

```
  Widget functions              fn view(&State, &mut Builder)
        |  build into arena, per frame
        v
  Node arena ............  Style + Paint + Surface + Semantics + Id
        |  taffy  (text measured via parley)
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
    pub surface:   Surface,
    pub semantics: Semantics,
    pub id:        Option<Id>,
}

pub enum Paint {
    None,
    Fill  { brush: Brush, radius: Corners, border: Option<Border> },
    Text  { run: TextRunId, color: Color },
    Path  { path: PathId, stroke: Stroke },
    Image { tex: TextureId },
}

pub enum Brush { Solid(Color), Linear { from: Color, to: Color, angle: f32 } }

pub struct Surface {
    pub elevation: f32,        // logical px, relative to the parent plane
    pub profile:   Profile,    // how elevation varies across the shape
    pub material:  MaterialId, // index into the material LUT
}

pub enum Profile { Flat, Dome, Bevel(f32), Groove(f32) }

pub struct Semantics {
    pub role:    Role,          // Knob, Slider, Button, Label, Meter, Group, None
    pub label:   Option<Str>,
    pub value:   Option<Value>, // normalized + display string
    pub actions: Actions,       // bitset: Activate, SetValue, Increment, ...
}
```

`Profile` is what collapses the knob. `heightmap.rs` already has a dome
shader for ellipses; generalizing it to a per-node profile is what lets six
nested gradient circles become one circle with `Profile::Dome`.

**Arena, not `Vec<Node>` children.** The tree is
`{ nodes: Vec<Node>, kids: Vec<NodeId> }` built through a `Builder` whose
buffers are cleared and reused every frame. Rebuild-per-frame is only cheap if
it is not also allocate-per-frame; this is the detail that makes §2.2 hold in
practice.

### 3.2 Display list

```rust
pub enum Cmd {
    Rect   { rect: Rect, radius: Corners, brush: Brush,
             border: Option<Border>, surface: Surface, id: Option<Id> },
    Glyphs { origin: Point, run: TextRunId, color: Color,
             surface: Surface, id: Option<Id> },
    Path   { rect: Rect, path: PathId, stroke: Stroke,
             surface: Surface, id: Option<Id> },
    Image  { rect: Rect, tex: TextureId, surface: Surface, id: Option<Id> },
    PushClip(Rect),
    PopClip,
}
```

Ordered back-to-front, absolute coordinates, no transforms to resolve. It is
`Vec<Cmd>` and it is the API that everything downstream consumes.

Consequences worth naming:

- **Damage tracking is a diff.** Compare frames; the union of changed rects is
  the damage region. Slint spends 33k lines (`partial_renderer.rs`) achieving
  this against a live property graph.
- **Snapshot tests are trivial and GPU-free.** See §6.

### 3.3 GL passes

One instanced pass writes both color and material. MRT with two attachments:

| Target | Format | Contents |
| --- | --- | --- |
| RT0 | RGBA8 | color |
| RT1 | RGBA16F | R = elevation, G = material id, BA = reserved |

53 of ~140 elements are rounded rects and every gradient is a vertical
two-stop, so a single instanced shader over
`(rect, radius, border, color_a, color_b, elevation, profile, material)` draws
essentially the whole UI in one draw call, writing both attachments. Runs of
consecutive same-kind commands batch; the display list is mostly rects, so the
runs are long.

Then the deferred pass — a rewrite of `postfx.rs` — reconstructs normals from
RT1, looks up per-pixel roughness/metallic/emissive from the material LUT
(a UBO indexed by RT1.G), and applies GGX specular, AO, fresnel, bloom,
vignette, grain and dither. The existing `PostFxConfig` uniforms survive as
the *lighting rig*; what moves into the G-buffer is the *surface description*.

### 3.4 Interaction

```rust
pub trait Interaction {
    type Data;
    fn step(&mut self, ev: &RawEvent) -> Phase<Self::Data>;
}
pub enum Phase<T> { Idle, Start(T), Update(T), End(T), Cancel }
```

Built-ins: `Press`, `Click`, `DoubleClick`, `Drag { anchor, delta, modifiers }`,
`Scroll`, `Hover`. Bindings attach an interaction to an `Id` and map its data
to a command:

```rust
ui.bind(KNOB_INPUT, Drag::vertical(),
        |d| Cmd::SetParam(PARAM_INPUT_GAIN, clamp01(d.anchor - d.delta.y / 200.0)));
```

Commands are values, so they are undoable, loggable and testable. The plugin
adapter maps `Phase::Start`/`End` onto `begin_gesture`/`end_gesture` — see
§2.3.

Hit-testing walks the display list front-to-back honoring the clip stack and
returns the topmost `Id` whose `Semantics::actions` accepts pointer input.

---

## 4. Dependencies

Small, single-purpose, permissive. No integrated vendor stack.

| Layer | Crate | License | Why |
| --- | --- | --- | --- |
| Layout | **taffy** 0.10 | MIT | Already in our `Cargo.lock` (Slint pulls it in). Covers flex row/column, gap, padding, align, grow, %, and `position: absolute` with 4-sided inset — which is exactly the `x: inset; width: parent.width - inset*2` idiom throughout the knob and panel rims. Text measured via `compute_layout_with_measure`. |
| Text shaping/layout/editing | **parley** | Apache-2.0/MIT | Shaping, line breaking, bidi, and `parley::editing` (`Cursor`, `Selection`, `PlainEditor`, IME). Removes the largest single effort item. |
| Glyph outlines | **skrifa** | Apache-2.0/MIT | Outline extraction for Slug's curve/band textures. |
| Glyph rasterization | **Slug**, ported | patent public domain 2026-03-17; MIT reference shaders | §2.1. |
| Path tessellation | **lyon** | MIT/Apache-2.0 | Four stroke-only polylines. |
| GL | **glow** 0.17 | MIT | Already in use. |

**Not femtovg.** The earlier report proposed it as a bootstrap. With Slug for
text and lyon for four paths, femtovg's remaining job is nothing, and pulling
it in would re-introduce a canvas abstraction between us and the G-buffer that
we would then have to fight — which is the exact shape of the problem we are
leaving. Instanced rects are a day of shader work.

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
  fairlightui-core/      Node, Surface, Semantics, display list, taffy,
                         hit-test, interactions. No GPU, no windowing.
  fairlightui-text/      parley + skrifa; glyph runs and Slug curve/band data.
  fairlightui-gl/        glow backend: instanced rects, Slug shader, lyon
                         paths, MRT G-buffer, deferred lighting.
  fairlightui-widgets/   knob, meter, sliders, panel, button, label.
  fairlightui-test/      snapshot + golden-image harness, UX audit.
  fairlightui-baseview/  plugin windowing.        (post-MVP)
  fairlightui-winit/     desktop windowing.       (post-MVP)
```

Rules from day one, because they are cheap now and expensive later:

- **No synth4 dependency, in any direction, ever.** This moves out.
- **No `rmx`.** The workspace uses rustmax in the CLI and DSP crates; a
  reusable UI toolkit wants a minimal dependency footprint. Applications built
  on fairlightui use rustmax freely.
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
- **Golden images (secondary).** GL under Xvfb as today, for shading and text
  quality — the things a display list cannot capture.
- **UX audit.** Iterate the display list, read `Semantics`, check touch-target
  and contrast thresholds from `botdocs/ux-design-checklist.md`. No
  `ElementHandle` reflection.
- **Interaction tests.** Drive FSMs directly and assert on emitted commands.
  No synthetic event streams.

---

## 7. MVP

**The compressor plugin, running on fairlightui, at visual parity, with the
material pass live and the fake rims deleted.** Nothing else.

### In scope

- `fairlightui-core`: node arena, taffy, display list, hit-test, interactions
- `fairlightui-gl`: instanced rounded rects with MRT G-buffer, clip stack,
  Slug text, lyon paths, deferred lighting (ported `postfx.rs`)
- `fairlightui-text`: parley layout, skrifa outlines, Slug data prep
- `fairlightui-widgets`: knob, meter bar, stereo meter, response slider,
  config slider, panel, button, label, path
- `fairlightui-test`: snapshot harness, golden images, UX audit
- `Semantics` in the data model (populated by widgets, no consumer yet)
- CLAP parameter gestures via interaction lifecycle
- Hot-reload preview binary

### Explicitly out of scope

Scrolling, virtualized lists, images, text input, focus and keyboard routing,
an AccessKit backend, animations, multi-window, popups, wgpu. All are
post-MVP and all are needed before `synth4-wt-app` can move.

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
| M0 | Core data model, taffy, display-list flattening, snapshot harness. No GPU. | 2 wk | Compressor layout reproduced as a snapshot test matching Slint's geometry within a pixel. |
| M1 | GL backend: instanced rects, MRT, clip, deferred lighting ported. Text as boxes. | 2 wk | Compressor renders recognizably; AO/specular driven by real per-node elevation. |
| M2 | Text: parley layout, Slug shader ported to GLSL, atlas fallback behind the same trait. | 2-3 wk | All 15 labels render at arbitrary fractional scale; glyph coverage present in RT1. |
| M3 | Interactions, hit-test, bindings, CLAP gestures, lyon paths. | 1-2 wk | Knob/slider drags match current feel; host records automation as gestures. |
| M4 | Widget set, port the compressor, delete the list above, ship. | 1-2 wk | Plugin runs on fairlightui; Slint removed from `synth4-effects`. |

**8-11 weeks to MVP.** The line counts are modest; the schedule is dominated
by pixel alignment, drag feel, and text quality.

### Sequencing notes

- **Build hot reload in M0**, not later. `view()` is pure and returns data, so
  a `libloading` dylib reload is feasible. For the MVP the preview binary
  drives a fixed set of scripted states rather than preserving live state
  across reloads — that avoids the Rust ABI problem entirely and is enough for
  the pixel work.
- **M2 is the risk.** Porting Slug's fragment shader from the MIT reference
  HLSL to GLSL 130 is the one genuinely novel piece. Mitigate by defining a
  `TextBackend` trait in M0 with a swash-atlas implementation as the fallback,
  so M2 can slip without blocking M3/M4.
- **Do not port `synth4-wt-app` during the MVP.** It stays on Slint. Two
  toolkits coexisting for one quarter is acceptable; scope creep into
  `ScrollView`/`ListView`/`TextInput` before the plugin ships is not.

---

## 8. Risks

- **Text quality.** parley handles shaping; Slug handles rasterization; the
  gap between "glyphs appear" and "glyphs look right" is subpixel positioning,
  gamma, and stem darkening. This is where home-grown toolkits look subtly
  wrong. Get the golden contact sheet running in M0.
- **Slug port.** See M2 mitigation. Note the paper answers one of the scoping
  questions itself: the *band split* optimization (§A.4) "can have a negative
  performance impact at small font sizes" because of pixel-shader divergence,
  and Lengyel makes it opt-in for text known to be large. Our text is 6-14 px
  before scale, so build the bands but skip the split.
- **HiDPI.** The current pipeline is pinned to `ScaleFactor(1.0)` by the
  Mesa/DRI3 viewport bug (`botdocs/gldebug.md`). That constraint is
  independent of the toolkit, but a new toolkit is the right moment to handle
  scale factor properly rather than inheriting the pin. Decide in M1.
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
