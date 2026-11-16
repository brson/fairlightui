# Report: Physically-Based Metadata on Slint Drawing Primitives

Investigation of what it would take to extend Slint so that drawing
primitives carry physical-rendering metadata (elevation, luminance,
specularity, roughness, material ID) and to consume that metadata in a
GPU-accelerated deferred lighting pass.

All source references are against the vendored crates in
`~/.cargo/registry/src/*/`, version **1.17.1**, which is what this
workspace resolves to.

> **Status: the alternative not taken.** Written in the synth4 tree before
> fairlightui existed; "now" and "today" below are synth4's Slint pipeline at
> the time. Its key finding -- that text could not take part in a material
> pass through Slint -- is half of why `report-custom-ui-toolkit.md` argued for
> owning the stack, and `fairlightui-design.md` cites it for that.

## 1. Where we are now

`synth4-gui/src/heightmap.rs` rasterizes a grayscale elevation buffer
from a flat `Vec<HeightElement>`, and `synth4-gui/src/postfx.rs` reads
it back in the compositor's post-processing shader to derive normals,
AO, specular and fresnel. That is already a deferred-shading pipeline in
miniature — the height buffer *is* a one-channel G-buffer.

The problem is entirely upstream of the shader: where the geometry comes
from. Today it is hand-transcribed. `compressor.slint` declares a
`HeightEntry` struct, a `Heights` global of elevation constants, and
per-component `h-entry` / `h-delta` properties that republish each
element's own `x`/`y`/`width`/`height` as plain floats
(`compressor.slint:6`, `:24-34`, `:91-97`, `:451`, `:601`, `:784`,
`:858-892`). `compressor.rs:246-315` then collects roughly a dozen
separate Slint models, switches on the current mode to decide which are
live, and recomputes the response-slider detent dots in Rust because
they have no addressable element.

Costs of that arrangement:

- **Duplication.** Every element that wants depth states its geometry
  twice, once for layout and once for the height map. 52 lines of
  `compressor.slint` exist only to feed the height pass.
- **Manual visibility tracking.** The Rust side re-implements "which
  elements are on screen" by matching on `mode`. Slint already knows.
- **No composition.** Clip, opacity, `Flickable` offsets, z-order and
  transforms are applied by Slint to the color pass and ignored by the
  height pass. They cannot diverge today only because the UI avoids
  the features that would make them diverge.
- **Shape vocabulary is fixed.** `HeightShape` is rect / rounded-rect /
  ellipse. The two `Path` elements (`compressor.slint:185`, `:1370`)
  and all 15 `Text` elements are invisible to the height map.
- **Cost scales with the UI.** Every new control needs new plumbing.

For scale: the compressor UI is 37 `Rectangle`s, 15 `Text`s and 2
`Path`s. A material pass that handles rectangles well and treats text as
flat already covers essentially the whole surface.

## 2. The key finding

The commonly repeated claim that Slint's renderer API is sealed is only
half true, and the half that is false is the half we need.

- `i_slint_core::renderer::Renderer` **is** sealed
  (`renderer.rs:28-37`: `pub trait Renderer: RendererSealed {}`). But
  `RendererSealed` is itself `pub`, so the seal only holds against the
  `slint` facade crate, not against a direct `i-slint-core` dependency.
- `i_slint_core::item_rendering::ItemRenderer` (`item_rendering.rs:441`)
  is **not sealed at all**. It is a plain public trait in a public
  module, with about 22 required methods, most of which are trivial
  state-stack bookkeeping.
- `render_component_items` and `render_item_children`
  (`item_rendering.rs:191`, `:243`) are `pub`, take
  `&mut dyn ItemRenderer`, and will walk any item tree.
- `WindowInner::from_pub(window).component()` (`window.rs:634`) hands
  out the root `ItemTreeRc`.
- Every `draw_*` method receives the `&ItemRc` of the item being drawn,
  so a custom renderer can consult per-item state that the
  `RenderRectangle`/`RenderText` view traits don't expose.

**Therefore: the rendering half of this needs no fork.** We can add
`i-slint-core = "1.17"` as a direct dependency of `synth4-gui` (we
already depend directly on `i-slint-renderer-femtovg` in
`window_adapter.rs`), implement `ItemRenderer` for a material
rasterizer, and re-walk the real item tree into the height/material FBO
after femtovg has drawn the color pass. That alone deletes all the
`HeightEntry` plumbing and makes the height buffer geometry-exact,
clip-correct and automatically in sync with layout.

What *does* need a fork is the authoring half: there is no way to write
`elevation: 0.4;` on a `Rectangle` in `.slint` and have it survive to
render time.

