# Proposal: components as `.fui` files

The goal is a button defined once, in its own `.fui` file, opened and edited in
the viewer on its own, collected with others into a library, and used by any
document -- with Rust behind it scoped to that component rather than to the
whole document.

`uilib/knob-30.fui` already has the shape: a whole document whose `model` is
the knob's state, whose `scene` is the knob, and which opens in the viewer by
itself. The proposal is to make that the rule. **A component is a document.**
Nothing new is needed to write one; what is new is a way for another document
to use it.

This is the first thing the language doc's §7 says to add "when a document
has the same subtree in two unrelated places", and imports are what it defers
"until there is a second screen". The nonogram's options screen has both.

## 1. The interface

A component's inputs are of two kinds, and they behave differently:

```fui
// uilib/button.fui
props { label = "OK"; value = 1 }   // values, re-evaluated every frame
model { slot = 0 }                  // places: state, the instance's own unless bound
```

- A **prop** is a document-scope `let` the caller may override. Inside the
  component it is a bare name, as a `let` is: `content = label`. The default
  is what the viewer shows when the file is opened on its own.
- A **model slot** is a place. `lib_button { slot = model.fresh }` makes
  the button's `model.slot` read and write the caller's `fresh`. A slot the
  caller does not pass is the instance's own state, initialised from its
  default.

Which block a name is declared in says whether its argument is a value or an
alias, so the call site needs no syntax for the difference. Passing a model
slot anything but a whole place -- `model.x` or `model[expr]` -- is reported,
one element of a list, `model.cells[i]`, included, and the slot stays the
instance's own.

An instance takes `id`, the component's props and its model slots, and nothing
else. It takes no layout properties, as a widget takes none: lay out what it
is put in. A component that wants to be sized says so with a prop.

## 2. Using one

```fui
use "../uilib/button.fui" as lib_button
```

Top level, with the path relative to the file that says it. The alias is the
element name. An alias that is a built-in element's name is an error, so the
built-ins can be replaced one at a time by changing a `use`, never silently.
Imports are loaded once each, however many files import them, and a cycle is
an error naming the files on it.

## 3. What travels and what is preview

| Block | Opened alone | Used as a component |
|---|---|---|
| `lighting` | lights the preview | ignored: one picture has one rig, and it is the host's |
| `theme` | replaces theme entries for it and everything it uses | ignored: the document's theme reaches in instead |
| `scene { size; finish }` | the preview's viewport and backdrop | ignored |
| `scene`'s body | the picture | what an instance builds, in place of the instance |
| `palette`, `let`s, `props` | evaluated | evaluated, in the component's own scope |
| `materials` | added to the table | added to the one table, which is scene-wide |
| `model` | the document's state | the instance's interface |

A component sees only its own palette, lets, props and model. Nothing in the
caller's scope reaches it except through an argument, bar the theme: a
document's `theme` block replaces entries for every component it uses, so a
component asks for `theme.bg_inset` as a role and its user says what that
looks like. `t` is global.

Materials are baked into the display list by index, so there is one table per
scene. A component's materials are merged into it; two files defining the
same name is a mistake until names are namespaced. (Planned as a load error;
built as a warning, the first definition used. See §8.)

## 4. Identity: ids and slots

An instance with `id = ok` scopes everything inside it. A control inside it
with `id = hit` is `ok/hit`; inside a `for`, `cells[37]` is part of the path,
so a board's cells are `board/cells[37]`. An instance without an `id` scopes
nothing. That is allowed only where it is harmless: an instance with a model
slot of its own -- one its caller did not pass -- must have an `id`, because
otherwise two of them would share the state silently.

The model stays one flat table. An instance's own slot is stored under its
path, `board/cells`, and an aliased slot under whatever the caller's name
resolves to. A binding records the resolved name, so `apply` is unchanged, the
inspector shows every instance's state, and a Rust host reads
`doc.model.get("board/cells")`. That is also the first step of scoping Rust to a
component (§7): a scope is a prefix.

## 5. Children

`children` in a component's body is where the caller's body goes, evaluated
in the caller's scope. That is what layout components need: the nonogram's
setting rows are

```fui
setting { label = "SIZE"; row { for k in [5, 10] { choice { … } } } }
```

## 6. Diagnostics and reload

A diagnostic names the file it is in, and a component's are rendered against
its own source. The check pass runs over each file once, with props in scope
as `let`s, and an instance's arguments are checked against the interface.

The viewer and every host watching a file watch every file it imports, so an
edit to `button.fui` redraws everything that uses it.

## 7. Later

In rough order. Only the first is built; the rest stand as written.

- **Rust scoped to a component.** A controller registered against a component
  file, one per instance, created when the instance first appears. (Built:
  it lives as long as the document instead of dropping when the instance
  goes; see §8.) It sees a `Scope` -- the instance's slots, by their short
  names -- and only the intents of ids under the instance's path. The file
  stays previewable without Rust, because the model defaults stand in.
