# fairlightui — Progress

Status against the milestones in `botdocs/fairlightui-design.md`.

## M0 — core, layout, display list, harnesses

**Done.** No GPU, no window, no font, no synth4 dependency.

| Crate | Lines | Contents |
| --- | --- | --- |
| `fairlightui-core` | 3372 | geometry, color, `Surface`, `Semantics`, text seam, node arena, builder, taffy layout, display list, hit-testing, interaction FSMs |
| `fairlightui-widgets` | 1377 | theme, materials, knob, meters, sliders, panel, button, plus the compressor port |
| `fairlightui-test` | 392 | snapshot harness, UX audit |

102 tests, clippy clean. `fairlightui-core`'s entire dependency tree is one
crate: taffy.

### Exit criterion

The compressor UI's main view and toolbar are ported and snapshotted. At a
840x340 viewport the scale resolves to exactly 1.0, so every number in
`compressor_main.txt` is a reference number and can be checked by hand against
`compressor.slint`. Spot-checked and matching:

- Device 800x300 centered at (20, 20).
- Input panel 200x203.20 — the 4:1 vertical stretch of 254px of usable height.
- Knob body 100x100 at (70, 72.80) — 128px column centered in a 200px panel,
  then the column's own content centered in 203.20.
- Meter inset 398 wide — 800 less two 200px panels and two 1px gaps.
- Meter bar fill 94.56 tall for -12 dB in a -60..20 range over a 157.60 track.
- Tick labels clamped to the track ends at y=36 and y=184.
- Knob body elevation 5.0 = panel 1.0 + knob 4.0, accumulated down the tree.

### What the port removed

- **Knob**: 8 nodes to 3. The body is one circle with `Profile::Dome` on a
  brushed-aluminium material instead of six nested gradient rings.
- **Panel**: 3 nodes to 1, `Profile::Bevel(2.0)` instead of two rim gradients
  plus a surface.
- **Theme**: 24 colors to 10. The 14 rim-gradient stops are gone; what a rim
  looks like is now computed.
- **`HeightEntry`**: gone entirely. Elevation is a field on every command.
- **Detent dots**: were unaddressable in Slint, so their positions were
  recomputed in Rust from six exported geometry properties. They are now nodes
  with ids like anything else.

### Bugs the harness caught

Both found by reading snapshots rather than by a failing assertion, which is
the argument for the format being readable:

- Every `config_slider` thumb sat at the same x regardless of value, and both
  track and thumb were vertically mispositioned. Fixed by adding percentage
  insets to `Position::Absolute` and a travelling-thumb idiom (a box pinned
  half a thumb in from each edge, plus a negative margin to center on the
  fraction).
- The response slider's thumb and detent dots were off by one to two pixels,
  because the caller passed a computed track width that disagreed with the
  resolved one. The travel box removed the caller-computed width entirely.

## Open questions

1. **Post-layout geometry.** `area-height: marks.height` in Slint is a binding
   resolved after layout. Without a reactive graph the caller computes it —
   see `marks_height` in `tests/compressor.rs`, guarded by a test so the
   duplication cannot drift silently. This is the one real ergonomic
   regression against Slint so far. Options: leave it to the caller, run
   layout twice, or add a post-layout hook that can feed the next frame.
   **Needs a decision before the widget set grows.**

2. **A panel overflows.** The RESPONSE heading lands 4.4px above its panel's
   top edge: the column's content (59.6) exceeds the panel's inner height
   (38.8) and `justify: center` overflows symmetrically. The Slint original
   has the same arithmetic and would overflow too, but that is unverified —
   it needs a side-by-side against a running plugin.

3. **Stack in-flow rule.** A child of a `Stack` with no position is treated as
   absolute at (0, 0) with an automatic size, so it sizes to content rather
   than filling. Slint's bare `Rectangle` child fills. Widgets say `.pin(0.0)`
   explicitly, which is clearer but is a place where a port can silently
   differ from its source.

4. **Text metrics are a stub.** `FixedMetrics` gives a deterministic advance
   of half the font size, which is what makes snapshots hermetic. Every
   text-driven dimension in the snapshots is therefore *self-consistent but
   not yet Slint-faithful*. Real metrics arrive with parley in M2, and the
   snapshots will move when they do.

## Not started

M1 (GL backend, MRT G-buffer, deferred lighting), M2 (parley, Slug, glyph
coverage), M3 (input routing, CLAP gestures), M4 (ship the plugin). The
config and FX views of the compressor are also unported; they are further
grids of `config_slider`, which is covered by its own snapshot.
