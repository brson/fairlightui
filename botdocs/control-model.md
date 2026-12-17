# What a control is, and what a gesture does

A design note: how the language says what a control is and what pressing,
dragging or typing into it does, where that was confusing, and a shape that
would take interactions it does not have yet. The first part of that shape
is built: a control's `role` says what kind it is, and decides what it
does (see "Done so far"). The rest is for when an interaction we want does
not fit, so it is designed against that case rather than invented first.

## How it works now

A control is a box with `bind`, which names a model slot the control shows
and changes, or `says`, a word it says when pressed. Its `role` says what
kind of control it is, and decides what it does:

| `role` | it is | a press or drag writes | written with |
| --- | --- | --- | --- |
| `button`, `list_item` | pressed | its `value`, its `alt_value` on a right click, or nothing, saying its word | `value` or `says`, and `alt_value` |
| `checkbox` | toggled | the opposite of what its true-or-false slot holds | nothing more |
| `slider`, `knob` | dragged | a number from 0 to 1 | nothing more; `travel`, `wheel`, `steps` |

A `field` is a text box by being a `field`, and takes no role. A role on a
box that is no control only names it, so a read-only knob is a `role =
knob` with no `bind`.

## How it worked

Before the role decided, the kind of control was not said anywhere: it was
inferred from what else was written beside `bind`.

| beside `bind` | the control | a gesture wrote |
| --- | --- | --- |
| nothing | a slider or knob | a drag, the wheel or a key: a number, 0 to 1 |
| `value` | a button | a click: `value` |
| `value = not model.x` | a toggle | a click: the other bool |
| several boxes on one slot, a `value` each | a tab row | a click: that box's `value` |
| `alt_value` | -- | a right click: `alt_value` |
| on a `field` | a text box | typing: the text |
| `bind = model.cells[i]` | any of these, on one element of a list | as above |
| `says` instead of `bind` | a button that holds nothing | nothing; the controller hears the word |