- **Keys for `for`.** Index paths move state between instances when a list
  reorders. `for c in cells key c.id` before that bites.
- **salsa across reloads.** One long-lived database, a `Source` per file,
  parse, imports, interface and check as tracked queries, so editing a
  component's body does not re-check its users unless its interface changed.
  bcts's lexer and bracer are already queries; today `parse` builds a fresh
  database per call. Parsing the nonogram costs 0.6ms in release and 4ms in
  debug, against 1.5ms and 22ms for a frame, so this is about scale and not
  about now. The frame is not salsa's job: it depends on `t` and the model,
  which change constantly. If components make frames expensive, the cache is
  an instance subtree keyed by its path and evaluated props, which is ours.
- **The library.** `uilib/` as the standard library, with the Rust widgets
  ported one at a time and each port held to the widget it replaces by a
  snapshot comparison before the widget is removed. bcts's `package_resolve2`
  has `sys` and `local` import spaces, which fit "shipped with fairlightui"
  and "the app's own"; `use "uilib:button"` may go through it once there is
  a library to name.
- **Components local to a file**, for the small ones, on the same machinery.
- **Namespaced materials**, so two libraries can both say `plastic`.

## 8. Order of work, and where it stands

1. `uilib/button.fui`, matching the Rust `button`, as a plain document. This
   says whether `.fui` is good enough to replace a Rust widget before any
   machinery is built.
2. `use`, `props`, instances, scoped ids and slots, per-file diagnostics,
   multi-file reload.
3. `children`.
4. The nonogram on components: `setting`, the clue, the button.
5. Rust controllers.

### Done

All five steps. Steps 1 to 4 came first; step 5, and how its controllers came
to talk through `in`, `out` and `changed`, follow them, and what landed after
that is under **Since**.

- `uilib/button.fui` draws exactly what the Rust `button` draws, lit and unlit,
  held and not, opened alone and used as a component, held to it by
  `crates/fairlightui-lang/tests/uilib.rs`. It needed one change on the Rust
  side: the widget painted its label with the `default` material, where the
  theme pairs every colour with `paint`, and now it does too. The two lit
  faces differ in the last bit of their emission (the document turns the lamp
  down after making it, the widget before), so the test compares the rounded
  snapshot form.
- `use`, `props`, `children`, instances, scoped ids and slots, per-file
  diagnostics, the check pass over every file, and both hosts (the viewer and
  the nonogram) reloading when any file in the graph is saved, through
  `Document::stamp`. Tests in `crates/fairlightui-lang/tests/components.rs`.
- The nonogram is the button and four components of its own: `setting`,
  `choice` and `board`, which `nonogram.fui` uses, and `clue`, which
  `board.fui` uses. It drew pixel for pixel what it drew before.

Step 5: `Controller`, `Scope` and `Hosted::control` in `fairlightui-lang`,
tested in `components.rs`, with the nonogram's game as the first real one.

- `hosted.control("tally.fui", |path| Box::new(Tally::new()))` puts a
  controller behind every instance of that file with an `id`. The file is
  matched to the documents' `use`s by where it is on disk.
- A controller is made when its instance is first drawn, and its `start`
  writes the instance's state before that frame is shown: the frame is drawn
  again, and whatever the first pass said about slots not yet written is
  forgotten, since under `--strict` it would have failed the frame.
- `apply` gets an intent on any control inside the instance, after the
  binding is applied, and the innermost controlled instance gets it: a board
  hears the buttons it is built of, unless they have controllers of their own.
- A controller lives as long as the document is hosted. An instance behind an
  `if` that goes and comes back finds the controller it had, as it finds its
  slots. `Hosted::reload` keeps them and runs each `start` again, into the
  fresh model.
- `Scope` is the instance's slots, by short name, and `scope.id("hit")` the
  id of a control inside it. It reads and writes only slots the component
  declares, and panics on any other name: the file says everything its
  controller reads and writes, and draws without it. (A board's cells were
  once slots `c0` .. `c99`, named by the controller and declared nowhere, and
  the board drew placeholders when opened alone. They are one `cells` list
  now, each cell bound to its element: `bind = model.cells[i]`.)

### Controllers talk through the slots they are passed

The nonogram's game reacts to NEW, CLEAR and the options, which are outside
the board. Of the ways to reach it -- a controller for the document that
calls into the board's, a controller told when a slot it was passed changes,
or named events -- the second was taken, because it keeps the whole contract
in the `.fui`: the use site, `board { fresh = model.fresh; offered =
model.offered; … }`, shows everything the board reads and writes, and the
host's Rust names no instance paths.

- **Directions.** A model slot is `in`, `out`, or unmarked for both, as
  Slint's properties are. The check pass reports a control bound to an `in`
  slot, and an `in` slot passed to an instance for a slot that instance
  writes, which `--strict` refuses; `Scope::set` on one panics. An `out`
  slot is never delivered to its own controller, which is what writes it.
