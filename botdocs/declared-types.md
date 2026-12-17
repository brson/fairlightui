# Declared types at the boundary: a design note

Every prop and model slot says its type; whole numbers are a type of their
own, `int`, held as an `i64`; and a selector's parameters are generic
because they say so, not because of how the body happens to use them.
Written December 2026, after the overflow review found counts and indexes
made from `f32` by casting (see [Issues](issues.md#numbers-became-counts-and-indexes-by-casting)).

## Contents

- [Where things stand](#where-things-stand)
- [What is wrong with it](#what-is-wrong-with-it)
- [Precedents](#precedents)
- [The design](#the-design)
- [Order of work](#order-of-work)
- [What it does for the formal model](#what-it-does-for-the-formal-model)

## Where things stand

A component's interface is its `props` and its `model`. Each may say its
type, `align: start | center | end = center`, and almost none do: of the 111
props and slots in `uilib/` and `swatches/`, 3 say one. The rest take their
default's type, widened so a caller may give another string or word.

Every number is a `Value::Num(f32, Unit)`. A whole number is a number that
happens to have no fraction, and the places that need one -- an index,
`fill`'s count, a `for`'s range, an `id`'s index, a seed, `fixed`'s places --
each check at run time, or did not until December.

A parameter is **generic** when every use the body makes of it is opaque --
written by a control, compared, interpolated -- and the parameters used
together share a type (`check::generics`). That is what lets one
`uilib/button.fui` select a tab, an integer, or a bool, and
`uilib/switch.fui` a command string.

## What is wrong with it

- **A default is not a declaration.** `gain = 0` and `tab = 0` are the same
  text and mean different things: the first is a level a slider writes
  `0.37` into, the second an index. Of the 41 props and slots that start as
  a bare number, about half are whole numbers by intent (`tab`, `index`,
  `depth`, `count`, `picked`, `taps`) and half are not (`gain`, `split`,
  `level`); `steps` is `0` in one file and `0.5` in another, meaning
  different things.
- **Whole numbers are not checked.** `xs[i / 2]` is found when it runs, if
  the frame that runs it is one anyone sees. The checker cannot say "this is
  an index" because it has no type for one.
- **Genericity is inferred from use**, so it changes when the body does. A
  component's author who adds `value + 1` to a label makes every caller who
  passed a bool wrong, and the error is at the callers.
- **The commonest generic use is a misuse.** Sixteen call sites of
  `lib_switch` are toggles: `value = not model.a; active = model.a`. The
  value is computed from the slot it writes, and `active` is overridden
  because `slot == value` is never true of a toggle. That is another control
  wearing a selector's interface.

## Precedents

- **Typst** separates `int` from `float` beside `length`, `angle` and
  `ratio`; a range and an array index take `int`, and `int / int` is a
  `float`.
- **Slint** has `int` and `float` beside `length`, `duration` and `angle`,
  and every property declares its type. It has no generics: a selector
  holds an `int` or a `string`.
- **QML** declares `int` and `real` properties separately, though the
  JavaScript beneath has one number.
- **CSS**'s grammar separates `<integer>` from `<number>`: `z-index`,
  `order`, grid lines.
- **Lua** had one number type until 5.3 added an integer subtype, for
  exactly this: indexes, and precision past 2^53. **JavaScript** still has
  one, and even it does not truncate: `a[1.5]` and `a[-1]` are `undefined`.
- **SwiftUI**'s `Picker` is generic, `selection: Binding<T>` and `.tag(T)`:
  a selector over any type, which is what the button is.
- **WGSL** and **HLSL** separate `f32`, `i32` and `u32`, and convert only
  when told.

The languages nearest this one declare property types and separate whole
numbers; the ones with one number type are the cautionary tales.

## The design

### Every prop and slot says its type

```fui
props {
  label: str = "OK"
  steps: int = 0
  range: range = { lo = 0, hi = 1 }
  marks: [{ text: str, at: number }] = []
}

model {
  gain: number = 0
  tab: int = 0
  open: bool = false
}
```

**Mandatory, and recoverable** (until step 5 below made it a parse error in
every load). A prop or slot with no type is a mistake at
*value* scope: said as a warning in a lenient load, refused in a strict or
complete one. Recovery is what happens today: the type is the default's,
widened -- an `int` default to `number`, so `gain = 0` still takes a
slider's `0.37` -- and an undeclared parameter used only opaquely is still
inferred generic. The diagnostic says what the default would make it, and
asks:

```text
Warning: `tab` says no type
   ,-[ t.fui:2:3 ]
 2 |   tab = 0
   |   ^^^
   | Help: `tab: int = 0` if it counts or selects, `tab: number = 0` if it measures
```

Only the boundary declares. A `let`, a palette entry, the theme and `defs`
are the file's own, and their types are worked out as now.

### The types a declaration can say

What it can say now, plus three:

| type | what it is |
| --- | --- |
| `int` | a whole number, `i64` |
| `word` | any word, which one not fixed: what a setting a caller chooses is |
| `name(T, …)` | a tagged value: `bevel(px)`, `vertical(px)`, `spring(ms, number)` |
| `T`, any name starting with a capital | a type variable, below |

`word` and tagged types exist so that every default the checked-in props
have can be written as a type; nothing is left that only inference can say.

### `int`

- **Values.** `Value::Int(i64)`. The host API gains `Value::int`.
- **Literals.** Digits with no point, no exponent and no unit are an `int`:
  `0`, `3`, `-1`. `1.0`, `1e3` and `10px` are numbers.
- **Arithmetic.** `+`, `-`, `*` and unary `-` on two `int`s are an `int`,
  and overflow is an error, not a wrap. `/` is a `number`, always: `7 / 2`
  is `3.5`, as in Typst and Python. An `int` with a `number` is a `number`;
  an `int` with a unit is that unit, `i * 20px`.
- **Widening.** An `int` goes wherever a bare `number` goes -- a property, a
  `number` slot, a function's argument -- and is not converted there: a
  `number` is any number with no unit, whole or not. A `number` where an
  `int` must go could be whole, so a normal check takes it and the frame
  holds it to being one, and a complete check refuses it; `floor` and
  `round` make one, and are `int`. Comparisons and `==` compare across the
  two: `1 == 1.0`.
- **Where an `int` must go**: an index, `fill`'s count, an `id`'s index, a
  `seed`, `steps`, `lines`, and `fixed`'s and `signed`'s places and width.
  The checker refuses a number in a unit there at load, and a `number` in
  a complete load; the run-time checks hold the rest. A `for`'s count, `a .. b`, is held to whole
  bounds when it runs, since its ends may be any number, and its variable,
  and a `for`'s index, are `int`.
- **Functions.** `floor` and `round` of a bare number are `int`. `min`,
  `max`, `abs` and `clamp` of `int`s are `int`; of anything else, `number`.

### Type variables

A selector is polymorphic by nature, and the button stays generic, but by
declaration:

```fui
props {
  label: str = "OK"
  value: T = 1
  active: bool = model.slot == value
}

model {
  slot: T = 0
}
```

Parameters that name one variable are a group and hold one type. An
instance's group takes the type of the first one it is given, and one given
none takes its default's, so the button opened on its own is still a
whole-number selector. Inside, a variable's parameters are opaque: written
by a control, compared, interpolated, and nothing else. Any other use is an
error at the use, in the component, rather than at its callers.

A variable is scoped to its file's interface. There are no bounds and no
variables anywhere else; that is all a selector needs.

### A toggle

`uilib/toggle.fui` takes `slot: bool` and a `label`, flips the slot on a
press, and is lit while it is true. The sixteen `value = not model.a;
active = model.a` call sites become `lib_toggle { slot = model.a }`. The
switch and the button stay selectors.

## Order of work

Each step leaves the suite passing and is committed alone.

1. **`int`.** `Value::Int(i64)`, `Ty::Int`, the literal rule, arithmetic,
   widening, the functions, and the places that require one; the Lean
   model's `Ty` and `Value` gain it, and its proofs and oracle follow. An
   inferred default stays `number` (the recovery rule), so only documents
   that index or count with an undeclared slot change, and they say `int`.
   Done.
2. **`word`, tagged types and type variables** in declarations, with the
   generic groups taken from the variables where they are written. Done: a
   tagged type matches by name, which it did not before, since any tagged
   value fitted any.
3. **`uilib/toggle.fui`**, and the toggles moved to it. Done: it wraps the
   switch rather than copying its look, so its control is `switch/hit`.
   (Later its own `checkbox`, sharing the switch's face, `switch_face.fui`,
   so its control is `hit`: see [the control model](control-model.md).)
   Sixteen swatch call sites and three in the viewer moved; the primer's
   two examples were switches that could only ever be turned on, and are
   toggles now.
4. **Declarations made mandatory**, and every document, test source,
   example in the docs and the generator's output given its types. Done.
   A prop or slot with no type says so (`check::untyped`), with help naming
   the type its default makes it. `id` joined the type names, for a slot
   holding `cell[i]`; it left them when an indexed id became a tuple,
   `(cell, i)`, of type `(word, int)`. The highlighter and the emacs mode show a
   declaration's name as a property and leave its type alone, where they
   took the type's last word for the property.
5. **No recovery.** A prop or slot with no type is a parse error, in every
   load, and the AST holds its type rather than an optional one. Gone with
   the recovery: a binding typed by its default, and a group of undeclared
   parameters inferred generic from their uses. A generic parameter an
   instance does not pass still takes its default's type, worked out from
   the default alone. Done, after the formal model's proofs showed
   inferred types to be where most of what they leave out came from.

## What it does for the formal model

Stage 4 models whole expressions and their evaluation. With types declared
at the boundary, it takes each prop's and slot's type as given rather than
modelling inference from defaults; with `int`, "an index is whole" is a
theorem about the checker and not a failure at run time, leaving only
"an index is in range", which no type here says. A type variable is opaque
inside its component, which is what `Ty::Unknown` already models.