`role` decided none of this. It was what a screen reader would be told,
once there is one to tell -- no host maps roles to AccessKit or ARIA yet --
and what the audit harness (`fairlightui-test`'s `audit`) sizes by: a
minimum height for a `button`, a diameter for a `knob`, a side for a
`slider`. Nothing checked it against the control: a box with `role =
slider` and a `value` was a button announced as a slider.

That independence is on purpose. The core's
`the_role_does_not_decide_how_a_control_is_driven` drives a `Slider` that
drags as a knob does and a `Knob` that drags as a slider does, each moved by
what it declared -- its `Actions` and its `Control`, the travel and the
wheel -- and not by what it is called. A knob and a slider differ in how a
drag feels, which is no business of what a screen reader says.

Under the language, adding an interaction touches four layers:

1. **The router** (`fairlightui-core`) turns input into an `Action`:
   `Begin`, `SetValue { normalized }`, `End`, `Cancel`, `Activate`,
   `AltActivate`, `StrokeOver`, `SetText`.
2. **The semantics** (`build::semantics_of`) say which actions a control
   takes, `ACTIVATE` or `ADJUSTABLE`, inferred from whether it has a payload.
3. **`Document::apply`** turns the action into an effect: writes the payload,
   the number or the text, or nothing for `says`.
4. **The controller** hears it in `Controller::apply`, and tells its controls
   apart by `Scope::bound` (the slot) or `Scope::says` (the word).

So a new interaction is a new `Action`, a new capability, a new combination
of properties for the language to infer it from, and a new rule for what it
writes. Each is one more meaning `bind` takes on from its neighbours.

## Two kinds of press

A button with `bind` sets state: what it writes outlives the press, is in
the model for anything to read, and lights the button while it holds. That
is a choice in a tab row, a switch, or a button that sets something to a
value.

A button with `says` is an event: UNDO, FIT, PRINT. It leaves nothing
behind; it looks pressed while held and is heard at every press. Before
`says` (commit `15cec0c`) an event had to be spelled as state: a word
written to a slot and cleared, as Grid Game's `command` was; a word written
to a slot nothing read, as the inspector's `act` was once `Scope::bound`
made every press heard; or a count, `value = model.go + 1`, so each press
changed something.

## What extends, and what does not

Extends:

- **More kinds of state.** A selection, a scroll position, a row expanded:
  each is a value, which `bind` already holds and anything can read.
- **Routing.** An intent goes to the controller of the innermost controlled
  instance its control is in, whatever the intent is.
- **More triggers of a fixed word.** A double click, a long press, a key on
  a focused control: each is another `Activate`, and a fixed word per
  trigger is `says` again, as `alt_value` is beside `value`.

Does not:

- **More than one number.** `SetValue` carries one `f32` and `bind` names
  one slot. An XY pad, a colour picker or a range with two thumbs needs a
  pair, which neither carries.
- **An event with data.** `says` is a word fixed when the frame is built. A
  drop needs what was dragged and where it landed, a swipe its direction, a
  pen its pressure: what only the gesture knows.
- **A gesture across controls.** `StrokeOver` is one such case, a paint
  stroke over a grid. Reordering a list by dragging, or dragging from one
  panel to another, has no general form.
- **Gestures other than the pointer's.** Pinch, rotate and multi-touch have
  no actions in the router.

## How other toolkits do it

From what is known of them rather than checked against their current
documentation; the shapes below have been stable for years.

**State and events are two things everywhere.** Before `says` the language
had only the first column, which is why an event had to be spelled as state.

| | two-way state, as `bind` | an event, as `says` |
| --- | --- | --- |
| SwiftUI | `Toggle(isOn: $muted)`, `Slider(value: $volume)`: a `Binding<T>` | `Button("Undo") { undo() }`: a closure |
| Slint | `Slider { value <=> root.volume; }`: a two-way binding | `clicked => { root.undo(); }`: a callback |
| QML | `Slider { value: volume; onMoved: volume = value }` | `Button { onClicked: undo() }`: a signal |
| React, the web | a controlled `value` and `onChange` | `onClick` |

**The kind of control is named, not inferred.** SwiftUI's `Button`,
`Toggle`, `Slider`, `TextField` and `Picker`, Slint's and QML's widgets and
Flutter's are each a type, and the type decides what it can be bound to: a
`Toggle` takes a `Binding<Bool>`, and a `Slider` has no payload to take.
uilib reads that way -- `lib_button`, `lib_toggle`, `lib_slider` -- but
the box under it infers its kind. Where the others build a control of their
own, the primitive says what it *hears* rather than what it *writes*:
Slint's `TouchArea` has `clicked` and `moved` and the pointer's state, and
the component makes of them what it will, as Flutter's `GestureDetector`
and the web's handlers on a `div` do. A fairlightui box says the outcome --
a click writes 2 to `tab` -- which needs no code for a tab row, and is why
each new interaction is a new inference.

**Text entry is its own primitive everywhere.** Slint's `TextInput`,
Flutter's `EditableText`, the web's `<input>`, SwiftUI's and QML's
`TextField`: focus, the IME, the caret and the selection need the engine,
and no toolkit builds them from a generic box. `field` is the same, and is
the one control here whose kind is stated by what it is. Its rules all key
on the element's name; the router knows it by the `TextField` its semantics
carry, and the `text_field` role is only what it is called. A `role`
written on a `field` is taken and ignored, even by a complete check.

**Roles are as the web's.** `role="button"` on a `div` makes nothing
clickable or focusable, and a role that disagrees with the behaviour is
among the commonest accessibility bugs, which linters such as axe check
for. Slint is closer still: an `accessible-role` the standard widgets set,
and a control built on a `TouchArea` must set for itself. SwiftUI takes the
trait from the control's type, changed by modifiers, so a built-in control
cannot get it wrong. The core's test keeping role from behaviour is Slint's
and the web's choice; what is missing is SwiftUI's guarantee that the two
agree.

**Where the logic lives: Slint is the nearest.** A document holds no code,
so an event can only be a name the Rust makes something of. Slint splits
markup from Rust the same way, and its events are declared callbacks:

```slint
export component App {
    callback undo();
    callback open(int);
    Button { text: "UNDO"; clicked => { root.undo(); } }
}
```
```rust
ui.on_undo(|| { /* ... */ });
ui.on_open(|i| { /* ... */ });
```

Against `says` as it first was, a bare string, that is declared, so a
misspelling is refused at compile time -- a misspelled word reached a
controller's `match` and panicked; it is typed and carries arguments, which
is the gap above; and each event is its own handler, rather than strings
matched in one `apply`. The first two are built here now: see "Done so
far".

## A shape that would

Two things stated rather than inferred:

- **What the control is, by `role`.** Built: see "Done so far". The role
  decides what it does, and the checker holds the rest to it: a `slider`
  may have `travel` and refuses `value`, a `checkbox` flips a bool slot and
  needs no `not model.x`, a `button` needs something to do. Which gestures
  the router sends it still follows from its `Actions`, which the kind
  decides.
- **What each gesture does, by a property per gesture.** An effect is
  either a write, for state, or a word, for an event; and a word may carry
  arguments, including what the gesture knows.

```fui
stack {
  id = (item, i); role = list_item
  on_press = select(model.selected, i)       // state: write a slot
  on_double = say("open", i)                 // an event, with data
  on_drop = say("move", dropped, i)          // data only the gesture has
}

stack { id = vol; role = slider; on_drag = set(model.volume) }
stack { id = undo; role = button; on_press = say("undo") }
```

This keeps what the core's test protects. The role would say the kind of
control -- one that is pressed, toggled, adjusted or typed into -- and so
which gestures reach it, which is what a screen reader needs too; how an
adjusted one feels under a drag stays with `travel` and `wheel`, so a
`knob` dragged sideways is still a knob. A role that names no kind --
`group`, `label`, `list`, `scroll_area` -- takes no gesture, and a control
that needs one says which kind it is.

`bind` and `says` become two of the effects rather than two grammars, a new
gesture is a new `on_` name rather than a new inference, and an event's
arguments come to the controller as a `Value` list beside the word.

**Events declared, as Slint's callbacks are.** A component's file already
declares every slot its controller touches; its events would be declared
the same way, beside the model:

```fui
events { undo(); open(int); move(int, int) }

lib_button { id = undo; says = undo(); label = "UNDO" }
stack { id = (item, i); role = list_item; on_double = open(i) }
```

Then an event that is not declared, or an argument of the wrong type, is
refused at load like a misspelled slot. Built, on `says` as it was, without
the rest of this shape: see "Done so far". A controller takes an event by
its name and its arguments, `Event { name, args }`, matched in `apply`; a
typed handler per event, as Slint's `on_undo`, is not built.

What to keep from fairlightui is the declarative payload: a tab row is three
boxes writing three values, with no code, where SwiftUI needs a `Picker`
and Slint a callback.

What is open:

- **The gesture's own values.** `dropped` above is a name the gesture binds
  for its effect's expression to read. Which names each gesture binds, and
  how the checker types them, is the core of the design.
- **What lights a stateful control.** Today a button is lit while its slot
  holds its `value`; with `on_press = select(..)` that has to be said from
  the effect, or by `active`.
- **Strokes.** `strokable` repeats a press along a row. It would be a
  gesture of its own, `on_stroke`, or a property of `on_press`.
- **The router.** Gestures across controls and from more than one pointer
  need the router to say where a drag ends and what it is over, which it
  does not now.

## What it would cost

- The parser, the checker, the evaluator and `Binding`, and the router's
  `Action` for each gesture added.
- The formal model in `formal/` does not model controls -- it has
  expressions and their types, and no `bind` -- so it needs nothing unless
  an effect's arguments become expressions it should type.
- Every bound control: uilib's components, the inspector's pages, the
  examples, the swatches, and logicgame's two documents. Most already carry
  a `role` that agrees with what they do.
- The language reference and primer, whose tables of `bind` combinations
  this replaces.

## Done so far

1. **The role says the kind, checked** (`c193797`). A box with `bind` or
   `says` must have a role, and the role must agree with what the box
   writes. A `field` refuses a `role`, being a `text_field` already. The
   kind was still inferred, and the role held to it.
2. **The role decides.** `build::Kind` is pressed, toggled or dragged, by
   the role, and `build::kind_for` holds what else a box is written with
   to it, for the checker at load and `bind_of` at the frame. A `checkbox`
   flips its true-or-false slot with no `value = not model.x`: its binding
   `toggles`, and `Document::apply` writes the opposite of what the slot
   holds at the press, so two presses with no frame between are two
   flips. `lib_toggle` is a `checkbox` of its own now rather than a
   `lib_switch` writing `not` its slot, drawn by the face it shares with
   the switch, `switch_face.fui`; its control is `hit`. A `button` may
   still write `value = not model.x`, which is a button that writes what
   its slot does not hold, as `lib_button` toggles in the mixer and the
   nonogram do.

3. **Events declared.** A file declares what its controls may say,
   `events { undo(); level(int) }`, and a control says one as a call,
   `says = level(i)`, which is a tagged value as `bevel(2px)` is, so the
   type system needed nothing new. The checker refuses a call to an event
   the file does not declare, one carrying the wrong number or type of
   values, and a string in `says`. An event given to a component whose
   control says one of its props -- `lib_button`'s generic `says: E` -- is
   checked against the caller's events: `Component::said` records which
   props flow to a box's `says`, through components that pass them on, as
   the generics walk already records what flows to `bind` and `value`. The
   controller gets an `Event`, its name and its arguments. Grid Game's
   `level {i}`, `less {i}` and `more {i}`, numbers spliced into strings and
   split apart in Rust, are `level(i)`, `less(i)` and `more(i)`.

   What is not checked: that an event is declared by the file whose
   controller hears it, which is a runtime matter -- events are declared by
   the file that writes the call, which in every document here is the one
   whose controller hears it; at a frame, only that `says` is an event and
   not a string; and that the Rust answers every event declared, which the
   inspector still has a test for, reading its `events` blocks.

A new kind of control is a new role now, rather than a new combination of
properties. Next, when an interaction needs it, are the effects per
gesture below, and events whose arguments come from the gesture.

## When to do the rest

When an interaction we want does not fit. The first good cases:

- **Dragging a line of the inspector's tree to reorder it**, which needs a
  gesture across controls and an event with where it landed.
- **An XY pad in the mixer**, which needs a control that writes two numbers.

Either would show which gesture names are needed and what they bind, which
is what this note cannot settle without one.
