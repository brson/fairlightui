# Everything in `.fui`: no Rust controls, theme, materials or rig defaults

The goal is a toolkit whose Rust is mechanism only — layout, rendering, the
language, routing — and whose every *value* and every *control* is a `.fui`
file: the standard materials, the theme, a shared palette, the default rig,
and the controls in `uilib/`. Today Rust still supplies all of those.

## Decisions

- **A prelude** holds the defaults: `uilib/prelude.fui`, with `materials`,
  `theme`, `palette` and `lighting` blocks and nothing else. Every document is
  evaluated as though layered over it.
- **The prelude's palette is shared.** Every module sees its entries, as it
  sees the theme. A module's own palette entry of the same name wins.
- **Nothing is embedded yet.** The prelude and `uilib/` are read from disk.
  The prelude is found at `FAIRLIGHTUI_PRELUDE` if set, otherwise at
  `uilib/prelude.fui` in the source tree the crate was built from. A host
  therefore runs from a checkout until embedding is designed.
- **`indicator()` is gone.** An indicator is written out:
  `{ albedo = c * 0.15, emission = c * 6, material = lens }`.
- **The sidebar becomes a document with a Rust controller**, with
  `Inspector` kept as the single source of truth. See step 4.

## Where Rust supplies these today

| what | where |
| --- | --- |
| standard material table | `fairlightui_widgets::theme::standard_materials`, `doc.rs` load |
| the `default` material, id 0 | `MaterialTable::new` in core |
| the ten theme entries, and that there are ten | `env.rs` `theme_entry`, `THEME_NAMES` |
| finish of a `text`, `columns`, `heading` with none; accent of `knob`, `meter`, `stereo_meter` with none | `build.rs`, from the Rust theme constants |
| `indicator()`'s lens, 0.15 window, 6x lamp | `env.rs`, `theme::indicator` |
| the default rig | `Lighting::STUDIO`, `doc.rs` load and `rig`; repeated as `schema::LIGHTING` defaults |
| built-in elements `panel` `knob` `slider` `response_slider` `meter` `stereo_meter` `button` `heading` | `build.rs` calling `fairlightui-widgets` |
| the viewer's sidebar | `fairlightui-view/src/inspector.rs`, built from `switch`, `stacked_slider`, `panel_with` |
| components held to Rust widgets | `fairlightui-lang/tests/uilib.rs` |
| Rust-built scenes | `fairlightui-widgets/tests/{compressor,swatches}.rs`, baseview's meter, view's `scale`, `stages`, `tiles` examples |

Of the built-in elements, documents use only `panel` (`cell.fui`,
`compressor.fui`, `mixer.fui`, `glyphs.fui`) and `heading` (`compressor.fui`,
`mixer.fui`, `nonogram.fui`). `icon` is a drawing primitive over the Lucide
outlines and stays.

## Steps

### 1. The prelude

- **Albedo is held to its ceiling in floats.** `albedo_value` rounded every
  albedo to 8-bit sRGB to reuse the hex range check, so a computed albedo
  such as `#4fc3f7 * 0.15` drifted by up to a level. A prerequisite for
  writing indicators out.
- **Loading.** The prelude is a module of the document, last in the list, so
  it is watched for edits and its diagnostics name its file. It may hold only
  `materials`, `theme`, `palette` and `lighting`.
- **Materials.** The table starts with core's `default` entry and the
  prelude's entries follow. A module's entry with the name of an existing
  entry *replaces it in place*, keeping its id: the prelude's `default`
  replaces core's, and a document's `matte_plastic` replaces the prelude's.
  Until now a redefinition was accepted and never used, because lookup took
  the first entry of a name. Two non-prelude modules defining one name is
  still the error it was.
- **Theme.** The prelude's `theme` block *declares* the theme's entries; a
  document's replaces them and may not add. `THEME_NAMES` and `theme_entry`
  go, and the check pass reads the names from the prelude.
- **Palette.** The prelude's entries are bound in every module's scope beneath
  its own.
- **Rig.** A frame's rig is the prelude's `lighting` block, then the
  document's over it. The prelude must set every numeric field; one missing is
  a load error naming it. `doc.rs` stops reading `Lighting::STUDIO`, and
  `schema::LIGHTING`'s defaults are held to the prelude by test rather than to
  `STUDIO`.
- **Element defaults** read the theme in force: a `text` with no finish is
  `theme.text_label` of the document's theme, not the built-in one.
- **`indicator()` is removed**, from the language, the checker, the documents
  and the tests.
- **Held to the Rust values while they exist.** A test asserts the prelude's
  material table equals `standard_materials()`, and its theme entries the Rust
  theme's finishes, so the change moves no pixel. Both go in step 5 with the
  Rust side.

### 2. `panel` and `heading` as components

