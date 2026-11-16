# GPU stroking: the two deferred papers, read against our pipeline

Assembled 2026-08-30. Supersedes the three-line entry in
`fairlightui-design.md` §2.5, whose premise has expired.

## Why this was revisited

§2.5 deferred both published stroking algorithms on a stated condition:

> **Levien & Uguray, *GPU-friendly Stroke Expansion*, arXiv:2405.00127** and
> **Kilgard, *Polar Stroking*, arXiv:2007.00308** — the correct answer if
> paths ever matter. We have four, all stroke-only polylines. lyon on the CPU
> is sufficient indefinitely.

"We have four" was a compressor-era fact. Reading the rest of the repo's UIs
against the toolkit — `ui-prototype/`, `crates/synth4-wt-app/ui/`, and every
device in `mandocs/product-ideas.md` — makes it false: waveforms, EQ curves,
envelopes and scopes are all many-point paths. The deferral's own trigger has
fired.

Two smaller discrepancies surfaced while checking:

- The deferral names **lyon on the CPU** as the sufficient fallback. lyon was
  never used. What shipped is flattening in `path.rs` plus min-distance in
  `stroke_fs`, which is neither the paper nor the stated fallback.
- `path.rs` names its own upgrade as "the analytic stroke... this module is
  what it would replace." **That upgrade does not fix the failure mode.**
  Analytic stroking replaces N line segments with M curves inside the same
  per-fragment loop: a constant-factor win, with the cost still
  `area × primitives`.

## The failure mode, measured

`stroke_vs` emits one quad covering the node's whole rect. `stroke_fs` loops
over every segment of the path for every fragment inside it, taking the
minimum distance. Predicted cost is **`area × segments`**, and for the displays
we want both factors grow together.

`cargo run --release -p fairlightui-gpu --example stroke_cost` measures it.
800x200 viewport, offscreen, queue drained each frame, marginal over a
backdrop-only baseline of 0.35 ms:

| points | segments | marginal | % of 16.7 ms | same data as columns |
| --- | --- | --- | --- | --- |
| 2 (knob pointer) | 1 | 0.1 ms | 0.6% | 0.05 ms |
| 128 (an EQ curve) | 127 | 1.2 ms | 7.2% | 0.03 ms |
| 800 | 799 | 2.3 ms | 14% | 0.05 ms |
| 2048 (a wavetable frame) | 2047 | 5.8 ms | 35% | 0.16 ms |
| 4096 | 4095 | 11.9 ms | 71% | 0.21 ms |

**Linear in segment count at about 2.9 µs per segment**, exactly as the model
says. The current renderer is not broken — at 1 segment it costs 0.4% of a
frame, which is correct for the knob pointer it was built for. It simply does
not extend.

One correction to the first draft of this report, which predicted "not viable"
at 800 points: 14.8% of a frame is bad but survivable. **The break is at
wavetable resolution**, 2048 points and up, where a single display eats a third
to three quarters of the budget. The mechanism was right; the consequence was
overstated by reasoning from an evaluation count instead of measuring.

The min-distance formulation was chosen deliberately — it gives round joins and
caps for free and never double-blends where segments meet, which
`a_join_does_not_darken_where_segments_meet` pins. Any replacement has to
answer the join question some other way.

## What the papers actually do

### Levien & Uguray, *GPU-friendly Stroke Expansion* (2024)

The Vello/piet-gpu algorithm. Converts a stroke into a **fill of its outline**.

- **Output**: line segments *or* circular arc segments, plus a 32-bit path id.
  Arcs are ~2-3x more compact than lines at 0.25 px tolerance and give a ~2x
  speedup from the reduced primitive count.
- **Method**: Euler-spiral approximations to parallel curves and evolutes. The
  subdivision-density integral is invertible, so the required subdivision count
  is *predicted* rather than found by recursive bisection —
  `n ∝ ∫√|κ(s)|ds` for lines, `n ∝ s·∛(|κ'|/120d)` for arcs.
