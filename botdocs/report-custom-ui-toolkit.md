# Report: An Owned UI Toolkit

Design for a house UI toolkit to replace Slint across the plugins, the
in-tree apps, and other personal projects. Keeps Slint's frontend/backend
isolation, buys layout and text off the shelf under permissive licenses, and
makes physical-surface metadata (elevation, material) a first-class property
of every drawing primitive.

> **Status: the case was taken; much of the recipe was not.** This is the
> report that argued for fairlightui, and §1, §2, §3's display-list boundary
> and §9 still stand. What was built instead of what it recommends: wgpu with an
> instanced rect pipeline and a deferred G-buffer from the start, not femtovg
> then glow (§4, §8); glyphs drawn from their outlines by a Slug shader, with
> no raster atlas and no swash; shaping by HarfRust and line breaking by
> `unicode-linebreak`, not parley, whose font stack would have duplicated ours;
> paths flattened in `fairlightui-core` and stroked by distance, never lyon
> (`report-gpu-stroking.md`); and the view written as `.fui` documents
> evaluated every frame, with hot reload by re-reading the file rather than a
> dylib. Text input, focus, scroll and images (§8's phase 2) are not built.
> `fairlightui-design.md` is the design as it is; the code references below
> are to the synth4 tree this was written in.

Supersedes the earlier plugin-only scoping of this document. The companion
`botdocs/report-slint-material-metadata.md` covers the alternative — extending
Slint in place — which remains the cheaper path if the goal were only to
delete the height-map plumbing. It isn't.

## 1. The ownership case

The stated concern is Slint narrowing access to `ItemRenderer`. That concern
is well-founded, but it is the weaker of the two arguments. The stronger one
is licensing, and it is checkable rather than predictive.

### Licensing

Every `slint` and `i-slint-*` crate is:

```
license = "GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR LicenseRef-Slint-Software-3.0"
```

There is no permissive option. The three choices are copyleft, a bespoke
royalty-free license with conditions, or a paid commercial license. Reading
`LICENSES/LicenseRef-Slint-Royalty-free-2.0.md` as shipped in the crate:

- **Attribution is mandatory.** You must either display the `AboutSlint`
  widget in an About screen "accessible from the top level menu of the
  Application", or put the Made-with-Slint badge on a public webpage where
  the binaries can be downloaded. A compressor plugin has no top-level menu,
  so in practice this is the webpage badge.
- **The grant is scoped to an "Application"**, defined as a program "designed
  to run on a general-purpose computer, typically installed and executed
  locally on the computer's operating system." §3 adds that the license "does
  not permit to distribute or make the Software publicly available alone and
  without integration into an Application." Whether a CLAP `.so` loaded into
  a host DAW is an Application under this definition is genuinely unclear.
- **§3 also forbids** distributing an "Application that exposes the APIs, in
  part or in total, of the Software" — relevant if a toolkit built on Slint
  were ever shared across projects or published.
- **Embedded Systems are excluded** entirely from the royalty-free grant.

I'm not giving a legal opinion, and the plugin question deserves a careful
read rather than my guess. But the shape of the problem is clear: the
foundation of three codebases sits on a license that requires per-project
analysis and a badge, with GPL-3.0 as the only unambiguous fallback. That is
a structural cost that doesn't go away and gets worse as the number of
projects grows.

### API policy

The narrower concern also holds up:

- `i_slint_core::renderer::Renderer` is sealed (`renderer.rs:28-37`).
- `ItemRenderer` is *not* sealed and is usable today, but lives in a crate
  whose own manifest describes it as "Internal Slint Runtime Library", and
  the surface is being actively reduced — [PR #7106](https://github.com/slint-ui/slint/pull/7106)
  removed `draw_rect()` "As discussed during API Review, reducing the API
  surface."
- Maintainers have said there is no public API for custom-rendered items and
  that `Item` is internal-only
  ([#5222](https://github.com/slint-ui/slint/discussions/5222),
  [#5315](https://github.com/slint-ui/slint/discussions/5315)).

So the material-metadata work would sit permanently on a fork of an
explicitly-internal API in a project moving the other direction. Workable for
one plugin; a bad foundation for a house toolkit.

## 2. The surface we'd have to own, measured

Counted across **all** in-tree `.slint` files — the compressor plugin
(`synth4-effects`), the wavetable editor (`synth4-wt-app`), and the sample
browser (`ui-prototype`), 3200 lines total:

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

**Twelve builtin element types.** No `GridLayout`, no `PopupWindow`, no
`ComboBox`, no `Dialog`, no `Flickable`, no `Timer`, no animations, no
states, no transitions, no `std-widgets` beyond `ScrollView`.

Paint features across everything: solid fills, two-stop `180deg` linear
gradients (all 11 gradients in the plugin are this shape), `border-radius`,
`border-width`/`border-color` (used only in `command_bar.slint`), stroke-only
polyline paths, one image, one clip. No radial gradients.

Behavioural features beyond the plugin's press/drag/scroll: `has-hover`,
`has-focus`, `overflow: elide` on text, `if`-conditional subtrees, and
`for x[i] in model` repetition. Both `ListView` uses are **uniform row
height** with flat models — `dir_tree.slint` even flattens tree depth into
left padding rather than nesting.

This is the finding that makes the project tractable. The usual reason not to
write a UI toolkit is that the surface is unbounded. Here it is bounded,
closed, and small — and it covers a plugin, a desktop app, and a file browser.

## 3. Architecture

Unchanged from the earlier sketch, because the boundary is the good part.
Three layers get added for general-purpose use.

```
  Widget functions (Rust)        fn view(&State) -> Node
        |  build, per frame
        v
  Node tree ...............  pure data: taffy::Style + Paint + Surface
        |  taffy (+ parley for text measurement)
        v
  Laid-out tree ...........  absolute rects
        |  flatten
        v
  Display list ............  flat, ordered, absolute coords  <-- THE BOUNDARY
        |         |          |         |          |
        v         v          v         v          v
     color    material    hit-test  focus/IME  golden tests
     pass      pass                             + UX audit
```

```rust
enum Cmd {
    Rect  { rect: Rect, radius: f32, brush: Brush, border: Option<Border>, surface: Surface },
    Glyphs{ run: GlyphRun, color: Color, surface: Surface },   // positioned, not a String
    Path  { path: PathRef, stroke: Stroke, surface: Surface },
    Image { rect: Rect, tex: TextureId, surface: Surface },
    PushClip(Rect), PopClip,
}

struct Surface {
    elevation: f32,
    material: MaterialId,
    luminance: f32,
    specular: f32,
    roughness: f32,
}
```

Properties this buys, none of which are available through Slint:

- **Material data is a field, not a fork.** No reserved properties, no
  `HeightEntry`, no `accessible-description` side channel.
- **Damage tracking for free.** Diff consecutive display lists; the union of
  changed rects is the damage region. Slint spends 33k lines
  (`partial_renderer.rs`) doing this against a live property graph.
- **Testing gets easier.** Golden tests become "build list, rasterize,
  compare" with no `Platform` impl or thread-local window. `ux_audit.rs`,
  which today reflects over the tree with
  `i_slint_backend_testing::ElementHandle`, becomes a loop reading `rect`s.
- **Text carries material.** See §5 — this is the problem the Slint route
  could not solve.

### Reactivity: still none

~200 nodes of arithmetic bindings. Rebuild `fn view(&State) -> Node` per
frame, run taffy, flatten. Tens to low hundreds of microseconds against a
16 ms budget. The plugin already redraws unconditionally and throttles with
`glFinish`, so nothing is given up.

This is not immediate mode in the egui sense — egui fuses input, layout and
paint into one call, which destroys the isolation being preserved here. The
view function is pure and produces data; input is dispatched afterward by
hit-testing `Id`-tagged commands. Elm-shaped, not egui-shaped.

Per-widget interaction state (drag anchors, scroll offsets, hover, focus)
lives in an `Id`-keyed side table owned by the runtime, not in the tree.

## 4. Dependencies

The goal is a small number of permissively-licensed, single-purpose,
independently-usable crates — the opposite of one vendor's integrated stack.

| Layer | Choice | Why |
| --- | --- | --- |
| Layout | **taffy** 0.10 (MIT) | Already in our `Cargo.lock` — Slint pulls it in for its own flexbox. Covers flex row/column, gap, padding, align, flex-grow, %, and `position: absolute` with 4-sided inset, which is exactly the `x: inset; width: parent.width - inset*2` idiom throughout the knob and panel rims. Intrinsic text sizing goes through `compute_layout_with_measure`. |
| Text layout + editing | **parley** (Apache-2.0/MIT) | Shaping, line breaking, bidi, and `parley::editing` with `Cursor`, `Selection`, `PlainEditor`, IME composition, AccessKit hooks. This is the single biggest effort item and it is off the shelf. |
| Rasterizer (bootstrap) | **femtovg** 0.25 (MIT/Apache) | Already a dependency, already drives glow, bundles swash. Covers every primitive in §2 on day one. |
| Rasterizer (endgame) | **swash** + **lyon** + **glow** | See below. |

**Not vello, yet.** Vello is the obvious long-term answer and is permissively
licensed, but as of 2026 there is no 1.0: `vello_hybrid` is at `0.0.x` with
"no API stability guarantees", and the unified "Vello API" effort was
abandoned in favour of external abstraction layers. Betting a house toolkit
on it now would trade one instability for another. The display-list boundary
means it can be swapped in later without touching anything above it.

**Not egui.** Mature and permissive, and `epaint::Shape` is genuinely a
display list — but egui's immediate-mode core fuses input/layout/paint, and
there is no path to per-primitive material metadata without forking it. Same
problem we're leaving.

### The endgame rasterizer

Worth naming because the numbers point at it. 53 of the ~140 elements are
rounded rects, and every gradient is a vertical two-stop. A single instanced
shader taking `(rect, radius, color_top, color_bottom, border, elevation,
material)` per instance draws **the entire UI except text, four paths and one
image in one draw call**, writing color and material to two MRT attachments
in a single pass rather than two.

What's left is glyphs (swash rasterization into an atlas we own — see §5),
paths (lyon tessellation; all four uses are stroke-only polylines), and image
blits. At that point femtovg is gone and the dependency list is taffy +
parley + swash + lyon + glow: five focused crates, all permissive.

Start on femtovg anyway. It works today and the boundary makes the migration
incremental.

## 5. Text is where owning the stack pays off twice

The earlier report identified text as the unsolvable part of extending Slint:
femtovg's `GLItemRenderer` is behind a private `mod itemrenderer`
(`i-slint-renderer-femtovg/lib.rs:39`), so a material pass has no glyph
coverage. The recommendation there was to treat text as flat and hope that
reads as intentional.

Owning the glyph atlas removes the problem. parley produces positioned glyph
runs; we rasterize them with swash into our own atlas; the display list
carries `Cmd::Glyphs` with a `Surface`. Text can then be genuinely engraved
or embossed, with real per-glyph coverage in the height buffer, lit by the
same deferred pass as everything else.

The second payoff is that `TextInput` stops being a wall. It was the largest
item on the "long tail" risk list, and parley's `PlainEditor` covers cursor
movement, selection, IME composition and accessibility. What remains ours is
key routing, focus chain, and clipboard — a few hundred lines, not a
subsystem.

## 6. The authoring win, restated

The compressor knob (`compressor.slint:119-207`) is `knob-body` containing
**six** nested inset circles with baked `@linear-gradient(180deg, ...)` fills,
plus a stroked pointer. Those six circles forge the lighting the height map is
supposed to compute. **14 of the 24 colors in `Theme` exist only to fake rim
lighting** (8 knob rim stops, 4 panel rim stops, 2 surfaces).

They are baked at 180deg while `fx-ao-angle` is a runtime slider
(`compressor.slint:1260`), so the painted rims will never respond to the
light. With elevation as a node field:

```rust
Node::circle(size)
    .id(id)
    .paint(Brush::Solid(theme::KNOB_SURFACE))
    .material(Material::BrushedAluminium)
    .elevation_profile(Profile::Dome, 0.4)
    .child(Node::stroke_path(pointer(v)).width(size * 0.02).cap(Cap::Round))
```

Six elements become two, the rims become real, and they track the light.

Also deleted along the way: the `glBindFramebuffer` intercept
(`compositor.rs:29-84`, which exists only because femtovg-under-Slint insists
on drawing to framebuffer 0), `meters.rs` and its 14 `out property <float>
*-bar-*` exports (`compressor.slint:839-853`), `window_adapter.rs`, and the
`visible:`-instead-of-`if` workaround at `compressor.slint:966-967`.

## 7. Packaging

If this serves three in-tree codebases and outside projects, it is its own
crate from day one, not a module in `synth4-gui`:

- A standalone repo, depended on by path during development and by git
  elsewhere. Splitting it out later is much harder than starting there.
- Split into `<name>-core` (Node, Surface, display list, taffy integration,
  hit-testing — no GPU) and `<name>-gl` (femtovg/glow backend). The core has
  no windowing or GL dependency, which is what makes the golden-image
  harness trivial and keeps the door open for other backends.
- Windowing stays out of the toolkit. `synth4-gui` keeps the baseview
  integration for plugins; desktop apps use winit. The toolkit consumes
  events and produces a display list; it does not own a window.
- **Third-party crates come in through `rmx`.** The workspace reaches
  rustmax's re-exports rather than the underlying crates directly, and the
  toolkit follows that convention. Crates rustmax does not re-export stay
  direct dependencies. Keep the set small regardless: a reusable UI toolkit
  should have a modest dependency footprint.

## 8. Staging

| Phase | Scope | Estimate |
| --- | --- | --- |
| 0 | `Node` / `Surface` / display list / taffy / hit-test. femtovg color backend. Material backend (recycles `heightmap.rs`). Golden-image harness. Hot-reload preview binary. | 3-4 weeks |
| 1 | Widget set for the compressor; ship the plugin on it. Delete the FBO hook, `meters.rs`, `window_adapter.rs`, all `HeightEntry` plumbing. | 2-3 weeks |
| 2 | parley text stack, glyph atlas, focus chain, `TextInput`. Scroll container + uniform-height virtual list. Images. | 4-6 weeks |
| 3 | Port `synth4-wt-app`; extract to a standalone repo; port `ui-prototype`. | 3-4 weeks |
| 4 | Instanced rect renderer, MRT single-pass G-buffer, deferred lighting rewrite of `postfx.rs`. | 2-3 weeks |

**Roughly 3-4 months to cover all three in-tree UIs**, with the plugin
running on it inside 6-8 weeks. The line counts are modest — §2 is small —
but the schedule is dominated by the long tail of pixel alignment, drag
semantics, DPI and text metrics, which is where home-grown toolkits look
subtly wrong before they look right.

Build the hot-reload preview in phase 0, not later. `fn view(&State) -> Node`
is pure and returns data, so a `libloading`-based dylib reload of just the
view function is genuinely feasible, and losing `slint-viewer` across three
codebases and ongoing design work hurts more than it did for one plugin.

## 9. Risks that ownership does not remove

- **Text rendering quality.** parley handles shaping and layout; subpixel
  positioning, hinting, atlas management and the DPI story are still ours.
  This is the classic place where home-grown toolkits look worse and nobody
  can articulate why. Budget for iteration, and get the golden-image contact
  sheet working early.
- **We own the bugs now.** That is the deal, and it is the right deal only
  because §2 is bounded. If the scope grows toward general-purpose desktop
  UI — menus, dialogs, tables, drag-and-drop, tooltips, RTL — the argument
  weakens with every addition.
- **Accessibility.** Slint has an AccessKit path we aren't using. parley
  offers AccessKit hooks for text, but a11y for the widget tree would be ours
  to build. Worth deciding deliberately whether that is in scope or
  explicitly out.
- **Three codebases in flight.** Phases 1-3 mean a period where some UIs are
  on Slint and some are not. That's unavoidable but should be kept short;
  the phase ordering above front-loads the smallest UI to shorten it.
- **HiDPI.** The current pipeline is pinned to `ScaleFactor(1.0)` by the
  Mesa/DRI3 viewport bug (`botdocs/gldebug.md`). That constraint is
  independent of the toolkit, but a new toolkit is the natural place to
  finally handle scale factor properly rather than inheriting the pin.

## Sources

- Slint license terms as shipped: `LICENSES/LicenseRef-Slint-Royalty-free-2.0.md` in `i-slint-core-1.17.1`
- [slint-ui/slint PR #7106 — Remove draw_rect() shortcut in ItemRenderer trait](https://github.com/slint-ui/slint/pull/7106)
- [slint-ui/slint discussion #5222](https://github.com/slint-ui/slint/discussions/5222), [#5315](https://github.com/slint-ui/slint/discussions/5315)
- [parley::editing docs](https://docs.rs/parley/latest/parley/editing/index.html)
- [Linebender in 2026 Q1 — Vello status](https://linebender.org/blog/tmil-25/)
- [vello_hybrid on crates.io](https://crates.io/crates/vello_hybrid)
