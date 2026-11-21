# Report: An Owned UI Toolkit

The report that argued for fairlightui: a house toolkit replacing Slint,
keeping its frontend/backend isolation, with physical-surface metadata as a
property of every drawing primitive. Written in the synth4 tree; references
to `.slint` files and `synth4-*` crates are to that tree.

**Outcome.** The case was taken; much of the recipe was not. What stands is
the licensing and API-policy argument (§1), the measured surface (§2), the
display list as the boundary (§3), and the risks (§6).
[fairlightui-design.md](fairlightui-design.md) is the design as it is. Where
this report and the code differ:

| recommended here | built |
| --- | --- |
| femtovg first, then swash + lyon + glow | wgpu throughout: an instanced rect pipeline and a deferred G-buffer from the start (`fairlightui-gpu`) |
| parley for shaping, layout and editing | HarfRust shapes, `unicode-linebreak` breaks, skrifa reads outlines (`fairlightui-text`); parley's font stack would have duplicated ours |
| swash glyph atlas | Slug: glyphs drawn from their quadratics in the fragment shader, no raster atlas |
| lyon tessellation for paths | paths flattened in `fairlightui-core::path`, stroked by distance and filled by winding in the shader; see [report-gpu-stroking.md](report-gpu-stroking.md) |
| `fn view(&State) -> Node` in Rust, hot reload by dylib | `.fui` documents (`fairlightui-lang`) evaluated every frame, hot reload by re-reading the file; Rust builds through `Builder` |
| `Surface { elevation, material, luminance, specular, roughness }` | a `Finish` per drawn surface (albedo, material, emission) and a `Relief` per box (elevation, profile, dim); a `MaterialId` indexes a `MaterialTable` |
| windowing outside the toolkit | the core has none; `fairlightui-view` (winit) and `fairlightui-baseview` (plugin editors) are crates of the workspace |

Not built: text input, focus, scroll containers, virtualized lists, images,
accessibility. Scrolling exists only as an interaction on a control.

**Contents**

