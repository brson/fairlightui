# Report: Physically-Based Metadata on Slint Drawing Primitives

What it would take to extend Slint so that its drawing primitives carry
elevation and material, consumed by a deferred lighting pass. Read against
Slint **1.17.1** in the synth4 tree, where the compressor plugin's UI was
Slint; "today" below is that pipeline.

**Outcome: the alternative not taken.** Slint was not extended; fairlightui
owns its stack ([report-custom-ui-toolkit.md](report-custom-ui-toolkit.md)).
The finding that decided it is §2's: the rendering half needs no fork, but
**text cannot take part in a material pass**, because the glyph rasterizer is
private. Three of its ideas carried over, altered; see §4.

## 1. The problem it set out to solve

synth4's `heightmap.rs` rasterized a grayscale elevation buffer from a flat
`Vec<HeightElement>`, and `postfx.rs` derived normals, AO, specular and
fresnel from it — a one-channel deferred pass in miniature. The geometry was
hand-transcribed: `compressor.slint` republished each element's
`x`/`y`/`width`/`height` through `HeightEntry` properties, and Rust collected a
dozen models and re-derived which were visible from the mode. So every element
with depth stated its geometry twice, clips, opacity and z-order applied to
colour but not height, `Path` and `Text` were invisible to the height map, and
every new control needed new plumbing.

## 2. The key finding

The claim that Slint's renderer API is sealed is half true.

- `i_slint_core::renderer::Renderer` is sealed — but `RendererSealed` is
  `pub`, so only against the `slint` facade.
- `item_rendering::ItemRenderer` is **not sealed**: a public trait of about 22
  methods, mostly state-stack bookkeeping.
- `render_component_items` is `pub` and walks any item tree into a
  `&mut dyn ItemRenderer`; `WindowInner::from_pub(window).component()` hands
  out the root; every `draw_*` gets the item's `&ItemRc`.

So **rendering needs no fork**: implement `ItemRenderer` for a material
rasterizer and re-walk the real tree after femtovg's colour pass, and the
height buffer is geometry-exact, clip-correct and in sync with layout.

**Authoring needs one**: nothing lets `elevation: 0.4;` on a `Rectangle`
survive to render time. It would be small — Slint lowers `opacity` to a
synthetic wrapper item through a generic compiler pass
(`lower_property_to_element`), and a `Material` wrapper is the same shape:
about six files across `i-slint-compiler` and `i-slint-core`, nearly all
additive. But it is a permanent fork of an API the maintainers call internal
and are narrowing, under GPL-3.0 / royalty-free / commercial terms.

**Text is the wall.** A hand-written `MaterialRenderer` can draw rects and
paths, but `draw_text` needs glyph coverage, and femtovg's `GLItemRenderer`
is behind a private `mod itemrenderer`. The options were: treat text as flat,
emboss its bounding box, or patch femtovg public and tessellate the whole UI
a second time. None gives engraved text cheaply.

## 3. What would have been built

Phase 1, a `MaterialRenderer` with elevation smuggled through
`accessible-description: "elev=0.4"` (a hack, burning an accessibility
property); phase 2, the fork for real `elevation:` syntax; phase 3, an MRT
G-buffer and a GGX rewrite of `postfx.rs`; text left flat. About three to
four weeks, on a foundation that would need edits at every Slint minor
release and inherited the `ScaleFactor(1.0)` pin.

## 4. What carried over

- **Elevation composes down a subtree**, as opacity does: a panel raises its
  group, a knob in it raises further. fairlightui's `Relief::elevation`
  accumulates through ancestors at flatten (`fairlightui-core::relief`).
- **Material as a table index**, so the tuning surface is one table rather
  than floats scattered through every file. fairlightui keeps the table
  (`MaterialId` into `MaterialTable`) but **not the id in the G-buffer**, as
  recommended here. That was built and reversed: the G-buffer is blended, and
  an index blended across an antialiased edge between two materials names a
  third, unrelated one. The renderer now resolves the id to roughness,
  metallic and specular per instance, and those interpolate
  (`Layers::material` in `fairlightui-gpu`).
- **The rig/surface split**: global uniforms are the lighting rig; the
  G-buffer is the surface. It is now albedo, elevation/roughness/dim, material
  terms and emission, plus a grain pass's anisotropy and coat layers, rather
  than the two targets proposed.

## Sources

- [Renderer Abstraction & ItemRenderer Trait — DeepWiki](https://deepwiki.com/slint-ui/slint/3-rendering-systems)
- [slint-ui/slint discussion #5222 — How to customize a new rust widget?](https://github.com/slint-ui/slint/discussions/5222)
- [slint-ui/slint discussion #5315 — How to write/register truly native components?](https://github.com/slint-ui/slint/discussions/5315)
- [slint-ui/slint PR #7106 — Remove draw_rect() shortcut in ItemRenderer trait](https://github.com/slint-ui/slint/pull/7106)
- [slint-ui/slint issue #7678 — API Review for 1.10](https://github.com/slint-ui/slint/issues/7678)