These two halves are independent and can be staged.

## 3. Authoring: the fork, and why it is small

Slint already has exactly the mechanism we want, used for `opacity`,
`cache-rendering-hint`, `visible`, `clip`, drop shadows and transforms:
a *reserved property* that any element may set, which a compiler pass
lowers into a synthetic wrapper item, which the renderer sees as a
push/pop of state around a subtree.

`passes.rs:161-170`:

```rust
lower_property_to_element::lower_property_to_element(
    component,
    core::iter::once("opacity"),
    core::iter::empty(),
    None,
    &SmolStr::new_static("Opacity"),
    &global_type_registry.borrow(),
    diag,
);
```

`lower_property_to_element` (`passes/lower_property_to_element.rs:19`)
is already generic over the property list and the wrapper element name.
Adding a `Material` wrapper is a matter of one more call.

The state-stack semantics are the right ones physically, not just
conveniently: elevation composes down a subtree the same way opacity
does. A panel raises its whole group; a knob inside it raises further.
That matches the additive `blend_func(ONE, ONE)` accumulation already in
`heightmap.rs:87`.

### Exact touchpoints

**`i-slint-compiler` — 3 files.** (Verified: `Opacity` appears in only
`layout.rs`, `passes.rs`, `passes/lower_property_to_element.rs`.)

1. `typeregister.rs:210` — add a `RESERVED_MATERIAL_PROPERTIES` table
   alongside `RESERVED_DROP_SHADOW_PROPERTIES` (`:217`):

   ```rust
   pub const RESERVED_MATERIAL_PROPERTIES: &[(&str, Type)] = &[
       ("elevation", Type::LogicalLength),
       ("luminance", Type::Float32),
       ("specular", Type::Float32),
       ("roughness", Type::Float32),
       ("metallic", Type::Float32),
       ("material", Type::Int32),   // or an enum, see below
   ];
   ```

   and chain it into `reserved_properties()` (`:285`).

2. `builtins.slint` — add an internal wrapper component next to the
   other synthetic ones:

   ```slint
   component Material inherits Empty {
       //-is_internal
       in property <length> elevation;
       in property <float> luminance;
       // ...
   }
   ```

   `load_builtins.rs` picks it up with no further registration.

3. `passes.rs:161` — one more `lower_property_to_element` call naming
   `"Material"` and the property list.

**`i-slint-core` — 3 files.** (Same verification: `Opacity` appears in
only `items.rs`, `item_rendering.rs`, `partial_renderer.rs`.)

4. `items.rs:849` — a `Material` item struct modelled directly on
   `Opacity` (`items.rs:850-980`). About 130 lines, of which ~110 is
   the boilerplate `impl Item` that ignores every input event, plus
   `impl ItemConsts` and `declare_item_vtable!`. The field names must
   match the `builtins.slint` property names; the Rust code generator
   emits the item type by name (`generator/rust.rs:1195`:
   `item_types.push(ident(&item.ty.class_name))`), so no separate
   registration table exists to update.

5. `item_rendering.rs:441` — add
   `fn visit_material(&mut self, ...) -> RenderingResult` to
   `ItemRenderer` **with a default body** returning
   `ContinueRenderingChildren`, so the Skia and software renderers keep
   compiling untouched. Add matching `push_material` / implicit-pop via
   the existing `save_state`/`restore_state` pair.

6. `item_rendering.rs:191` — add
   `|| ItemRef::downcast_pin::<Material>(item).is_some()` to the
   render-even-if-clipped list, mirroring the `Opacity` / `Layer` /
   `Transform` cases at `:211-215`.

7. `partial_renderer.rs` — forward the new method, one delegation.

**Optional:** `slint-interpreter`'s item registry needs one line if we
want `slint-viewer` previews to keep working on files that use the new
properties. Worth doing; `slint-viewer` is in the current workflow
(`botdocs/rendering.md`).

### `material` as an index, not a widened struct

Rather than piling per-primitive floats into the G-buffer, `material`
should resolve to a small integer index into a material lookup table
(brushed aluminium, matte plastic, glass, backlit LED, …) uploaded as a
UBO. Per-element overrides stay as the individual float properties for
the cases that need them. This keeps the G-buffer to 8 bits for the
whole material description and puts the tuning surface in one table
instead of scattered through the `.slint` files — which is the same
argument as `Heights` and `Theme` being globals today.

### Fork mechanics

