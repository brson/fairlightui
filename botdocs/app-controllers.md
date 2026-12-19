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
  the document's own `model` block, path `""`. It is made and started when
  it is put there, started before any instance's and again after each reload, made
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

## The viewer's browser

The browser (`browser.rs`, `browser.fui`) is the first host with
controllers of more than one type, and more than one of a type: a `Tree`
behind the document itself, which keeps what the viewed scene was built
from, what is open and what is selected, and a `ScrollList` behind each of
its two lists (`scroll_list.rs`, `scroll_list.fui`), which keeps where the
list is scrolled to and how many lines fit. What is open, how wide it is
and where the sash is are the document's own slots, written by its
controls and carried across a reload. It was a hand-written state with a
`PanelDoc`, which wrote some forty slots before every build and read every
click back by the name of the slot it was bound to.

It needed two things controllers did not have:

- **Where things landed.** How many lines fit is known only once the list
  is laid out. `Controller::laid_out(scope, scene)` is shown every frame
  built; a write that changes a slot builds the frame once more, and no
  more, so nothing is seen laid out for a size it no longer has.
  `Scope::set` notes whether a write changed what the slot held.
- **Being told.** The viewed scene's outline and a click on the canvas come
  from outside the document. `Hosted::tell::<T, _>(path, f)` runs `f` on a
  controller as an intent's would be, so what it writes is passed on. For
  the document's own to be told before anything is drawn, it is now made
  when `control_root` is called rather than with the first frame.

The overlay still holds the browser as a `Browser`, which caches the
scene it built until something it was told, the pointer, the window or a
reload changes it: the overlay draws three views and asks for each at
every poll, which `DocumentApp`, one document to one `App`, does not
cover.

## The viewer's sidebar

The sidebar (`sidebar.rs`, `inspector.fui`) followed the browser. Its
frame -- folding away, the mode, the drafts, the scheme, the zoom, the
width -- is `inspector.fui` with a `Frame` behind it, and each page is a
component with a controller of its own type: `rig_page.fui` (`RigPage`),
`finish_page.fui` (`FinishPage`) and `lighting_page.fui`
(`LightingControl`), with the lengths they share in `sidebar_style.fui`.
Before, one hand-written `Sidebar::write` set some forty-five slots, `f_` and
`l_` prefixed by page, and `Sidebar::intent` read every press back by the
name of its slot into an `Intent` that the overlay, and each test
harness, routed again by hand.

Unlike the browser's, what the pages show is not theirs:

- The rig is the `Inspector`, which the window's thread keeps and tells
  the overlay of. A control's write is turned into a `Command` for the
  window, and the page is written again from the inspector when it comes
  back.
- The finish page's `Picker` and the lighting page's `LightingPage` hear
  the viewed scene, and each other's edits, whether their page is drawn or
  not, and a page's controller is not made until it is first drawn.

So `Sidebar` keeps those three and shares them with the controllers, and
whenever it changes them -- an inspector, a scene, a pick -- has each
controller made so far write its page again (`Sidebar::sync`). What a
gesture asks for comes back from `Sidebar::apply` as `Said`: a command for
the window, or a revision for the viewed source, an edit one page made
having been told to the other already. The overlay and the tests pass
those on and nothing else.

A press is heard in `apply`, and told apart by `Scope::bound(&action)`:
which of the instance's slots the control is bound to, by the component's
names, which element of a list, and what a press writes -- through the
library components the control is inside, as a `lib_switch` in a page.
Every press of a switch is heard, whether or not it changes its slot, a
slider says which of a list it is, and its begin, end and cancel come the
same way. `changed` is left for what it is for: a slot something else
wrote, as the browser's lists write where they are scrolled to for the
tree to hear. A first cut heard presses as slots changing, and needed
three conventions to make up for it -- a momentary switch's slot set back
so the next press was heard, and toggles and sliders compared with what
was last written to tell which moved -- which `bound` retired.

A momentary switch -- UNDO, FIT, PRINT RIG -- writes nothing at all. It
says an event, `lib_switch { id = fit; says = fit() }`, which its page
declares, `events { … fit() … }`, and `Scope::says` hands the controller
the event, whose name the controller matches. Before, each page declared an
`act` slot for them to write their names to, which nothing read: a slot
there only so `bound` had something to name. Then for a while they said
bare strings, which nothing checked until a press reached the `match`.