- **Error**: Fréchet distance, typically 0.25 device pixels.
- **Joins and caps**: bevel/miter/round and butt/square/round, emitted by the
  thread handling adjacent segments.
- **Cusps and evolutes**: where parallel-curve curvature exceeds the reciprocal
  of the half-width, evolute segments are emitted **twice with reversed
  winding**, which is what keeps the outline watertight and the winding
  positive throughout. This is the paper's correctness story and it is
  load-bearing.
- **Downstream**: requires a **nonzero-winding fill**. Their renderer bins the
  "line soup" into 16x16 tiles in a compute stage and runs a scanline
  rasterizer.
- **Stage requirement**: their implementation is compute-shader only, one
  dispatch, workgroup 256, recursion unrolled onto an explicit two-scalar
  stack. **But a sequential CPU implementation exists and is benchmarked
  against Skia and Nehab; the core algorithm is compute-agnostic.**
- **Cost of the GPU form**: no shader `malloc`, so the output buffer is
  pre-sized by an inflated Wang's formula — **3-17x memory over-allocation.**
  Dashing is still on the CPU.
- **Scale**: mmark-120k (120k input segments) expands to ~2.0M arc segments and
  takes 19.86 ms on an M1 Max; ~3.5 ms for their largest case on a Mali-G78.

### Kilgard, *Polar Stroking* (2020)

Converts a stroke into **geometry**, not a fill.

- **Output**: quads. A triangle (e.g. a miter join) is emitted as a degenerate
  quad with two colocated vertices, so processing stays uniform. Each quad is a
  pair of "ribs" — points on the generator curve offset by ±w/2.
- **Error**: a single quality parameter `q`, the maximum step in *tangent
  angle*. Steps per interval are `Δᵢ = ⌈δᵢ/q⌉` where `δᵢ` is the tangent-angle
  change. Ordinary facet angle is bounded below `2q`, **non-recursively**. For
  a serpentine cubic at 126 quads it holds a 5.29° maximum facet angle against
  17.12° for uniform parametric stepping — 69% better for the same budget.
- **Joins and caps**: unified as zero-length segments with distinct start and
  stop tangent angles. A cap pivots 180°, a join pivots by the turn. Same
  tessellation path as everything else, which is the elegant part.
- **Uniform tangent steps** also give cheap arc-length accumulation, which is
  what dashing and along-path texturing want.
- **The catch**: the generated quads **bow-tie** — opposite edges intersect.
  "Treating bow-tie quads as overlapping triangles, as GPUs do by default,
  exaggerates stroked coverage; the excess coverage diminishes as `q`
  diminishes." Their fix is **proper quad rasterization via geometry shaders.**
- No execution-time comparison against Skia, Direct2D or Anti-Grain is given —
  the evaluation is a quality metric, not a speed one.

## What our pipeline can host

`fairlightui-gpu` has **five render pipelines and no compute stage**
(`lib.rs:534-780`). More importantly, wgpu follows WebGPU, which deliberately
omits **both geometry and tessellation shaders**. Vertex, fragment and compute
are the whole vocabulary.

That is decisive in one direction: **polar stroking's own remedy for its own
overlap artifact is not available to us.** We could adopt the tessellation and
accept the excess coverage at bow-tie quads, but we cannot implement the fix
the paper implemented.

Compute *is* available — we are native, not web — so the Levien & Uguray form
is reachable. Whether we want it is a separate question, below.

We also already own most of a fill rasterizer. Slug is one: Appendix A.2-A.3 is
a per-fragment winding-number test by ray-casting against quadratics with
fractional coverage for antialiasing, and it is live in `shaders.wgsl` for
glyphs. `lib.rs:851-863` already packs glyph curves and stroke segments into a
single texture with segments numbered from the end of the glyph curves.

## The finding: expansion is not our bottleneck