All `i-slint-*` crates live in one repository, so this is a git fork of
`slint-ui/slint` plus a `[patch.crates-io]` block in the workspace
`Cargo.toml`. The changes above are almost entirely *additive* — new
table, new component, new struct, new defaulted trait method — which is
the cheapest possible shape to carry across upstream releases. The two
edits that touch existing lines (the `passes.rs` call list and the
`render_item_children` downcast chain) are both in stable, rarely
churned code.

Upstream posture is worth knowing: Slint maintainers have said there is
no public API for custom-rendered items and that `Item` is internal
([discussion #5222](https://github.com/slint-ui/slint/discussions/5222),
[#5315](https://github.com/slint-ui/slint/discussions/5315)), and the
`ItemRenderer` surface is being actively *reduced*
([PR #7106](https://github.com/slint-ui/slint/pull/7106)). So plan on
carrying the fork rather than upstreaming it. Note also the licensing:
`i-slint-compiler` is GPL-3.0 / Royalty-free-2.0 / Software-3.0, so a
fork's distribution terms need checking against how the plugin ships.

## 4. Rendering: the G-buffer pass

### Structure

Keep femtovg for the color pass exactly as it is. Add a second,
purpose-built pass:

```
femtovg  --> FBO_color   (existing, via the glBindFramebuffer hook)
MaterialRenderer --> FBO_gbuf (new, MRT: RT0 material, RT1 height)
postfx   <-- FBO_color + FBO_gbuf + material LUT --> backbuffer
```

`MaterialRenderer` is a `struct` in `synth4-gui` implementing
`i_slint_core::item_rendering::ItemRenderer`. It maintains the same
state stack femtovg does (translate / rotate / scale / clip /
save / restore), plus a material stack pushed by `visit_material`, and
its `draw_rectangle` / `draw_border_rectangle` emit exactly the SDF
quads that `heightmap.rs` already emits today. The existing rect,
rounded-rect and ellipse programs are reusable nearly verbatim; the
ellipse case becomes the `border-radius == width/2` case of the rounded
program rather than a separate shape enum.

Driving it is one call, after femtovg's `render()`:

```rust
let window_inner = WindowInner::from_pub(window);
render_component_items(
    &window_inner.component(),
    &mut material_renderer,
    LogicalPoint::default(),
    &window_adapter,
);
```

This is the whole reason the fork's authoring half is worth doing: the
walk is the *same* walk, so elevation lands under the same clips, the
same transforms and the same z-order as the pixels it describes.

### G-buffer format

MRT with two attachments, one pass. Both GL 3.0 (`#version 130`, which
is what the existing shaders target) and GLES 3.0 support it.

- **RT1 height:** `R16F`. Absolute elevation in logical pixels.
  Accumulated additively over a 0.5-equivalent base, as now. 8 bits is
  not enough once normals are derived from it by finite differences —
  the current `f32` texture works, but a single-channel float target is
  both smaller and precise.
- **RT0 material:** `RGBA8`. `R` = roughness, `G` = specular intensity,
  `B` = emissive / luminance, `A` = material ID. The ID indexes the
  material UBO; the three explicit channels are per-element overrides.

Note that femtovg cannot write MRT — it is a 2D canvas with its own
fixed fragment shaders — which is precisely why the material pass wants
to be our own rasterizer rather than a second femtovg canvas.

### Deferred lighting in postfx

`postfx.rs` already does normal reconstruction from height
(`postfx.rs:154-181`), Blinn-Phong specular, and a fresnel rim. With a
real G-buffer it becomes a proper deferred pass:

- normals from `RT1` finite differences (unchanged in principle, but
  the sample spacing hack at `postfx.rs:161` — `s = 3.0` texels to
  smooth edges — can be replaced with a small blur of the height target
  or a proper depth-aware filter);
- per-pixel roughness driving GGX instead of the hard-coded
  `pow(..., 64.0)` at `postfx.rs:171`;
- metallic/specular from `RT0` instead of the single global `uSpecular`;
- emissive add from `RT0.B`, which also gives the bloom threshold
  something better to key off than screen luminance
  (`postfx.rs:195-198`);
- AO from `RT1` as today, but now with real geometry in it.

The per-effect global uniforms in `PostFxConfig` stay as the *lighting
rig* (key light angle, ambient ratio, exposure, grain, vignette,
dither). What moves into the G-buffer is the *surface* description. That
split is the right one and is roughly what `PostFxConfig` already
implies.

### Text and paths

The gap. A hand-rolled `MaterialRenderer` can rasterize rectangles and
paths (`Path`'s command list is available on the item), but `draw_text`
needs glyph coverage, and the font stack lives inside femtovg's
`GLItemRenderer`, which is behind a private `mod itemrenderer`
(`i-slint-renderer-femtovg/lib.rs:39`). Options, in order of cost:

1. **Treat text as flat.** `draw_text` writes nothing to the height
   target. Labels stay on the base plane and are lit by ambient only.
   For this UI that is probably the *correct* look, not a compromise —
   engraved or embossed labels are exactly the artist-driven touch this
   approach exists to avoid.
2. **Bounding-box emboss.** Cheap, and looks it. Not recommended.
3. **Patch `i-slint-renderer-femtovg` to make `itemrenderer` public**
   (or add a brush-override hook to
   `internal_render_with_post_callback`, `lib.rs:146`), then run a
   second femtovg canvas over the same tree with brushes substituted by
   material-encoded colors. ~50 lines of patch, gets glyphs and paths
   for free, at the cost of a full second femtovg tessellation per
   frame. Only worth it if (1) proves insufficient.

### Partial rendering

Slint's `PartialRenderer` computes dirty regions. A material pass that
always redraws everything defeats it. Today the plugin full-redraws
anyway and throttles with `glFinish` (`botdocs/rendering.md`), so this
is not an immediate problem — but if partial rendering is ever turned
on, the material pass has to be handed the same dirty region, and the
G-buffer has to be persistent rather than cleared each frame.

## 5. Staging and effort

| Phase | Work | Estimate |
| --- | --- | --- |
| 1 | `MaterialRenderer: ItemRenderer` in `synth4-gui`, driven by `render_component_items`. Elevation sourced from a side channel (see below). Delete the `HeightEntry` plumbing from `compressor.slint` and `compressor.rs`. | 2-4 days |
| 2 | Fork `slint`, add reserved material properties + `Material` item + `visit_material`. Replace the side channel with real `elevation:` / `material:` syntax. | 3-5 days |
| 3 | MRT G-buffer, material LUT UBO, GGX/deferred rewrite of `postfx.rs`. | 1-2 weeks |
| 4 | Text/path fidelity in the material pass, if wanted. | open-ended |

Phase 1 is independently valuable and reversible. It is worth doing
first even if phases 2-3 never happen, because it removes the
duplication that makes the current UI expensive to extend.

**Side channel for phase 1.** Since `draw_*` receives the `&ItemRc`, and
`ItemRc::accessible_string_property` (`item_tree.rs:510`) reads
`accessible-description` — a reserved string property settable on *any*
element without a fork — phase 1 can carry material data as
`accessible-description: "elev=0.4;rough=0.2"` and parse it per item.
This is a hack and should be labelled as one; it burns an accessibility
property and costs a string parse per item per frame (cacheable via
`ItemCache` keyed on `ItemRc`). Its only virtue is that it lets phase 1
ship and prove the tree-walk before committing to a fork. If phase 2 is
going to happen anyway, it may be cleaner to do phases 1 and 2 together
and skip the side channel entirely.

## 6. Risks

- **Fork maintenance.** Six files, mostly additive, but rebased every
  Slint release. The current dependency-upgrade cadence (commit
  `2436a6d`) would have to account for it.
- **Licensing.** `i-slint-compiler` is GPL-3.0 / Royalty-free-2.0 /
  Software-3.0. Forking it changes nothing about the license itself but
  is worth confirming against the plugin's distribution plan.
- **`ItemRenderer` is unstable by policy.** Not sealed, but explicitly
  internal, and being narrowed. A `MaterialRenderer` will need edits at
  Slint minor releases. This applies to phase 1 with or without the
  fork.
- **Second rasterization cost.** A full extra tree walk per frame. The
  material pass is simple flat-shaded quads, so it should be far cheaper
  than the femtovg pass — but it is not free, and the current pipeline
  is already `glFinish`-throttled.
- **HiDPI.** The pipeline is pinned to `ScaleFactor(1.0)` by the
  Mesa/DRI3 viewport bug (`botdocs/gldebug.md`). The material pass
  inherits that constraint; `ItemRenderer::scale_factor` must agree with
  what femtovg used or the two buffers will not register.

## Sources

- [Renderer Abstraction & ItemRenderer Trait — DeepWiki](https://deepwiki.com/slint-ui/slint/3-rendering-systems)
- [slint-ui/slint discussion #5222 — How to customize a new rust widget?](https://github.com/slint-ui/slint/discussions/5222)
- [slint-ui/slint discussion #5315 — How to write/register truly native components?](https://github.com/slint-ui/slint/discussions/5315)
- [slint-ui/slint PR #7106 — Remove draw_rect() shortcut in ItemRenderer trait](https://github.com/slint-ui/slint/pull/7106)
- [slint-ui/slint issue #7678 — API Review for 1.10](https://github.com/slint-ui/slint/issues/7678)
