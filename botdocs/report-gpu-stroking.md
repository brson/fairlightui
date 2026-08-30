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

## The failure mode, precisely

`stroke_vs` emits one quad covering the node's whole rect. `stroke_fs` loops
over every segment of the path for every fragment inside it, taking the
minimum distance. Cost is **`area × segments`**, and for the displays we want
both factors grow together.

A knob pointer is 2 segments over a 100x100 box: 20k evaluations, free. An
800-px waveform in an 800x200 box is 160k fragments x ~800 segments =
**~128M distance evaluations per frame.** Not viable.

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
| expansion + banded Slug fill | 1 quad over the bbox | O(segments per band) | none | yes |

Expansion followed by an unbanded Slug fill **does not solve the problem**: it
trades 800 segments for 1600 in the same per-fragment loop. That is worth
stating plainly, because "convert stroke to fill, we already have a fill" is
the tempting conclusion and on its own it is wrong.

Slug's band acceleration (Appendix A.4) is what closes it. The progress doc
records bands as deliberately skipped, and that decision is explicitly scoped:
"UI text is 6-14 px, where a glyph has tens of curves and the straightforward
loop is affordable." A waveform outline is hundreds of curves over a large
area, which is the regime where Lengyel says bands pay. The 16-band cap is a
glyph-sized choice, not a property of the technique. A waveform outline is also
near-monotone in x, so banding is close to ideal for it: 128 bands over 1600
segments is ~12 per band, ~2M evaluations rather than ~256M.

`outline.rs` already says where bands go.

## Recommendation

1. **Adopt Levien & Uguray's expansion, on the CPU.** It is the correctness
   story we need — parallel curves, evolutes, cusps, watertight winding — and
   its parallel form solves a problem we do not have. Emit arcs rather than
   lines if the fill can consume them; otherwise lines.
2. **Rasterize with the Slug winding test we already have**, extended with
   bands. This makes `Paint::Path` fill and scalable stroke *the same feature*,
   which they are not currently planned as, and reuses a tested shader.
3. **Do not adopt polar stroking**, despite it being the cheaper rasterization
   in principle. Its overlap artifact is intrinsic to the output and its
   remedy needs a shader stage WebGPU does not have. Revisit only if the
   banded fill measures badly.
4. **Check first whether the highest-volume case needs a path at all.** A
   waveform reduced to min/max per column is a column chart: one instanced rect
   per column, drawn by the pipeline that already exists, antialiased
   correctly, no new machinery. That likely covers the wavetable editor, the
   browser's thumbnails and the scopes. It does *not* cover EQ curves or
   envelopes, which are genuinely smooth and genuinely need a stroke.

## What to measure before writing any of it

Numbers above marked as estimates are arithmetic, not measurements.

- The actual frame cost of a realistic waveform through the **current**
  renderer, to confirm `area × segments` bites where predicted rather than
  being absorbed. If it does not, this whole report is premature.
- Segments per band for a real waveform outline at a realistic band count, to
  confirm banding gets us where the arithmetic says.
- Whether the rect pipeline drawing 800 column instances is cheaper than any
  path approach, which would settle recommendation 4 empirically.

## Sources

- Levien & Uguray, *GPU-friendly Stroke Expansion*, arXiv:2405.00127 —
  <https://arxiv.org/abs/2405.00127>
- Kilgard, *Polar Stroking: New Theory and Methods for Stroking Paths*,
  arXiv:2007.00308 — <https://arxiv.org/abs/2007.00308>
- Lengyel, *GPU-Centered Font Rendering Directly from Glyph Outlines*,
  JCGT 6(2), 2017 — <http://jcgt.org/published/0006/02/02/>; band acceleration
  summarized in `fairlightui-design.md` Appendix A.4.