The papers are largely about making *expansion* fast and parallel. At our scale
expansion is free either way.

An 800-point waveform expands to an outline of roughly 1600-3200 segments. That
is **three orders of magnitude** below the paper's mmark-120k, and we have a
~16 ms budget of which the entire rebuild-layout-flatten pass currently uses
199 µs. A CPU expansion is not going to show up.

So what we need from Levien & Uguray is its **output format and its correctness
story** — a watertight, positively-wound outline, with the evolute and cusp
handling that makes it watertight — not its compute-shader parallelism. Taking
the algorithm and running it sequentially on the CPU is a legitimate reading of
the paper, not a compromise: they ship and benchmark exactly that.

**The bottleneck is rasterization**, and that is where the choice actually
lives:

| | geometry emitted | per-fragment work | overlap / double-blend | fits our stack |
| --- | --- | --- | --- | --- |
| today | 1 quad over the node rect | O(segments) | none, by construction | yes |
| polar stroking | ~1 quad per tangent step | O(1) | bow-tie quads overlap | fix needs geometry shaders |
| expansion + Slug fill | 1 quad over the outline's bbox | O(outline segments) | none, watertight winding | yes |
| **banded min-distance** | 1 quad over the node rect | O(segments per band) | none, unchanged | yes |

Expansion followed by an *unbanded* Slug fill **does not solve the problem**: it
trades 800 segments for 1600 in the same per-fragment loop. Worth stating
plainly, because "convert the stroke to a fill, we already have a fill" is the
tempting conclusion and on its own it is wrong.

So banding is the load-bearing part, not expansion — and once that is clear,
the question becomes what we are banding. **Banding applies to the existing
min-distance shader directly, with no expansion at all.**

### Why a distance query bands better than a winding query

This is the measurement that changed the recommendation, and it turns on a
distinction easy to miss.

A **winding** query casts a ray to infinity, so its bands must be perpendicular
to the ray (Slug, Appendix A.4), and the shader casts along *both* axes and
averages — `fairlightui-text` learnt the hard way that one axis is not enough,
when a horizontal ray dropped the bottom bar of an L at 6 px. A fill is
therefore priced by the *worse* of the two directions.

A **distance** query is local. A segment further away than `half_width + 0.5`
cannot affect coverage at all, so culling by proximity is **exact rather than
approximate**, and one banding direction is enough. A stroke is priced by the
*better* direction.

That gap is large, and it is structural rather than a tuning artifact.
Segments a fragment would loop over, for a 4096-point waveform:

| bands | vertical (a distance query uses this) | horizontal (a fill pays this too) |
| --- | --- | --- |
| 1 | 4095 | 4095 |
| 16 | 257 | 476 |
| 64 | 65 | 168 |
| 128 | 33 | 110 |
| 256 | **17** | 77 |

The horizontal column **plateaus**: 16 to 256 bands moves it only 476 to 77,
because a horizontal strip through an oscillating waveform is crossed many
times however thin the strip gets. The vertical column keeps halving.

A Lissajous figure, included as a control because it is monotone on neither
axis, comes out near-isotropic — 40 and 39 worst-case at 128 bands. So banding
is not a trick that only works on waveforms, and ~40 per band is a reasonable
planning number for arbitrary curve content.

At 256 bands the 4096-point waveform goes from 4095 segments per fragment to
17: a **241x reduction**, putting the 11.85 ms case at roughly 0.05 ms.

The progress doc records bands as deliberately skipped, and that decision is
explicitly scoped — "UI text is 6-14 px, where a glyph has tens of curves and
the straightforward loop is affordable." Paths are the regime Lengyel says
bands pay for. The 16-band cap is a glyph-sized choice, not a property of the
technique. `outline.rs` already says where they go.

## The GPU was only half the frame

Columns win on the GPU by 53x. They lose most of that back on the CPU, and the
first version of this report did not measure it. A path of any length is **one
node**; a column chart is **one node per column**, and rebuild-per-frame prices
every one of them.

