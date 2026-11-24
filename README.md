# fairlightui

A GPU-accelerated UI toolkit where every drawing primitive carries physical
surface metadata -- elevation, material, specularity -- alongside its colour,
so that depth and lighting are computed by a deferred pass rather than
hand-painted by an artist.

Built for audio front ends: knobs, meters and sliders on panels that look
milled rather than drawn.

| Crate | Contents |
| --- | --- |
| `fairlightui-core` | the scene a renderer draws, geometry, colour, `Surface`, `Semantics`, node arena, builder, taffy layout, display list, hit-testing, interaction, lighting rig, output transforms |
| `fairlightui-gpu` | wgpu renderer and shaders |
| `fairlightui-text` | skrifa fonts, one-line layout, glyph outlines, the bundled faces, colour emoji |
| `fairlightui-icons` | the Lucide icon set as stroked paths |
| `fairlightui-view` | application host, viewer binary, control sidebar, the `.flui` scene file |
| `fairlightui-lang` | the `.fui` document language |
| `fairlightui-android` | the Android host: a NativeActivity drawn with wgpu |
| `fairlightui-test` | snapshot and UX-audit harnesses |

The controls, the theme, the materials and the default rig are not Rust: they
are `.fui` files in `uilib/`, with `uilib/prelude.fui` the defaults every
document starts from.

`fairlightui-core`'s default dependency tree is one crate: taffy.

## Looking at something

```sh
cargo run -p fairlightui-view -- panel.fui                # a document
cargo run -p fairlightui-view -- panel.fui --png out.png  # no display needed
cargo run -p fairlightui-view -- panel.fui --zoom 3
```

Two worked documents are checked in at `crates/fairlightui-lang/examples/`.

The window opens with a sidebar of controls for the lighting rig: the key, the
fill and tone, the occlusion and bloom, and a switch for each of the six layers
of the shading chain, so any scene can be asked what each of them was
contributing. It is drawn in fairlightui as a scene of its own, with a rig of
its own, composited over the scene being viewed — so it stays legible with the
scene's shading switched right off. PRINT RIG writes what you dialled in as a
`lighting` block, ready to paste into a `.fui`.

```sh
cargo run -p fairlightui-view -- --no-inspector            # just the scene
cargo run -p fairlightui-view -- --layers 100000 --png k.png  # key light only
cargo run -p fairlightui-view -- --rig key_elevation=12deg  # a raking key
```

```sh
just test         # the suite; the window tests run under a virtual X server
just test-window  # the shutdown tests against your own display, Wayland included
```

## Documents

Everything is in `botdocs/`.

- `fairlightui-design.md` — why the toolkit is shaped the way it is, and the
  milestones.
- `fairlightui-progress.md` — status against those milestones.
- `fairlightui-authoring.md` — colour, material and relief, for someone
  building a UI on it.
- `fairlightui-demos.md` — putting your own app in front of it.
- `fairlightui-language.md` — the `.fui` document language.
- `fairlightui-language-primer.md` — how to write a `.fui`, with the closed
  lists: materials, profiles, roles, flags, functions, theme names.
- `fairlightui-bibliography.md` — the reading behind the rendering.
- `report-custom-ui-toolkit.md`, `report-slint-material-metadata.md` — the two
  reports that led here.
- `report-gpu-stroking.md` — the two published stroking algorithms, read
  against this pipeline.
- `report-icons-and-emoji.md` — which icon set and emoji font are bundled,
  and why those.

## Editing documents

`fairlightui-mode.el` is an emacs mode for `.fui`: highlighting, indentation
and imenu, with colour literals drawn in their own colour.

```elisp
(add-to-list 'load-path "/path/to/fairlightui")
(require 'fairlightui-mode)
```

## History

The toolkit was developed in-tree in the synth4 repository and moved here once
the MVP landed; the history from before the move came with it.
