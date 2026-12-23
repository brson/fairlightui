# Text zoom

A plan: text that grows on its own, the boxes that hold it growing to fit,
for the reader who wants larger type -- in the inspector's panels first, and
in any document a host draws.

## The kinds of scaling

| | changes | laid out again | here |
| --- | --- | --- | --- |
| the display's scale | physical pixels per logical one | no | `ScaleFactor` |
| the canvas zoom | how large the scene is drawn | no | the inspector's `zoom`, a `Fit` |
| the panel zoom | how large a panel's contents are drawn in the room it takes | yes, in fewer of its units | the inspector's `panel_zoom` |
| the UI scale | how much room a panel takes, and its contents with it | yes, at more pixels | `--ui-scale` |
| **the text scale** | only the type, and the boxes that hold it | yes, with larger text measured | this plan |

Every row but the last is one number in a `Fit`, multiplied after layout.
The text scale cannot be: a box grows to fit its text only if the layout is
solved with the larger text measured. So it is an input to evaluation, read
before layout, not a factor applied after it.

## The language: `text_scale`

A name the language binds everywhere, as it binds `t` and `window`: a bare
number, one unless the host says otherwise, which `Document::set_text_scale`
and `Hosted::set_text_scale` set. A document multiplies it into whatever
should follow the reader's text size:

```
let label_size = 7px * text_scale
let row = 18.2px * text_scale
```

and into nothing else. `size = 10px` is ten pixels at any text scale.

### Why a name and not a unit

The first sketch was a unit, `7sp`, a length the text scale multiplies.
The name was chosen instead, for what the rest of the language already does:

- **Solving a literal.** The finish page moves a literal to make a value it
  is asked for, by replaying the value's derivation (`replay.rs`). A read of
  the host is a part a replay reads back as it was, so in `7px * text_scale`
  the literal is `7px`, the scale is an input, and solving for 12 at a scale
  of 1.5 writes `8px`. A unit would make the literal's own value depend on
  the host: reading, replaying and writing a literal would each have to be
  told the scale, and a solved `7sp` written back in the unit it was
  written in.
- **Reuse.** A read of `text_scale` is a `Read::TextScale`, so an element
  kept from the last frame is built again exactly when the scale it read
  has changed, as for the clock. Nothing else had to learn of it.
- **One meaning.** `px` is pixels everywhere. A text size scaled by the
  host whatever it was written in would scale twice when it was made from a
  length that already follows the scale, `size = row * 0.5`.

What it costs is brevity: `* text_scale` written where `sp` would have been.
In practice that is a few lines of a style file -- the sizes a library
defines once -- and a unit can be added later as shorthand for exactly this
product, if the product turns out to be written often.

## What follows the text scale

1. **Type sizes**, all of them.
2. **The heights of boxes that hold one line of type**: a switch, a field
   row, a tree line, the panels' `row`; and lengths made from them, as
   `w = 2 * row`. Widths stay in pixels: a label that no longer fits elides
   or wraps.
3. **Icons beside type**, which are sized from the type already:
   `size = 2 * style.label_size`.

A box whose text wraps is sized by its contents, `h = auto` and padding,
and needs nothing: layout measures the larger text and the box grows.

## Steps

1. **The name, the setter, the plumbing to the document.** Done. `text_scale`
   in `env.rs` (an input, read through `Env::text_scale`, recorded as a
   `Read`), the check pass (a bare number), the highlighter, the emacs mode,
   the formal model (`boundTy` and `boundVal`, with `bound_word` proved again)
   and the oracle's names; `Document::set_text_scale`, kept by a reload;
   `DocumentView` builds again when it changes. Tested in
   `crates/fairlightui-lang/tests/text_scale.rs`: what follows it and what
   does not, the check, reuse, a reload, and solving a literal through it.
2. **The style files, and the app path.** Done. `uilib/style.fui`
   (`label_size`, `text_size`) and the inspector's `sidebar_style.fui`
   (`label`, `row`, `line`) multiplied by `text_scale`; every type size on
   every page of the sidebar follows it, which a test holds. Brought forward
   from steps 4 and 5, so that the rest can be looked at: `App::text_scale`,
   required as `App::scheme` is, told before the first scene by
   `Front::spawn` and after by `Front::text_scale`; the inspector's panels
   follow the host's; and the viewer's `--text-scale` and
   `FAIRLIGHTUI_TEXT_SCALE`, so `--png` draws at a text scale.

   What it shows, at 1.5: the type and the rows grow as they should, and the
   top bar, whose `min_w` does not, packs its switches until the words run
   into each other. Widths are step 3's.
3. **The library and the panels.** The thirteen uilib components that draw
   text and the browser's own lengths, each fixed height classified: one line
   of type (follows), or content-sized (made `auto`). Two type sizes written
   in pixels alone: `response_slider.fui`'s captions and `tree_row.fui`'s
   chevron. The narrowest widths of what holds a row of words, as the top
   bar's `min_w`. Lengths written in Rust follow too: the editor's
   `Font::new(12.0)` in `source.rs`, and the scroll lists' line heights.
4. **The inspector.** A panel text scale in the top bar, beside the panel
   zoom, multiplying the host's; and the viewed scene's text scale, to see a
   design at a reader's larger text, told through `Front::text_scale`.
5. **The system's text size.** Where the platform says: GNOME's
   `text-scaling-factor`, Windows' `TextScaleFactor`, Android's
   `Configuration.fontScale` (the activity passes one), a page's root font
   size (the web host never tells one). Baseview has nothing to read.

## Tests

- **Nothing moves at one.** `1px * text_scale` is `1px`, so every snapshot
  and render test holds without change. Each step is checked by the whole
  suite passing untouched.
- **Nothing spills.** For every uilib component and every panel, at text
  scales 1.3 and 2: every text command's measured extent lies inside its
  parent's box. The test that finds what step 3 missed.
- **What does not follow is said.** A document drawn at two text scales whose
  text has a size that did not change is a size not written to follow it: a
  test helper over the library, rather than a check pass, since which
  lengths follow is a dependency the checker does not track.

## Open questions

- **The narrowest widths.** At a text scale of 2 the sidebar's 224 units are
  mostly ellipses. Its `min_w` could follow the scale too, widening the panel
  as the panel zoom does when the contents no longer fit.
- **Nonlinear scaling.** Android 14 grows large text less than small. A
  curve applied to `text_scale` would bend the heights that follow it as
  well, which are not type sizes; linear until a heading at 200% says
  otherwise.
- **Reuse through definitions.** A frame whose elements read a definitions
  module keeps none of them once an input the module read has changed --
  true of the clock already. A library's type sizes are read that way, so a
  change of text scale builds every panel again: right, and a frame's cost,
  but worth knowing.