| points | as a path | as columns |
| --- | --- | --- |
| 128 | 2 µs | 33 µs |
| 800 | 8 µs | 212 µs |
| 2048 | 20 µs | 549 µs |
| 4096 | 40 µs | 3179 µs |

Full-frame, at 4096 points: the path is 0.04 ms CPU + 11.9 ms GPU ≈ **11.9 ms**;
columns are 3.2 ms CPU + 0.21 ms GPU ≈ **3.4 ms**. Columns still win by 3.5x,
but "53x cheaper" was a GPU-only number and it is not the number that matters.

Where the column time goes, for 4096 columns:

| stage | time | share |
| --- | --- | --- |
| build | 170 µs | 6% |
| **layout** | **2824 µs** | **92%** |
| flatten | 62 µs | 2% |

The same profile §2.2a records for 512 sliders — layout 94%, build 4%,
flatten 2%. Taffy is solving a flexbox problem for 4096 absolutely positioned,
fixed-size, out-of-flow boxes whose coordinates were already arithmetic before
they were handed over. About 0.7 µs per node of pure overhead for a node that
needs no solving at all.

**So the column approach needs no new renderer — it needs the columns to stop
being nodes.**

### A false start worth recording

The first version of this section proposed a fast path in `layout.rs` for
"fully-determined absolute leaves": a node out of flow with a fixed position
and size cannot affect its siblings or its parent, so resolve it directly and
skip taffy.

**That does not apply to a waveform, and the benchmark is what misled.**
`as_columns` positions each column at an absolute pixel offset computed from a
hardcoded 800x200, because the benchmark knows its own viewport. A real
waveform view does not: it takes whatever rect the layout gives it —
`grow(1.0)` in a column, a split pane, a resized window — and cannot know its
own width at build time. That is the same post-layout problem `Place` solved
for tick labels, and it is the normal case, not the exception. Only a
fixed-size plugin panel looks like the benchmark.

Expressing the columns as percentages instead would fix the correctness but not
the cost: 4096 percentage-positioned nodes are still 4096 taffy nodes.

### What the geometry actually is

A waveform is **one layout box whose contents are a pure function of that box
and an array of data.** The columns are not layout participants and should
never have been nodes.

`Paint::Path` already works exactly this way: `PathCmd` lives in a normalized
0-to-1 viewbox that flatten maps onto the resolved rect, so one node gets
whatever size layout gives it and the geometry follows. A column series is the
same idiom with different geometry — `Paint::Columns { values }` in normalized
space, expanded in `emit_paint` where `layout.rect(id)` is already in hand.

Two consequences, and the second is the stronger argument:

- **Taffy sees one node.** That is the 92%, and it holds however the box was
  sized, which the fast-path idea did not.
- **The right number of columns is a function of the resolved width**, so
  nothing before layout can know it. A 4096-sample waveform in a 200 px box
  wants 200 columns, not 4096 — twenty columns per pixel is wasted work that
  also aliases. Decimating at expansion time caps the drawn count at the pixel
  width no matter how long the data is, which no build-time scheme can do.

  Sharpened once built: it is the *device* width, not the resolved logical one,
  and the two differ by the fit. Which is why the expansion ended up in the
  renderer rather than in flatten.

### Built: `Cmd::Columns`, expanded by the renderer

Implemented at the command level, not the paint level. `Paint::Columns` becomes
one `Cmd::Columns` at flatten, carrying the rect and the data; `column_rects`
expands it in `fairlightui-gpu`, after `Fit` has been applied.

The reason is the one thing a flatten-time expansion gives up. Every other
primitive is resolution independent under the fit: glyph outlines are placed
after it, and `path.rs` flattens after it so zooming subdivides further. A
series expanded at flatten has already been reduced to rectangles, so `fitted`
can only make its columns *wider* — on a 2x display, half the detail the panel
could show. `a_series_resolves_detail_the_display_can_show_but_the_layout_`
`could_not` renders twice as many samples as logical pixels and asserts the
alternation is merged at 1x and resolved at 2x. Verified by mutation: dropping
the fit's `Cmd::Columns` arm fails it and its core-side counterpart.

