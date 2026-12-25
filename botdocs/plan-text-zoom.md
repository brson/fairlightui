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

and into nothing else. `size = 10px` is ten pixels at any text scale. The
same is written `7sp` and `18.2sp` since `sp` was added: see below.

### Why a name and not a unit

The first sketch was a unit, `7sp`, a length the text scale multiplies.
The name was chosen instead, for what the rest of the language already does:

- **Solving a literal.** The element page moves a literal to make a value it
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

What it cost was brevity: `* text_scale` written where `sp` would have
been, 38 times by the end of step 3.

### `sp`, as shorthand

Added after step 5, as shorthand for exactly that product rather than as a
unit of its own: the parser reads `7sp` as `7px * text_scale`, the `7px`
and the name each spanning the whole of what was written. So no value or
type is ever in `sp` -- it is pixels by the time anything reads it, and
`sp` is refused as a type -- and the reasons above still hold: the literal
is a number in pixels and the scale an input, so solving and replaying are
as they were. What `sp` adds is that a literal is read and written back in
it: `Literal::read` knows the product by its parts spanning the whole, and
`Unit::Sp` is kept only for writing, `Unit::valued` turning it to pixels
wherever a literal's unit becomes a value's. The formal model needs
nothing: the oracle writes `2sp` in the source and gives the model the
product. 34 of the 38 products became `sp`; the rest multiply a variable,
as the knob's diameter. There is no lint for a type size written in `px`.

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
3. **The library and the panels.** Done.
   - **Library.** A box's default height follows wherever it holds a line
     of type: `button`, `switch`, `toggle`, `float_switch`, `field_row`,
     `tree_row` (and its chevron), `heading`, `cell`'s caption, the caption
     rows of `stacked_slider` and `response_slider`. A caller's size still
     wins. So do the widths kept for a word: `slider`'s label and readout
     columns, `stacked_slider`'s readout. The knob's value and name follow
     as fractions of its diameter did. Widths otherwise stay in pixels.
   - **Panels.** Their narrowest widths follow: the sidebar's and the
     browser's 224 units and the top bar's 440, so a larger text scale
     widens them, as the panel zoom does when their contents no longer fit.
     The sashes still travel in units at text scale one, which is what the
     Rust keeps the widths in. The browser's rows and labels follow, and its
     lists' line heights, which `browser.rs` writes, since a `scroll_list`
     reads its line height from its model. The editor's type follows
     (`View::set_look`, keeping the line at the top); its width does not,
     since its lines scroll.
   - **The inspector.** `Inspector::text_scale` is the panels' text scale,
     which the window's thread sizes the window, the canvas and the docks
     by, from `sidebar::design` and `bar_design` drawn at it; `Panels::spawn`
     seeds it from the host's, and the overlay hands it to the documents.
     So the overlay's `App::text_scale` does nothing: the window's thread is
     where the panels' size is decided.
   - **Held by** `Audit::spills` (`fairlightui-test`): no text taller than
     its box, or wider without eliding, measured by the shaper that draws
     it. Every uilib component and the library sheet at 1, 1.3 and 2
     (`tests/uilib.rs`); the top bar, the sidebar on each page and the
     browser with an element selected (`overlay.rs`); and the docks agree
     with what the window is sized by.
   - **Not done.** `stereo_meter`'s scale labels follow, at fixed places on
     the scale, and at 2 run into each other: the audit measures a text
     against its own box, not against its neighbours. The library sheet's
     own captions, the materials' and roles' names, are the sheet's and in
     pixels.

4. **The inspector.** Done. The top bar's third row: TEXT, the panels'
   text, and SCENE, the viewed scene's, each stepping `TEXT_SCALES`, 85% to
   200% (Android's font sizes), as a share of the host's text scale; the
   percentage between each pair puts it back. `Inspector` keeps the host's
   (`host_text`, seeded by `Panels::spawn`) and the two shares;
   `text_scale()` is the panels', and `scene_text_scale()` the scene's,
   which `Chrome::text_scale` hands the window and the window tells the
   viewed app through `Front::text_scale`, as it does the scheme. The panel
   zoom's switches took the zoom icons, so that the A-arrows are the
   text's.

5. **The system's text size.** Done. `fairlightui-system` asks each
   platform, and nothing else in the toolkit knows how:

   | platform | where | one is |
   | --- | --- | --- |
   | Linux and the BSDs | the settings portal's `org.gnome.desktop.interface` `text-scaling-factor`, over D-Bus (zbus) | 1.0 |
   | Windows | `TextScaleFactor` in `HKCU\Software\Microsoft\Accessibility` | 100 |
   | macOS | `NSFont`'s body text style's size | 13 points |
   | iOS | `UIFont`'s body text style's size, which Dynamic Type sets | 17 points |
   | Android | `Configuration.fontScale`, through JNI | 1.0 |
   | the web | the root element's computed font size | 16 pixels |

   - **Optional.** The desktop, Android and web hosts depend on it through a
     `system` feature, on by default, and the viewer passes its own to the
     desktop's. The workspace takes the hosts without their defaults, so a
     crate says which it wants. Off, nothing of it is built -- no zbus, no
     Objective-C -- and the app is drawn at `--text-scale`, or
     `FAIRLIGHTUI_TEXT_SCALE`, or one. An app that keeps the feature and
     still wants its own size has `--text-scale`, or ignores
     `App::text_scale`.
   - **When it is asked.** A window asks as it opens, and again each time it
     gets the focus back, which is when a reader who changed the setting in
     the system's settings returns to it: one way for every desktop, rather
     than each system's own notice of a change. A change goes to the app
     through `Front::text_scale` and to the inspector through
     `Chrome::set_host_text_scale`. Android asks as the window comes and on
     every change of configuration, which `fontScale` is one of in both
     manifests. The web asks once, as the canvas opens. A PNG or a dump is
     never drawn at the system's, so it is the same on every machine.
   - **Held by** a portal of the tests' own on a bus of their own
     (`dbus-daemon`): the factor read through the variant `Read` wraps it in,
     nothing where the setting or the portal is not, and the public
     `text_scale()` finding the session's bus as an app does. The other
     platforms are checked to compile here -- Windows by the gnu target, the
     Apple ones by `just check-apple`, Android and the web by their targets
     -- and each one's reader runs, where CI runs the suite, only as far as
     "a plausible scale or nothing". Nothing here has run them against a
     setting moved.
   - **Not done.** The plugin host, baseview, is still drawn at one: a
     plugin is a guest in a host that may want its own size. The system's
     scheme is still each host's own business (winit's theme on the desktop,
     `uiMode` on Android, `prefers-color-scheme` on the web), not this
     crate's.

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

- **Nonlinear scaling.** Android 14 grows large text less than small. A
  curve applied to `text_scale` would bend the heights that follow it as
  well, which are not type sizes; linear until a heading at 200% says
  otherwise.
- **Reuse through definitions.** A frame whose elements read a definitions
  module keeps none of them once an input the module read has changed --
  true of the clock already. A library's type sizes are read that way, so a
  change of text scale builds every panel again: right, and a frame's cost,
  but worth knowing.
