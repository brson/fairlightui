# GPU stroking: the two papers, read against our pipeline

Levien & Uguray's stroke expansion and Kilgard's polar stroking, read when
the design's "four stroke-only paths" stopped being true: waveforms, EQ curves,
envelopes and scopes are many-point paths, and the stroke shader's cost grew
with them.

**Outcome.** Neither paper was adopted. Their shared purpose is turning a
stroke into a fill; a stroke that stays a distance query and is banded never
needs that. What the code does, all in `fairlightui-gpu` unless named:

- **Strokes.** A path is flattened to line segments by
  `fairlightui-core::path`, at a tolerance in device pixels after the fit is
  applied, in `build_strokes`. `stroke_fs` takes the minimum distance from the
  fragment to the segments of its instance. `band_stroke` splits a path of 64
  segments or more into up to 256 bands along its longer axis, about 32
  segments each, every band its own quad over its own slice of the segment
  buffer.
- **Fills.** `fill_fs` is Slug's winding test for line segments, unbanded.
- **Waveform-shaped data** is not a path at all but a column series:
  `Paint::Columns` (`columns` in a document) flattens to one `Cmd::Columns`,
  expanded after the fit by `column_rects` and drawn as one rect instance.
- Pass order is rects, fills, glyphs, strokes: a shape is filled, labelled,
  then stroked.

The min-distance stroke gives round joins for free and never double-blends
where segments meet (`a_join_does_not_darken_where_segments_meet` pins it).
Any replacement has to answer the join question some other way.

It gives round caps too. Butt and square caps are cuts: `path::stroke_segments`
gives each open end a line square to the path (a square cap first extends the
end by half the width), and hands it to every segment with a join within half
the width of that end, since on a curve flattened finer than the stroke is wide
the joins a piece or two back would otherwise round the end off. The shader
takes `max(distance, half_width + distance past the cut)` near the segment's
facing end only, so a segment just before a sharp turn is not sliced, and the
same pixel ramp antialiases the cut. The cuts ride in the segment's second
texel, which was unused; a band reads them only if it holds a cut segment
(`range.w`), so the rest of a long path still pays one fetch a segment. A cut
only removes coverage, so the band cull stays exact.
`each_cap_ends_a_line_its_own_way` and
`a_butt_cap_holds_where_the_last_pieces_are_shorter_than_the_stroke_is_wide`
pin it.

**Contents**