`uilib/panel.fui` and `uilib/heading.fui`, held to the Rust widgets by
`tests/uilib.rs` as the others are. The four documents switch to them, the ~18
inline snippets in `tests/documents.rs` that use built-in controls switch to
components, and the eight widget elements leave the vocabulary, the schema and
`fairlightui-mode.el`.

### 3. Libraries without the source tree (deferred)

How a shipped plugin finds the prelude and `uilib/`: `use "lib:button.fui"`
resolved against embedded sources, or files beside the binary. Not started;
until it is, every host runs from a checkout.

### 4. The sidebar as a document

`inspector.fui`, built from `uilib/` controls, opened as a separate
`Document` with its own router and always the standard prelude, so the
viewed scene's theme or rig can never reach it.

- **`Inspector` stays the truth.** Before each frame the host writes what the
  sidebar shows into the document's model: tab, source, slider positions,
  layer switches, zoom readout, pixel mode. An intent from the document goes
  to a controller that is today's `Inspector::apply`. Keyboard, wheel and pan
  input keep writing `Inspector` directly.
- **The rig table stays in Rust**, because `--rig` and PRINT RIG need it, and
  the host writes it into the model as a list of records the document loops
  over, so labels and ranges have one source.
- **Its size comes from the window.** The scene's size reads model slots the
  host writes, and `--ui-scale` is the scale the document is fitted at,
  replacing `Metrics`.
- **Cost:** the compressor measured 132us as Rust and about 250us as a
  document (`examples/bench.rs`); the sidebar is of the same order, under 2%
  of a frame.

### 5. Delete `fairlightui-widgets`

- `tests/uilib.rs` becomes snapshots of the components' own output, recorded
  from the widgets before they go.
- `fairlightui-widgets/tests/compressor.rs` is deleted; `compressor.fui`
  superseded it. `swatches.rs` is ported to read the prelude.
- Baseview's meter is a document; baseview depends on `fairlightui-lang`.
- `scale`, `stages` and `tiles` become documents, and their numbers are
  remeasured, since they measured widget cost.
- `Lighting::STUDIO` leaves core's public API; the GPU tests keep a fixture
  rig of their own.
- The crate and its dependents' references go.

## Status

- **Step 1: done.** `uilib/prelude.fui` holds the materials, theme, a palette of
  four metals and the rig; `tests/prelude.rs` holds it to the Rust theme and
  table exactly and covers the replacement, sharing and default rules, and
  `tests/prelude_override.rs` the variable and the refusals. Left in Rust and
  not yet planned: the defaults of a material's own fields when a `materials`
  entry omits one (roughness 0.5, metallic 0, specular 0.5, in `doc.rs`), and
  `schema::LIGHTING`'s defaults, which a test still holds to
  `Lighting::STUDIO` rather than to the prelude.
- **Step 2: done.** `uilib/panel.fui` and `uilib/heading.fui`, held to the
  widgets by `tests/uilib.rs`; every document uses them, pixel-identical. The
  eight widget elements are gone from `build.rs`, the schema and the emacs
  mode, and with them the property names only they read (`accent`, `inset`,
  `level`, `range`, `scale`, `marks` and six more) and the schema's records
  and ranges. A box with `bind` and no `id` is now an error, since it was the
  removed controls that said a control needs one. A heading's type size is
  `type_size`, `size` being placement.
- Step 3: deferred.
- **Step 4: done.** `crates/fairlightui-view/src/inspector.fui` draws the
  sidebar from `panel.fui`, `switch.fui` and a new `stacked_slider.fui`, held
  to its widget. `sidebar.rs` opens it, writes `Inspector`'s state into its
  model every frame, gives it the router's pointer so a held switch sinks,
  reloads it when it is saved, and turns a click into the `Action`
  `Inspector::apply` answers by reading which slot and payload the control was
  bound to. `Inspector` keeps no drawing code; its width and minimum height
  are the document's declared size. The document is written at seven tenths
  of its size on screen, since the controls' labels are seven pixels and the
  sidebar's ten, and fitted up by `sidebar::SCALE` times `--ui-scale`.
  Compared with the Rust sidebar at a UI scale of 0.7, where the two are the
  same size, it drew the same display list on every page in both sources.
  One thing differs at other scales: the panels' 1px relief now scales with
  the rest, where the Rust sidebar left it at 1px.
- **Step 5: done.** `fairlightui-widgets` is deleted. The uilib tests hold the
  components to snapshots recorded while they still matched the widgets; the
  swatch sheet reads the prelude; baseview's meter is a document; `scale` is a
  document of uilib sliders and `stages` a tree of plain nodes. One departure:
  `Lighting::STUDIO` stays in core, as the prelude's rig written out for code
  with no document, held equal to the prelude by `tests/prelude.rs`, rather
  than copied into four test crates.