Three things fell out that were listed as convenience and turned out to matter:

- **The display list is 2 commands** — backdrop plus series — whatever the
  sample count, so flatten's contribution disappears entirely.
- **Snapshots stay readable.** One line, `columns (x, y) wxh n=4096 drawn=200`,
  rather than 800 near-identical rectangles burying the rest of the frame.
- **The scene file carries the series, not its geometry**, so a file recorded
  on a 1x machine still has the samples a 2x machine can resolve. Pinned by
  `a_column_series_survives_as_data_not_as_rectangles`.

The surface was small, as predicted: `values` are normalized so `fitted` only
scales the rect, `hit.rs` reads semantics and did not change, and the serde
derive was automatic. The renderer work was extracting `rect_instance` so a
column produces exactly what an ordinary rect does rather than a near-copy that
could drift.

### Built, and measured

`Paint::Columns` is implemented: `node.rs` carries the variant, `emit_columns`
in `display.rs` expands it against `layout.rect(id)`, and decimation reduces by
min and max to one column per pixel of resolved width.

| points | as a path | columns as nodes | `Cmd::Columns` | commands |
| --- | --- | --- | --- | --- |
| 128 | 4 µs | 67 µs | 4 µs | 2 |
| 512 | 11 µs | 464 µs | 6 µs | 2 |
| 800 | 10 µs | 269 µs | 10 µs | 2 |
| 2048 | 25 µs | 2232 µs | 24 µs | 2 |
| 4096 | 50 µs | 4801 µs | 48 µs | 2 |

**Two orders of magnitude cheaper than one node per column at 4096 points, and
flat in sample count** — the display list holds the same two commands whatever
the buffer length, so a longer buffer costs nothing to display. What remains is
building the `Vec<Column>` itself. Full-frame at 4096 points, against 11.9 ms
for the same data as a stroked path:

    0.05 ms CPU + ~0.2 ms GPU, well under 2% of a 60 Hz frame

Verified visually as well as numerically: 4096 samples decimated to 516 columns
in a box the widget never chose — `grow(1.0)` beside a fixed sidebar — renders
as a correct envelope.

## Bands: built, and the cost is now flat

Implemented in `build_strokes`, not in the shader. `stroke_fs` is byte-for-byte
unchanged — it still loops the range it is handed. What changed is that a path
now emits one instance *per band*: a quad covering a slice of the bounding box,
over a slice of the segment buffer.

Measured, same harness, marginal over a backdrop-only baseline:

| points | segments | before | after |
| --- | --- | --- | --- |
| 128 | 127 | 1.2 ms | ~0.4 ms |
| 800 | 799 | 2.3 ms | ~0.4 ms |
| 2048 | 2047 | 5.8 ms | ~0.3 ms |
| 4096 | 4095 | 11.9 ms | ~0.3 ms |

**Linear became flat.** 41x at 4096 points, and the residual varies by less than
the run-to-run noise, so segment count no longer shows up at all in the range
tested. Both terms of `area x segments` fall at once: band count scales with
segment count so the per-fragment loop stays around `BAND_TARGET`, and each
band's quad is tightened to the cross-axis extent of its own segments, which for
a curve that is a function of x collapses the covered area to the ribbon itself.

Three properties worth recording:

- **No divergence and no band lookup.** Slug selects a band per fragment from
  the pixel's coordinate, so neighbours in a wavefront can loop lists of
  different lengths. Baking the band into the draw means every fragment in a
  quad loops the same list.
- **The cull is exact.** A segment further than `half_width + 0.5` cannot affect
  coverage, so a band holding everything within `pad` of its slab renders
  identically to one holding all of them.