## The panels as views

Each panel -- the sidebar, the browser and the mark -- is a
`fairlightui_host::document::DocumentView`: a `Hosted`, reloaded when
saved, and the scene it last built, given again, the same `Arc`, while
nothing it is built from has changed. That is what an app of several views
owes the host, which asks every view whenever any may have changed, and it
was written three times over, three ways, before. `DocumentApp` is the
`App` around one, for a document on its own.

What a scene is built from is the model, the reload, the window, the
scheme, the pointer and the focused field. The model's part is
`Model::version`, counted up by any write that changes what a slot holds
-- the host's, a controller's, a control's binding -- so a host writing
`h` into a panel's model is seen as a controller's write is, and an
inspector told at every frame of a pan writes what is already there and
builds nothing. The panels keep writing their height into their models
rather than reading the language's `window`: a scene's `size` may not be
made from `window`, and making a panel `fill` its viewport would change how
one shorter than its contents is laid out and routed.

The overlay's `App` is a loop over the three: its `next_frame` is the
soonest of theirs, which is idle for documents that cannot be saved; its
`wake`, `generation` and notices are theirs together; and the scheme goes
to each.

## Which examples are hosted so

`nonogram` (a component's controller), `glyphs` (the document's own,
which writes the page of a library on show), and `showcase` and `mixer`
(the document's own, writing the model before each frame by
`Controller::frame` and `Controller::message`: a waveform from the clock,
and meters from what a signal thread sends) are
`DocumentApp::hosting`. Two are not, each for a reason a controller cannot
meet:

- `finish` changes the scene built, setting the material it edits in the
  scene's table.
- `typography` measures the paragraph drawn, with the frame's text
  metrics, and builds the frame again with the numbers. `laid_out` may now
  meet it, if what it measures can be read from the scene.

Each answers `next_frame` itself: `finish` waits on the file, and
`typography` draws at every refresh, as its document reads `t`, at every
page, since the `let` its animated readout is in is made at every frame
whether the page draws it or not.

## The clock

`Controller::frame(scope, t)` is called before every frame, on the
controllers of the instances drawn and the document's own, and what it
writes is in the frame and heard by whoever reads it. A host builds a frame
only when something may have changed, so a controller whose writes move
with the clock says so, `Controller::ticking`, and `Hosted::reads_clock` --
the document reading `t`, or a drawn controller ticking -- is what
`DocumentView` asks to build at every refresh. The mixer's document reads
no clock; its meters move when its signal publishes new levels, which
`DocumentView` polls for. The showcase's reads it anyway, for its
animations.

## Other threads

A document is not `Send`, so another thread writes its model through a
controller. Every host makes the app with a `Link` to the build thread, the
maker's argument: `run(|link| ...)`, `open_with(parent, options, |link|
...)`. A thread sends on it, which wakes the build thread in every host,
`DocumentApp::message` offers the message to every controller running, by
`Controller::message`, and a frame is built after one heard it.

`--check`, `--dump` and `--png` have no build thread, and make the app with
`Link::unheard`, on which every send says the app is gone.

This replaced an `Inbox` a controller emptied in `frame`, answering
`ticking` with whether anything waited. That delivered but could not wake
the host: baseview's `request_poll` could, and the desktop and Android
hosts gave the app nothing to wake them with. `Link` already reached the
build thread and woke it, from the overlay to the app it inspects.

The audio thread is outside this: it may not allocate or wake another
thread in its block, which a send can do. It writes to the wait-free
channels of `fairlightui-rt` instead, which `DocumentApp::listening` polls
and offers to the controllers by the same `Controller::message`, or which a
courier its bell wakes sends on the `Link`; see [the real-time
channels](rt.md). The mixer's signal stands in for an audio thread so.

## What is still an `App` of one's own

`finish` and `typography`, for the reasons above: each needs more of the
frame than a model to write into.

Also not done: a control the document marks as what back does
(`back = true`), which would let a document with no Rust behind it go back
from a dialog of its own.