- [The failure mode, measured](#user-content-the-failure-mode-measured)
- [What the papers do, and why neither fits](#user-content-what-the-papers-do-and-why-neither-fits)
  - [Why a distance query bands better than a winding query](#user-content-why-a-distance-query-bands-better-than-a-winding-query)
- [Columns, not paths, for waveform data](#user-content-columns-not-paths-for-waveform-data)
- [What is still open](#user-content-what-is-still-open)
- [Sources](#user-content-sources)

## The failure mode, measured

Before banding, a stroke was one quad over the whole path, and every fragment
looped every segment: cost `area × segments`. `cargo run --release -p
fairlightui-gpu --example stroke_cost`, 800x200 offscreen, marginal over the
backdrop, on an AMD Radeon 780M (RADV, integrated — the laptop a DAW user has;
±10% run to run):

| points | segments | unbanded | banded | fill (unbanded) |
| --- | --- | --- | --- | --- |
| 2 (knob pointer) | 1 | 0.1 ms | — | — |
| 128 (an EQ curve) | 127 | 1.2 ms | ~0.4 ms | 1.4 ms |
| 800 | 799 | 2.3 ms | ~0.4 ms | — |
| 2048 (a wavetable frame) | 2047 | 5.8 ms | ~0.3 ms | 14.6 ms |
| 4096 | 4095 | 11.9 ms | ~0.3 ms | 27.3 ms |

Unbanded was linear at ~2.9 µs a segment and broke at wavetable resolution.
Banded is flat in segment count across the range tested.

## What the papers do, and why neither fits

**Levien & Uguray, *GPU-friendly Stroke Expansion* (2024).** The Vello
algorithm. Expands a stroke into the outline of a fill, as line or arc
segments, using Euler-spiral approximations whose subdivision count is
predicted rather than searched, at ~0.25 px Fréchet error. Cusps and evolutes
are emitted twice with reversed winding, which keeps the outline watertight
and positively wound — the load-bearing correctness story. It needs a
nonzero-winding fill downstream. The GPU form is one compute dispatch with
output pre-sized at 3-17x over-allocation; a sequential CPU form exists and is
benchmarked.

**Kilgard, *Polar Stroking* (2020).** Tessellates a stroke into quads stepped
by tangent angle, bounding facet angle non-recursively, with joins and caps as
zero-length segments that pivot. The quads bow-tie, which over-covers, and the
paper's fix is proper quad rasterization by geometry shaders. WebGPU has no
geometry or tessellation stage, so that fix is unavailable to us.

**Expansion is not our bottleneck; rasterization is.** An 800-point waveform
expands to 1600-3200 outline segments, three orders of magnitude below the
paper's 120k benchmark, and free on the CPU. But expanding and then filling
unbanded *doubles* the segments in the same per-fragment loop. Culling is what
matters, and it applies to the distance shader directly.

| | geometry | per-fragment work | overlap | fits our stack |
| --- | --- | --- | --- | --- |
| unbanded distance | 1 quad over the path | O(segments) | none | yes |
| polar stroking | ~1 quad per tangent step | O(1) | bow-ties over-cover | fix needs geometry shaders |
| expansion + Slug fill | 1 quad over the outline | O(outline segments) | none | yes |
| **banded distance** (built) | 1 quad per band | O(segments per band) | none | yes |

### Why a distance query bands better than a winding query

A **winding** ray runs to infinity, so its bands must be perpendicular to it
and full-length, and a fill casts along both axes (one axis drops thin
features — `fairlightui-text` learnt this when a horizontal ray lost the foot
of an L at 6 px). A fill is priced by the *worse* direction.

A **distance** query is local: a segment further than `half_width + 0.5`
cannot affect coverage, so culling by proximity is exact and one direction is
enough. A stroke is priced by the *better* direction. Segments a fragment
loops, for a 4096-point waveform:

| bands | along x (a stroke takes this) | along y (a fill pays this too) |
| --- | --- | --- |
| 1 | 4095 | 4095 |
| 16 | 257 | 476 |
| 64 | 65 | 168 |
| 256 | 17 | 77 |

The second column plateaus because a horizontal strip through an oscillating
waveform is crossed many times however thin it gets. A Lissajous figure, the
control, is near-isotropic at ~40 per band, so banding is not a waveform
trick.

Three properties of the built form: the band is baked into the draw, so every
fragment in a quad loops the same list with no divergence or band lookup; each
band's quad is tightened to the cross-axis extent of its segments, so a
function of x covers little more than its ribbon; and bands tile, so nothing
is shaded twice and joins are untouched. `banding_does_not_change_the_picture`
draws one line as 2 and as 400 segments and requires the frames to agree. The
invariant test's fixture is a dashed line, because a dense path hides dropped
along-axis padding — a missing segment's neighbour is nearly as close — and
only a path *ending* near a band boundary shows a clipped cap.

## Columns, not paths, for waveform data

A path of any length is one node; the obvious alternative, a column per
sample, is one node per column, and rebuild-per-frame prices every one.
Taffy spent 92% of such a frame solving 4096 boxes that needed no solving.
A waveform is one layout box whose contents are a function of that box and
an array, so a series is a paint, not nodes:

| points | as a path (CPU) | columns as nodes | `Cmd::Columns` |
| --- | --- | --- | --- |
| 128 | 4 µs | 67 µs | 4 µs |
| 2048 | 25 µs | 2232 µs | 24 µs |
| 4096 | 50 µs | 4801 µs | 48 µs |

Full frame at 4096 points: ~0.05 ms CPU plus ~0.2 ms GPU, against 11.9 ms
for the same data as an unbanded stroke.

The right number of columns is one per **device** pixel of the box, known
only after layout and the fit, which is why `column_rects` runs in the
renderer and not at flatten: a 4096-sample series in a 200 px box draws 200
columns, each the min and max of its group, so a longer buffer costs nothing
to display, and a 2x display resolves twice the detail
(`a_series_resolves_detail_the_display_can_show_but_the_layout_could_not`).
The display list and the scene file carry the samples, not rectangles
(`a_column_series_survives_as_data_not_as_rectangles`).

Two refinements since: interior column boundaries are snapped to whole
pixels, because two antialiased half-covered edges composite to three
quarters and a solid series came out full of holes; and the series is drawn
as **one** rect instance over its box with the columns in the curve texture
(`shape_distance` in `shaders.wgsl` finds the one under the fragment), because
a rect per column restarted every box-relative term — gradient, texture,
profile — in every column.

## What is still open

- **Banding a fill.** A winding ray cannot be pruned along itself, and the
  two axes want different bands, which one quad cannot carry. A 2D tile grid
  holding each tile's row and column would be ~100 segments a tile for a
  4096-point waveform against 4095. Fills today are thumbnails of tens of
  segments, where unbanded is fine.
- **Band construction cost** runs per frame and allocates small vectors per
  path; not isolated, and not visible against the noise.
- **`BAND_TARGET`** is 32 on weak evidence: 8 was within noise either way.
- **Stroke expansion** stays the answer if something needs a real
  stroke-to-fill conversion — dashing along a curve, or a translucent stroke
  where the min-distance guarantees stop mattering — and then on the CPU.
- **Joins** are round, always. Miter and bevel would be cuts at every
  vertex rather than at two ends, and nothing has asked for them.
- **An analytic stroke** replaces N segments with M curves in the same loop,
  a constant factor; it does not touch `area × segments`, which banding did.

## Sources

- Levien & Uguray, *GPU-friendly Stroke Expansion*, arXiv:2405.00127 —
  <https://arxiv.org/abs/2405.00127>
- Kilgard, *Polar Stroking: New Theory and Methods for Stroking Paths*,
  arXiv:2007.00308 — <https://arxiv.org/abs/2007.00308>
- Lengyel, *GPU-Centered Font Rendering Directly from Glyph Outlines*, JCGT
  6(2), 2017 — <http://jcgt.org/published/0006/02/02/>, whose bands serve a
  winding query and so differ from the stroke's.