- **Bands tile, so nothing is shaded twice.** The join behaviour
  `a_join_does_not_darken_where_segments_meet` pins is untouched, because within
  a band it is still a minimum over every relevant segment.

`banding_does_not_change_the_picture` renders the same straight line as 2
segments and as 400 — one below the banding threshold, one well above — and
requires the frames to agree to within a level.

### What the tests had to be, and one that lied

The pixel tests do **not** catch dropped along-axis padding: on a dense path a
neighbouring segment in the same band is always nearly as close, so the picture
barely moves. It matters where a path *ends* near a boundary, because then the
band on the far side is empty and the cap gets clipped. So the fixture for the
invariant test is a **dashed** line — two hundred short strokes, four hundred
ends — and the test asserts directly that every band holds every segment within
`pad` of its slab, with a counter proving at least one segment actually
straddled a boundary.

Verified by mutation: dropping the along-axis padding fails only that test,
dropping the cross-axis padding fails only the two pixel tests, and making bands
overlap fails the tiling test. Each of the three rules has exactly one test that
notices.

Worth flagging how that was found. A first pass at this looked like it had
passed a mutation check, and had not — the backup being restored between
mutations predated the unit tests, so every restore silently deleted them and
`cargo test` was reporting zero tests as success. The lesson is the same one
this file already records twice: a test that has not been seen to fail has not
been shown to test anything.

### Tuning left alone

`BAND_TARGET` is 32 segments per band. 8 was tried; it was better at 128
segments and worse at 4096, both within the run-to-run noise on this machine, so
the value stands on the grounds that fewer bands mean fewer instances and less
boundary duplication. A machine quiet enough to separate them would be needed to
do better, and the difference does not matter at 0.3 ms.

## Fills: built, and priced

`Paint::Path` carries `fill: Option<Brush>` and `stroke: Option<Stroke>`, both
independent as in SVG. `fill_fs` is the **line-segment case of Slug's A.3**,
which collapses almost to nothing next to the glyph version: a segment is a
degenerate quadratic, so the eight-class sign table becomes "do the endpoints
straddle the ray" and the crossing is a lerp rather than a quadratic root. What
survives from the paper is the part that matters — accumulating *fractional*
coverage from the crossing distance instead of an integer winding number, which
is what antialiases the edge.

It reuses `stroke_vs` and the `StrokeInst` layout unchanged; fills and strokes
share one instance buffer and differ only by fragment stage and instance range.
Pass order is rects, fills, glyphs, strokes — a shape is filled, then labelled,
then stroked.

Three properties, each with a test that fails without it:

- **Fractional coverage**, not integer winding, or a diagonal edge is a
  staircase.
- **Both axes**, or a thin horizontal bar flickers with its sub-pixel offset —
  the same trap `fairlightui-text` fell into, and a filled thumbnail is
  fourteen pixels tall.
- **Magnitude per axis**, so contour direction does not matter and a shape
  authored clockwise is not an invisible element. That is the non-zero rule for
  simple contours and departs from it for self-intersecting ones, which nothing
  here draws.

Verified against the real target: the `hit` waveform thumbnail from
`sample_list.slint`, its path taken verbatim, renders correctly at 1x, 2x and
4x.

### Fills are not banded, and it shows

| segments | stroke (banded) | fill (unbanded) |
| --- | --- | --- |
| 127 | 0.4 ms | 1.4 ms |
| 511 | 0.2 ms | 4.6 ms |
| 2047 | 0.4 ms | 14.6 ms |
| 4095 | 0.5 ms | 27.3 ms |

**A fill is exactly where the stroke was before banding** — linear in segment
count. For what fills are actually for this is fine: the browser's thumbnails
are eighteen segments in a 60x14 box. For a large shaded region it is not, and
anything waveform-shaped should be `Cmd::Columns` regardless.