- [1. The ownership case](#user-content-1-the-ownership-case)
  - [Licensing](#user-content-licensing)
  - [API policy](#user-content-api-policy)
- [2. The surface we'd have to own, measured](#user-content-2-the-surface-wed-have-to-own-measured)
- [3. Architecture](#user-content-3-architecture)
  - [Reactivity: none](#user-content-reactivity-none)
- [4. Dependencies](#user-content-4-dependencies)
- [5. The authoring win](#user-content-5-the-authoring-win)
- [6. Risks that ownership does not remove](#user-content-6-risks-that-ownership-does-not-remove)
- [Sources](#user-content-sources)

## 1. The ownership case

Two arguments, of which licensing is the stronger because it is checkable
rather than predictive.

### Licensing

Every `slint` and `i-slint-*` crate (1.17.1, as read) is:

```
license = "GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0"
```

No permissive option. The royalty-free licence, as shipped in the crate:

- **Attribution is mandatory**: an `AboutSlint` widget reachable from a
  top-level menu, or a Made-with-Slint badge where the binaries are
  downloaded. A plugin has no top-level menu, so it is the badge.
- **The grant is scoped to an "Application"**, a program "installed and
  executed locally". Whether a CLAP `.so` loaded by a DAW is one is unclear.
- **§3 forbids** distributing an Application that "exposes the APIs" of the
  Software, which rules out a shared toolkit built on Slint.
- **Embedded Systems are excluded.**

Not legal advice; but a foundation for several codebases that needs
per-project analysis and a badge, with GPL-3.0 the only unambiguous fallback,
is a structural cost that grows with the number of projects. fairlightui is
`Apache-2.0 OR MIT`, and what it links is permissive.

### API policy

- `i_slint_core::renderer::Renderer` is sealed.
- `ItemRenderer` is not, but lives in a crate describing itself as "Internal
  Slint Runtime Library", and its surface is being reduced
  ([PR #7106](https://github.com/slint-ui/slint/pull/7106) removed
  `draw_rect()`, "reducing the API surface").
- Maintainers say there is no public API for custom-rendered items
  ([#5222](https://github.com/slint-ui/slint/discussions/5222),
  [#5315](https://github.com/slint-ui/slint/discussions/5315)).

So material metadata through Slint sits permanently on a fork of an internal
API in a project moving the other way; see
[report-slint-material-metadata.md](report-slint-material-metadata.md).

## 2. The surface we'd have to own, measured

Across every in-tree `.slint` file — the compressor plugin, the wavetable
editor and the sample browser, 3200 lines:

| Builtin element | Uses |
| --- | --- |
| `Rectangle` | 53 |
| `Text` | 41 |
| `HorizontalLayout` | 31 |
| `VerticalLayout` | 20 |
| `TouchArea` | 17 |
| `Path` (+ 10 `MoveTo`/`LineTo`) | 4 |
| `ScrollView` | 2 |
| `ListView` | 2 |
| `TextInput` | 1 |
| `Image` | 1 |
| `FocusScope` | 1 |

Twelve builtin types; no grid, popup, combo box, dialog, timer, animation,
state or transition. Paint: solid fills, two-stop `180deg` gradients (all
eleven), corner radii, borders, stroke-only polylines, one image, one clip.
Both `ListView`s are uniform-height flat lists.

This is what makes the project tractable: the surface is bounded and small.
The path count has since expired — the other UIs want waveforms, EQ curves
and envelopes, many-point paths the four `Path`s did not predict — which is
what [report-gpu-stroking.md](report-gpu-stroking.md) answers.

## 3. Architecture

The boundary is a flat, ordered display list in absolute coordinates. One
tree walk feeds the colour and material passes, hit-testing, interaction,
semantics and snapshot tests. What that buys over Slint:

- **Material data is a field, not a fork.** No reserved properties, no
  `HeightEntry`, no `accessible-description` side channel.
- **Testing needs no platform.** A snapshot is "build the list, compare the
  text" (`fairlightui-test`), with no window or GPU.
- **Text carries material.** Glyph coverage reaches the G-buffer, so text can
  be engraved or embossed — what the Slint route could not do.
- **Damage tracking is possible** by diffing consecutive lists. Not built,
  and unlikely to be: deferred lighting means a rig change touches every
  pixel.

### Reactivity: none

~200 nodes of arithmetic. Rebuild per frame, lay out, flatten: tens to low
hundreds of microseconds against 16 ms. The design doc has the measurements
and where the cliff is.

Not immediate mode in egui's sense, which fuses input, layout and paint and
so destroys the isolation. The view is pure and produces data; input is
dispatched afterwards by hit-testing id-tagged commands, and per-control
interaction state lives in the runtime (`Ui`, in `fairlightui-core::ui`), not
in the tree. Elm-shaped, not egui-shaped.

## 4. Dependencies

Few, permissive, single-purpose crates rather than one vendor's stack. taffy
(MIT, now 0.15) does flexbox, including the absolute insets of the rim idiom,
with text sized through `compute_layout_with_measure`; it is the one choice
taken as written.

- **Not vello.** Permissive and the obvious long-term answer, but pre-1.0
  with no API stability, and our needs are a rect shader, glyphs and simple
  paths.
- **Not egui.** `epaint::Shape` is a display list, but the immediate-mode
  core fuses input, layout and paint, with no route to per-primitive material
  metadata short of a fork.

The observation that shaped the renderer still holds: rounded rects and
two-stop gradients are most of a UI, so one instanced rect shader writing
colour and material to several targets in one pass draws almost everything.
That is `rect_fs` today, and a gradient now reaches every surface.

## 5. The authoring win

The compressor knob was six nested inset circles with baked
`@linear-gradient(180deg, ...)` fills, and 14 of the 24 colours in its theme
existed only to fake rim lighting. Baked at 180°, they could never follow the
light-angle slider. With elevation a property of the node, the knob is one
domed body and a stroked pointer (`uilib/knob.fui`, `profile = dome`), lit by
the deferred pass. Deleted with Slint: the `glBindFramebuffer` intercept,
`meters.rs` and its exported bar properties, `window_adapter.rs`, and the
`HeightEntry` plumbing.

## 6. Risks that ownership does not remove

- **Text quality.** Subpixel positioning and DPI are ours. Slug removes the
  atlas and hinting questions, not the need for a contact sheet to judge by.
- **We own the bugs.** The right deal only while §2 stays bounded. Menus,
  dialogs, tables, drag-and-drop, tooltips and RTL each weaken it.
- **Accessibility** is ours to build. `Semantics` is declared on every
  control and read by the router and the audit, but there is no AccessKit
  backend.
- **HiDPI**, pinned to 1.0 under Slint by a Mesa viewport bug, is handled: a
  display list is scaled by `Fit`, and paths, glyphs and column series are
  resolved after the fit, at device resolution.

## Sources

- Slint licence terms as shipped: `LICENSES/LicenseRef-Slint-Royalty-free-2.0.md` in `i-slint-core-1.17.1`
- [slint-ui/slint PR #7106 — Remove draw_rect() shortcut in ItemRenderer trait](https://github.com/slint-ui/slint/pull/7106)
- [slint-ui/slint discussion #5222](https://github.com/slint-ui/slint/discussions/5222), [#5315](https://github.com/slint-ui/slint/discussions/5315)
- [Linebender in 2026 Q1 — Vello status](https://linebender.org/blog/tmil-25/)
- [vello_hybrid on crates.io](https://crates.io/crates/vello_hybrid)
