# fairlightui — a `.fui` primer

How to write a document, from the first line to a component of your own. The
audience is someone laying out a control, not someone working on the
interpreter. The reference and the reasons the language is shaped this way
are in the [language doc](fairlightui-language.md); how a surface's colour,
material, relief and light are chosen is the
[authoring guide](fairlightui-authoring.md); putting Rust behind a document is
the [demos doc](fairlightui-demos.md).

Everything here is checked against `crates/fairlightui-lang` as built. Where a
list is closed in the code -- elements, properties, units, functions, roles,
the names a property takes -- the table here is the whole list. The examples
are written as though saved in a directory beside `uilib/`, as `swatches/` is,
and each passes `--check`.

**Contents**

- [1. Running a document](#1-running-a-document)
- [2. The shape of a document](#2-the-shape-of-a-document)
  - [What goes at the top level](#what-goes-at-the-top-level)
  - [Members](#members)
- [3. Elements](#3-elements)
  - [Which properties each element reads](#which-properties-each-element-reads)
  - [The common properties](#the-common-properties)
  - [`text`](#text)
  - [`path`](#path)
  - [`columns`](#columns)
  - [`icon`](#icon)
- [4. Values](#4-values)
  - [Units](#units)
  - [Arithmetic](#arithmetic)
  - [Operators, loosest first](#operators-loosest-first)
  - [Functions](#functions)
  - [Names bound everywhere](#names-bound-everywhere)
  - [Colour and finish, briefly](#colour-and-finish-briefly)
- [5. Layout](#5-layout)
- [6. Model, binding and controls](#6-model-binding-and-controls)
  - [Dragged: a knob by hand](#dragged-a-knob-by-hand)
  - [Clicked: buttons, tabs, toggles](#clicked-buttons-tabs-toggles)
  - [`pressed` and `hovered`](#pressed-and-hovered)
  - [Roles](#roles)
- [7. `for`, `if` and `let`](#7-for-if-and-let)
- [8. Transitions and appear](#8-transitions-and-appear)
- [9. Components](#9-components)
  - [Writing one](#writing-one)
  - [What an instance takes](#what-an-instance-takes)
  - [What travels, and what does not](#what-travels-and-what-does-not)
  - [What `uilib/` holds](#what-uilib-holds)
- [10. Checking, and what a mistake costs](#10-checking-and-what-a-mistake-costs)
  - [Nothing here stops the picture](#nothing-here-stops-the-picture)
- [11. Things that bite](#11-things-that-bite)
- [12. What the language does not have](#12-what-the-language-does-not-have)
- [13. Where the worked examples are](#13-where-the-worked-examples-are)

---

## 1. Running a document

```sh
just view mine.fui                       # a window beside the rig sidebar, reloaded on save
just view mine.fui --check               # is it fine? no window, no GPU
just view mine.fui --png /tmp/mine.png   # one frame to a file, no display
```

`just view` is `cargo run -p fairlightui-view --`. The flags a document's
author reaches for first:

| flag | |
| --- | --- |
| `--check` | load, build one frame, print every warning and error, exit non-zero if there was any |
| `--png FILE` | render one frame off-screen, write it, exit |
| `--zoom N` | open (or render) at N times the scene's size |
| `--scheme light` | draw the light scheme rather than what the window system asks for |

The rest -- the rig, the shading layers, pixels, displays, timing -- are in
the [authoring guide](fairlightui-authoring.md)'s "Seeing what you get". From
an agent session, read [running the viewer](running-the-viewer.md) first.

`--check` prints `FILE: fine` and exits 0, or prints each complaint and exits
1. A warning counts, so a file `--check` passes is one the viewer draws
exactly as written.

**The window reloads when the file, or any file it uses, is saved**, so the
loop is: save, look. Every save prints one line to the terminal, so you know
it landed:

```text
mine.fui: reloaded
mine.fui: changed, and will not parse
Error: `w = …` ends here
   …
mine.fui: reloaded
```

`drawing again` turns up when a frame that had been failing stops failing. A
warning is printed once per distinct complaint, however many frames it
survives.

A mistake mid-edit is a normal state, and almost none stops the picture: a
property that will not read is dropped and the element drawn without it, and
an element that cannot be built leaves a marked hole where it stood (§10).
What costs the frame -- a file that will not parse, say -- leaves the last
good picture up. A reload starts the model over; the scheme is kept.

---

## 2. The shape of a document

The smallest document that draws something:

```fui
scene {
  size = (200px, 80px)
  finish = theme.bg_panel
  text { pin = 0px; align = center; valign = center; content = "HELLO" }
}
```

And the smallest with a control in it:

```fui
use uilib/knob as lib_knob

model { gain: number = 0.5 }

scene {
  size = (200px, 200px)
  finish = theme.bg_panel

  column {
    pin = 0px; justify = center; align = center
    lib_knob { id = gain; slot = model.gain; label = "GAIN"; diameter = 100px; range = { lo = -36, hi = 36 } }
  }
}
```

There are no built-in controls: the knob is a component from the `uilib`
library (§9), found wherever the document is.

### What goes at the top level

All optional except `scene`:

| block | what it is | more |
| --- | --- | --- |
| `use uilib/knob as name` | a library's component, used as the element `name` | §9 |
| `use "file.fui" as name` | a file's component, used as the element `name` | §9 |
| `component name { … }` | a component written in this file, holding what a file would | §9 |
| `defs name { … }` | definitions written in this file, read as `name.x` | §9 |
| `model { … }` | the state this document owns; a slot may be marked `in` or `out` | §6, §9 |
| `props { … }` | what a caller may pass, when this file is used as a component | §9 |
| `let name = expr` | a document-level binding, any number | §7 |
| `theme { … }` | replaces entries of the theme, for every component too | [authoring](fairlightui-authoring.md) |
| `palette { … }` | named finishes of this file's own | [authoring](fairlightui-authoring.md) |
| `materials { … }` | entries added to (or replacing) the material table | [authoring](fairlightui-authoring.md) |
| `lighting { … }` | rig fields, over the prelude's | [authoring](fairlightui-authoring.md) |
| `scene { size = (W, H); … }` | the tree, and the window it opens in | §3 |

`theme`, `palette` and `lighting` may also be given for one colour scheme,
`theme light { … }` or `lighting dark { … }`, over the block written for
both; the host says which scheme is in force. Nothing else may be.

A repeated block **merges** into the first, and a name written twice takes the
last, so rig fields may be set near what they affect. A second `scene` is an
error, and so is a `for`, an `if` or a bare property at the top level.

Every document is evaluated over the **prelude**, `uilib/prelude.fui`, whose
materials, theme and rig are what a document starts from; the
[authoring guide](fairlightui-authoring.md) covers it.

**Order of evaluation.** The parser does not care about order; the evaluator
binds, in turn: the material table (once, at load), the model's initial
values, the theme, the palette, the props, the `let`s in the order written,
the rig, and the tree. So a palette entry may read the theme, and a `let` the
palette and any earlier `let`. A model slot's initial value is evaluated
before anything is bound, so it cannot read a `let`, a prop or another slot.

### Members

Everything inside a brace is a **member**, and what follows its name says
which kind:

| written | is |
| --- | --- |
| `name = value` | a property |
| `name { … }` | a child element |
| `name` | a flag: `name = true` |
| `let name = expr` | a binding |
| `for … { … }`, `if … { … }` | a repeat, a branch |
| `children` | where a component puts its caller's body (§9) |
| `in name = v`, `out name = v` | a model slot's direction, inside `model` only (§9) |
| `name: type = v` | a model slot's or a prop's type, which every one says: `items: [{ name: str }] = []` |

Members are separated by a newline, a `;` or a `,`, at every level and inside
every kind of brace. Nothing is separated by adjacency, so
`gap = 8px radius = 4px` is an error, not two properties. Comments are `//`
and `/* */`.

---

## 3. Elements

The whole built-in vocabulary is eight names; anything else is
`` `foo` is not an element `` unless a `use` names it.

| element | what it draws |
| --- | --- |
| `row`, `column`, `stack` | a box that lays out its children along x, along y, or over each other; any of them paints, so a panel and a layout box are one thing |
| `text` | a run of type |
| `field` | one line typed into, bound to a slot holding a string |
| `path` | a curve, filled, stroked or both |
| `columns` | a series of samples as columns: a waveform, a spectrum |
| `icon` | a Lucide icon, by name |

`scene` is the root block rather than an element: there is one, it fills the
viewport, and it lays out and paints as a `stack`.

```fui
scene {
  size = (220px, 90px)
  finish = theme.bg_backdrop
  column {
    pin = 10px; gap = 6px
    text { content = "RESPONSE"; size = 9px; weight = 700; tracking = 1px }
    path { h = 30px; d = "M 0,1 C 0.3,1 0.35,0.1 0.6,0.1 L 1,0.1"; stroke = (1.5px, theme.text_label); cap = round }
    icon { name = "rocket"; size = 16px }
  }
}
```

### Which properties each element reads

The vocabulary is closed. A name an element does not read is reported with
the list it does.

| properties | `row` `column` `stack` | `text` `path` `columns` | `icon` | `scene` |
| --- | --- | --- | --- | --- |
| `w` `h` `min_w` `min_h` `max_w` `max_h` | yes | yes | -- | -- |
| `size` | the box | the box; on `text`, the type size | the square, 24px | the viewport, required |
| `at` `pin` `pin_x` `margin` `place_x` `place_y` | yes | yes | -- | -- |
| `grow` `shrink` `basis` `align_self` `aspect` `square` `visible` | yes | yes | -- | -- |
| `padding` `gap` `align` `justify` `wrap` `clip` | yes | yes; on `text`, `align` and `wrap` are the glyphs' | -- | yes |
| `finish` | yes | `text`, `columns`; a `path` refuses it | yes | yes |
| `radius` `border` | yes | -- | -- | -- |
| `elevation` `profile` `dim` | yes | yes | yes | yes |
| `seed` | yes | yes | yes | -- |
| `transition` `animates` `appear` | yes | yes | -- | yes |
| `role` `label` `readout` `steps` `travel` `wheel` `strokable` `cursor` `id` `bind` | yes | yes | -- | -- |
| `value` `alt_value` `says` `scroll` `carve` | yes | -- | -- | -- |

A `row` or `column` also reads `direction`. A `field` reads what a `stack`
does but `value`, `alt_value`, `says`, `scroll` and `carve`, and its `size` is the
type size, as a `text`'s is.

and each leaf's own:

| element | its own properties |
| --- | --- |
| `text` | `content` (required), `weight` (400), `tracking` (0px), `valign`, `face`, `lines`, `overflow` |
| `field` | `placeholder`, `live` (true), `weight` (400), `tracking` (0px), `face`; `id` and `bind` are required |
| `path` | `d` (required), `fill`, `stroke`, `cap` |
| `columns` | `data` (required) |
| `icon` | `name` (required), `weight` |

### The common properties

| property | takes | default and notes |
| --- | --- | --- |
| `w`, `h` | a length, or `auto` | the layout decides |
| `size` | one or two lengths | `size = 40px` is a square |
| `min_w` `min_h` `max_w` `max_h` | a length | bounds on what the layout decides |
| `at` | `(x, y)` | absolute, from the parent's top left |
| `pin` | 1, 2 or 4 lengths, or a record of `left`, `top`, `right` and `bottom` | absolute on every edge; `pin = 0px` fills the parent |
| `pin_x` | `(left, right)` | absolute horizontally only |
| `margin`, `padding` | 1, 2 or 4 lengths, or a record as `pin`'s | two are x then y; four are left, top, right, bottom |
| `gap` | a length | 0px; between children along the axis |
| `align` | `stretch` `start` `center` `end` | `stretch`; across the axis |
| `align_self` | as `align` | the parent's `align`; for this box alone |
| `justify` | `start` `center` `end` `space_between` | `start`; along the axis |
| `grow`, `shrink` | a bare number | 0; a share of the line's leftover space, and of its overflow |
| `basis` | a length, or `auto` | `auto`, its own size; the size along the line that `grow` and `shrink` start from |
| `direction` | `row` `column` | on a `row` or `column`, the way its name says; turns one written once |
| `wrap` | flag | off; a row or column that does not fit starts a new line |
| `aspect` | a bare number | width over height |
| `square` | flag | `aspect = 1` |
| `place_x`, `place_y` | a bare number | where the centre goes, as a fraction of the parent, kept inside it |
| `clip` | flag | cuts what is inside off at this box's edge |
| `scroll` | `none` `vertical` `horizontal` | `none`; on a `row`, `column` or `stack`, the content scrolls along that axis (§5) |
| `visible` | bool | `true` |
| `finish` | a finish | nothing: unsaid, a box paints nothing, and a `text`, `columns` or `icon` is `theme.text_label` |
| `radius` | a length, or four | 0px; four go round from the top left |
| `border` | `(width, finish)` | none; a band with a finish of its own |
| `elevation` | a length | 0px; relative to the parent ([authoring](fairlightui-authoring.md)) |
| `profile` | a profile | `flat` ([authoring](fairlightui-authoring.md)) |
| `carve` | a record of `by`, an id, and optionally `gap`, `edge` and `fillet`, or a list of them | uncut; on a `row`, `column` or `stack`, other nodes' outlines cut out of this one ([authoring](fairlightui-authoring.md)) |
| `dim` | a bare number, 0 to 1 | 1; turns the subtree down, multiplying down the tree |
| `seed` | a whole number | where the element is written; which variant of a textured material it and its subtree wear |
| `transition` | `none`, `spring(time)`, `spring(time, bounce)` | as its parent; §8 |
| `animates` | a list: `layout` `shape` `elevation` `dim` `finish` | everything; what the `transition` beside it moves; §8 |
| `appear` | `none` `fade` `rise` `grow` | as its parent; §8 |
| `role` | §6 | `none` |
| `label` | a string | what the control is called |
| `readout` | a string | what a control announces as its value: `"30ms"` rather than `0.3` |
| `steps` | a whole number | continuous; how many positions a control stops at, 2 or more |
| `travel` | `vertical(d)`, `horizontal(d)` | none: the pointer does not drag it |
| `wheel` | a bare number | 0; one notch, as a fraction of the range |
| `strokable` | flag | off; §6 |
| `cursor` | `arrow`, `pointer`, `text`, `resize_x`, `resize_y` | `arrow`; what the pointer looks like over a control, and while it is held |
| `id` | a name, or a name and an index, `(tab, i)` | none; identity for gestures, one node's in a scene |
| `bind` | a model place | none; the slot a control reads and writes |
| `value`, `alt_value` | anything | what a click and a right click write |
| `says` | an event the file declares, `undo()` | none; what a press says to the controller, writing nothing; `""` says nothing |

### `text`

```fui
scene {
  size = (220px, 70px)
  finish = theme.bg_panel
  column {
    pin = 8px; gap = 4px
    text { content = "LEVEL"; size = 9px; weight = 700; tracking = 1px }
    text { content = "-12.0 dB"; face = mono; size = 11px; align = right }
    text { w = 100px; content = "A paragraph that will not fit on one line"; lines = 1 }
  }
}
```

| property | takes | default |
| --- | --- | --- |
| `content` | a string; a number is made one with `"{n}"`, `fixed` or `signed` | required |
| `size` | a length: the type size, never the box | 12px |
| `weight` | 100 to 900; mono stops at 700 | 400 |
| `tracking` | a length | 0px |
| `face` | `sans` `mono` `emoji` | `sans`; emoji fall back from either text face on their own |
| `align` | `left` `center` `right` | `left` |
| `valign` | `top` `center` `bottom` | `top` |
| `wrap` | flag | off: one line |
| `lines` | a whole number, 1 or more | none; caps wrapped lines, and wraps on its own |
| `overflow` | `clip` `elide` | `elide` under `lines`, otherwise `clip` |

### `path`

`d` is an SVG-like string in a 0-to-1 box mapped onto the element's rect, with
`M`, `L`, `Q`, `C` and `Z` and nothing else. **A path is painted by `fill` and
`stroke` and takes no `finish`** -- writing one is an error rather than a
no-op. It needs at least one of the two, and each is a whole finish of its
own:

```fui
scene {
  size = (120px, 60px)
  finish = theme.bg_inset
  path {
    pin = 10px
    d = "M 0,1 L 0.5,0 L 1,1 Z"
    fill = theme.bg_panel
    stroke = (2px, theme.accent)
    cap = round
  }
}
```

`stroke` is `(width, finish)`; `cap` is `butt` (the default), `round` or
`square`.

### `columns`

`data` is a flat list of numbers -- a series about the centre line, positive
above -- or a list of `{ lo = …, hi = … }` records for an envelope.

```fui
scene {
  size = (200px, 60px)
  finish = theme.bg_inset
  columns { pin = 6px; data = [0.1, 0.5, -0.4, 0.8, -0.7, 0.3, -0.2, 0.6] }
}
```

The engine picks the column count from the width it ends up with, so cost is
flat in sample count. **A waveform is a column series, not a path**: the same
data stroked is linear in points, and a 4096-sample frame costs most of a
60 Hz budget.

### `icon`

```fui
scene {
  size = (120px, 40px)
  finish = theme.bg_panel
  row {
    pin = 8px; gap = 8px
    icon { name = "play"; size = 24px }
    icon { name = "square"; size = 24px; weight = 1.5px; finish = theme.accent }
    icon { name = "settings"; size = 24px; weight = 3 }
  }
}
```

`name` is one of the Lucide icons; one it does not know is an error naming
the nearest. `weight` is the line: a bare number is units of the icon's
24-unit grid (Lucide's own is 2), a length is pixels whatever the size. An
icon reads only `size`, `finish`, `elevation`, `profile`, `dim` and `seed`,
so it is placed by wrapping it.

---

## 4. Values

| kind | written |
| --- | --- |
| whole number | `4`, `-1`, `0` |
| number | `0.85`, `4.0` |
| measurement | `200px`, `50pct`, `-36db`, `55deg`, `120ms`, `7sp` |
| string | `"ATK"`, `"{model.gain} dB"` |
| bool | `true`, `false` |
| colour | `#3f3f3f`, always six hex digits |
| tuple | `(40px, 40px)`, `(tab, i)` |
| list | `[1, 2, 3]` |
| record | `{ label = "ATK", unit = "ms" }` |
| finish | `{ albedo = #3f3f3f, material = matte_plastic }`, `theme.bg_panel` |
| name | `dome`, `own`, `center`, `matte_plastic` |
| tagged value | `bevel(2px)`, `vertical(own)`, `spring(120ms)` |
| `if` | `if model.on { 1 } else { 0 }`, both arms required |

A parenthesis holding one value is grouping; holding two or more, it is a
tuple, each place its own type and none of them indexed; a list is written
in brackets and is of one type. A string interpolates `{expr}`, and
`\n`, `\t`, `\u{301}` and a backslash before anything else (`\"`, `\\`, `\{`)
escape.

### Units

A measurement writes its unit, and a bare number does not take one: `w = 200`
and `grow = 1px` are both reported, naming the property. The six units, and
this is the list:

| unit | is | taken by |
| --- | --- | --- |
| `px` | logical pixels | every length |
| `pct` | a fraction of the parent's inner box | `w`, `h`, a box's `size`, `min_*`, `max_*`, `basis`, `at`, `pin_x` and an `edge` profile's measures only |
| `db` | decibels | no property: a level carried to a readout; a `range`'s ends are bare numbers |
| `deg` | an angle, the only unit of one | rig angles, a `dome`, `cylinder` or `edge` profile's angle, gradients, grain, `sin`, `cos` |
| `ms` | a time, the only unit of one | `spring(time)` |
| `sp` | pixels that follow the reader's text size: `7sp` is `7px * text_scale` | every length; for type sizes, and the heights of boxes that hold a line of type |

### Arithmetic

A unit survives arithmetic, so `size * 1.28` stays pixels and
`-240deg + model.pos * 300deg` stays an angle.

| expression | is |
| --- | --- |
| `10px + 5px` | `15px` |
| `10px * 2`, `2 * 10px` | `20px` |
| `20px / 2` | `10px` |
| `20px / 2px` | `10`, a ratio |
| `(i + 1) / 4` | a bare number |
| `10px + 5deg`, `50pct + 10px`, `10px + 5` | refused: not the same quantity |
| `10px < 5deg`, `10px == 5` | refused: a comparison is of one quantity too |
| `min(10px, 5deg)`, `max(4px, 1)`, `lerp(0px, 8px, 2px)` | refused: a function compares and blends one quantity, by a bare fraction |
| `10px * 2px`, `20px / 4deg`, `2 / 10px` | refused: not a quantity |
| `#4fc3f7 * 6` | a colour six times as bright: how a light is written from a hue |
| `theme.accent * 0.35` | the finish with its emission scaled, its paint untouched |
| `"A" + "B"` | `"AB"` |

### Operators, loosest first

| | |
| --- | --- |
| `or` | short-circuits |
| `and` | short-circuits |
| `==` `!=` `<` `<=` `>` `>=` | `==` and `!=` compare any two values, the numbers in them one quantity |
| `+` `-` | |
| `*` `/` | |
| `-` `not` | unary |
| `.field` `[index]` | |

### Functions

The list is closed, and every call is arity-checked:

| function | gives |
| --- | --- |
| `lerp(a, b, f)` | `a + (b - a) * f`, in `a`'s unit; `f` is a bare number |
| `clamp(v, lo, hi)` | `v` held between the two, all three one quantity |
| `min(a, b)`, `max(a, b)` | both one quantity |
| `abs(x)`, `floor(x)`, `round(x)` | in `x`'s unit |
| `sqrt(x)` | a bare number |
| `sin(a)`, `cos(a)` | a bare number; `a` must be an angle, so `sin(t * 90deg)` |
| `fixed(v, places)`, `fixed(v, places, width)` | `v` with exactly that many places, padded with zeros to `width`: a readout that keeps its width |
| `signed(v, places)`, `signed(v, places, width)` | the same, always with a sign: `signed(12.34, 1, 6)` is `+012.3` |
| `fill(v, n)` | a list of `n` copies of `v`: `fill(0, 100)` |
| `oklch(l, c, h)` | a colour of OKLCH lightness `l` (0 to 1), chroma `c` and hue `h`, an angle: `oklch(0.66, 0.197, 23deg)` |
| `linear_rgb(r, g, b)` | the colour of those amounts of red, green and blue light, linear, exactly: `linear_rgb(0.5, 0.2, 0)`. Mostly what the tools write a colour as when no hex literal is it |
| `mix(a, b, f)` | the colour `f` (0 to 1) of the way from `a` to `b`, in OKLab, where halfway looks halfway |
| `lighten(c, by)`, `darken(c, by)` | `c` with its OKLCH lightness moved by `by`, a bare number: `lighten(c, 0.1)` |
| `saturate(c, by)`, `desaturate(c, by)` | `c` with its OKLCH chroma moved by `by`, a bare number: `saturate(c, 0.05)`. Chroma runs from 0, a grey, to about 0.3, the most a display shows, and a grey stays a grey |
| `metal(c)` | `c` as a metal can be: its OKLCH lightness moved as little as will do until its brightest channel is from 0.5 to 0.9 linear, about `#bcbcbc` to `#f3f3f3`, keeping its hue. A colour already so is `c`, and black is `#bcbcbc` |

The colour functions give the nearest colour the display shows, as eight-bit
sRGB: one it cannot show gives up chroma, keeping its lightness and hue, by
CSS Color 4's gamut mapping. So a hex literal written as `oklch` to enough
places is exactly that literal, and `lighten(c, 0)` and `saturate(c, 0)` are
`c`. A colour given to one is no brighter than white: make the colour, then
scale it into a light, `lighten(c, 0.1) * 6`. Otherwise a colour only scales
by a bare number, `c * 0.5`, not below 0 and not endless, and compares with
`==`.

A call to any other name is a **tagged value**, which the receiving property
interprets. These are all of them:

| property | forms |
| --- | --- |
| `profile` | `flat`, `dome`, `dome(angle)`, `bevel(width)`, `groove(width)`, `cylinder(axis)`, `cylinder(axis, angle)`, with the axis `horizontal` or `vertical`, and `edge` of one side or four |
| `travel` | `vertical(distance)`, `horizontal(distance)`, the distance a length or `own` |
| `transition` | `none`, `spring(time)`, `spring(time, bounce)` |
| a finish's `albedo` | a colour, or `linear(angle, from, to)` |
| a material's `grain` | `radial`, `linear(angle)` |

### Names bound everywhere

| name | is |
| --- | --- |
| `t` | seconds since the host started |
| `window` | the viewport, `window.w` and `window.h`: the window, for a scene that says `fill`; and `window.inset`, what the system draws over |
| `text_scale` | how much larger the reader wants text, a bare number: `size = 7sp`, which is `7px * text_scale`, follows it, `size = 7px` does not |
| `pressed`, `hovered` | whether the pointer holds or is over the enclosing control (§6) |
| `model` | the model's slots, `model.gain` or `model["gain"]` |
| `theme` | the theme's roles, `theme.bg_panel` |

A `let` or a `for` binding of the same name shadows any of them.

**An undefined name is not an error where it is written.** A bare identifier
evaluates to itself, which is how `dome` and `own` reach the property that
interprets them, so a misspelt `let` surfaces at the property: as "no material
named `anodissed`", or as a wrong-kind complaint.

### Colour and finish, briefly

A colour, `#3f3f3f`, is a quantity of light that says nothing about whether it
is paint or a lamp, so **nothing that draws takes a bare colour**. What draws
takes a *finish*: `{ albedo = …, emission = …, material = … }`, any subset, or
a name from the theme or a palette.

```fui
scene {
  size = (160px, 50px)
  finish = theme.bg_panel
  row {
    pin = 10px; gap = 10px
    stack { w = 30px; finish = { albedo = #343434, material = matte_plastic } }
    stack { w = 30px; finish = theme.accent }
    stack { w = 30px; finish = theme.accent * 0.35 }
  }
}
```

What those fields mean, the theme's roles, the materials, relief and the rig
are the [authoring guide](fairlightui-authoring.md).

---

## 5. Layout

A `row` lays its children along x and a `column` along y; across the axis
they stretch unless told otherwise. Sizes are given in `px` or `pct`, or come
from `grow`:

```fui
scene {
  size = (240px, 60px)
  finish = theme.bg_backdrop
  row {
    pin = 0px; padding = 10px; gap = 8px
    stack { w = 40px; finish = theme.bg_panel }
    stack { grow = 1; finish = theme.bg_inset }
    stack { w = 25pct; finish = theme.bg_panel }
  }
}
```

`align` places children across the axis and `justify` along it:

```fui
scene {
  size = (240px, 80px)
  finish = theme.bg_backdrop
  row {
    pin = 0px; padding = 10px; gap = 8px
    align = center; justify = space_between
    stack { size = 20px; finish = theme.bg_panel }
    stack { size = (20px, 40px); finish = theme.bg_panel }
    stack { size = 20px; finish = theme.bg_panel }
  }
}
```

| `align` (across) | `justify` (along) |
| --- | --- |
| `stretch`, the default: fill the line | `start`, the default |
| `start` | `center` |
| `center` | `end` |
| `end` | `space_between`: first and last at the ends, the rest spread |

`grow` shares out what is left of the line, and `shrink` shares out an
overflow; both default to 0, so nothing shrinks unless it says so. `min_*`
and `max_*` bound what the layout decides.

```fui
scene {
  size = (300px, 40px)
  finish = theme.bg_backdrop
  row {
    pin = 0px; gap = 4px
    stack { grow = 1; finish = theme.bg_panel }
    stack { grow = 2; finish = theme.bg_inset }
    stack { grow = 1; max_w = 40px; finish = theme.bg_panel }
  }
}
```

`wrap` starts a new line when the children do not fit:

```fui
scene {
  size = (150px, 80px)
  finish = theme.bg_backdrop
  row {
    pin = 0px; padding = 6px; gap = 6px; wrap
    for i in 0 .. 7 { stack { size = 30px; finish = theme.bg_panel } }
  }
}
```

A `stack` lays its children over its own box. Each fills it unless it says
`pin`, `at`, `pin_x` or a `place_`:

```fui
scene {
  size = (200px, 100px)
  finish = theme.bg_backdrop
  stack { at = (10px, 10px); size = 30px; finish = theme.bg_panel }
  stack { pin = (60px, 20px); finish = theme.bg_inset }
  stack { size = 20px; place_x = 1; place_y = 1; finish = theme.bg_panel }
  stack { pin_x = (10px, 10px); h = 4px; place_y = 0.5; finish = theme.accent }
}
```

| | places |
| --- | --- |
| `pin = 0px` | on every edge: fills the parent |
| `pin = (x, y)` | x in from left and right, y in from top and bottom |
| `pin = (l, t, r, b)` | each edge on its own |
| `at = (x, y)` | the top left, from the parent's |
| `pin_x = (l, r)` | left and right only |
| `place_x`, `place_y` | the centre, as a fraction of the parent: 0 flush left or top, 1 flush right or bottom |

`aspect` fixes width over height and `square` is `aspect = 1`; `clip` cuts
what is inside off at the box's edge, rounded corners included:

```fui
scene {
  size = (120px, 60px)
  finish = theme.bg_backdrop
  row {
    pin = 10px; gap = 10px
    stack { square; finish = theme.bg_panel; radius = 20px }
    stack {
      grow = 1; radius = 8px; clip; finish = theme.bg_inset
      stack { at = (-10px, -10px); size = 30px; finish = theme.bg_panel }
    }
  }
}
```

**A `stack` is not sized by what is in it.** In a `row` it has no width
unless it says `w` or `grow`, and no height either when the row says
`align = center`; in a `column` the same with the axes swapped. What is
inside still draws, hanging off an empty box's corner. Wrap content in a
`row` or `column`, which is sized by what it holds, and keep `stack` for
layering over a box with a size. The check pass says so where it can be sure.

**Content past the scene's `size` is lost**, not scrolled to. To scroll,
put it in a box that says so: `stack { grow = 1; scroll = vertical; column
{ w = 100pct; ... } }` in a column takes what is left of it, and its content
scrolls under a finger, a drag of the mouse or the wheel. A tap still clicks
what it lands on; a drag does not.

**A scene that says `fill` is laid out in the window** rather than scaled
to it, and reads its shape as `window.w` and `window.h`; `size` is then what
it is where there is no window. `swatches/mobile.fui` turns from one column
to two on its side with `let wide = window.w > window.h`, and keeps clear
of a phone's status and navigation bars and its cutout with
`pin = window.inset`.

---

## 6. Model, binding and controls

```fui
model {
  input: number = 0.5
  tab: int = 0
  bypass: bool = false
  cells: [int] = fill(0, 16)
}
```

> `bind` names the model slot a control reads for its display and writes when
> the user acts. Nothing else in a document writes anything.

That is the whole data model. A control is a box with an `id`, a `bind`, a
`role`, and either a `travel` (it is dragged) or a `value` (it is clicked);
a `field` (§3), typed into, is the one control that is neither. The uilib
controls are boxes like these, bound by passing a place to their `slot`
(§9).

### Dragged: a knob by hand

```fui
model { cutoff: number = 0.5 }
scene {
  size = (80px, 80px)
  finish = theme.bg_panel
  stack {
    size = 40px; radius = 20px; place_x = 0.5; place_y = 0.5
    elevation = 4px; profile = dome; finish = theme.knob_surface
    id = cutoff; bind = model.cutoff
    role = knob; label = "CUTOFF"; readout = "{round(model.cutoff * 100)}%"
    travel = vertical(120px); wheel = 0.02
  }
}
```

A gesture writes a number from 0 to 1. `travel` is `vertical(distance)`,
rising upward, or `horizontal(distance)`, rising rightward; the distance is a
length, or `own` for the box's own extent along that axis, which is what makes
a track's thumb follow the pointer. `wheel` is one notch as a fraction of the
range. `steps = 5` makes the control stop at five positions, `k / 4`, and a
notch one step. With no `travel` the value is still readable, settable by the
host and announced, but not dragged: a readout.

### Clicked: buttons, tabs, toggles

```fui
model { tab: int = 0; bypass: bool = false; count: int = 0 }
scene {
  size = (220px, 40px)
  finish = theme.bg_panel
  row {
    pin = 6px; gap = 6px
    for i in 0 .. 3 {
      stack {
        w = 30px; id = (tab, i); bind = model.tab; value = i; role = button
        finish = if model.tab == i { theme.accent * 0.35 } else { theme.bg_inset }
      }
    }
    stack {
      w = 30px; id = bypass; bind = model.bypass; role = checkbox
      finish = if model.bypass { theme.accent * 0.35 } else { theme.bg_inset }
    }
    stack {
      w = 30px; id = again; bind = model.count; value = model.count + 1; role = button
      finish = theme.bg_inset
    }
  }
}
```

A click on a `button` writes `value` to the bound slot. Three boxes on one
slot, each writing its own index, is a tab row; a `checkbox` writes no
`value` and flips its true-or-false slot, so it is a toggle;
`model.count + 1` counts presses. The payload may read the slot it
writes, so one click can step a cell round three states:
`value = if model.c == 2 { 0 } else { model.c + 1 }`.

`alt_value` is what a right click writes; a box without one ignores the right
click. No uilib component passes it through, so a right-clickable control is
assembled by hand.

A button that means "do this" rather than "hold this" -- UNDO, PRINT --
says it: `says = undo()` writes nothing, is never lit, and the controller
hears the event at every press, by `Scope::says`. The file declares what
its controls may say at the top, beside its model, with the types of what
each carries, and a call it does not declare is refused at load:

```fui
events { undo(); level(int) }

lib_button { id = undo; says = undo(); label = "UNDO" }
for (i, l) in levels { lib_button { id = (level, i); says = level(i); label = l.name } }
```

`lib_button`, `lib_switch` and `lib_float_switch` pass `says` through, and
what is given them is checked against the file that gives it.

| on the box | is |
| --- | --- |
| `id` | identity: what a gesture holds on to while the scene is rebuilt. `(tab, i)` is an indexed id |
| `bind` | storage: `model.x`, `model[name]`, or one element of a list, `model.cells[i]` |
| `value`, `alt_value` | what a click, a right click, writes |
| `says` | the event a click says to the controller, writing nothing |
| `travel`, `wheel`, `steps` | how a drag, a notch, reach the value |
| `role`, `label`, `readout` | what it announces; `role` is also what kind of control it is |
| `strokable` | one of a grid painted by a stroke (below) |

An element with a `bind` or a `says` must have an `id`, and a `role` that
says what kind of control it is (§6, Roles). **Interactivity follows from
binding**: with no `bind` there is nothing to adjust and the pointer passes
through, so a read-only knob is a knob that was not bound.

`bind = model.cells[i]` reads and writes one element of a list slot, which is
how a grid is one slot, `cells = fill(0, 100)`, rather than a hundred. An
element past the end is reported where it is bound.

`strokable` makes such a box one of a grid painted with a stroke: a press acts
at once rather than on release, and dragging carries on along the row or
column the stroke first leaves in. Each box reached gets what the first box
got, if it held what the first box held.

### `pressed` and `hovered`

Inside any element with an `id`, `pressed` is true while the pointer holds it
and `hovered` while it is over it; elsewhere both are `false`. A button is
pressed while held with the pointer still on it; a knob or slider for the
whole drag.

```fui
model { go: int = 0 }
scene {
  size = (80px, 50px)
  finish = theme.bg_panel
  stack {
    size = (50px, 24px); place_x = 0.5; place_y = 0.5; radius = 4px; profile = bevel(1.5px)
    id = hit; bind = model.go; value = model.go + 1; role = button
    elevation = if pressed { -0.5px } else { 1px }
    finish = if hovered { theme.bg_panel } else { theme.bg_inset }
    transition = spring(120ms)
  }
}
```

Neither is model state: no gesture writes it and a controller never hears of
it. The host hands it over each frame, so a host that does not is never
pressed. A component instance's own `id` binds neither, since what is pressed
is a control inside it.

### Roles

The list is closed: `none` (the default), `group`, `label`, `button`, `knob`,
`slider`, `meter`, `checkbox`, `text_field`, `scroll_area`, `list`,
`list_item`. `lib_toggle` is a `checkbox`; `text_field`, `scroll_area`,
`list` and `list_item` are vocabulary no uilib component uses yet, though a
`field` announces itself as a `text_field`.
`role` is what a screen reader would announce, and on a control, what kind
of control it is, which decides what it does:

| `role` | a press or drag | written with |
| --- | --- | --- |
| `button`, `list_item` | writes its `value`, or says its event | `value` or `says`; `alt_value` for a right click |
| `checkbox` | flips its true-or-false slot | nothing more |
| `slider`, `knob` | writes a number from 0 to 1 | nothing more; `travel`, `wheel`, `steps` |

A control must have one, and one written with what its kind does not take
is refused. `travel` is how a drag reaches the value, which the role does
not decide. A `field` takes no `role`: it is a `text_field` already.

---

## 7. `for`, `if` and `let`

| form | |
| --- | --- |
| `for x in list { … }` | once per element |
| `for (i, x) in list { … }` | with its index |
| `for i in 0 .. 8 { … }` | counts, half-open; `..` is a `for`'s alone |
| `for x in list key x.id { … }` | each repetition named by its key |
| `if c { … }`, `if c { … } else { … }`, `if c { … } else if d { … } else { … }` | a branch of members |
| `if c { a } else { b }` | a branch of values, both arms required |
| `let name = expr` | a binding, for the rest of its block |

```fui
model { tab: int = 0 }
let tabs = ["MAIN", "CONFIG", "FX"]
scene {
  size = (240px, 60px)
  finish = theme.bg_panel
  column {
    pin = 8px; gap = 6px
    row {
      gap = 6px
      for (i, name) in tabs {
        text { content = name; finish = if model.tab == i { theme.accent } else { theme.text_label } }
      }
    }
    if model.tab == 0 {
      text { content = "the main page" }
    } else if model.tab == 1 {
      text { content = "the config page" }
    } else {
      text { content = "the effects page" }
    }
  }
}
```

**`else` goes on the same line as the `}` it follows.** A newline there ends
the `if`, and an `else` on its own line is a parse error.

A `let` is not a variable: there is no assignment, and it is evaluated again
every frame like everything else, which is why this animates:

```fui
let level = sin(t * 90deg) * 0.5 + 0.5
scene {
  size = (200px, 30px)
  finish = theme.bg_inset
  stack { at = (5px, 5px); w = level * 190px; h = 20px; finish = theme.accent }
}
```

A list of records plus a `for` is how one control is repeated down a table of
parameters, and `model[p.slot]` indexes the model by a computed name:

```fui
use uilib/slider as lib_slider

model { attack: number = 0.2; release: number = 0.6 }

let params = [
  { slot = "attack",  label = "ATK", unit = "ms", range = { lo = 0.01, hi = 200 }  }
  { slot = "release", label = "REL", unit = "ms", range = { lo = 10, hi = 2000 } }
]

scene {
  size = (260px, 60px)
  finish = theme.bg_panel
  column {
    pin = 8px; gap = 6px
    for (i, p) in params {
      lib_slider { id = (cfg, i); slot = model[p.slot]; label = p.label; unit = p.unit; range = p.range }
    }
  }
}
```

A list's elements are separated as members are, so the newline between the
rows is the separator.

**Identity.** Every element is identified by where it is written, which an
`if` before it does not change; a repetition by its index. `key` names a
repetition by something of its own -- a number, a string or a name -- so a row
that moves keeps its identity, its transition and its texture variant (§8).
A key does not reach component state, which is kept under the instance's `id`.

---

## 8. Transitions and appear

`transition` makes an element move from what it was to what it is now, rather
than jump: position, size, elevation, dim, corner radii and colour, of it and
of everything inside it.

```fui
use uilib/toggle as lib_toggle

model { open: bool = false }

scene {
  size = (220px, 70px)
  finish = theme.bg_panel
  column {
    pin = 8px; gap = 8px
    lib_toggle { id = sw; slot = model.open; label = "OPEN" }
    stack {
      h = 16px; radius = 4px
      w = if model.open { 200px } else { 40px }
      finish = if model.open { theme.accent * 0.35 } else { theme.bg_inset }
      transition = spring(300ms, 0.2)
    }
  }
}
```

| `transition` | |
| --- | --- |
| `none` | at once |
| `spring(time)` | arrives in about `time` without overshooting |
| `spring(time, bounce)` | overshoots; `bounce` from 0 to 0.95 |

It is inherited, so one on a panel moves the panel's contents with it, and
one on `scene` reaches everything. `spring(120ms)` is a button's press, as
`uilib/button.fui` has it; 250 to 450ms suits a panel or a page.

`animates` says what it moves, of `layout` (where and how big), `shape`
(radii, line widths), `elevation`, `dim` and `finish`; the rest change at
once. A button says `animates = [elevation, finish]`: its press eases, and
when the layout moves it, it is there at once. A window or panel being
resized never animates what it moves.

`appear` is how an element comes and goes, timed by its `transition` -- with
none, it appears at once whatever `appear` says. It is inherited too.

| `appear` | coming in, and the reverse going out |
| --- | --- |
| `none` | at once |
| `fade` | from transparent |
| `rise` | fading, and up out of the surface by its own elevation |
| `grow` | fading, and from half size about its centre |

```fui
use uilib/button as lib_button

model { count: int = 3 }

scene {
  size = (200px, 160px)
  finish = theme.bg_backdrop
  column {
    pin = 8px; gap = 6px
    lib_button { id = more; slot = model.count; value = model.count + 1; label = "MORE"; active = false }
    for n in [model.count, model.count - 1, model.count - 2] key n {
      stack {
        h = 24px; radius = 4px; elevation = 2px; finish = theme.bg_panel
        transition = spring(400ms, 0.15); appear = rise
        text { pin = 0px; align = center; valign = center; content = "MESSAGE {n}" }
      }
    }
  }
}
```

Keyed, the two messages that stay move down and the oldest leaves; unkeyed,
every row would be the same row with new text. An `if` whose arms both fade
crosses over from one to the other. Something leaving is drawn until it has
gone, but only as pixels: the layout has already closed its space and
nothing routes to it. A document opening, or reloaded, is drawn as it is
rather than arriving. `swatches/motion.fui` and `swatches/appear.fui` show
both in the places a UI needs them.

---

## 9. Components

A component is a document another document uses as an element. Nothing marks
a file as one: `uilib/button.fui` opens in the viewer on its own, and is also
what this uses:

```fui
use uilib/button as lib_button

model { fresh: int = 0 }

scene {
  size = (200px, 40px)
  finish = theme.bg_panel
  row { pin = 6px; lib_button { id = fresh; slot = model.fresh; value = 1; label = "NEW" } }
}
```

`use` goes at the top level and names a library's module, as `uilib/button`,
or a file, quoted, its path relative to the file that says it; the name after
`as` is the element. A built-in's name, an alias used twice
and a file that ends up using itself are refused, and a file with no `scene`
is definitions rather than a component (below). Each
file is loaded once however many use it. The uilib components are
conventionally used as `lib_` and the file's name.

### Writing one

The interface is two blocks: `props` holds values, `model` holds places.

```fui
// badge.fui
props {
  label: str = "OK"
  lit: bool = false
}

scene {
  size = (60px, 22px)
  stack {
    size = (60px, 22px); radius = 11px; elevation = 1px; profile = bevel(1px)
    finish = if lit { theme.accent * 0.35 } else { theme.bg_inset }
    text {
      pin = 0px; align = center; valign = center; size = 8px; weight = 700; content = label
      finish = if lit { theme.text_on_lit } else { theme.text_label }
    }
  }
}
```

```fui
use "badge.fui" as badge

model { armed: bool = false }

scene {
  size = (200px, 40px)
  finish = theme.bg_panel
  row {
    pin = 9px; gap = 8px
    badge { label = "MIDI" }
    badge { label = "ARMED"; lit = model.armed; w = 74px }
  }
}
```

A **prop** is a `let` the caller may override: a bare name inside
(`content = label`), whose default may read the model and the props above it.

A **model slot** is state. Passed a place -- `slot = model.gain`,
`model[p.slot]` or one element, `model.muted[i]` -- it reads and writes the
caller's. Not passed, it is the instance's own, starting at its default, and
kept under the instance's `id`, so an instance with state of its own must have
one. Passing a slot a plain value is reported, and the slot stays the
instance's own.

A slot may be marked with which way it flows:

```fui
model {
  n: int = 10                 // both ways: what a button's `slot` is
  in fresh: int = 0           // the caller's to write; nothing inside may
  out solved: bool = false     // the component's to write; the caller reads it
}
```

A control inside bound to an `in` slot, or an instance inside passed one for
a slot it writes, is reported at load, by `model[r.slot]` too where the names
`r.slot` may be are known; one bound by a name only a frame knows is reported
there, and draws a placeholder.

### What an instance takes

| | |
| --- | --- |
| `id` | the instance's name: its controls are `id/…` and its own slots `id/slot` |
| its props, its model slots | by name |
| a body | what `children` stands for inside it |
| placement: `w` `h` `size` `min_*` `max_*` `aspect` `square` `grow` `shrink` `basis` `align_self` `margin` `at` `pin` `pin_x` `place_x` `place_y` `visible` `dim` | replaces what the component's root says, field by field; where it sits is the caller's alone, and a root's own `pin` or `at` only places it when the file is opened on its own |
| `seed` | a whole number: seeds everything inside it, as on an element |

Anything else -- `finish`, `padding`, `radius`, `gap` -- is the component's,
and an instance given one is told so; a component that wants a caller to vary
one declares a prop for it, as `cell.fui` and `bar.fui` do `gap` and `align`.
A prop may not have a placement name. `dim` multiplies the root's own.

So the root is where a component says its natural size, a default the caller
may replace; the scene's `size` is only the window it opens in alone. A
component placed by its caller builds one box at its top.

**`children`** is where a component puts its caller's body, built in the
caller's scope:

```fui
// labelled.fui
props { label: str = "SIZE" }
scene {
  size = (240px, 28px)
  row {
    gap = 12px; align = center
    text { w = 60px; content = label }
    row { grow = 1; gap = 6px; children }
  }
}
```

```fui
use "labelled.fui" as labelled
use uilib/toggle as lib_toggle

model { a: bool = false; b: bool = false }

scene {
  size = (240px, 40px)
  finish = theme.bg_panel
  labelled {
    pin = 8px; label = "MODE"
    lib_toggle { id = a; slot = model.a; label = "A" }
    lib_toggle { id = b; slot = model.b; label = "B" }
  }
}
```

### What travels, and what does not

| | |
| --- | --- |
| the component's palette, materials, props and `let`s | go with it |
| the caller's names | do not reach in, except through an argument |
| the theme | is the document's, and reaches every component |
| `t`, `window` and `text_scale` | are everyone's |
| the component's `lighting`, `theme` and its `scene`'s own properties | are for opening it alone, and ignored when it is used |
| its materials | join the one table; two files defining one name is reported, and the first loaded wins |

Ids nest: inside an instance `id = fresh`, a control `id = hit` is
`fresh/hit`, which is what a test presses and a host routes; under a `choice`
written `id = (level, 2)` holding a button `pick`, it is `level[2]/pick/hit`.
A mistake in a component is reported against the component's file, and
saving it redraws everything that uses it.

**`id = self`** gives a control inside a component the instance's own id,
rather than a name under it: in a `pad` with `id = self` on its button,
`pad { id = (tab, 1) }` is pressed as `tab[1]`, `Id::new("tab").indexed(1)`, which is just what the button
would be written out in place. So making a control into a component changes
nothing a test or a host addresses it by. Only one control in a component
can be `self`, and not inside a `for`; an instance whose component has one
needs an `id`, and an instance's own `id` cannot be `self`.

### In the same file

A component small enough not to want a file of its own is written in the
file that uses it:

```fui
component pad {
  props { label: str = "OK"; value: T = 1 }
  model { slot: T = 0 }
  scene {
    size = (96px, 48px)
    stack { id = self; bind = model.slot; value = value; role = button; label = label; h = 48px }
  }
}

model { tab: int = 0 }

scene {
  size = (320px, 48px)
  row { for (i, name) in ["ONE", "TWO"] { pad { id = (tab, i); slot = model.tab; value = i; label = name; grow = 1 } } }
}
```

Inside the braces is what a file holds, and the component is what it would be
as a file: it sees none of the file's palette, props or `let`s, only its own.
What it shares with the file is element names: the file's `use`s and the
components written above it, as a `let` sees those above it, so two cannot
use each other. Moving one to a file of its own is a cut, a paste and a
`use`, plus a `use` for each of the file's elements it used.
`swatches/mobile.fui` is written this way.

### Definitions

What several components share -- a size, a motion, a finish -- is
**definitions**: `let`s and a `palette`, read by name and drawing nothing.

```fui
// sizes.fui
let target = 48px
let press = spring(120ms)
palette { lamp = theme.accent * 0.35 }
```

```fui
use "sizes.fui" as sizes

scene {
  size = (100px, 60px)
  stack { h = sizes.target; transition = sizes.press; finish = sizes.lamp }
}
```

A file another `use`s with no `scene` is definitions; `defs sizes { … }`
writes the same in the file that reads it, and moving it out is a cut and a
`use`, as for a component. What they define is only ever read qualified,
`sizes.target`: nothing arrives in a file unannounced, two sets cannot
collide, and renaming one is a search. A component written in a file reads the
`defs` above it, as it uses the components above it.

Definitions hold `let`, `palette` (for a scheme too), `materials`, `use` and
`defs`. They read the theme, `t`, `window`, `text_scale` and their own `use`s, and nothing of
whoever reads them: no model, no props, so they are the same wherever they are
read. A caller that should be able to change a value is passed a prop, or
changes the theme the value is made from. Each is evaluated once a frame.

**Rust behind a component.** A host may put a controller behind every
instance of a component file. It hears `start`, every intent on a control
inside, and `changed` for a slot it reads that something else wrote; it reads
and writes its slots by their short names. `changed` is how instances talk:
the nonogram's NEW button writes `model.fresh`, passed to the board's
`in fresh`, and the board's controller deals a new puzzle. Controllers that
keep answering each other panic after 32 rounds, naming the slots. The
[demos doc](fairlightui-demos.md) has the Rust side.

### What `uilib/` holds

There are no built-in controls; these are. Each opens in the viewer on its
own, its header comment says how to use it, and
`crates/fairlightui-lang/tests/uilib.rs` holds each to a snapshot of what it
draws and announces.

| component | props, with their defaults | model | |
| --- | --- | --- | --- |
| `button.fui` | `label = "OK"`, `value = 1`, `active = model.slot == value` | `slot = 0` | 60x28; a click writes `value`; lit at `theme.accent * 0.35` while `active`, and sunk while held |
| `switch.fui` | `label = "ON"`, `value = true`, `active = model.slot == value`, `icon = ""`, `says = ""` | `slot = false` | 58x20; a button's shape lit about a quarter as bright, for "this is on"; given a Lucide `icon`, draws that instead of its label |
| `switch_face.fui` | `label: str = "ON"`, `icon: str = ""`, `active: bool = false` | -- | what a switch shows, its label or icon, lit while `active`: shared by `switch.fui` and `toggle.fui` |
| `toggle.fui` | `label: str = "ON"`, `icon: str = ""`, `active: bool = model.slot` | `slot: bool = false` | a `checkbox` that flips its slot, lit while it is true, drawn as a switch; its control is `hit` |
| `float_switch.fui` | `label = "OPEN"`, `icon = "panel-right-open"`, `value = true`, `weight = 2`, `ring = 2.5` | `slot = false` | 18x18; a white icon on a ring of black and nothing else, for a switch floating over a scene, such as a folded panel's |
| `knob.fui` | `label = "GAIN"`, `accent = theme.accent`, `diameter = 100px`, `range = { lo = 0, hi = 1 }` | `slot = 0.5` | a dome with a pointer, a signed dB readout above, the label below; 200px of vertical travel; 1.28 times `diameter` wide |
| `slider.fui` | `label = "ATK"`, `unit = ""`, `range = { lo = 0, hi = 1 }`, `steps = 0` | `slot = 0.3` | label, track and readout in a row; fills its width, 18px tall |
| `stacked_slider.fui` | `label = "LEVEL"`, `unit = ""`, `range = { lo = 0, hi = 1 }` | `slot = 0.3` | name and readout on a line above the track, for a narrow column; 23px tall |
| `sash.fui` | `label = "WIDTH"`, `travel = 300px`, `vertical = false` | `slot = 0.5` | a panel's edge: the slot rises to the right over `travel` of drag, or up when `vertical`, with the resize cursor; a hairline lit while under the pointer or held; give it `w` and `h` |
| `scrollbar.fui` | `label = "SCROLL"`, `shown = 0.25`, `track = 200px`, `wheel = 0.05` | `slot = 1` | 6x200; a groove and a thumb `shown` of its length, at the top with the slot at 1; dragged against `track`, and nothing drawn when everything is in view |
| `tree_row.fui` | `index = 0`, `depth = 0`, `open = 0`, `label = "stack"`, `note = ""`, `selected = false`, `indent = 8px` | `select = -1`, `toggle = -1` | 16px tall and as wide as what it says unless sized; a tree's line, indented, with a chevron writing `index` to `toggle` when `open` is 1 or 2, the rest writing it to `select`; drawn on `theme.bg_panel` |
| `field_row.fui` | `name = "name"`, `value = ""`, `note = ""`, `heading = false`, `split = 0.38` | none | 200x14; a name and what it is, elided, with a quieter `note`; or a `heading` over a rule |
| `response_slider.fui` | none | `slot = 0.5` | a FAST-to-SLOW track with five detents, `(dot, 0)` to `(dot, 4)`; 40px tall |
| `meter.fui` | `accent = theme.accent`, `level = 0.6`, `top_down = false`, `width = 24px` | none | a sunk track lit `level` of the way up, or down if `top_down`; as tall as its caller makes it |
| `stereo_meter.fui` | `label = "IN"`, `accent = theme.accent`, `left = 0.6`, `right = 0.5`, `top_down = false`, `marks = [{ text = "0", at = 0 }, { text = "-60", at = 1 }]` | none | two meters with each mark centred `at` of the way down between them, the label below |
| `panel.fui` | `inset = false`, `clip = false`, `pad = 0px` | none | a raised plate in `theme.bg_panel`, or a recess when `inset`, with the caller's body down it in a column, `pad` in from its edges; as big as that unless sized; a body meant to be clipped short pins itself |
| `heading.fui` | `content = "HEADING"`, `type_size = 9px`, `tracking = 1px`, `finish = theme.text_label` | none | a bold line centred across its width |
| `cell.fui` | `caption = "CELL"`, `across = false`, `pad = 8px`, `gap = 6px`, `align = stretch`, `justify = start` | none | a caption over an inset panel whose contents run down a column or, `across`, a row; as big as what it holds unless sized |
| `bar.fui` | `gap = 5px`, `align = center` | none | a raised row padded 5px: a tab row, a toolbar; as tall as what it holds |

And one set of definitions, `style.fui`, which the controls read and a
document may too, `use uilib/style as style`:

| name | | |
| --- | --- | --- |
| `label_size`, `text_size` | 7px, 8px | a control's name; a readout or a button's word |
| `up`, `down` | 1px, -0.5px | standing on the panel; held down |
| `press` | `spring(120ms)` | how a control goes down and comes back |
| `thumb`, `lit` | `theme.accent * 0.4`, `* 0.35` | a slider's thumb; a button that is on |
| `groove`, `ink` | the inset's and the label's paint, default material | a track cut into the panel; labels and readouts |

Common to all: a continuous slot holds 0 to 1, and `range` and `unit` only
label it. The control inside each is `hit`, so a slider placed as `atk` is
pressed as `atk/hit`. `size` is the caller's, so a knob's is `diameter` and a
heading's type size `type_size`. A control lights in `theme.accent` unless
handed another, `accent = warning`. The meters take a value, `level =
model.left`, rather than a place.

---

## 10. Checking, and what a mistake costs

Two layers look at a document, and they see different things.

**At load**, before a frame, a pass types every expression in the whole tree,
including the branches that are false and the bodies of empty loops, so a
mistake on page four is reported when the file is opened rather than when the
tab is clicked. It catches:

- sums and products of the wrong kinds: `10px + 5deg`, `50pct + 10px`,
  `10px + 5`, `10px * 2px`, `20px / 4deg`;
- a slot, a theme role, a record field, a rig or material field, or a call
  form that does not exist;
- a property the element does not have, one written twice, a required one
  missing, and a value of the wrong shape;
- a component argument it does not declare, a model slot passed a value, and
  an `in` slot written from inside;
- a name read before the file binds it: the palette before the props, the
  props before the `let`s, the theme before definitions. A colour a palette
  is made from goes in `defs`, `hue.orange`;
- a `stack` a `row` or `column` leaves without a size.

**While a frame is drawn**, the property readers catch what only a value
shows: a colour brighter than any surface, a material name that is not in the
table, a metal darker than any metal. These are repaired and reported.

```text
Warning: `radius` is a length, and this is a bare number
   ,-[mine.fui:4:39]
   |
 4 |         size = (30px, 30px); radius = 15
   |                                       ^|
   |                                        `-- a bare number
---'
```

### Nothing here stops the picture

A mistake costs what it damaged and no more:

| what went wrong | what you get |
| --- | --- |
| a colour out of range, a material not in the table | the repaired value; the element is whole |
| a property that will not read, a name the element does not have | the element without it, at its default |
| a rig or material field that will not read | lit or shaded as though the line were not there |
| a `text` with no `content`, a `path` with no `d`, a bound element with no `id`, an unknown element, a property whose expression will not evaluate, a stateful component instance with no `id` | a placeholder: a dark red recess in the element's own box, routing nothing |
| a `let`, an `if` or a `for` that will not evaluate | that item and nothing else |
| a parse error; no `scene`; the scene's `size`, or a model slot's initial value, will not evaluate; a `use` that is missing, recursive, or takes a taken name; definitions holding a `model`, `props`, a `scene`, a `theme` or `lighting`; a prop with a placement name | the last good picture |

The placeholder is a recess in a red dark enough to be a real surface: a box
that lost its `radius` is still visibly a box, but an element that is not
there has nothing else to say so.

`Document::parse_strict` and `open_strict` refuse everything the above
repairs, and are what the document tests use; `--check` is their equivalent
from the command line. [Types, and how strictly a document is
checked](types.md) lists every type and says what strict and complete
loading each promise.

---

## 11. Things that bite

| mistake | what happens |
| --- | --- |
| `radius = 15`, `grow = 1px` | reported, and drawn at the default: a length writes its unit, a bare number does not take one |
| `gap = 8px radius = 4px` | will not parse: two members need a newline, `;` or `,` between them |
| `[0.02 -0.05]` | one element, the difference; write `[0.02, -0.05]` |
| `}` newline `else {` | a parse error; `else` follows the `}` on its line |
| a property written twice | the first is read; both are underlined |
| `stack { text { … } }` in a `row` | a stack with no width; use a `row` or `column` |
| `text { size = 40px }` meant as a box | `size` on a `text` is the type size; a box is `w` and `h` |
| `lib_panel { finish = … }` | reported: an instance takes placement, `seed` and its props, nothing else |
| a misspelt `let` name | reported where it lands, as a wrong kind or a missing material, not where it is written |
| `10px + 5` | refused, and the element is a placeholder: a bare number is not a length; write `5px` |
| `"{if on { "on" } else { "off" }}"` | "an interpolation is not closed": a `"` ends the string even inside `{…}`; bind the text with `let`, `let shown = if on { "on" } else { "off" }`, and write `"{shown}"`, or join with `+` |
| content past the scene's `size` | not drawn |
| `for i in 0 .. 4 { stack { id = cell; … } }` | reported when the scene is built: an id names one node, so index it, `id = (cell, i)`. The first keeps the id and the rest lose it |
| `id = t` | `t` is the clock: a number, not a name |
| a document left open for days, reading `t` | the clock is narrowed to 32 bits where it is read, so it steps by about a millisecond after two hours and 8ms after a day; anything that keeps time belongs in Rust, computed into the model |

If a surface looks wrong and nothing stopped, read the warnings; there will be
one.

---

## 12. What the language does not have

- **Functions of your own.** A subtree wanted twice is a component, written
  in a file of its own or in a `component` block (§9).
- **A timeline.** Animation is `t` with `sin` and `cos`, and `transition`,
  which moves an element to where it now is.
- **Taking a string apart**, or a gradient on a light: only paint may run
  between two colours.
- **Namespaced materials.** Two components cannot both define one name.
- **Keyed component state.** A `for`'s `key` names its repetitions but not
  the state of an instance inside one, which is kept under its `id`:
  `id = (cells, i)` follows the index, so a list that reorders moves state
  between instances.

A document is a *view*; anything that wants more is Rust, computed into the
model by the host or by a component's controller. What else is not done yet
is at the end of the [progress log](fairlightui-progress.md).

---

## 13. Where the worked examples are

| file | what it shows |
| --- | --- |
| `uilib/*.fui` | the prelude and the controls; each opens on its own |
| `swatches/library.fui` | every uilib component and every material and theme role, under the prelude as it stands |
| `swatches/controls.fui` | the buttons and switches under a rig and theme written out in full |
| `swatches/elevation.fui` | one plate raised and sunk by 2 to 8 pixels |
| `swatches/cylinders.fui` | the cylinder profile on both axes, every kind of corner, a range of rim angles |
| `swatches/edges.fui` | the edge profile: its shapes, meeting angles, an edge per side, every kind of corner, sunk |
| `swatches/carve.fui` | `carve` following knobs that move: round a slab, along a rail, keys in moats, a gap that breathes |
| `swatches/motion.fui` | `transition` on everything it moves, flipping itself while AUTO is on |
| `swatches/appear.fui` | `appear` in tabs, a disclosure, notifications, a keyed list, a dialog, a tooltip |
| `crates/fairlightui-lang/examples/swatches.fui` | materials and relief, no model; the file to copy when tuning a look |
| `crates/fairlightui-lang/examples/compressor.fui` | a whole front panel, interactive, no Rust |
| `crates/fairlightui-lang/examples/tiles.fui` | a 1920x1080 scene on a 30px module, placed by arithmetic |
| `crates/fairlightui-view/examples/showcase/` | the elements, finishes, relief and rig on five tabbed pages, including one that drives the rig from sliders |
| `crates/fairlightui-view/examples/nonogram/` | components with state and a Rust controller: hand-assembled buttons over one list slot, stroked and right-clicked, `in` and `out` slots |
| `crates/fairlightui-view/examples/finish/` | one finish on every kind of surface, every field on a slider |
| `crates/fairlightui-view/examples/mixer/` | channel strips whose levels the Rust beside them writes |
| `crates/fairlightui-view/examples/typography/` | everything the toolkit does with text |
| `crates/fairlightui-view/examples/glyphs/` | every Lucide icon and Twemoji emoji |

The examples under `crates/fairlightui-view/examples/` run with
`cargo run -p fairlightui-view --example NAME`. For any other file,
`--check` answers whether it is still valid.
