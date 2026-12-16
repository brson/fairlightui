# Rust behind a whole document

How an app with Rust behind it is hosted, and why it is hosted the way any
document is. Written when logicgame's Grid Game and the nonogram example
were moved onto it.

## The problem

There were two ways to put Rust behind a `.fui`:

- a `Controller` behind a component (`Hosted::control`), for what belongs
  to one component, as the nonogram's board; and
- an `App` of one's own wrapping a `Hosted`, for everything else.

`DocumentApp`, the `App` around a `Hosted`, was closed: it made its own
`Hosted` from a `Document`, so nothing could be set on it. So every app
with any Rust in it wrote its own `App`, and with it, by hand, what
`DocumentApp` does: reloading, `next_frame` and `wake`, `focus`, `sources`
and `revise`, `back`, the notices. They were copied unevenly. Grid Game,
following the guide's example, had no `next_frame`, so built a scene at
every refresh, on a phone; the nonogram had none either, nor `focus` or
the editor's revisions.

And what belongs to the whole app -- which screen is shown, what is saved,
where the system's back goes -- had no controller to be: the document
itself is no instance.

## The design

- **A controller behind the document itself.**
  `Hosted::control_root(make)` puts one behind the document, whose scope is
  the document's own `model` block, path `""`. It is made with the first
  frame, started before any instance's and again after each reload, made
  again by the reload after a panic stopped it, and hears every intent on
  a control that no instance's controller does: the end of the walk up the
  instance paths that `Hosted::apply` already did.
- **Back is the controllers'.** `Controller::back(scope) -> bool` is asked
  of the controllers of the instances drawn, innermost first, and of the
  document's own last, until one goes somewhere (`Hosted::back`). One not
  drawn is not asked: a dialog behind an `if` that is closed keeps its
  controller, and must not claim back.
- **A controller can say something.** `Scope::say(notice)` joins the
  document's notices, which the host takes: a save that failed.
- **`DocumentApp` hosts a `Hosted` you set up.**
  `DocumentApp::hosting(hosted)`, `.titled(..)`, `.carrying()` to keep the
  slots a reload's models share, `hosted()` for a test, and `back`.

So an app is a document, its controllers, and one line to host it:
`DocumentApp::hosting(hosted)`. Everything a host asks of an app is
answered once, in `DocumentApp`.

## Which examples are hosted so

`nonogram` (a component's controller) and `glyphs` (the document's own,
which writes the page of a library on show) are `DocumentApp::hosting`.
Four are not, each for a reason a controller cannot meet:

- `showcase` and `mixer` write the model at every frame, from the clock:
  a waveform, and meters an audio engine drives.
- `finish` changes the scene built, setting the material it edits in the
  scene's table.
- `typography` measures the paragraph drawn, with the frame's text
  metrics, and builds the frame again with the numbers.

Each answers `next_frame` itself: `finish` waits on the file, and the other
three draw at every refresh, as their documents read `t`. `typography`'s
does at every page, since the `let` its animated readout is in is made at
every frame whether the page draws it or not.

## What is still an `App` of one's own

A model written before every frame whatever happened -- the mixer's
meters, which an audio engine drives -- has no controller hook: a
controller hears intents and slots, not frames. Such an app still wraps a
`Hosted`, and the guide says to copy `DocumentApp`'s `next_frame` and
`wake`. A controller hook for the frame, `frame(scope, t)`, with a say in
`next_frame`, would close it; nothing needs it yet but the demos.

Also not done: a control the document marks as what back does
(`back = true`), which would let a document with no Rust behind it go back
from a dialog of its own.