Banding a fill is **not** the same construction and is why it was not done here.
A distance query is local, so a stroke's band can prune along its own axis. A
winding ray runs to infinity, so pruning along the ray is invalid: the band must
be perpendicular and full-length. Worse, the two axes want *different* bands —
horizontal ones for the +x ray, vertical for the +y — and a single quad cannot
carry two segment lists. The way out is a 2D tile grid holding the union of each
tile's row and column, which the measured occupancy puts at roughly 100 segments
per tile for a 4096-point waveform against 4095 unbanded. Worth doing when
something needs it; it is a design step rather than a mechanical one.

## Recommendation

Both papers stay deferred — but for a different and better-supported reason
than §2.5 gave. Their shared purpose is to turn a stroke into a fill. If
strokes stay distance-based and get banded, we never need that conversion.

1. **Draw waveform-shaped data as columns, not paths** — `Cmd::Columns`,
   **done**. The rect pipeline draws them instanced and antialiased with no new
   machinery, the display list holds one command whatever the buffer length,
   and expanding in the renderer lets the count follow device pixels.
2. **Band the stroke shader** — **done**. Per-path band lists built in
   `build_strokes`, one instance per band; `stroke_fs` is unchanged. Linear
   became flat, 41x at 4096 points.
3. **Fill** — **done**, on Slug's winding test, unbanded. Right for the
   thumbnails it exists for; see the pricing above before using it on a large
   many-segment region.
4. **Do not adopt polar stroking.** Its overlap artifact is intrinsic to its
   output and the paper's own remedy is proper quad rasterization via geometry
   shaders, which WebGPU does not have.
5. **Do not adopt stroke expansion** unless something later needs a genuine
   stroke-to-fill conversion — dashing along a curve, or stroking with a
   translucent brush where the min-distance formulation's guarantees stop
   mattering. If that day comes, Levien & Uguray on the CPU is the answer, and
   the reasoning above still holds.

## What is still open

- **Band construction cost.** It runs per frame in `build_strokes`, which is
  GPU-side upload rather than the layout hot path, and it did not show up
  against the noise. It has not been isolated, though, and it allocates three
  small vectors per path per frame that a reused scratch buffer would avoid.
- **Divergence** is not a concern for the stroke after all: the band is baked
  into the draw, so every fragment in a quad loops the same list. It would
  return for a Slug-style fill, which selects its band per fragment.
- **`BAND_TARGET`** is 32 on weak evidence; see above.
- ~~**Whether columns antialias acceptably at sub-pixel column widths.**~~
  Looked at, and they did not: each column antialiased its own edges, so two
  half-covered seams composited to three quarters and a solid series was full
  of holes. Shared boundaries snap to whole pixels now (`b8df578`); see
  "The column series was antialiased, and that was the problem" in
  `fairlightui-progress.md`.
- **Banding a fill**, which needs a 2D tile grid rather than the stroke's
  one-dimensional slabs, for the reason above.

## Reproducing

```sh
cargo run --release -p fairlightui-gpu --example stroke_cost
```

Measured on **AMD Radeon 780M (RADV PHOENIX), integrated, Vulkan** — the
conservative case, and the one a laptop DAW user actually has. Run-to-run
spread is around ±10%, so the table is rounded; the ratios are the result, not
the absolute milliseconds. The example prints its adapter for exactly this
reason.

## Sources

- Levien & Uguray, *GPU-friendly Stroke Expansion*, arXiv:2405.00127 —
  <https://arxiv.org/abs/2405.00127>
- Kilgard, *Polar Stroking: New Theory and Methods for Stroking Paths*,
  arXiv:2007.00308 — <https://arxiv.org/abs/2007.00308>
- Lengyel, *GPU-Centered Font Rendering Directly from Glyph Outlines*,
  JCGT 6(2), 2017 — <http://jcgt.org/published/0006/02/02/>; band acceleration
  summarized in `fairlightui-design.md` Appendix A.4.
