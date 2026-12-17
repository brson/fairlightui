# What a control is, and what a gesture does

A design note, written before it is needed: how the language says what a
control is and what pressing, dragging or typing into it does, where that
is confusing now, and a shape that would take interactions it does not have
yet. Nothing here is built. It is for when an interaction we want does not
fit, so the fix is designed against that case rather than invented first.

## How it works now

A control is an element with `bind`, which names a model slot the control
shows and changes. What kind of control it is is not said anywhere: it is
inferred from what else is written beside `bind`.

| beside `bind` | the control | a gesture writes |
| --- | --- | --- |
| nothing | a slider or knob | a drag, the wheel or a key: a number, 0 to 1 |
| `value` | a button | a click: `value` |
| `value = not model.x` | a toggle | a click: the other bool |
| several boxes on one slot, a `value` each | a tab row | a click: that box's `value` |
| `alt_value` | -- | a right click: `alt_value` |
| on a `field` | a text box | typing: the text |
| `bind = model.cells[i]` | any of these, on one element of a list | as above |
| `says` instead of `bind` | a button that holds nothing | nothing; the controller hears the word |

`role` decides none of this. It is what a screen reader would be told, once
there is one to tell -- no host maps roles to AccessKit or ARIA yet -- and
what the audit harness (`fairlightui-test`'s `audit`) sizes by: a minimum
height for a `button`, a diameter for a `knob`, a side for a `slider`. That
is the only place a role changes an outcome. Nothing checks it against the
control: a box with `role = slider` and a `value` is a button announced as
a slider.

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

## A shape that would

Two things stated rather than inferred:

- **What the control is, by `role`.** The role decides which gestures the
  router sends it, and the checker holds the rest to it: a `slider` may have
  `travel` and refuses `value`, a `checkbox` flips a bool slot and needs no
  `not model.x`, a `button` needs something to do.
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
- The formal model in `formal/`, where it says what a control's slot holds.
- Every bound control: uilib's components, the inspector's pages, the
  examples, the swatches, and logicgame's two documents. Most already carry
  a `role` that agrees with what they do.
- The language reference and primer, whose tables of `bind` combinations
  this replaces.

## When to do it

When an interaction we want does not fit. The first good cases:

- **Dragging a line of the inspector's tree to reorder it**, which needs a
  gesture across controls and an event with where it landed.
- **An XY pad in the mixer**, which needs a control that writes two numbers.

Either would show which gesture names are needed and what they bind, which
is what this note cannot settle without one.
