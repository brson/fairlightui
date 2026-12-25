# fairlightui — Writing an App

The Rust side: a program that hosts a document or a scene, writes what a
document cannot compute, and is tested without a window. The language itself
is the [primer](fairlightui-language-primer.md) and the
[reference](fairlightui-language.md); colour, material and relief are
[authoring](fairlightui-authoring.md); why it is shaped this way is the
[design](fairlightui-design.md). Running the viewer from an agent session is
[running the viewer](running-the-viewer.md).

**Contents**

- [1. Five shapes of app](#1-five-shapes-of-app)
- [2. The `App` trait](#2-the-app-trait)
- [3. What the host does](#3-what-the-host-does)
- [4. Hosting a document](#4-hosting-a-document)
- [5. Controllers](#5-controllers)
- [6. Testing without a window](#6-testing-without-a-window)
- [7. Scene files](#7-scene-files)
- [8. Plugin windows and web pages](#8-plugin-windows-and-web-pages)
- [9. The examples in the tree](#9-the-examples-in-the-tree)
- [10. Reference](#10-reference)

---

## 1. Five shapes of app

| shape | Rust | example |
| --- | --- | --- |
| A document alone | none: `fairlightui-view panel.fui` | `uilib/knob.fui`, `swatches/*.fui` |
| A document the host writes into | a `Hosted`, and model writes before each frame | `typography`, `finish` |
| A document with controllers | `Hosted::control` and a `Controller` per component, or `control_root` for the document's own, hosted by `DocumentApp` | `nonogram`, `glyphs`, `mixer`, `showcase` |
| A scene built in Rust | core's `Builder`, `layout`, `display` | `stages`, `tiles`, the tests |
| A scene file | none: `fairlightui-view scene.flui` | `--dump` output |

There are no controls in Rust. A knob, a slider or a button is a component in
`uilib/`, so a UI with controls in it is a document, and Rust is what stands
behind the document: an audio engine, a puzzle generator, a list of glyphs. A
scene built in Rust gets core's nodes and semantics and nothing more, which is
right for a benchmark or a test and wrong for a UI.

Start with a document in the viewer. Add Rust when the document needs a value
it cannot compute.

## 2. The `App` trait

Everything a window, a PNG or a dump needs from an application. The trait is
`fairlightui_host::App`, and every host re-exports it, as `fairlightui_view::App`,
`fairlightui_baseview::App` and `fairlightui_web::App`:

| method | default | what |
| --- | --- | --- |
| `scene(&self, t, metrics) -> Scene` | required | the frame at `t` seconds since start |
| `apply(&mut self, Action)` | ignores it | one intent from the router |
| `scheme(&mut self, Scheme)` | required | light or dark, before the first frame and on each change |
| `pointer(&mut self, hover, pressed)` | ignores them | what the router has hovered and every control it holds, before each build |
| `focus(&mut self, focused)` | ignores it | the text field that has the keyboard and the edit it is in, before each build while either changed |
| `window(&mut self, Option<Size>)` | ignores it | the area drawn in, in the scene's pixels, before the first frame and on each change; a document that says `fill` is laid out in it |
| `inset(&mut self, Edges)` | ignores it | how far in from each edge the system draws over the window, where the host knows; a document that says `fill` reads it as `window.inset` |
| `title(&self) -> &str` | `"fairlightui"` | the window title |
| `next_frame(&self, t) -> NextFrame` | `Now` | when to build again with no input: `Now`, `After(d)`, `Idle` |
| `wake(&self) -> bool` | `true` | whether an `After` frame has anything new; `false` waits again. Every host asks |
| `generation(&self) -> u64` | `0` | bumped on a reload, so the new scene does not animate in |
| `notices(&self) -> Vec<Notice>` | none | what to say since last asked; the viewer prints them and `--check` fails on a fault, the plugin host sends them to its log |
| `sources(&mut self, on)` | ignores it | put `Scene::sources` on each scene from the next, or stop: where its finishes were written, for the element page |
| `revise(&mut self, Revision)` | ignores it | make a revision of the source the sources described -- an edit, drafted; the end of a step; undo, redo, revert to the commit, commit -- and draw what it makes |
| `message(&mut self, Message) -> bool` | panics | a message from the host or another app (§3.1); say whether the scene has to be built again |
| `outbox(&mut self) -> Vec<Message>` | none | what the app asks of its host, taken after each message, intent and build (§3.1) |
| `anchor(&self) -> Anchor` | `Canvas` | where the scene goes in a window that shows several (§3.1), asked with each build |
| `views(&self) -> usize` | 1 | how many scenes the app draws, each placed and routed apart (§3.1); asked once |
| `view_scene`, `view_apply`, `view_pointer`, `view_focus`, `view_anchor` | the plain methods, for view 0 | the same, for one view of several |

`scheme` has no default on purpose: an app with one look says so with an
empty body.

The smallest app with a control in it, a knob built from core's nodes:

```rust
use fairlightui_core::prelude::*;
use fairlightui_view::{App, Scene, Scheme};

#[derive(Default)]
struct Mine { gain: f32 }

impl App for Mine {
    fn scene(&self, _t: f64, metrics: &mut dyn TextMeasure) -> Scene {
        let mut b = Builder::new();
        let tree = b.build(Node::fill(Style::stack().fill(), Albedo::hex(0x343434)), |b| {
            b.leaf(
                Node::rounded(Style::stack().at(50.0, 50.0).size(100.0, 100.0), Albedo::hex(0x424648), 50.0)
                    .id(Id::new("gain"))
                    .relief(Relief::dome(4.0))
                    .semantics(
                        Semantics::new(Role::Knob)
                            .label("GAIN")
                            .value(self.gain, format!("{:.2}", self.gain))
                            .actions(Actions::ADJUSTABLE)
                            .control(Control::KNOB),
                    ),
            );
        });
        let layout = layout::solve(tree, Size::new(200.0, 200.0), metrics);
        Scene::new(display::flatten(tree, &layout), MaterialTable::new(), Lighting::STUDIO)
    }

    fn apply(&mut self, action: Action) {
        if let Action::SetValue { normalized, .. } = action {
            self.gain = normalized;
        }
    }

    fn scheme(&mut self, _scheme: Scheme) {}

    fn text_scale(&mut self, _scale: f32) {}
}

fn main() {
    fairlightui_view::run(Mine::default)
}
```

As `crates/fairlightui-view/examples/mine.rs`:

```sh
cargo run -p fairlightui-view --example mine
cargo run -p fairlightui-view --example mine -- --zoom 3
cargo run -p fairlightui-view --example mine -- --png /tmp/mine.png   # no display
cargo run -p fairlightui-view --example mine -- --frames 30           # exits on its own
```

`examples/` is the one place where core, lang, text, gpu and io are all in
scope with no manifest of its own. An example's unit tests run with the suite
only if `Cargo.toml` gives it an `[[example]]` entry with `test = true`, as
every demo there does. A demo that outgrows `examples/` becomes a crate
depending on `fairlightui-view`, and nothing else about it changes.

## 3. What the host does

`run(make)` parses the process's arguments and hosts the app `make` makes.
It refuses a positional path, since the program hosts its own scene.
`run_with(args, make)` takes arguments already parsed, for a binary that
looks at them first, as `fairlightui-view` looks at `Args::scene`. Call
either before starting a thread of your own: on WSL it sets an environment
variable to reach the GPU.

Three crates make this. `fairlightui-desktop` is the host: the winit
window, the PNG, the flags. `fairlightui-inspector` is the viewer's
sidebar, browser and mark, written against `fairlightui-host` alone and
knowing no window library. `fairlightui-view` ties them: its `run` and
`run_with` are `fairlightui_desktop::run_dressed` with the inspector as the
host's chrome when `--inspector` asks for it, and its flags are the
inspector's added to the host's. The host knows the inspector only as
`fairlightui_host::chrome::Chrome` -- the layers it draws, where the scene
goes among them and how it is lit, the keys it takes, its scheme, and the
frames held for its answers -- so a host may be dressed with other chrome,
or none, through `fairlightui_desktop::Dress`.

The app is made by a closure because, in a window, it lives on a thread of
its own (`fairlightui_host::Front`): its scenes are built there, and the
window's thread routes input, springs transitions and scrolls towards the
scene last built, and draws, so none of them waits for a build. A document
is not `Send`, so it is made where it lives. `--check`, `--dump` and `--png`
make it on the calling thread, since they open no window.

**It gives you:** every flag in the [reference](#10-reference);
a window at the scene's natural size times `--zoom`; scaling and letterboxing
on resize, or with `--inspector` the sidebar and a zoom that is a control;
hit-testing that undoes the fit before routing; glyphs placed at the size
they are drawn; Escape to exit; and a teardown order that does not segfault
on Wayland.

**It does not:** hold your state, interpret an intent, or decide what a
control means.

The rules the trait encodes:

- **`scene` takes `&self`.** A frame is a function of the state; state
  changes in `apply`. A host writing a document's model before each frame
  does it through a `RefCell` (§4), which is writing inputs, not reacting.
- **A scene is built only when something changed:** an intent applied, the
  hover or press moved, the scheme changed, or `next_frame` asked. A resize,
  a pan or the sidebar relighting redraws the scene already built. State that
  changes behind the host's back, such as levels from an audio engine, needs
  `next_frame` to say `Now` or `After`.
- **Hover and press are the router's.** `pointer` hands them over before each
  build; `pressed` is every control held down: a button while the pointer
  holding it is over it, a control being dragged wherever its pointer is,
  one for each finger. A document host passes both to
  `Document::pointer`, which is what a document's `hovered` and `pressed`
  read.
- **Measure with the `metrics` you are handed.** It is the face the host
  renders with, one long-lived shaper whose cache survives across frames.
  Measuring with another face puts text outside the box laid out for it.

What the router emits, from `fairlightui_core::ui::Action`:

| action | when |
| --- | --- |
| `Begin { id }` | a gesture on an adjustable control starts |
| `SetValue { id, normalized }` | a new value, 0 to 1 |
| `End { id }` | the gesture finished |
| `Cancel { id }` | the gesture was abandoned; restore the value it began at |
| `Activate { id }` | a press and release on the same control |
| `AltActivate { id }` | the same with the secondary button; a plain button ignores it |
| `StrokeOver { id }` | a stroke from a `Control::stroke` control reached another one |
| `SetText { id, text }` | a text field's text, as typed: on every change, or when it is let go of |

### 3.1 Several apps in one window

A window can show more than one app, each on a `Front` of its own: the
viewer's overlay -- the sidebar, the browser and the selection mark -- is an
app over the one it shows, written against nothing but what follows
(`fairlightui-inspector/src/overlay.rs` is the worked example).

**One app, several places** is an app of several views: `App::views` says
how many, and `App::view_scene`, `view_apply`, `view_pointer`, `view_focus`
and `view_anchor` take which; each defaults to the plain method, for an
app of one. `Front::try_spawn_views` makes a front for each view, which the
host places and routes to like any other, while the app keeps one state on
one thread. The views built together are published together, and a view
whose `view_scene` returns the `Arc` it returned last is not published
again, so keep each view's scene until what it shows changes. Make parts
separate apps only where one must not wait for the other.

**Where each goes** is the app's to say, by `App::anchor`, with each scene
(`fairlightui_host::layout`): `Anchor::Dock(Dock { edge, scale, across,
takes })` against an edge of the window, laid out `across` that many
logical pixels and taking `takes` of them from the canvas, or
`Anchor::Canvas`, over the canvas in the units of the scene there, so it
pans and zooms with it. The host places every scene from these at its size
that frame, so a scene and its place always agree.

**Talking to each other** is by capabilities the host grants when it makes
the apps; an app holds no other way to reach another:

| from | gives the holder | the receiver gets |
| --- | --- | --- |
| `Front::link()` | a `Link`: `send(message)`, or `ask(message)` to have the frame held until it is answered | `App::message` |
| `Front::rewriter()` | a `Rewriter`: only `revise(revision)`, which asks | `App::revise` |
| `Front::watch(link)` | every scene the front's view builds, the last one first; one behind hears only the newest waiting | `Watched(Arc<Scene>)` by `App::message` |
| `Front::capture(link)` | a `Capture`: `take(on)` the clicks on the app's scene in place of its router | `Clicked(Point)`, in that scene's units, by `App::message` |

A `Message` is a `Box<dyn Any + Send>`: what two apps say is theirs to
agree, and each downcasts what it expects. `App::message`'s default panics,
since a message to an app that takes none is a mistake in whoever sent it.
What an app asks of its host -- the sidebar's commands for the inspector --
goes by `App::outbox`, and the host decides whose it reads.

**When a frame waits** is when one app asked another something:
`Front::fence()` marks what has been sent so far and `Front::reached(f)`
says whether the scene taken shows it; `Front::asked()` is the fence a
`Link::ask` or an edit left. A host holds the frame until its fences are
reached or a frame's worth of time passes, and the build thread wakes it
when they are; `fairlightui_host::hold::Hold` keeps those fences and the
deadline, and `fairlightui_host::layers::Layers` the apps over the one a
window shows, for a host to place, draw and route the pointer to. `Front::settle()` waits outright, for a first frame.
`Front::try_spawn` makes an app that can fail to open.

## 4. Hosting a document

`fairlightui_lang::Hosted` holds a `Document` and its controllers.
`fairlightui_view::document::DocumentApp` is the `App` around one, with the
reload loop, and is what the viewer opens a `.fui` with:

```rust
use fairlightui_view::document::DocumentApp;

fn main() {
    fairlightui_view::run(|_| DocumentApp::open("panel.fui").unwrap_or_else(|e| panic!("{e}")))
}
```

Rust behind a document is a controller (§5), behind a component or behind
the document itself, set on a `Hosted` that `DocumentApp::hosting` then
hosts as it hosts any document: rereading on save, asking for frames only
while the document reads the clock, the keyboard's edit, the editor's
revisions, back, and what to say about all of it.

```rust
let mut hosted = Hosted::new(Document::open("game.fui").unwrap());
hosted.control_root(|_| Box::new(Game::new()));
fairlightui_view::run(move |_| DocumentApp::hosting(hosted).titled("Game"));
```

`.carrying()` keeps the slots the old and new models share across a
reload, for a controller that writes only some of the model.

A model written before every frame whatever happened, as a meter driven by
an audio engine is, is a controller's `frame`, with `ticking` saying it
moves with the clock, so `DocumentApp` builds a frame at every refresh:

```rust
use fairlightui_lang::{Controller, Document, Hosted, Scope, Value};
use fairlightui_view::document::DocumentApp;

struct Level;

impl Controller for Level {
    fn start(&mut self, _: &mut Scope<'_>) {}

    fn frame(&mut self, scope: &mut Scope<'_>, t: f64) {
        scope.set("level", Value::num((t.sin() * 0.5 + 0.5) as f32));
    }

    fn ticking(&self) -> bool {
        true
    }
}

let mut hosted = Hosted::new(Document::open("meter.fui")?);
hosted.control_root(|_| Box::new(Level));
fairlightui_view::run(move |_| DocumentApp::hosting(hosted).carrying());
```

`showcase` writes its waveform so.

A document is not `Send`: it lives on the host's build thread. Every host
makes the app with a `Link` to that thread, the maker's argument, which is
`Send` and `Clone`. Another thread -- a plugin's host thread with a
parameter the host automated, a file watcher, a network client -- sends on
it, which wakes the host, and the controllers are offered the message by
`Controller::message`, the one that knows its type taking it. A frame is
built after it, in every host:

```rust
use std::any::Any;
use fairlightui_lang::{Controller, Document, Hosted, Scope, Value};
use fairlightui_view::document::DocumentApp;

/// A parameter the host moved.
struct Param(&'static str, f32);

struct Params;

impl Controller for Params {
    fn start(&mut self, _: &mut Scope<'_>) {}

    fn message(&mut self, scope: &mut Scope<'_>, message: &dyn Any) -> bool {
        let Some(Param(slot, v)) = message.downcast_ref() else { return false };
        scope.set(slot, Value::num(*v));
        true
    }
}

fairlightui_view::run(|link| {
    // Wherever the parameters change, which here is a thread of its own.
    std::thread::spawn(move || {
        link.send(Box::new(Param("cutoff", 0.4)));
    });
    let mut hosted = Hosted::new(Document::open("editor.fui").unwrap_or_else(|e| panic!("{e}")));
    hosted.control_root(|_| Box::new(Params));
    DocumentApp::hosting(hosted)
});
```

`Link::send` says `false` once the app is gone, which is when a thread that
only sends should stop. A message no controller hears is dropped. `--png`
and the other pictures of one frame make the app with a link nothing
listens on, so a thread sending on it stops at once, and the picture is the
app before anything was sent.

An audio thread is the exception: a send can allocate, and wakes the build
thread, neither of which an audio thread may do in its block. It publishes
to the wait-free channels of `fairlightui-rt` instead -- a `snapshot` for
what it measures, `events` for what happens -- and `DocumentApp::listening`
looks in them about once a refresh, offering what it finds to the
controllers by `Controller::message`, as from a link. Finding nothing, it
builds nothing:

```rust
use fairlightui_rt::snapshot;

// What the audio thread measures, with the value that means nothing yet.
let (mut tap, levels) = snapshot([0.0f32; 2]);

// On the audio thread, once a block: waits for nothing, allocates nothing.
tap.publish_changed([left, right]);

// The controller hears a `[f32; 2]` in `message`.
DocumentApp::hosting(hosted).listening(levels)
```

`mixer` is this at full size, both ways: its signal runs on a thread
standing in for an audio thread, and is sent the faders, pans and mutes,
which are the document's own slots, on an `events` ring whenever they move;
it puts what each channel is sending through them and publishes the levels
to a snapshot, which its `Engine` hears and writes for the meters. See [the
real-time channels](rt.md) for commands, heap resources, and a courier
that a plugin host's callback wakes.

Host the `Hosted` yourself only for what needs more of the frame than a
model to write into: to change the scene built, as `finish` sets the
material it edits in the scene's table, or to measure with the frame's
text metrics, as `typography` does. The `App` is then a reload, what it
does around the frame, and delegations; copy `DocumentApp`'s `next_frame`
and `wake` too, or it builds a scene at every refresh:

```rust
use std::cell::RefCell;
use fairlightui_core::prelude::*;
use fairlightui_lang::{Hosted, Notice, Value};
use fairlightui_view::{App, Scene, Scheme};

struct Host { hosted: RefCell<Hosted> }

impl App for Host {
    fn scene(&self, t: f64, metrics: &mut dyn TextMeasure) -> Scene {
        let mut hosted = self.hosted.borrow_mut();
        hosted.reload_if_changed(|old, new| new.model.carry(&old.model));
        hosted.doc.model.set("level", Value::num((t.sin() * 0.5 + 0.5) as f32));
        hosted.frame(t, metrics)
    }

    fn apply(&mut self, action: Action) {
        self.hosted.borrow_mut().apply(action)
    }

    fn pointer(&mut self, hover: Option<Id>, pressed: &[Id]) {
        self.hosted.borrow().doc.pointer(hover, pressed)
    }

    fn scheme(&mut self, scheme: Scheme) {
        self.hosted.get_mut().set_scheme(scheme)
    }

    fn text_scale(&mut self, scale: f32) {
        self.hosted.get_mut().set_text_scale(scale)
    }

    fn generation(&self) -> u64 {
        self.hosted.borrow().generation()
    }

    fn notices(&self) -> Vec<Notice> {
        self.hosted.borrow_mut().take_notices()
    }
}
```

| piece | what |
| --- | --- |
| `Document::open(path)` | parse, with every component it `use`s; `Err` is the rendered diagnostic |
| `Document::open_strict(path)` | the same, refusing what it would otherwise repair; for tests |
| `doc.model.get(name)` / `.set(name, v)` | a slot; `set` on one the document does not declare, or with a value not of its type, panics when loaded strictly and is a warning when loaded to be edited |
| `Value::num`, `Value::Bool`, `Value::List`, `Value::Str` | what a slot holds; `as_num`, `as_bool` read it |
| `Hosted::frame(t, metrics)` | the scene; a failed frame returns the last good one |
| `Hosted::error()` | why the last frame failed, if it did |
| `Hosted::reload_if_changed(prepare)` | reread if a file the document came from was saved; `prepare(old, new)` runs first |
| `Hosted::set_scheme(scheme)` | draw in `scheme`, or say why not |
| `Hosted::take_notices()` | reloads, frame failures said once, recoveries, and the document's warnings |
| `Hosted::generation()` | how many reloads, for `App::generation` |
| `Hosted::changed()` | whether a file was saved since it was read, for `App::wake` |
| `Hosted::reload(doc)` | swap in a document yourself, keeping controllers and scheme |
| `model.carry(&old)` | take every slot two models share, for `prepare` |
| `doc.reads_clock()` | whether the document reads `t`, for `next_frame` |

**Reloading** starts the model over unless `prepare` says otherwise.
`DocumentApp` lets it; the demos `carry` every slot the old and new models
share, so the faders stay where they were, and `finish` then writes its
table of presets again, since that is the new document's. A controller
writes its own state into the new model, so `nonogram` passes `|_, _| {}`.
A save that will not parse, or will not draw in the scheme in force, leaves
the old document drawing and says so as a fault.

**Notices** are what the host prints, on stderr. A fault is a load, frame
or scheme that failed, or a warning; a note is a reload or a frame drawing
again. `--check` on a demo builds a first frame in each scheme and exits 1
if any notice was a fault, as it does for a `.fui`.

## 5. Controllers

When Rust belongs to one component rather than to the whole document, put a
`Controller` behind the component. `Hosted::control(file, make)` puts one
behind every instance of the component in `file`, matched to the documents'
`use`s by where the file is on disk; it panics if the file does not exist.
`make` gets the instance's path and is called when an instance with an `id`
is first drawn, and the controller lives as long as the document is hosted.

When Rust belongs to the whole app -- which screen is shown, what is saved,
where back goes -- put one behind the document itself with
`Hosted::control_root(make)`. Its scope is the document's own `model`
block, its path is `""`, it is made and started when it is put there,
before any instance's, and it hears every intent on a control that no
instance's controller does.

What happens outside the document -- the scene another part of the app
drew, a click it took -- reaches a controller by
`Hosted::tell::<T, _>(path, |controller, scope| ...)`, which runs as an
intent's controller does: what it writes is heard by whoever reads it. It
is `None` where the controller is stopped, and panics where there is none
yet, as an instance's before its first frame.

A die, and a button that rolls it:

```fui
// dice.fui
model { in roll: int = 0; out face: int = 1 }
scene { size = (40px, 20px); text { content = "{model.face}" } }
```

```fui
// table.fui
use "dice.fui" as dice
model { roll: int = 0 }
scene {
  size = (100px, 60px)
  column {
    stack { id = throw; size = (40px, 20px); bind = model.roll; value = model.roll + 1; role = button }
    dice { id = d; roll = model.roll }
  }
}
```

```rust
use fairlightui_lang::{Controller, Document, Hosted, Scope, Value};

struct Dice { rolls: u32 }

impl Controller for Dice {
    fn start(&mut self, scope: &mut Scope<'_>) {
        scope.set("face", Value::int(1));
    }

    fn changed(&mut self, scope: &mut Scope<'_>, slot: &str) {
        assert_eq!(slot, "roll");
        self.rolls += 1;
        scope.set("face", Value::int((self.rolls * 5 % 6 + 1).into()));
    }
}

let mut hosted = Hosted::new(Document::open("table.fui").unwrap());
hosted.control("dice.fui", |_path| Box::new(Dice { rolls: 0 }));
```

The button counts its presses into `roll`, because only a change is heard:
a slot set to the value it already holds tells nobody. That is for a press
another instance's controller hears; one for the controller of the instance
the button is in says an event instead, `says = roll()`, declared in the
file's `events { roll() }`, which writes nothing and is heard in `apply` at
every press.

| `Controller` method | default | called |
| --- | --- | --- |
| `start(scope)` | required | before the instance's first frame, and after each reload |
| `apply(scope, action)` | ignores it | an intent on a control inside the instance, after the document applied its binding; a control in a nested instance with no controller comes here too |
| `changed(scope, slot)` | ignores it | a slot the instance reads holds something new that this controller did not write; never for an `out` slot |
| `laid_out(scope, scene)` | ignores it | after every frame built, for the instances drawn: where their controls landed, as `scene.display.semantics` has them by `scope.id(..)`; a write that changes a slot builds the frame once more, and that is the one seen |
| `frame(scope, t)` | ignores it | before every frame, for the instances drawn and the document's own: write what moves with the clock, as a meter or a waveform; what it writes is in that frame |
| `ticking()` | false | whether what `frame` writes moves with the clock, so the host builds a frame at every refresh, as for a document that reads `t`; see `Hosted::reads_clock` |
| `message(scope, message) -> bool` | hears none | a message another thread sent on the app's `Link`, offered to every controller running; say whether it was this one's, by its type, and a frame is built after one heard it |
| `back(scope) -> bool` | goes nowhere | the system's back, as Android's button: asked of the controllers of the instances drawn, innermost first, and the document's own last, until one goes somewhere; where none does, the host does what the system would |

| `Scope` | what |
| --- | --- |
| `get(name)` | a slot, by the component's name for it |
| `set(name, v)` | write a slot; panics on an `in` slot, the caller's to write |
| `id("hit")`, `id("cells").indexed(i)` | the id of a control inside the instance |
| `bound(&action)` | what the control an intent came from is bound to, by the instance's names: `BoundTo { slot, index, payload }`, through any library component it is in; how `apply` tells its controls apart, every press of each |
| `says(&action)` | the `Event` a press of a control with `says` says, its `name` and its `args`, through any library component it is in: a button that means "do this", which writes no slot |
| `path()` | the instance's path: `board`, `row[1]/right`; `""` for the document's own |
| `say(notice)` | say something to the host, with the document's notices: a save that failed |

`get` panics on a name the component does not declare, and so does `set`, or
`set` on an `in` slot, when loaded strictly. Loaded to be edited, `set` says
it and drops the write, and a controller that panics is said and stopped
until the next reload makes it again, so an edit to the file cannot crash the
host. So the component's `model` block is the whole of what its controller
touches.
Controllers answering each other run round by round until nothing changes,
and panic after 32 rounds. `Hosted::reload` keeps them, and they write their
state into the fresh model, which is why the nonogram keeps its game across
a save. `Hosted::controller::<T>(path)` hands one back, for a test.

`examples/nonogram/` is the worked case: `Board` is the controller behind
`board.fui`, hearing NEW, CLEAR, UNDO and the options through the slots
`nonogram.fui` passes it, and `DocumentApp::hosting` is the whole of its
app. logicgame's `gridgame-gui` is the case for the document's own: the
game's screens, its saving and its back are one controller behind the
desktop's or the phone's document.

## 6. Testing without a window

Nearly everything a demo shows is assertable with no GPU and no display. Build
the scene, feed `Ui::event` the events of a gesture, apply what comes back,
and assert on the state or the next frame. Events carry their own times, so
a gesture is data:

```rust
use fairlightui_core::prelude::*;
use fairlightui_core::window::DevicePoint;
use fairlightui_view::App;

fn centre(app: &Mine, id: Id) -> DevicePoint {
    let scene = app.scene(0.0, &mut FixedMetrics::default());
    let e = scene.display.semantics.iter().find(|e| e.id == Some(id)).expect("drawn");
    DevicePoint::new(e.rect.x + e.rect.w / 2.0, e.rect.y + e.rect.h / 2.0)
}

#[test]
fn dragging_the_knob_up_raises_the_gain() {
    let mut app = Mine::default();
    let mut ui = Ui::new();
    let p = centre(&app, Id::new("gain"));
    let up = DevicePoint::new(p.x, p.y - 40.0);
    let mut metrics = FixedMetrics::default();
    for ev in [Event::down(p, 0.0), Event::moved(up, 0.1), Event::up(up, 0.2)] {
        let scene = app.scene(0.0, &mut metrics);
        for action in ui.event(ev, &scene.display) {
            app.apply(action);
        }
    }
    assert!(app.gain > 0.0);
}
```

Find a control through `display.semantics` by id, not by coordinates, or the
test quietly stops testing it when the layout moves. A control inside a
component has a path for an id: `mute[1]/hit`, `board/cells[37]`.
A right click is `Event::down(p, t).with_button(Button::Right)`, with
`fairlightui_core::interact::Button`.

| check | how |
| --- | --- |
| Gestures against the real router | the loop above |
| What a frame draws, as text | `scene.display.snapshot()` |
| A snapshot kept in the tree | `fairlightui_test::assert_snapshot!(name, &text)`, into `tests/snapshots/`; `UPDATE_SNAPSHOTS=1` rewrites |
| Touch targets, knob sizes, legend sizes | `fairlightui_test::Audit::new().run(&display)`, or `.report` as text |
| A document draws without complaint | `Document::open_strict`, a frame, `take_warnings().is_empty()` |

The templates in the tree:

| what | where |
| --- | --- |
| What each `uilib` control draws and announces | `fairlightui-lang/tests/uilib.rs` |
| Colour, material, emission through the pipeline | `fairlightui-lang/tests/swatches.rs` |
| Components and controllers | `fairlightui-lang/tests/components.rs` |
| Gestures against the compressor document | `fairlightui-desktop/tests/input.rs` |
| Flags, `--check`, scene files | `fairlightui-view/tests/host.rs` |
| A scene through a file and back | `fairlightui-view/tests/roundtrip.rs` |
| The sidebar composited over a scene | `fairlightui-view/tests/inspector.rs` |
| Pixels, offscreen on a real GPU | `fairlightui-view/tests/fit.rs` |
| A real window, under Xvfb | `fairlightui-view/tests/shutdown.rs` |
| A whole game through the router | the unit tests in `examples/nonogram/main.rs` |

## 7. Scene files

`fairlightui_view::scenefile::write(path, &scene)` writes a `.flui`; `fairlightui-view
scene.flui` opens it, and `--dump FILE` writes one from any host. The viewer
re-reads the file when it changes, so regenerating it with the viewer open is
a hot reload, and a half-written file shows the last good scene.

A scene file is a picture, not a program: the router hit-tests it, but there
is no model for an intent to land in. Use it for a scene generated by
something that is not a Rust binary, or to inspect a dump.
`cargo run -p fairlightui-view --example show scene.flui` prints its display
list as text.

## 8. Plugin windows and web pages

`fairlightui-baseview` hosts the same apps in a window the program does not
own: the child a CLAP host hands an editor. `fairlightui-web` hosts them in
a page's `<canvas>`. Every host shares `fairlightui-host`, which has no
window library: the `App` trait, the `Front` that builds an app's scenes on
a thread of its own only when something they are built from changed and
routes input to it, the scheduling of frames an app asks for, the animator
and the glyph atlas. The web page, with no threads, uses the `Editor`,
which does the same on one. What differs is the window around it.

What the system says of its reader -- the text size -- each host asks
through `fairlightui-system`, behind a `system` feature on by default: an
app that will not follow it turns the feature off and builds none of the
platforms' ways of asking.

| | `fairlightui-desktop` | `fairlightui-baseview` | `fairlightui-web` |
| --- | --- | --- | --- |
| window | owned, with winit's event loop | a child of `parent`, or its own, driven by baseview's callbacks | a canvas the page owns, driven by animation frames |
| a frame asked for by time | the build thread's timer, then a user event | the build thread's timer, then a `WindowWaker` | a timer, then an animation frame |
| `scheme` | the window system's, or `--scheme`, or the sidebar's | `Options::with_scheme`, dark by default: neither CLAP nor baseview reports one | the page's `prefers-color-scheme`, or what the page fixes |
| `text_scale` | `--text-scale`, or `FAIRLIGHTUI_TEXT_SCALE`, or the system's text size, asked again whenever the window gets the focus back; a PNG is one without the flag | one: a plugin is a guest in a host that may want its own size | the page's root font size against 16 pixels |
| `title` | the window's | unused: `Options::with_title`, which a parented window does not show | unused |
| `wake` | asked, so a still document costs a file's timestamp | asked | asked |
| `notices` | stderr; `--check` fails on a fault | `Options::with_log`, stderr by default | the browser's console |
| graphics backends | all of them | the primary one only, since tearing down EGL broke the host's Wayland connection | WebGPU, or WebGL2 where there is none |
| HDR | queried and followed | SDR always | SDR always |
| flags, sidebar, pan and zoom | yes | no | no |

```rust
let window = fairlightui_baseview::open(
    Some(parent),
    fairlightui_baseview::Options::new(480.0, 320.0).with_natural(Size::new(240.0, 160.0)),
    Editor,
)?;
```

`open` takes an app that is `Send`, since it is moved to the thread its
scenes are built on. `open_with` takes a closure that makes the app there
instead, for one that is not, such as a `DocumentApp`:

```rust
let window = fairlightui_baseview::open_with(Some(parent), options, move |_| {
    DocumentApp::open(&path).expect("checked before the window opened")
})?;
```

`Options::new` is in physical pixels, as a CLAP host answers
`gui.get_size`. `with_title`, `with_scheme`, `with_scale`, `with_log`,
`with_frames` and `with_capture` are the rest. As in the viewer, a scene is
built only when input produced an intent or moved the hover or press, or
`next_frame` asks; an expose, a resize, or a transition on its way, which
draws at every refresh until it arrives, draws the scene already built. State changed on the host's side
is sent on the `Link` `open_with`'s maker is given, which builds a frame for
it, as above; `Window::request_poll` asks the app's `next_frame` again, for
state it reads for itself. A meter fed by the audio thread reads a
`fairlightui-rt` snapshot, since a send from the audio thread is not safe:
`next_frame` answers `After(FEED_POLL)` and `wake` whether the snapshot is
fresh, so a meter standing still builds nothing.

`crates/fairlightui-baseview/examples/meter.rs` hosts `meter.fui` this way;
`just meter` opens it, `just meter --parented` nests it in another window as
a DAW does, and `cargo run -p fairlightui-baseview --example png -- meter.png`
renders it with no display.

In a page, an app of your own is a module of your own, built for
`wasm32-unknown-unknown`, that calls `start`:

```rust
let running = fairlightui_web::start(canvas, Editor, None).await?;
running.forget();
```

`start` is async, since a browser hands out a GPU only through promises.
The last argument fixes the scheme, or with `None` follows the page. The
`Running` it returns stops the app when dropped; `forget` keeps it for the
page's life. A document alone needs no Rust: `fairlightui-web`'s own module
has `openDocument`, which is what the website's demos are. A document
reaches a page as a `Bundle` of its files rather than a path, since a page
has no file system to read its `use`s from. See [the web host](web.md).

## 9. The examples in the tree

In `crates/fairlightui-view/examples/`, each a document and the Rust behind
it. Each opens with `cargo run -p fairlightui-view --example NAME` (`--release`
for the heavy ones), and the variables set the starting state so `--png` can
capture any of it without a display. Every one's documents reload on save
and keep their state.

| example | Rust does | shows | starting state |
| --- | --- | --- | --- |
| `showcase` | writes a 2048-sample waveform into `series` and `wave` | every capability, on five pages: shapes, surface, layout, controls, the rig; a SHADING row switching each layer of the chain | `SHOWCASE_PAGE=2`, `SHOWCASE_LAYERS=100000` |
| `finish` | replaces the `edited` material each frame from the sliders | one finish on every kind of surface, and every field of it on a slider; PRINT FINISH writes the `.fui` | `FINISH_PAGE=0..5`, `FINISH_PRESET=brushed` |
| `typography` | measures the paragraph the document drew and writes its line count and widths back | faces, weight, shaping, wrapping, text as a surface | `TYPO_PAGE`, `TYPO_WEIGHT`, `TYPO_WIDTH`, `TYPO_ALIGN`, `TYPO_LINES` |
| `glyphs` | lists the icon and emoji libraries a page at a time | every Lucide icon and Twemoji emoji, at sizes and in finishes | `GLYPHS_TAB=emoji`, `GLYPHS_PAGE`, `GLYPHS_PICK=rocket` or `1f680`, `GLYPHS_FINISH` |
| `mixer` | a stand-in audio thread, told the faders on a ring and publishing levels to a snapshot the document listens to | four strips and a master bus, meters driven by the model | none |
| `nonogram` | a controller behind `board.fui`: puzzle generation and solving | controllers talking through slots | `NONOGRAM_SEED=7`, `NONOGRAM_SIZE=5`, `NONOGRAM_LEVEL=hard`, `NONOGRAM_PICTURE=pipes` |

Documents with no Rust behind them open in the viewer as they are:

| document | what |
| --- | --- |
| `crates/fairlightui-lang/examples/compressor.fui` | a compressor front panel |
| `crates/fairlightui-lang/examples/swatches.fui` | the materials and lighting sheet |
| `swatches/library.fui` | every `uilib` component, and the prelude |
| `swatches/controls.fui` | buttons and switches under a rig written out in full |
| `swatches/elevation.fui` | plates raised and sunk |
| `swatches/cylinders.fui` | cylinders on both axes, every corner, rim angles |
| `swatches/edges.fui` | edge profiles: shapes, meeting angles, per side, corners, sunk |
| `swatches/carve.fui` | one shape carved out of another, following what it is carved by |
| `swatches/motion.fui` | transitions; AUTO flips them every two seconds |
| `swatches/mobile.fui` | a phone's screen in dp that fills the window, one column upright and two on its side, finger-sized, a section per missing mobile feature; the Android test app |
| `swatches/appear.fui` | things arriving and leaving, a cell per case |
| `uilib/knob.fui`, any component | one component alone |

`motion.fui` and `appear.fui` have to be watched: `--png` draws the first
frame only.

The rest are measurements, each with its reasoning in its header and meant
for `--release`:

| example | measures |
| --- | --- |
| `fairlightui-desktop --example bench` | a frame of the compressor on the CPU |
| `fairlightui-view --example scale` | a growing grid of `uilib/slider.fui` |
| `fairlightui-view --example stages` | which stage of a frame the time goes to |
| `fairlightui-view --example tiles` | a 1920x1080 tile grid, as nodes and as a document |
| `fairlightui-view --example motion_cost` | a transition's frames on the GPU, offscreen |
| `fairlightui-gpu --example target_cost` | a frame, split between what is drawn and its size |
| `fairlightui-gpu --example stage_cost` | a frame's fixed cost, a stage at a time |
| `fairlightui-gpu --example stroke_cost` | a many-segment stroked path, against the alternatives |

## 10. Reference

| item | what |
| --- | --- |
| `fairlightui_host::App` | the trait (§2), re-exported by every host |
| `fairlightui_host::{Front, Editor, Pane}` | what a host runs an app through: input, building, scheduling, the animator and glyphs; `Front` builds on a thread of its own |
| `fairlightui_host::layout::{Anchor, Dock, Edge, canvas}` | where each scene goes in a window that shows several (§3.1) |
| `fairlightui_host::layers::{Layers, Layer, Target, route, Drawing}` | apps over the one a window shows: placed, hit-tested, drawn and routed to (§3.1) |
| `fairlightui_host::hold::{Hold, PATIENCE}` | the fences a frame is held for, and how long (§3.1) |
| `fairlightui_host::{Message, Link, Rewriter, Capture, Watched, Clicked, Fence}` | apps reaching each other by capabilities, and frames held for their answers (§3.1) |
| `fairlightui_view::run(make)` | parse this process's arguments and host the app `make` makes |
| `fairlightui_view::run_with(args, make)` | the same, arguments already parsed |
| `fairlightui_view::Args::parse(prelude)` | parse, printing `prelude` and every flag on `--help` |
| `fairlightui_view::Args::parse_from(iter, prelude)` | parse a list, `Err` on a bad flag |
| `fairlightui_view::help()` | every flag's help text: the viewer's, then the host's |
| `fairlightui_desktop::run_dressed(args, make, dress)` | host the app dressed with `Dress`: the chrome around it, and how a scene is lit where there is none |
| `fairlightui_host::document::DocumentView` | a document drawn as one view of an app: reloaded when saved, and its last scene kept while nothing it is built from changed; `DocumentApp` is the `App` around one |
| `fairlightui_host::chrome::Chrome` | what a host draws around its app, and the say it has in where the app's scene goes |
| `fairlightui_view::caps()` | what `--caps` prints |
| `fairlightui_view::SceneFile::open(path)` | an `App` that is a `.flui` |
| `fairlightui_host::document::DocumentApp::open(path)` | an `App` that is a `.fui`, reloaded on save; the `document` feature, re-exported as `fairlightui_view::document` |
| `fairlightui_host::document::DocumentApp::new(doc)` | the same, for a `Document` already read, from a `Bundle` or anywhere |
| `fairlightui_web::start(canvas, app, scheme)` | host `app` in a canvas (§8) |
| `fairlightui_lang::{Bundle, Disk, Files}` | where a document's files are read from |
| `fairlightui_host::document::check(path, mode)` | what `--check` says about a `.fui`, loaded in `mode`, empty when fine |
| `fairlightui_view::{Scene, Scheme, Notice, NextFrame}` | re-exported from io and core |
| `fairlightui_lang::{Document, Hosted, Notice, Controller, Scope, Value}` | a document, and Rust behind it (§4, §5) |
| `fairlightui_test::{Audit, assert_snapshot!}` | checks on a display list (§6) |
| `fairlightui_baseview::{Options, open, open_with}` | a plugin window (§8) |
| `fairlightui_rt::{snapshot, events, resources, Bell, Courier, Feed}` | wait-free channels to and from an audio thread (§5, [the real-time channels](rt.md)) |
| `fairlightui_host::document::DocumentApp::listening(feed)` | offer the controllers what an audio thread publishes, looked for every `FEED_POLL` |

Every host built on `run` takes these flags:

| flag | what |
| --- | --- |
| `--png FILE` | render one frame, write a PNG, exit; no display needed |
| `--dump FILE` | write the scene as a `.flui`, exit |
| `--check` | build a first frame in each scheme, say what is wrong, exit non-zero if anything is |
| `--complete` | with `--check` on a `.fui` in `fairlightui-view`, refuse any expression whose type cannot be worked out at load, and anything that would be repaired; parsed and unused elsewhere |
| `--caps` | report the graphics adapters, exit |
| `--zoom N` | open at N times the natural size; the starting zoom with the sidebar |
| `--size WxH` | open at exactly this size |
| `--pixels` | draw at 1:1 and enlarge nearest-neighbour |
| `--frames N` | exit cleanly after N frames |
| `--inspector`, `--no-inspector` | the sidebar on or off; on for `fairlightui-view`, off for every other host |
| `--ui-scale N` | the sidebar's size, on top of the display's scaling |
| `--layers MASK` | the six shading switches: `100000` is the key light alone |
| `--rig K=V,...` | rig fields by their `lighting` names: `key_elevation=12deg` |
| `--view lit\|height` | the picture, or the elevation field it is lit from |
| `--scheme light\|dark` | override the system; a PNG or dump is dark without it |
| `--text-scale N` | what `text_scale` reads, the reader's text size; default `FAIRLIGHTUI_TEXT_SCALE`, or one |
| `--sdr` | present in SDR whatever the display offers |
| `--gamma N` | scene-to-display exponent; 1 changes nothing |
| `--display SPEC` | open on a monitor by index or name; `list` or `?` lists them |
| `--timing` | where the frames' time went, every two seconds |

A flag missing its value, or a flag that does not exist, is refused rather
than skipped.

| variable | what |
| --- | --- |
| `FAIRLIGHTUI_DISPLAY` | default for `--display` |
| `FAIRLIGHTUI_UI_SCALE` | default for `--ui-scale` |
| `UPDATE_SNAPSHOTS=1` | rewrite snapshots rather than compare |