- **Delivery.** `Controller::changed(scope, slot)` is called for each slot
  the instance reads that holds something new and whose last writer was not
  this controller. The document's bindings are nobody, so a board hears its
  own UNDO button's slot change as well as the header's NEW. Only a change is
  delivered: a press that means "again" counts, `value = model.fresh + 1`.
- **Rounds.** `Hosted::apply` snapshots every slot a controller reads, applies
  the binding and the innermost controller's `apply`, then delivers what
  changed; what the controllers wrote in answer is the next round. The same
  follows `start`, on attach and on reload. A change undone within a round is
  no change. After 32 rounds it panics with the slots still changing: a
  controller loop is a bug in Rust, and the frame cannot be drawn honestly.
  React stops at 50 nested updates and Vue at 100 for the same reason.
- **Hidden instances hear.** A controller keeps the slot wiring of its
  instance's last frame, so the board, behind an `if` while the options are
  showing, deals a new puzzle when the size changes, and is that size when it
  comes back.
- **Looking in.** `Hosted::controller::<T>(path)` downcasts a controller for a
  host or a test to read. It is not how controllers talk.

The nonogram's game is now `Board`, the controller of `board.fui`, and
`main.rs`'s app is a host that reloads. `nonogram.fui` is the header and the
options screen; it drew pixel for pixel what it drew before.

### Since

- **The theme block.** A document's `theme { … }` replaces entries of the
  ten-name theme for it and every component it uses, and adds none; a
  component's own is for opening it alone, as its `lighting` is. The Rust
  widgets, and the default finish of a `text` or `columns` that names none,
  still read the built-in one.
- **One element of a list.** `bind = model.cells[i]` reads and writes element
  `i` of `cells`, and `fill(0, 100)` declares the list, so the board's grid is
  one slot. A component's model slot may be passed one too, `slot =
  model.muted[i]`, which is how the mixer's four MUTE buttons are
  `uilib/button.fui` over one list: the instance reads and writes that element
  alone, and a controller behind it hears only that element change. Inside,
  the slot is the element and has no elements of its own to index.
- **`pressed` and `hovered`**, true for an element with an `id` and
  everything inside it while the pointer holds it down or is over it, which is
  how `button.fui` sinks while held. The host hands them over before each
  frame through `App::pointer`; they are not model state.

- **Placement.** §1's rule, that an instance takes no layout properties and a
  component wanting a size declares a prop, did not survive a second shared
  control. A switch is a fixed 58x20 in a row of six and shares the width of
  a sidebar three to a line; a captioned cell is 240px wide on one page and
  takes the leftover on the next, and a prop cannot say "unset" for either.
  The box vocabulary is split instead: **placement** -- size, `grow`,
  `shrink`, `margin`, `at`, `pin`, `place_*`, `visible`, `dim`, `schema.rs`'s
  `PLACEMENT` -- is how a box takes part in its parent's layout, and is the
  caller's; the rest -- `padding`, `gap`, `align`, `justify`, `wrap`, `clip`,
  finish and relief -- is how it lays out and draws itself, and is the
  component's. An instance takes placement and applies it to the component's
  root after it is built, field by field over what the root says, with `dim`
  multiplying. That is CSS's split between a flex item and a flex container,
  Flutter's parent data, and Compose's `modifier` on a composable's root.

  Merged onto the root rather than given to a box wrapped around it, as
  SwiftUI and Flutter wrap, because a stack takes no size from its children:
  a wrapper would hide the component's natural size, and every instance would
  have to give one. A component placed by its caller builds one box at its
  top. A prop may not have a placement name, so `clue.fui`'s `w` and `h` props
  went, and its callers did not change. `uilib/switch.fui` came with it, held
  to the Rust `switch` both at its own size and stretched by `grow = 1`.

### Not built

Everything in §7 after controllers: keys for `for`, salsa across reloads
(`parse` still builds a fresh database per call), the library -- `uilib/`
holds `button.fui`, `switch.fui`, `slider.fui`, `response_slider.fui`, `knob.fui`, `meter.fui`, `stereo_meter.fui`, `cell.fui` and `bar.fui`, but there is no `use "uilib:button"` and
no Rust widget has been removed -- components local to a file, and namespaced
materials. Nor is there a way for a
component's control to take the instance's own id (below).

### What the implementation decided that the plan did not

- **An instance's own slot is stored lazily.** It reads as its default until
  written. The default is stored before the next intent is applied, so a
  gesture's `Begin` finds something to restore on `Cancel`. A host that reads
  `doc.model` before any intent sees nothing at that path yet.
- **A material two files both define is a warning, not a load error.** The
  first definition wins, which is the repair; `--strict` refuses it.
- **A prop's default may read the model and earlier props**, which is how the
  button's `active` defaults to `model.slot == value`.
- **The press target of a component is a path, `fresh/hit`.** There is no way
  for a component's control to take the instance's own id, which would read
  better for one-control components and is worth considering.
