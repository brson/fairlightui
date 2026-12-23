# fairlightui — the `.fui` language

`.fui` is a text format that describes a fairlightui interface, loaded and
reloaded by the viewer without a Rust compile. This document is the reference:
what the language is and why it is small, its grammar, every element,
property, block and function in full, the interpreter, and what is left out on
purpose. To learn it, read the [primer](fairlightui-language-primer.md); for
colour, material, relief and the rig, the [authoring guide](fairlightui-authoring.md);
for a Rust host, [demos](fairlightui-demos.md).

The language is `crates/fairlightui-lang`. Where a list here is closed --
elements, properties, settings, functions, units, blocks, rig and material
fields, theme roles -- it is the whole list, and `src/schema.rs` is where it is
declared.

```sh
fairlightui-view doc.fui                    # open it, and reload on save
fairlightui-view doc.fui --check            # say what is wrong, exit non-zero if anything is
fairlightui-view doc.fui --png out.png      # render one frame off-screen
fairlightui-view doc.fui --dump out.flui    # write the scene as a .flui
```

From an agent session, run these under `env -u WAYLAND_DISPLAY -u DISPLAY`;
see [running the viewer](running-the-viewer.md).

**Contents**

- [What it is, and why it can be small](#what-it-is-and-why-it-can-be-small)
- [Syntax](#syntax)
  - [Grammar](#grammar)
  - [Members and separators](#members-and-separators)
  - [Lexical](#lexical)
- [Values](#values)
  - [Kinds](#kinds)
  - [Units, and checked arithmetic](#units-and-checked-arithmetic)
  - [Comparison and logic](#comparison-and-logic)
  - [Names the language binds](#names-the-language-binds)
  - [Functions](#functions)
  - [Finishes](#finishes)
- [Elements](#elements)
  - [The eight built-ins](#the-eight-built-ins)
  - [Common properties](#common-properties)
  - [What each element reads](#what-each-element-reads)
- [Top-level blocks](#top-level-blocks)
  - [`lighting`](#lighting)
  - [`materials`](#materials)
  - [`palette`](#palette)
  - [`theme`](#theme)
  - [Schemes](#schemes)
  - [The prelude](#the-prelude)
  - [`model`](#model)
  - [`scene`](#scene)
- [Binding](#binding)
- [`for`, `if` and `let`](#for-if-and-let)
- [Components](#components)
- [A complete document: the compressor](#a-complete-document-the-compressor)
- [The interpreter](#the-interpreter)
  - [Where it sits](#where-it-sits)
  - [The element table](#the-element-table)
  - [The check pass](#the-check-pass)
  - [What a mistake costs](#what-a-mistake-costs)
  - [The shape of a diagnostic](#the-shape-of-a-diagnostic)
- [Hotloading](#hotloading)
- [What a document gets for free](#what-a-document-gets-for-free)
- [What is deliberately not in the language](#what-is-deliberately-not-in-the-language)
- [Open questions](#open-questions)

---

## What it is, and why it can be small

`.fui` is what you write. `.flui` is the binary transport for an
already-rendered scene, which is what the renderer eats.

```text
doc.fui --parse--> AST --eval(model, t)--> Tree --layout::solve--> display::flatten --> Scene
                                                                                         |--> renderer
                                                                                         |--> .flui (--dump)
                                                                                         `--> .png  (--png)
```

Three properties the toolkit already has make this a small language rather than
a compiler:

| property | what it removes |
| --- | --- |
| **No callbacks.** A control declares an `id`; the router turns gestures into `Action`s; the application decides what they mean. | callback declarations, argument types, generated traits. Nothing in a document holds a closure, which is also what keeps a display list serializable. |
| **No reactivity.** `App::scene` takes `&self`, and the host calls it whenever anything might have changed -- an intent, a hover or press, the scheme, or a frame the app asked for, as a document reading `t` does every refresh -- and the whole document is evaluated again. Pan, zoom, resize and relighting only recompose the scene it has. | a dependency graph, change tracking, invalidation. |
| **No two-way binding.** The model is written by one mechanism in a document: an `Action` from a gesture on a bound control. | everything else that looks like data flow is a read. |

Re-evaluating the whole document is affordable, and measured rather than assumed by
`cargo run --release -p fairlightui-view --example stages`, which builds a grid
of slider-shaped trees directly:

```text
 sliders   build us  layout us flatten us       cmds
      32         13        161          8        129
     128         60        655         26        513
     512        233       3012        126       2049
```

At 129 commands, busier than the compressor front panel, building the tree is
13 of 182 microseconds. An interpreter ten times slower than building it
directly costs about 2% of a 60 Hz frame. Layout dominates, and layout is the
same whoever built the tree.

What is left is a tree, some expressions, and a table of elements.

---

## Syntax

### Grammar

```text
document  := (top sep)*
top       := use | component | defs | let | block | schemed
block     := ('lighting' | 'materials' | 'palette' | 'theme' | 'model' | 'props') '{' (prop sep)* '}'
           | 'scene' '{' (member sep)* '}'
schemed   := ('lighting' | 'palette' | 'theme') ('light' | 'dark') '{' (prop sep)* '}'
sep       := NEWLINE | ';' | ','

use       := 'use' STRING 'as' IDENT
component := 'component' IDENT '{' (top sep)* '}'
defs      := 'defs' IDENT '{' (top sep)* '}'
let       := 'let' IDENT '=' expr
member    := prop | flag | element | let | for | if | 'children'
prop      := ('in' | 'out')? IDENT (':' type)? '=' expr
                                                // `in` and `out` only inside `model`,
                                                // a type only inside `model` or `props`
flag      := IDENT                              // the same as `IDENT = true`
element   := IDENT '{' (member sep)* '}'
for       := 'for' pattern 'in' (expr | binary '..' binary) ('key' expr)? '{' (member sep)* '}'
if        := 'if' expr '{' (member sep)* '}' ('else' ('{' (member sep)* '}' | if))?
pattern   := IDENT | '(' IDENT ',' IDENT ')'

type      := tatom ('|' tatom)*
tatom     := IDENT ('(' (type sep)* ')')? | STRING | '[' type ']'
           | '(' type (',' type)+ ')' | '{' (IDENT ':' type sep)* '}'

expr      := binary
binary    := unary (op unary)*                  // precedence below
unary     := ('-' | 'not') unary | postfix
postfix   := primary ('.' IDENT | '[' expr ']')*
primary   := number | string | 'true' | 'false' | colour | IDENT | call
           | '(' expr ')' | tuple | list | record | cond
call      := IDENT '(' (expr sep)* ')'          // a function, or a tagged value
tuple     := '(' expr (',' expr)+ ')'           // as many as written, each its own type
list      := '[' (expr sep)* ']'
record    := '{' (IDENT '=' expr sep)* '}'
cond      := 'if' expr '{' expr '}' 'else' '{' expr '}'
number    := DIGITS ('.' DIGITS)? EXPONENT? unit?
unit      := 'px' | 'pct' | 'db' | 'deg' | 'ms' | 'sp'
colour    := '#' HEX HEX HEX HEX HEX HEX
```

A number in `sp` is shorthand, read as the product it means: `7sp` is
`7px * text_scale`, so it is a length in pixels that follows the reader's
text size. It is no type; a prop that takes one is declared `px`.

| binding, loosest first | operators |
| --- | --- |
| or | `or` |
| and | `and` |
| comparison | `==` `!=` `<` `<=` `>` `>=` |
| additive | `+` `-` |
| multiplicative | `*` `/` |
| prefix | `-` `not` |
| postfix | `.field` `[index]` |

Binary operators associate to the left.

An index is a whole number from 0: `xs[-1]`, `xs[1.5]` and `xs[0 / 0]` are
mistakes said as such, not the first or the second element.

A call's parenthesis and an index's bracket are written against what precedes
them: `f(x)` is a call, `f (x)` a name followed by a value. A call to a name
that is not one of the functions is a **tagged value** -- `bevel(2px)`,
`vertical(own)`, `spring(150ms)` -- whose meaning is the receiving property's.
A parenthesis holding one value groups it, and holding more is a **tuple**:
as many as are written, each in its place and of its own type, `(40px,
40px)` a size and `(1px, theme.bg_panel)` an outline. A bracket is a
**list**: any number, `[]` included, of the join of its elements' types,
which a loop runs over and an index reads. They are different values.
`size`, `padding`, `radius`, `pin` and `border` read a tuple and refuse a
list, however many it holds; `for` and an index read a list and refuse a
tuple, whose places are not numbered from a variable; `carve`, `animates`
and a `[T]` prop take a list.

A value-position `if` has exactly two arms of one value each, and no
`else if`. A member `if` takes `else if` chains, and its `else` follows the
closing brace on the same line: a newline there ends the `if`.

### Members and separators

**A member starts with a name, always**, and what follows the name says which
kind it is: `= value` a property, `{` an element, nothing a flag. There are no
positional members -- a `text`'s string is `content = "…"`, a scene's size is
`size = (840px, 340px)` -- which is what lets a bare name be a flag anywhere
with no closed list of flags.

Members are separated by a newline, a `;` or a `,`, the same three at every
level and inside every kind of brace; so are a list's elements, a record's
fields and a call's arguments. Nothing is separated by adjacency, because
juxtaposition and infix operators cannot both separate: `[0.02 -0.05]` is one
subtraction, and `[0.02, -0.05]` is two samples. A parser that guessed once
turned 128 samples into sixty-odd and drew the waveform as noise. The same rule
catches two members run together:

```text
Error: `gap = …` ends here
   ,-[sep.fui:3:21]
   |
 3 |   stack { gap = 8px radius = 4px }
   |                     ^^^|^^
   |                        `----
   |
   | Note: a newline, a `;` or a `,` separates one member from the next
---'
```

### Lexical

| | |
| --- | --- |
| comments | `// to end of line` and `/* … */` |
| strings | `"…"`; `{expr}` interpolates; `\` escapes the next character, with `\n`, `\t`, `\{` a literal brace, and `\u{301}` a code point of one to six hex digits |
| colours | `#` and six hex digits, written against each other |
| numbers | `4`, `0.85`, `1e3`, with an optional unit suffix written against the digits |
| indentation | two columns, which is what `fairlightui-mode.el` produces; not significant |

The front end is `bcts`, which lexes and matches braces. Braces are matched once, by a matcher that recovers, but
an unbalanced brace is still an error for the whole file. Everything from a
member's shape up is `src/parse.rs`, and every node carries a span.

---

## Values

### Kinds

| kind | written | notes |
| --- | --- | --- |
| whole number | `4`, `-1`, `0` | digits alone: an index, a count, a selection; type `int` |
| number | `0.85`, `4.0`, `1e3` | no unit: a share, a ratio, a weight; type `number` |
| length | `200px`, `50pct` | `pct` is a fraction of the parent's inner box |
| decibels | `-36db` | for readouts labelled in dB |
| angle | `55deg`, `-25deg` | the only unit of an angle; the rig, grain, gradients, rim angles, `sin` and `cos` |
| time | `150ms`, `0.5ms` | the only unit of a time; how long a `transition` takes |
| string | `"ATK"`, `"{db} dB"` | `+` joins two strings |
| bool | `true`, `false` | |
| colour | `#3f3f3f` | a quantity of light and nothing else; it cannot paint on its own |
| finish | `{ albedo = #3f3f3f, material = matte_plastic }` | one surface; see below |
| tuple | `(40px, 40px)` | as many as written, each its own type; not indexed |
| list | `[1, 2, 3]` | any number, of one type |
| record | `{ label = "ATK", unit = "ms" }` | fields by name, each named once |
| name | `dome`, `center`, `input` | a bare identifier no binding claims; it has no elements, so indexing one is refused |

**A whole number is a number**, and goes wherever a bare number does: `grow
= 1` and `weight = 700` are whole numbers read as bare numbers. The other
way does not hold. An index, `fill`'s count, a `for`'s count, an `id`'s
index, a `seed`, `steps`, `lines` and `fixed`'s places are whole numbers. A
`number` is any number with no unit, whole or not, so one there could be
whole: a load takes it and the frame holds it to being one, and a complete
load refuses it as it refuses any value it cannot vouch for. A value that
is no whole number, `xs[i / 2]` when `i` is odd, is refused when it runs;
`floor` and `round` make one. Whole numbers are worked out whole,
as an `i64`: `+`, `-` and `*` of two are one, and one past the largest is a
mistake said rather than a wrap. `/` is always a number, `7 / 2` being
`3.5`. A whole number with a unit is that unit, `i * 20px`.

Where a whole and a bare number meet, the bare one wins the type:
`if c { 1 } else { 2.5 }` is a `number`, as are `[1, 2.5][0]` and a field
one of two records has as a whole number and the other as a bare one. No
value is changed to fit it: the first arm makes a whole number, which a
`number` is, and a slot or a `let` typed `number` holds a whole number as
it was written. So `xs[if c { 1 } else { 2.5 }]` loads, indexes when the
first arm runs and is refused when the second does, and a sum of such a
whole number past the largest is said where it runs.

A bare name that is not bound is not an error where it is written: it is a
`name`, and the property that receives it reads it as a setting
(`align = center`), a material (`material = lens`), a profile
(`profile = dome`) or an identity (`id = input`). A repeated control's id
is a name and its index, `id = (cfg, i)`: a tuple, the index a whole number.
Where a name is wrong, the property says so.

### Units, and checked arithmetic

**A number that has a unit writes it**: `w = 200px`, never `w = 200`, and
`grow = 1`, never `grow = 1px`. A length position refuses a bare number and a
bare-number position refuses a unit, each by name, as a warning that draws the
property at its default:

```text
Warning: `radius` is a length, and this is a bare number
   ,-[panel.fui:4:43]
   |
 4 |     stack { size = (30px, 30px); radius = 15 }
   |                                           ^|
   |                                            `-- a bare number
---'
```

A unit is part of the value and survives arithmetic, and arithmetic is
checked: a sum or an ordering is of two of the same thing, and a measurement
is scaled by a bare number. A bare number is not the same thing as a length, so `10px + 5`
is refused like `10px + 5deg`. Each quantity has one unit -- an angle is in
degrees and a time in milliseconds -- so nothing converts, and one quantity
is one unit. A function is held to the same rule: what `min`, `max` and `clamp` compare, and
the two ends `lerp` blends between, are one quantity, in the first
argument's unit, and `lerp`'s fraction is a bare number. `min(10px, 5deg)`
and `max(4px, 1)` are refused as `10px + 5deg` and `10px + 5` are.

| expression | result |
| --- | --- |
| `10px * 1.28`, `(i + 1) / 4` | a length; a bare number |
| `10px + 5px`, `model.x * 300deg` | a length; an angle |
| `20px / 2px` | a bare number: like over like is a ratio |
| `20px / 2` | a length |
| `90deg / 45deg` | `2`, a ratio |
| `10px + 5deg` | refused: a length and an angle |
| `10px + 5` | refused: a length and a bare number |
| `10px < 5deg`, `10px == 5` | refused, as the sums are |
| `50pct + 10px` | refused: a percentage is of a box the expression cannot see |
| `10px * 2px` | refused: an area is not a quantity this language has |
| `2 / 20px`, `20px / 4deg` | refused: nor is an inverse length |

The check pass refuses these at load and the evaluator at the frame, in the
same words, so the refused expression costs its element, drawn as a
placeholder, rather than drawing fifteen pixels. An angle is held in degrees
wherever it is stored -- a rig's `30deg` is exactly thirty -- and converted
only where the renderer or `sin` wants radians.

### Comparison and logic

`==` and `!=` compare numbers, strings, booleans, colours, names and
finishes; lists, tuples and tagged values element by element; and records field by
field by name, so `{ a = 1, b = 2 }` equals `{ b = 2, a = 1 }`. Values of two
kinds are simply unequal, `"a" == 1` is false, but two numbers compared --
by `==` and `!=`, anywhere inside a list or record, or by the four orderings
-- must be one quantity, so `10px == 10`, `[1px] == [1deg]` and `10px < 5deg`
are refused as the sums are. `and` and `or` take booleans and short-circuit; a value `if` evaluates only the arm it
takes, and its condition must be a boolean -- there is no truthiness.

### Names the language binds

| name | is | |
| --- | --- | --- |
| `t` | seconds since the host started | in scope everywhere; `id = t` is a number and refused as an id |
| `window` | the viewport, `window.w` and `window.h` in `px`, and `window.inset`, a record of `left`, `top`, `right` and `bottom` in `px` | in scope everywhere; the host's window when the scene says `fill`, its `size` otherwise |
| `text_scale` | how much larger than written the reader wants text: a bare number, one unless the host says otherwise | in scope everywhere; multiplied into what should follow it, `7px * text_scale` |
| `pressed` | a pointer holds this control down: the mouse, or any of the fingers | bound by any built-in element with an `id`, for it and everything inside; `false` elsewhere |
| `hovered` | the pointer is over this control | as `pressed` |
| `enabled` | what is being built is turned on: false inside an element or instance given `enabled = false` | `true` where nothing turned it off |
| `model` | the document's state | `model.x`, or by computed name `model[p.slot]` |
| `theme` | the roles | `theme.accent` |

A `let`, `for` or prop of the same name shadows any of them. The host keeps
the clock as an `f64`, but a document's numbers are `f32`, so the `t` a
document reads steps by about a millisecond after two hours and 7.8 ms after a
day: enough for `sin(t)` to move a meter, and nothing to keep time with.
`pressed` and `hovered` are not model state: the host's router hands them over
before the scene is built, through `App::pointer`, and no controller hears of them.
`enabled` is the document's own: see [Turned off](#turned-off).

`text_scale` is the host's, as the scheme is: the system's text size, or a
size its user picked, through `App::text_scale` and
`Document::set_text_scale`; the viewer's is `--text-scale`. Nothing follows it
unless the document multiplies it in -- a type size, and the height of a box
that holds a line of type -- so a `size = 10px` stays ten pixels at any text
scale, and a library makes its type follow it by defining its sizes once in
`sp`, `let label_size = 7sp`, which is `7px * text_scale`. Because the scale
is read from the host and the literal is the number and its unit, a tool
that moves the literal to make a size it is asked for writes another number
in `sp`, `8sp`, and leaves the scale as it reads. See
[the plan](plan-text-zoom.md).

### Functions

The list is closed, and every function is arity-checked. Text is built by
interpolation, `"{a} of {b}"`, and joined by `+`. A hole holds no string,
since a `"` ends the string around it: text chosen by a condition is bound
by a `let` and interpolated, or joined with `+`.

| function | gives |
| --- | --- |
| `lerp(a, b, t)` | `a + (b - a) * t`; `a` and `b` one quantity, `t` a bare number |
| `clamp(v, lo, hi)` | `v` held between the bounds, given in either order; all three one quantity |
| `min(a, b)`, `max(a, b)` | both one quantity; of whole numbers, a whole number |
| `abs(v)` | of a whole number, a whole number |
| `floor(v)`, `round(v)` | of a bare number, a whole number; of a measured one, that unit |
| `sin(angle)`, `cos(angle)` | a bare number; the argument must be an angle |
| `sqrt(v)` | a bare number |
| `fixed(v, places)`, `fixed(v, places, width)` | `v` with exactly `places` decimals, zero-padded to `width`, without its unit |
| `signed(v, places)`, `signed(v, places, width)` | the same, always signed: `signed(12.34, 1, 6)` is `+012.3` |
| `fill(value, count)` | a list of `count` copies, a whole number from 0 to 65536: `cells = fill(0, 100)` |
| `oklch(l, c, h)` | a colour of OKLCH lightness `l` (0 to 1), chroma `c`, not below 0, and hue `h`, an angle |
| `linear_rgb(r, g, b)` | the colour of those amounts of red, green and blue light, linear, as the renderer has them, each a bare number not below 0; above 1 is a light |
| `mix(a, b, t)` | the colour `t` (0 to 1) of the way from `a` to `b`, in OKLab |
| `lighten(c, by)`, `darken(c, by)` | `c` with its OKLCH lightness moved by `by`, a bare number: `lighten(c, 0.1)` |
| `saturate(c, by)`, `desaturate(c, by)` | `c` with its OKLCH chroma moved by `by`, a bare number: `saturate(c, 0.05)`. Chroma runs from 0, a grey, to about 0.3, the most a display shows, and a grey stays a grey |
| `metal(c)` | `c` as a metal can be: its OKLCH lightness moved as little as will do until its brightest channel is from 0.5 to 0.9 linear, about `#bcbcbc` to `#f3f3f3`, keeping its hue. A colour already so is `c`, and black is `#bcbcbc` |

The colour functions give the nearest eight-bit sRGB colour, one the display
cannot show giving up chroma, and take colours no brighter than white;
`linear_rgb` alone is exact. A number past where its argument goes -- a
lightness or a fraction outside 0 to 1, a chroma or a channel below 0 --
is a colour out of range, and is repaired to the nearest end and said, so
a lightness a slider drags below 0 draws black; an endless one is refused. It is how every colour is written, a light or a
colour scaled between eight-bit steps among them, where a tool writes one
out to be read again, as the browser does what a value came to; a document
is written in hex and `oklch`.

The numeric functions bar `sin`, `cos` and `sqrt` return the unit of their
first argument, so `lerp(-180deg, 180deg, model.az)` is an angle.
Places and widths are whole numbers from 0 to 32.
Interpolation writes a number with at most three decimals and no
trailing zeros, so `"{5.0} ms"` is `5 ms`; `fixed` is for a readout that
should keep its width.

### Finishes

**A colour cannot paint.** `#3f3f3f` says nothing about what it is for, so
nothing that draws takes one; every paint position takes a **finish**, the
paint, material and light of one surface. Its shape -- `elevation`, `profile`
-- is the element's.

| field | takes | is |
| --- | --- | --- |
| `albedo` | a colour, or `linear(angle, from, to)` | reflectance: what the surface returns of the light on it, at most 0.9 |
| `emission` | a colour | light the surface makes, with no ceiling |
| `material` | a material, named bare | what it is made of; `default` if absent |

```text
{ albedo = #3f3f3f }                                   paint
{ albedo = #424648, material = anodised_aluminium }    a colour and what it is made of
{ albedo = #4fc3f7 * 0.15, emission = #4fc3f7 * 6, material = lens }
                                                       an indicator: window, lens and lamp
```

A surface returns `albedo * irradiance + emission`. A colour times a bare
number is that colour scaled, which is how a light is written from a hue:
`* 6` is six times diffuse white. A `linear` gradient runs across the box of
whatever wears it and is paint only.

An albedo above 0.9 -- nothing returns more light than fell on it -- is pulled
to the nearest reflectance at the same hue and reported once, at the line that
wrote it, naming the hex that would not have needed it:

```text
Warning: #ff8a65 returns 1.0000 of the light that hits it, which is more than fell on it: no surface reflects above 0.9, about fresh snow
   ,-[palette.fui:2:13]
   |
 2 |   warning = { albedo = #ff8a65 }
   |             ^^^^^^^^^^|^^^^^^^^^
   |                       `-----------
   |
   | Note 1: the lightest hex that passes at this hue is #f38360; write that or darker
   |
   | Note 2: drawing it as #f38360 so the rest of the scene still shows
   |
   | Note 3: `albedo` is reflectance; a light this bright goes in `emission`, where there is no ceiling
---'
```

A finish answers to its three fields: `.albedo` is its albedo as written, a
colour or a gradient, typed `albedo`: it passes whole into another finish,
and scales, a gradient stop by stop, but is not a colour, so it is no
gradient's stop,
`.emission` its light, black if none was written, and `.material`
what it is made of, which is how one colour is worn by several materials.
A material answers `.name` with the name it was defined by. A record is made a finish where it is bound to a name that is
one: a theme role, a palette entry, or a prop declared `finish`, so a
record passed for such a prop is checked as a finish property checks it and
answers as any finish does. A finish is a prop's whole type or no part of
it: `[finish]` or `{ face: finish }` is refused, since a record inside one
would stay a record. A record a `let` holds stays a record until it lands
where a finish goes. **Scaling a finish scales its light and
leaves its paint**, so `theme.accent * 0.35` is the same lamp turned down
behind the same window. A finish naming a material none in scope is called is
shaded as though it named none, with a warning.

A material's name is a binding, resolved where it is written, as a palette
entry's is: the prelude's materials are beneath every file, a file's own
`materials` are bound before its theme and palette, and a component written
inside a document sees the document's. A component in a file of its own does
not see its user's, and is handed one as a value instead: `chip { m = felt }`
gives the component the caller's `felt`, whatever the component calls it, and
its prop is typed `material`. A material is not a string, so
`material = "lens"` is refused, and a word that is bound to none is no
material.

The physics -- what albedo, emission and the materials mean -- is the
[authoring guide](fairlightui-authoring.md)'s.

---

## Elements

### The eight built-ins

There are eight built-in elements. The controls are components in `uilib/`
(see [Components](#components)), except a field typed into, which needs
the keyboard and is built in.

| element | what | adds |
| --- | --- | --- |
| `row` | lays children left to right; sized by them | `value`, `alt_value`, `says` |
| `column` | lays children top to bottom; sized by them | `value`, `alt_value`, `says` |
| `stack` | lays children over its own box, each placed by its own `pin`, `at` or alignment; takes no size from them | `value`, `alt_value`, `says` |
| `text` | one string, in a bundled face | `content` (required), `weight`, `tracking`, `face`, `lines`, `overflow`, `valign` |
| `field` | one line typed into, bound to a string slot | `placeholder`, `live`, `weight`, `tracking`, `face` |
| `path` | an SVG-style path in a 0-to-1 box | `d` (required), `fill`, `stroke`, `cap` |
| `columns` | a min/max series | `data` (required) |
| `icon` | a Lucide outline | `name` (required), `weight` |

Any layout box can paint, so a panel and a layout box are the same thing:

```fui
stack {
  w = 200px; h = 40px; radius = 4px
  elevation = 1px; profile = bevel(2px)
  finish = { albedo = #3f3f3f, material = matte_plastic }
  border = (1px, { albedo = #4a4a4a })
}
```

### Common properties

Every built-in reads these except where the per-element table says otherwise.
Absent means the default in the last column.

**Layout**

| property | takes | absent |
| --- | --- | --- |
| `w`, `h` | a length, `px` or `pct`, or `auto` | the layout decides |
| `size` | one or two lengths, `(w, h)` | the layout decides |
| `min_w`, `min_h`, `max_w`, `max_h` | a length, `px` or `pct` | unbounded |
| `at` | one or two lengths, `(x, y)`: placed by its top left, out of the flow | in the flow |
| `pin` | one, two or four `px` insets from the parent's edges, or a record of `left`, `top`, `right` and `bottom`, each in `px`, out of the flow | in the flow |
| `pin_x` | one or two lengths, `(left, right)`, inset from the parent's sides, out of the flow | in the flow |
| `margin`, `padding` | one, two or four `px` lengths | none |
| `gap` | a `px` length between children | `0px` |
| `align` | `stretch`, `start`, `center`, `end`: across the axis | `stretch` |
| `align_self` | as `align`, for this node alone | the parent's `align` |
| `justify` | `start`, `center`, `end`, `space_between`: along it | `start` |
| `grow`, `shrink` | a bare number, a share of the room left over or lacking | `0` |
| `basis` | a length, or `auto`: the size along the line that `grow` and `shrink` start from | `auto`, its own size |
| `direction` | (`row`, `column`) `row` or `column`: the way it runs | the way its name says |
| `wrap` | flag: children that do not fit start a new line | `false` |
| `aspect` | a bare number, width over height | free |
| `square` | flag: `aspect = 1` | `false` |
| `place_x`, `place_y` | a bare number 0 to 1: where in the parent the centre goes, once sized, kept inside the parent, so at 0 and 1 the node is flush with its edges | where the layout put it |
| `clip` | flag: children are cut at the box | `false` |
| `scroll` | (`row`, `column`, `stack`) `vertical`, `horizontal` or `none`: the content scrolls along that axis | `none` |
| `visible` | bool: when false, takes no room and draws nothing | `true` |

Two lengths in an edge quantity are `(horizontal, vertical)`; four are
`(left, top, right, bottom)`. `pin` wins over `at` when both are written.

Every length the layout resolves -- `w`, `h`, their minimums and maximums,
`size`, `at`, `pin_x` and `basis` -- also takes `auto`, which is what
leaving it out means, so an `if` can leave the layout to decide in one arm:
`h = if wide { auto } else { 200px }`. `direction` turns a row or a column
written once, `direction = if wide { row } else { column }`, and two
children with `grow = 1; basis = 0px` share a line evenly where their own
sizes would not. As in CSS, neither then goes below its content's minimum
width unless its `min_w` says it may. `shrink` is `0` unless written,
unlike CSS: a control that asks for a size means it.

A box with `scroll` is the size the layout gives it and not its content's,
and clips its content to itself. One that grows along its parent's line
with no size there of its own starts from nothing, as with `flex: 1` in
CSS, so `grow = 1; scroll = vertical` in a column takes what is left and
no more. How far it is scrolled is not the document's: the host keeps it,
by where the box is written, and moves the content when it draws, so a
scroll builds nothing. A finger or a mouse that drags along the content
scrolls it and clicks nothing, one that does not move clicks what it
landed on, and a scroll let go while moving coasts. A control with a
`travel` of its own, such as a slider, is dragged instead. The wheel
goes to the first control under it with a `wheel`, and otherwise scrolls
the box.

**Paint and relief**

| property | takes | absent |
| --- | --- | --- |
| `finish` | a finish | nothing painted (a `text`, `columns` or `icon` is drawn in `theme.text_label`) |
| `radius` | one `px` length, or four: top left, top right, bottom right, bottom left | `0px` |
| `border` | a width and a finish, `(1px, theme.bg_inset)` | none |
| `elevation` | a `px` length, positive raised, negative sunk | `0px` |
| `profile` | `flat`, `dome`, `dome(angle)`, `bevel(w)`, `groove(w)`, `cylinder(axis)`, `cylinder(axis, angle)`, `edge(side)`, `edge(top, right, bottom, left)` | `flat` |
| `carve` | (`row`, `column`, `stack`) a record of `by`, an id, and optionally a `px` `gap`, an `edge` side and a `px` `fillet`, or a list of up to 8: other nodes' outlines cut out of this one | uncut |
| `dim` | a bare number, multiplying down the tree | `1` |
| `seed` | a whole number: which variant of a textured material | where the element is written |

A box with neither `finish` nor `border` paints nothing. Sign lives on
`elevation`, not on the profile: a bevel with a negative elevation is a
recess. A profile's width is a `px` length; a rim angle is between 0 and 90
degrees exclusive; a cylinder's axis is `horizontal` or `vertical`. A side
of an `edge` is `none` or a record of `cove`, `round` and `meet`, each `px` or
`pct`, and optionally `angle` and a `px` `plateau_radius`; see the authoring
guide. A `carve`'s `by` must name a node somewhere in the scene, or that
carve is reported and dropped. `dim`
turns a subtree down, diffuse, specular and emission together: greying out is
`dim = 0.4`, never a paler colour. Two elements given one `seed` match;
without one, every element is seeded by where it is written, so two plates of
one textured metal differ and each stays the same from frame to frame.

**Motion**

| property | takes | absent |
| --- | --- | --- |
| `transition` | `none`, `spring(time)`, `spring(time, bounce)` | as its parent |
| `animates` | a list of `layout`, `shape`, `elevation`, `dim`, `finish`: what the `transition` beside it moves | everything |
| `appear` | `none`, `fade`, `rise`, `grow` | as its parent |

`transition` says how an element moves when what it is changes. The time is
how long the move takes to look finished and must be more than zero; the
bounce runs from 0, which arrives without passing its target, to 0.95, which
rings. What moves is what is drawn: position and size, elevation, dim, radii,
line widths, and the colour and light of every surface.

`animates`, written beside a `transition`, says which of those it moves;
the rest change at once. `layout` is where the element is and how big,
`shape` its radii and line widths, `elevation` and `dim` themselves, and
`finish` the colour and light. A button eases its press and not where the
layout puts it, so it says `animates = [elevation, finish]`, and moved by a
change around it -- a sidebar being dragged wider -- it is where it now is at
once. Inherited with the transition. Arriving and leaving, `appear` moves
everything whatever `animates` says.

Nothing animates a change of the size the scene is laid out at: a window or
a panel being resized moves everything in it at once, while whatever was
already moving carries on from there, and nothing comes or goes with it.

A material changes at
once, as does anything whose shape changed (a border appearing, a solid
becoming a gradient). An element seen for the first time is drawn where it is.
While something moves the host draws the scene it has rather than building the
document again, and a gesture lands on where things are going.

`appear` says how an element comes and goes, timed by its `transition`;
without one it comes and goes at once. Every way in fades; `rise` also comes
up out of its surface by its own elevation, and `grow` from half its size
about its centre. Leaving is the same backwards: the host keeps the element's
last picture where it was after the document stops describing it. What is
leaving cannot be pressed, and its neighbours close the gap at once. Neither
the first frame of a document nor the first after a reload brings anything in.

Both reach everything inside the element unless it says otherwise, so a label
rides on a button that sinks, and on `scene` one line animates a change of
scheme. An `if` whose arms both say `appear = fade` crosses over; a keyed `for`
lets rows in and out while the rest make room:

```fui
model { rows: [{ id: int, n: str }] = [{ id = 3, n = "a" }, { id = 7, n = "b" }]; open: bool = true }

scene {
  size = (200px, 100px)
  transition = spring(200ms)
  column {
    gap = 4px
    for row in model.rows key row.id {
      text { content = row.n; transition = spring(350ms, 0.15); appear = rise }
    }
    if model.open {
      text { content = "OPEN"; appear = fade }
    } else {
      text { content = "SHUT"; appear = fade }
    }
  }
}
```

**Semantics**

| property | takes | absent |
| --- | --- | --- |
| `id` | a name or a string, or either and a whole number, `(cfg, i)` | none: not a control |
| `bind` | a model slot, or an element of a list slot | unbound |
| `role` | one of the roles below | `none` |
| `label` | a string: what the control is called | none |
| `readout` | a string: what it announces as its value | the bare position |
| `steps` | a whole number, 2 or more: positions it stops at | `0`, continuous |
| `travel` | `vertical(d)` or `horizontal(d)`, `d` a `px` length, `own`, or `own` less a `px` length | not draggable |
| `wheel` | a bare number: one notch, as a fraction of the range | `0`, ignores the wheel |
| `strokable` | flag: a drag from it repeats it along its row or column, turning corners | `false` |
| `cursor` | `arrow`, `pointer`, `text`, `resize_x` or `resize_y`: the pointer over the control, and while it is held | `arrow` |
| `enabled` | bool: when false, turns off this element and everything in it; see below | `true` |
| `value` | (`row`, `column`, `stack`) what an activation writes to `bind` | not a button |
| `alt_value` | (`row`, `column`, `stack`) what a right click writes | ignores the right click |
| `says` | (`row`, `column`, `stack`) the event a press says to the controller, `undo()`, which the file declares in `events`, in place of writing anything; `""` says nothing | writes, or is not a button |

`role` is the `Role` enum in snake case: `none`, `group`, `label`, `button`,
`knob`, `slider`, `meter`, `checkbox`, `text_field`, `scroll_area`, `list`,
`list_item`. It is what a screen reader would announce -- nothing announces
it yet, but the audit harness reads it to pick a minimum size -- and, on a
control, what kind of control it is, which has to agree with what the
control writes: see "A control says what kind it is" below. It decides no
more than the kind: how a drag feels is `travel`'s and `wheel`'s, so a `knob`
may be dragged sideways. Vertical rises upward and horizontal rightward;
there is no inverted form. `own` is this node's resolved length along the
axis, which only the layout knows, and is what makes a track's thumb follow
the pointer. `own - 48px` is that less a thumb: the control can then be the
whole track, so a thumb is grabbed wherever it is drawn, even at an end
where it overhangs the run of its centre, while it still moves as far as
the finger. `swatches/mobile.fui`'s faders are written so. With `steps`, a gesture writes only `k / (steps - 1)` and a wheel
notch moves one step.

#### Turned off

`enabled = false` turns off an element and everything in it: every control
inside takes no pointer and no keyboard, is never `pressed` or `hovered`, and
says it is turned off (`Semantics::disabled`), keeping its role and what it
would do. It keeps the pointer from what is under it, so a button turned off
on a row that is a button does not select the row; the wheel passes through
it to what scrolls. A focused field turned off lets the keyboard go, writing
nothing typed into it and not yet written, and a control held or dragged
when it is turned off is let go of, a drag cancelled and put back. The
document takes nothing a control turned off is sent but that, from the
router or anything else (`Document::takes`). Nothing inside turns back on
what is around it: `enabled = true` there is still off. An instance whose
`enabled` will not read is turned off, as an element whose `enabled` will
not read is a placeholder.

What that looks like is not the language's: being turned off draws nothing
of itself. An element's own properties and everything inside it read
`enabled`, as they read `pressed`, and say how it looks:

```
stack {
  id = undo; bind = model.command; value = "undo"; role = button
  enabled = model.can_undo
  dim = if enabled { 1 } else { 0.4 }
  text { content = "UNDO"; weight = if enabled { 700 } else { 400 } }
}
```

Its own `enabled` is read before its other properties, so they see it, and
reads the `enabled` of what it is in. A component's body reads the
`enabled` of where the instance is, and an instance takes `enabled` too, so
`lib_button { enabled = model.can_undo }` turns off the button, everything
in it and the body it is given, and the component draws that however it
says; `uilib`'s controls dim. No component has a prop or a model slot of
its own called `enabled`, which would take the caller's `enabled = false` as
itself and turn nothing off: the name is refused there.

```fui
model { cutoff: number = 0.5 }

scene {
  size = (100px, 100px)
  stack {
    size = (40px, 40px); radius = 20px
    elevation = 4px; profile = dome
    finish = { albedo = theme.knob_surface.albedo, material = anodised_aluminium }
    id = cutoff; bind = model.cutoff
    role = knob; travel = vertical(120px); wheel = 0.02
  }
}
```

### What each element reads

Not every element reads all of the common set; which it reads is declared, so
the complaint about a name it does not have lists the names it does.

| element | reads | reads differently |
| --- | --- | --- |
| `row`, `column`, `stack` | everything | |
| `text` | all but `radius`, `border` | `size` is the type size, a `px` length, `12px`; `align` places each line, `left`, `center` or `right`, `left` |
| `field` | everything | `size` is the type size, `12px`; `bind` and `id` are required |
| `path` | all but `radius`, `border`; `finish` is refused | |
| `columns` | all but `radius`, `border` | |
| `icon` | only `size`, `finish`, `elevation`, `profile`, `dim`, `seed` | `size` is its side, `24px` |
| `scene` | `padding`, `gap`, `align`, `justify`, `wrap`, `clip`, `finish`, `elevation`, `profile`, `dim`, `transition`, `animates`, `appear` | `size` is required: the viewport, in `px`; `fill`, its own flag, lays it out in the host's window instead |

| element | property | takes | absent |
| --- | --- | --- | --- |
| `text` | `content` | a string | required |
| | `weight` | a bare number on the weight axis: 100 to 900 for `sans`, 100 to 700 for `mono` | `400` |
| | `tracking` | a `px` length of letter spacing | `0px` |
| | `face` | `sans` (Roboto), `mono` (Roboto Mono), `emoji` (the emoji form of characters that have both) | `sans` |
| | `wrap` | flag: break into lines at the width the parent gives | `false` |
| | `lines` | a whole number: at most this many lines, wrapping | unlimited |
| | `overflow` | `clip` or `elide` | `elide` with `lines`, else `clip` |
| | `valign` | `top`, `center`, `bottom`: the block of lines in the box | `top` |
| `field` | `placeholder` | a string, drawn dimmed while the field holds nothing | none |
| | `live` | bool: write the slot as it is typed into, or only when the field is let go of | `true` |
| | `weight`, `tracking`, `face` | as `text`'s | |
| `path` | `d` | a string: `M`, `L`, `Q`, `C`, `Z` | required |
| | `fill` | a finish: the interior | none |
| | `stroke` | a width and a finish: the line | none |
| | `cap` | `butt`, `round`, `square` | `butt` |
| `columns` | `data` | a list of numbers, or of `{ lo = …, hi = … }` records | required |
| `icon` | `name` | a string, a Lucide icon name | required |
| | `weight` | a bare number in the icon's 24-unit grid, or a `px` length | Lucide's `2` |

There is no font family to name: layout is computed from font metrics, and a
face from the machine's fonts would lay out differently on every machine. Both
text faces fall back to the bundled colour emoji face (Twemoji). Wrapped text
breaks where Unicode allows -- never at a no-break space, always at a newline
-- and a word wider than the line breaks between letters; in a row, the
narrowest a wrapped text goes is its widest word.

```fui
scene {
  size = (240px, 120px)
  column {
    w = 220px; gap = 4px
    text { content = "A paragraph that wraps to the column."; wrap = true }
    text { content = "At most two lines, and an ellipsis if there is more to say than that."; lines = 2; align = center }
    icon { name = "rocket"; size = 16px; weight = 1.5px }
  }
}
```

**`field`** is a line of text typed into: a box, painted as a `stack` is,
holding what its slot holds, cut at its padding. It is bound to a slot that
holds a string and has an `id`, which is what holds the keyboard. A click
puts the caret where it lands and a drag selects; a second click selects a
word and a third the line. The arrows, Home and End move, by word with Ctrl
or Alt; Shift extends; Backspace and Delete take a character or, with Ctrl
or Alt, a word; Ctrl (Command on macOS) with A, C, X, V, Z and Y selects
all, copies, cuts, pastes, undoes and redoes. Enter, a click elsewhere, or
Tab to the next field lets it go; Escape puts back what it held when it was
focused. A `live` field writes its slot at every change, the default; one
with `live = false` writes it only when it is let go of, which is what a
number wants. What is being typed, the caret and the selection are the
host's router's until they are written, and the field draws them over its
text, sliding the text to keep the caret in view.

```fui
model { name: str = "" }
scene {
  size = (240px, 48px)
  field {
    id = name; bind = model.name; placeholder = "Name"
    w = 220px; h = 32px; padding = (10px, 0px); size = 14px
    radius = 6px; finish = theme.bg_inset
  }
}
```

**`path`** coordinates are absolute in a 0-to-1 box, 0 at the top, mapped
onto the node's rect; a lower-case letter reads as its upper case, numbers are
separated by spaces or commas, and `d` may be interpolated. A path needs a
`fill`, a `stroke` or both, each a whole surface of its own, and `finish` is
refused rather than ignored, since a finish with nowhere to go looks like one
that worked. A box's `finish` and `border` are likewise two surfaces:

```fui
scene {
  size = (120px, 60px)
  row {
    gap = 8px
    stack { w = 40px; h = 40px; finish = { albedo = #202020 }; border = (1px, theme.accent) }
    path {
      w = 60px; h = 40px
      d = "M 0,1 C 0.3,1 0.35,0.1 0.6,0.1 L 1,0.1"
      stroke = (2px, { albedo = #aaaaaa, emission = #4fc3f7 * 6, material = anodised_aluminium })
      cap = round
    }
  }
}
```

**`columns`** draws a series whose cost is flat in sample count: the engine
draws as many columns as the width it ends up with. A number is a sample from
-1 to 1 about the centre line; a `{ lo = …, hi = … }` record is one column of
an envelope, its edges as fractions of the height from the top. The same data
as a stroked path is linear in points, and 4096 samples cost most of a frame,
so **a waveform is a column series, not a path**.

Relief applies to every element, text, paths, series and icons included: a
stroke sits on the plane its path sits on.

---

## Top-level blocks

| at the top level | holds | |
| --- | --- | --- |
| `use library/module as name` | | a library's component, as a new element name |
| `use "path.fui" as name` | | a file's component, as a new element name |
| `component name { … }` | what a file holds | a component written in this file |
| `defs name { … }` | `let`, `palette`, `materials`, `use`, `defs` | definitions written in this file, read as `name.x` |
| `let name = expr` | | a document binding |
| `lighting` | rig fields | with every scene; may be per scheme |
| `materials` | `name = { … }` records | once, at load |
| `palette` | `name = finish` | with every scene; may be per scheme |
| `theme` | `role = finish` | replaces prelude roles; may be per scheme |
| `model` | `slot = initial`, optionally `in` or `out` | the state the document owns |
| `props` | `name = default` | what a caller may pass a component |
| `events` | `name(type, …)` | what the file's controls may say |
| `scene` | the picture | required to draw, and one only |

Every block but `scene` and `events` holds only `name = value` members. A second block of
the same kind adds to the first, and a name given twice takes the last. A
property, `for`, `if`, `children` or other element at the top level is
refused. `lighting`, `palette` and `theme` may be given for one scheme,
`theme light { … }`; nothing else may. A `use` goes only at the top level,
`in` and `out` only inside `model`, and `children` means something only in a
component's scene. Inside the scene, `let`, `for` and `if` go anywhere a child
element may.

### `lighting`

The rig. It starts from the prelude's, the studio rig, and each field named
replaces that one. It is evaluated with every scene and may read the model, so a
switch or a slider can drive any field; a field that will not read, or arrives
bad when a slot moves, costs that field and not the frame.

| field | takes | studio rig |
| --- | --- | --- |
| `key_azimuth` | an angle; 0 lights from above, 90 from the right | `-15deg` |
| `key_elevation` | an angle; 90 is head-on | `55deg` |
| `key_intensity` | a bare number | `1.0498662` |
| `key_color` | a colour with some light in it; only its hue is read | `#ffffff` |
| `key_softness` | an angle | `30deg` |
| `shadow_strength` | a bare number | `0.4` |
| `ambient` | a bare number | `0.14` |
| `exposure` | a bare number | `1` |
| `specular` | a bare number | `1` |
| `relief` | a bare number | `1` |
| `ao_strength` | a bare number | `1.4` |
| `ao_radius` | a `px` length | `5px` |
| `bloom_strength` | a bare number | `0.05` |
| `bloom_threshold` | a bare number | `1` |
| `bloom_radius` | a `px` length | `4px` |
| `studio_sweep` | a bare number, in multiples of `ambient` | `3` |
| `studio_floor` | a bare number, in multiples of `ambient` | `0.2` |
| `studio_card` | a bare number, in multiples of `ambient` | `1` |
| `studio_horizon` | an angle | `12deg` |
| `normalize` | flag: rebalance the key so a flat surface returns its albedo | absent |

```fui
model { az: number = 0.4306; key: bool = true }

lighting {
  key_azimuth = lerp(-180deg, 180deg, model.az)
  key_intensity = if model.key { 1.0499 } else { 0 }
}

scene { size = (100px, 100px); finish = theme.bg_panel }
```

The slot holds 0 to 1, as every control's does, and the rig does the mapping.
A rig that is to show what a layer contributes leaves out `normalize`, which
would otherwise rescale the key to hold the exposure. `Document::lighting()` is
the rig at `t = 0` with the initial model; the rig a frame was drawn with is on
that frame's `Scene`. A component's `lighting` is for opening it alone and is
ignored when it is used. What the fields mean is the
[authoring guide](fairlightui-authoring.md)'s.

### `materials`

Defines materials, each bound to its name in this file. A name the prelude
uses is shadowed here and nowhere else: the prelude's theme keeps the
prelude's. An entry is a record:

| field | takes | absent |
| --- | --- | --- |
| `roughness` | 0 to 1 | `0.5` |
| `metallic` | 0 to 1 | `0` |
| `specular` | a bare number | `0.5` |
| `anisotropy` | 0 to 1 | `0` |
| `grain` | `radial`, or `linear(angle)` | none |
| `clearcoat` | 0 to 1, a gloss lacquer over it | `0` |
| `clearcoat_roughness` | 0 to 1 | `0.08` |
| `sheen` | 0 to 1, fibres, brightest at grazing | `0` |
| `sheen_roughness` | 0 to 1 | `0.5` |
| `texture` | `none`, `noise`, `streaks`, `dimples`, `pebbles` | `none` |
| `texture_scale` | a `px` length, the largest features | `4px` |
| `texture_relief` | a `px` length, how far it rises and falls | `0px` |
| `texture_tone` | a bare number, albedo variation | `0` |
| `texture_gloss` | a bare number, roughness variation | `0` |
| `texture_stretch` | a bare number, a streak's length over width | `24` |
| `texture_detail` | 0 to 1, each finer octave's share | `0.5` |
| `texture_seed` | a whole number | `0` |

```fui
materials {
  machined = { roughness = 0.35, metallic = 1.0, anisotropy = 0.6, grain = radial }
  brushed = {
    roughness = 0.35, metallic = 1, anisotropy = 0.7, grain = linear(0deg)
    texture = streaks, texture_scale = 3px, texture_tone = 0.08, texture_stretch = 40
  }
}

scene { size = (100px, 60px); finish = { albedo = #bcbcbc, material = brushed } }
```

The prelude's four are `default`, `matte_plastic`, `anodised_aluminium` and
`lens`. A name already in the table is replaced where it stands, so every
finish naming it gets the new one, the theme's included; two files both
defining a name is refused, the prelude excepted. The table is resolved once
and cannot read the model: a material id is baked into the display list.

### `palette`

Named finishes, private to their file; an entry is a bare name there,
`finish = chassis`. It is evaluated with every scene, after the theme, and in order,
so an entry may read the theme, the model and the entries above it. The
prelude's palette, if it has one, is beneath every file's; the standard
prelude has none.

```fui
palette {
  chassis = { albedo = #343434, material = matte_plastic }
  edge = { albedo = chassis.albedo * 1.4 }
  warning = { albedo = #ff8a65 * 0.15, emission = #ff8a65 * 6, material = lens }
}

scene { size = (100px, 60px); stack { pin = 8px; finish = chassis; border = (1px, edge) } }
```

### `theme`

Replaces roles of the prelude's theme, and reaches every component the
document uses: a component asks for `theme.bg_inset` and the document says what
that looks like. It replaces and does not add -- a component that asked for
`theme.danger` would depend on whoever used it having said what that is.

| role | what asks for it |
| --- | --- |
| `bg_backdrop` | the backdrop behind everything |
| `bg_inset` | a recess: a track, a well, an unlit button |
| `bg_panel` | a panel's face |
| `knob_surface` | a knob's cap |
| `knob_pointer` | the line on a knob's cap |
| `text_label` | a label, and any `text`, `columns` or `icon` given no finish |
| `text_on_lit` | text on a lit accent |
| `accent` | an indicator: a dark window, a lens, and a lamp at six times diffuse white |

```fui
theme {
  accent = { albedo = #ffb74d * 0.15, emission = #ffb74d * 6, material = lens }
}

scene { size = (100px, 60px); finish = theme.accent }
```

A component's own `theme` is for opening it alone and is ignored when it is
used. What each role arrives as through the studio rig is
`crates/fairlightui-lang/tests/snapshots/swatches.txt` and
`swatches_light.txt`, regenerated by `tests/swatches.rs`.

### Schemes

A document is drawn light or dark, and the host says which -- what the window
system asked for, or what its user picked -- through `Document::set_scheme`.
Dark is the default. A `lighting`, `palette` or `theme` block given for one
scheme counts only in it:

```fui
palette {
  face = { albedo = #343434, material = matte_plastic }
  edge = { albedo = face.albedo * 1.4 }
}
palette light { face = { albedo = #c8c8cc, material = matte_plastic } }
theme light { bg_panel = { albedo = #d0d0d4, material = matte_plastic } }
lighting light { bloom_threshold = 2.0 }

scene { size = (100px, 60px); stack { pin = 8px; finish = face; border = (1px, edge) } }
```

What a scheme sees is the shared blocks with its own written over them. An
entry it gives is put where the shared one of that name stands, so `edge`,
below `face`, follows the light `face`. A palette name only one scheme gives
is reported, since a file reading it works until the host switches. Both
schemes are evaluated at load, so a mistake in the block not in force is found
when the file opens. A component's `palette` follows the scheme of the document
using it. A scheme is not a model slot: a control that switches it is the
host's to wire.

### The prelude

`uilib/prelude.fui` is what every document is written over: its `materials`
are the table, its `theme` declares the roles, its `palette` is in every
file's scope, and its `lighting` is the rig a document's block overrides, so it
must give every field. Each may be per scheme, and then every scheme must give
every role and every rig field. It holds those four blocks and nothing else,
is evaluated once per scheme at load against an empty model at `t = 0`, and is
a file of the document like any other, so editing it reloads what is open. It
is found at `FAIRLIGHTUI_PRELUDE`, or at `@res/uilib/prelude.fui` among the
resources: the checkout the language was built from, or else the copy
embedded in the `fairlightui-uilib` crate, as `FAIRLIGHTUI_RESOURCES` can
also say (`files.rs` in `fairlightui-lang`). A document read from a `Bundle`,
the in-memory files a host with no file system reads from, gets the embedded
prelude.

### `model`

The state the document owns, each slot with its type and its initial value. Initial values are evaluated once, before anything else is in
scope, so they are literals or arithmetic on them -- `fill(0, 100)` -- never a
read of the palette or a `let`.

```fui
model {
  input: number = 0.5
  tab: int = 0
  bypass: bool = false
  cells: [int] = fill(0, 100)
}

scene { size = (100px, 60px) }
```

**Every slot says its type**, `name: type = value`, as every prop does: a
default is not a declaration. `gain = 0` and `tab = 0` are the same text, and
one is a level a slider writes `0.37` into while the other is an index; only
`gain: number = 0` and `tab: int = 0` say which. A type also says what a
value cannot, an empty list's elements or a set of words:

```fui
model {
  items: [{ name: str, char: str }] = []
  align: start | center | end = center
  in level: db = -12db
}
```

The value is checked against it element by element, so `[]` is a list of
what the type says, and the document is checked with it: `it.nmae` over
`model.items` is found with nothing in the list.

**Every slot holds one type**, written on it or worked out from its initial
value, less the text of a string and which word a word is, and a host's
`Model::set` and a controller's `Scope::set` are held to it: `gain = 0.5`
takes `0.7` and not `"loud"`. Loaded strictly, a write of the wrong type
panics, since the document was checked against that type and a host writing
another is a bug in the host. Loaded to be edited, it is said once, among the
document's warnings, and stored, and whatever reads it repairs it: there an
edit to a slot's type can make a host that was right wrong, and a save must
not crash it. A reload keeps a slot's value only if its new type still
takes it.

| type | what it is |
| --- | --- |
| `str`, `bool`, `colour`, `finish`, `material` | those kinds |
| `range` | `{lo: number, hi: number}`, the record a slider or knob labels its readout with |
| `gradient` | `linear(angle, from, to)`, an albedo that is not one colour |
| `albedo` | `colour \| gradient`, what a finish paints |
| `number` | any number with no unit, whole or not; where a whole number is wanted it could be one, which a complete load refuses |
| `int` | a whole number |
| `px`, `pct`, `db`, `deg`, `ms` | a number in that unit |
| `word` | any word, which one not fixed: a setting its caller chooses |
| `name(T, …)` | a tagged value of that name and of arguments of those types: `bevel(px)` |
| a name starting with a capital, `T` | a type variable, below |
| any other name | that word: `center` |
| `"left"` | a string of that text |
| `[T]` | a list of `T`, of any length |
| `(T, U, …)` | a tuple of those, two or more, each in its place: `(px, px)` |
| `{ name: T, … }` | a record of exactly those fields, each named once |
| `T \| U` | either: `start \| center \| end` is a setting's words |

**A tuple says how many it holds and what each is**: `(10px, 4px)` is two
lengths, and `(1px, theme.bg_panel)` a width and a finish, so bound to a
`let` it is still checked where it lands as a `size`, a `padding`, a
`radius` or a `border`. A list is refused there whatever it holds, a prop
typed `[px]`, what `fill` makes and `[1px, 2px]` alike: those properties
read a tuple. A list's elements are of one type, the join of what is
written: `[1, 2.5]` is a list of numbers, made bare, as an `if`'s arms
are.

**A prop or slot that says no type is refused**, in every load, as a file
that will not parse is: `gain = 0` could be a level a slider writes `0.37`
into or an index, and only its type says which. The error's help says which
type the default would make it. A host writes a slot typed `int` with
`Value::int`.

**A slot holds plain data**, the state a document shares with its host, so
it may not be typed `finish` or `material`, which are the document's own. A
record in a slot is a record, and becomes a finish where it lands in one:
`finish = model.f` draws it, and `model.f * 0.5` is refused. A host that
edits a finish keeps all of it but the material in a record,
`look: { albedo: albedo, emission: colour }`, and the document
makes the finish of that and a material it names; a host that chooses a
look keeps a word or a flag in a slot, and the document chooses the finish.

A document with a `model` is self-contained: the viewer loads it and gestures
work with no Rust. One without is a picture, still laid out and hit-tested.
A slot is read as `model.x`, or by a computed name as `model[p.slot]`; a slot
the model does not have is an error with a suggestion. The name is a string
the file writes, such as a table's `{ slot = "atk" }`, so the check pass knows
which slots it may be; one whose text is not known, a `str` slot's or one
built by interpolation, is refused, and a family of like values is a list slot,
`model.cells[i]`, instead. Used as a component,
the model is the interface, and `in` and `out` mark which way a slot carries
state.

### `events`

```fui
events { undo(); redo(); level(int); move(int, int) }
```

What the file's controls may say, each by its name and the types of what it
carries. A control says one with `says`, written as a call: `says =
undo()`, `says = level(i)`. The event goes to the controller of the
innermost controlled instance the control is in, which hears it in `apply`
as an `Event`, its name and its arguments: `Scope::says(&action)`, or
`Document::says` for a host with no controller.

An event is declared by the file that writes the call, and checked there: a
call to an event the file does not declare is refused, as is one carrying
the wrong number of values or one of the wrong type, and so is a string in
`says`, which is how words were said before there were events. A component
whose control says one of its props -- `lib_button`'s `says = says` --
takes an event from its caller, and the caller's call is checked against
the caller's `events`, through as many components as pass it on. The prop
is generic, `says: E = ""`, and the empty string says nothing, which is how
a library button given no event is the button its `bind` makes it.

An event may not share a function's name, `round`, which a call to it would
be, and is declared once. A second `events` block adds to the first.

### `scene`

What is drawn: a `stack` filling the viewport, whose `size`, in pixels, is
required and is the size the host opens at. It reads only what a root can use
(see [What each element reads](#what-each-element-reads)); the
rest is reported, since it has no siblings and is never routed to.

A host scales a scene to its window, letterboxed, unless the scene says
`fill`: then the viewport is the window, in the scene's pixels -- logical
pixels on a desktop, dp on Android -- and `size` is the viewport only where
there is no window, as for a PNG or a test. `window` reads as the viewport
either way, so a document lays out for the shape it is given:

```fui
let wide = window.w > window.h

scene {
  size = (412px, 916px)
  fill
  row {
    wrap; gap = 10px
    column { w = if wide { (window.w - 10px) / 2 } else { window.w }; … }
    column { w = if wide { (window.w - 10px) / 2 } else { window.w }; … }
  }
}
```

`size` and `fill` are read before the viewport is known, so a `size` made
from `window` is refused. A `let` may read `window`: the scope is made with
the host's window as a guess, and made again with the viewport if something
read the guess and it was wrong.

`window.inset` is how far in from each edge the system draws over the
window: on a phone, the status bar, the navigation bar and a camera's
cutout, which move as it turns. It is nothing where the host has no such
thing, and for a scene that does not fill. `padding`, `margin` and `pin`
take it whole, so `column { pin = window.inset; … }` keeps a scene's
content clear of them while what is under them is painted to the edge.

The viewer lays a filling scene out in its
canvas, and `--png --size WxH --zoom Z` at WxH over Z. A plugin's window is
the scene's size and a plugin host does not tell it a window.
`swatches/mobile.fui` is one, upright and on its side.

---

## Binding

> **`bind` names the model slot a control reads for its display and writes when
> the user acts. Nothing else in a document writes anything.**

```fui
model { input: number = 0.5; tab: int = 0; bypass: bool = false; cells: [int] = fill(0, 4) }
events { undo() }

let p = { slot = "input" }

scene {
  size = (200px, 40px)
  row {
    gap = 4px
    stack { id = input; bind = model.input; role = knob; travel = vertical(200px); w = 20px; h = 20px }
    stack { id = (cfg, 0); bind = model[p.slot]; role = slider; travel = horizontal(own); w = 40px; h = 20px }
    for i in 0 .. 3 {
      stack { id = (btn, i); bind = model.tab; value = i; role = button; w = 20px; h = 20px }
    }
    stack { id = byp; bind = model.bypass; role = checkbox; w = 20px; h = 20px }
    stack { id = undo; says = undo(); role = button; w = 20px; h = 20px }
    stack {
      id = (c, 1); bind = model.cells[1]; value = 1; alt_value = 0; role = button; w = 20px; h = 20px
      elevation = if pressed { -0.5px } else { 1px }
    }
  }
}
```

| what is written | what it makes |
| --- | --- |
| `role = slider` or `knob`, `bind` and `travel` | a dragged control; the slot holds a position, 0 to 1 |
| the same with no `travel` | settable by the host and the keyboard, not by dragging: a numeric field |
| `role = button`, `bind` and `value` | a button: a press writes `value`; lit when the slot equals it |
| several buttons, one slot, a `value` each | a tab row or radio group |
| `role = checkbox` and `bind` | a toggle: a press flips the true-or-false slot |
| `alt_value` | what a right click on a button writes |
| `role = button` and `says` | a button that writes nothing: a press says the event to the controller, every press |
| `strokable` | acts on the press, and a drag writes the same payload to each box along its row or column, turning corners with the drag, that held what the first did |
| `bind = model.cells[i]` | reads and writes element `i` of a list slot alone; out of range is reported and binds nothing |
| no `bind` | not interactive: no `SET_VALUE` is declared, so the router will not grab it |

A dragged slot holds 0 to 1 whatever it controls; a knob's dB or a slider's
milliseconds are labels or mappings in the document (`range` on a uilib
control), never stored. A box with a `bind` must have an `id`, and one without
is a placeholder. A cancelled gesture puts back the value it started from.

**A control's role says what kind it is.** A box with `bind` or `says` is a
control, and its `role` decides what it does when acted on, and so what else
it may be written with:

| `role` | it is | a press or drag writes | written with |
| --- | --- | --- | --- |
| `button`, `list_item` | pressed | its `value`, its `alt_value` on a right click, or nothing, saying its event | `value` or `says`, and `alt_value` |
| `checkbox` | toggled | the opposite of what its true-or-false slot holds | no `value`, `alt_value` or `says` |
| `slider`, `knob` | dragged | a number from 0 to 1 | no `value`, `alt_value` or `says` |

A control with no `role`, a role that is no control (a bound `label`), or
one written with what its kind does not take -- a `slider` with a `value`,
a `button` with neither a `value` nor a word -- is refused, at load where
the role is named and at the frame where it is worked out. How a drag feels
is not the role's: `travel` and `wheel` say it, so a `knob` may be dragged
sideways. A `field` is a `text_field` without being told, and refuses a
`role`. A `role` on a box that is no control says only what it is called, so
a read-only knob is a `role = knob` with no `bind`.

**A button that means "do this" says it.** `says = undo()` makes a box a
button that writes nothing: no slot holds UNDO, it is never lit, and every
press is heard, by the controller of the innermost controlled instance it is
in, through `Scope::says(&action)`; a host with no controller reads it with
`Document::says`. The event is declared in the file's `events` block, which
is what it is checked against (see `events` above). A box with `says` needs
an `id`, as a bound one does. One with both `says` and `bind` says, and
writes nothing, unless `says` is the empty string, which says nothing: that
is how a library button passes along an event it was not given and is
otherwise the button its `bind` makes it.

**The slot holds what the control writes.** A dragged control's slot holds a
bare number: bound to anything else it is refused, at load where the slot's
type is known and when drawn where it is not, rather than drawn at 0. A
checkbox's holds true or false, and a `field`'s a string. A button's slot
holds its payload's type, so `value = 2` on a slot that starts `false` is
refused. A `readout` says where a control is, so it needs a slot
that holds a number.

**`id` is identity, `bind` is storage.** The id is what a gesture holds onto
across frames, `Id::new` hashed FNV-1a; `(cfg, i)` is
`Id::new("cfg").indexed(i)`, and inside a component instance with `id = board`
the same control is `Id::new("board/cfg").indexed(i)`. A slot that holds an
id is typed `(word, int)`.

A host and a component's controller write the model too; the rule is about the
document. Which slots a controller may write is what `in` and `out` say.

---

## `for`, `if` and `let`

| form | |
| --- | --- |
| `for x in xs { … }` | once per element of a list |
| `for (i, x) in xs { … }` | with the index, from 0 |
| `for i in 0 .. 8 { … }` | counts: half-open, whole steps, so eight times; whole bounds, each a whole number as an `int` property is, so `0 .. 2.0` is refused, and at most 65536 steps. `..` is a `for`'s alone, and is refused anywhere else |
| `for x in xs key x.id { … }` | each repetition named by its key rather than its place |
| `if c { … }` | `c` must be a boolean |
| `if c { … } else if d { … } else { … }` | `else` on the closing brace's line |
| `let name = expr` | bound for the rest of the enclosing block |

```fui
model { tab: int = 1 }

let names = ["MAIN", "CONFIG", "FX"]
let level = sin(t * 34.3775deg) * 0.5 + 0.5

scene {
  size = (200px, 60px)
  column {
    row { for (i, name) in names { text { content = "{i}:{name} " } } }
    if model.tab == 0 {
      text { content = "MAIN" }
    } else if model.tab == 1 {
      text { content = "CONFIG {fixed(level, 2)}" }
    } else {
      text { content = "FX" }
    }
  }
}
```

A `let` is not a variable: there is no assignment, and it is re-evaluated
with every scene, which is why `level` above animates. Document `let`s bind in
order after the theme, the palette and the props, so a later one may read an
earlier one and not the other way round.

**Identity.** Every element is identified by where it is written: its place in
its block, the `if` arm, the component instance it is inside, and for a
repetition its place in the list. That identity is the `Key` every node it
builds carries into the display list, which is what anything carried from one
frame to the next -- a transition, an appearance, a texture variant -- attaches
to. So by default a list that reorders moves each identity to whichever row
now sits there. `key` names each repetition instead, by a number, a string, a
boolean or a name, so a row that moves keeps its motion and its texture. Two
repetitions with one key are reported and the second is keyed by its place. A
key does not reach a component instance's state, which is kept under the `id`
written on it: `id = (cells, i)` still follows the index.

A list of records plus a `for` is how a document carries a table, and covers
much of what a component would otherwise be for. The same subtree in two
unrelated places is a component.

---

## Components

A component is a document another document uses as an element. Nothing marks
a file as one: `uilib/button.fui` opens in the viewer on its own, and is also
what this uses:

```fui
use uilib/button as lib_button

model { fresh: int = 0 }

scene {
  size = (200px, 40px)
  row { lib_button { id = fresh; slot = model.fresh; value = 1; label = "NEW" } }
}
```

A `use` names a library's module, unquoted and without the `.fui`, or a file,
quoted. A library module is found wherever the document is: `uilib` is the
one library, the controls of `uilib/`, read from the checkout the language
was built from or else embedded in it (`plan-vio.md`). A misspelt library or
module is said with the nearest and with what there is. A file's path is
relative to the file that says it and written out, with nothing
interpolated; a document's own components are files beside it, and inside
uilib the controls use each other that way, `use "style.fui" as style`.
Each file is loaded once however many use it, by either form; a file
that ends up using itself is refused with the chain; a file with no `scene`
is definitions, below, and not an element. The alias may not be a built-in's name or one already used in
the file.

**The interface is `props` and `model`.** A prop is a `let` the caller may
override, a bare name inside the component, whose default may read the
palette, the model and the props above it (`active = model.slot == value` is
`uilib/button.fui`'s); a prop may not take a placement name. A model slot is a
place: passed one -- `slot = model.fresh`, `slot = model[p.slot]`,
`slot = model.muted[i]` -- the instance reads and writes the caller's; not
passed one, it is the instance's own, starting at its default. A model slot is
never passed a plain value.

**An argument is typed by its parameter's type**: what is written on it,
`align: start | center | end = center`, as on a model slot. An argument is held to it: a
number of the same quantity, a record of exactly its fields, each of a type
that fits, and so on. The component's body was checked against that type, so this is
what makes the check sound across the boundary.

**A parameter typed by a variable is generic.** `value: T = 1` and
`slot: T = 0` say that the two hold one type, whatever the caller gives,
and an instance's pair takes the type of the first given, or its default's.
Inside the component they are opaque: written by a control, compared,
interpolated or passed on, and any other use of one is said there, at the use, rather
than at every caller. A variable is scoped to its file's interface.

**A generic parameter is opaque.** There is
no trait system, so a generic parameter is opaque: the body may do with it
only what every value supports. That is to write it into a slot through a
control -- `bind = model.slot; value = value` on a `row`, `column` or `stack`
-- to compare it, `model.slot == value`, to interpolate it, `"{value}"`, or
to pass it on whole to a generic parameter of a component it uses,
`lib_button { slot = model.slot; value = value }`, which holds it as
opaquely. All but interpolating say the parameters involved hold one type,
the last as the component passed to holds its own, so each instance is
held to giving them one: `uilib/switch.fui` takes a bool slot and a bool
`value` as readily as a number and a number, and refuses a number and a
bool. Any other use is said at the use, in the component.

| an instance takes | |
| --- | --- |
| `id` | scopes the ids and state inside it |
| each prop | a value |
| each model slot | a place |
| placement: `w`, `h`, `size`, `min_w`, `min_h`, `max_w`, `max_h`, `aspect`, `square`, `grow`, `shrink`, `basis`, `align_self`, `margin`, `at`, `pin`, `pin_x`, `place_x`, `place_y`, `visible`, `dim` | replaces what the component's root says, field by field; where it sits is the caller's alone |
| `seed` | seeds everything inside it |
| `enabled` | turns off everything inside it, and the body; see [Turned off](#turned-off) |
| a body | built where the component writes `children`, in the caller's scope |

Anything else on an instance -- `finish`, `padding`, `transition` -- is
refused, with a note to declare a prop if callers should vary it: how the root
lays out its children and what it looks like are the component's.

**Where an instance sits is the caller's.** A `pin`, `pin_x`, `at`,
`place_x` or `place_y` on an element at the top of a component places it in
the component's own scene, which exists only when the file is opened on its
own, to preview it. Used as a component, those are dropped: the instance is
in its caller's flow unless the caller positions it, as it would position an
element of its own. So a component that fills its preview with `pin = 0px`
is still laid out in a column its caller puts it in, given only `h`. Sizes
are another matter, and a root's `size` stands until the caller replaces it.

**Ids and state are scoped by the instance's `id`.** Inside `id = fresh`, a
control written `id = hit` is `fresh/hit`, and the instance's own slots live in
the one model under the same path, `fresh/slot`. An instance with state of its
own must have an id; one whose every slot is passed, or that has none, needs
none. An instance an `if` stops drawing keeps its state.

| slot marked | the caller writes | the component writes | its controller hears a change |
| --- | --- | --- | --- |
| `in fresh = 0` | yes | no: a control bound to it is reported at load | yes |
| `out solved = false` | no | yes | no, being what changes it |
| `slot = 0` | yes | yes | yes |

**A slot passed is held to the caller's type by its flow.** A slot is a place,
so whether the component's type may differ from the caller's depends on who
writes it. An `in` slot is only read, so the component may take less than the
caller holds: a caller's `{ a, b, c }` passed to an `in r: { a: number, b:
number }`. An `out` slot holds just what the caller's does, as a slot both
read and written does: the component writes it, and its own expressions read
it too, so a caller's `number` in an `out c: int` would be read inside as
whole. A component taking `{ a, b }` of a caller's `{ a, b, c }` could write
back a record with no `c`. At run time a controller's write is held to both:
the component's type, and the type of the place it lands in.

**What travels.** The component's palette, props and `let`s go with it;
nothing of the caller's reaches in except through an argument, bar the theme,
the prelude's palette and `t`. Its materials are its own; the caller's reach
it as arguments.
Its `lighting`, its `theme` and its scene's `size` and `finish` are for opening
it alone. A mistake in a component is reported against the component's file,
and a host watching a document watches every file it uses.

**`id = self`.** A control inside a component written `id = self` has the
instance's own id instead of a name under it: `pad { id = (tab, 1) }` presses as
`Id::new("tab").indexed(1)`, as the control written out in place would, so
moving a control into a component, or the component into a file, changes no
id a host or a test uses. It is one id, so a second `self`, or one inside a
`for`, is refused at load; an `if`'s arms count as one. An instance whose
component has a `self` needs an `id`, and an instance's own `id` cannot be
`self`. In a document opened alone, `self` is the name `self`.

**Components written in a file.** `component name { … }` at the top level
holds what a file holds -- `props`, `model`, `palette`, `let`, `use`, a
`scene`, and components of its own -- and is used by `name` as a `use`d file
is, with the same isolation: none of the file's palette, props or `let`s
reach it. What it shares is element names: the file's `use`s and the
components written above it, and what the file sees if it is itself written in
one. Seeing only those above, two cannot use each other. Its name may not be
a built-in's or one already used. So moving one to a file is the braces'
contents into the file and `use "file.fui" as name` in its place, and a `use`
in the new file for each of the old file's elements it named; the loader says
which, as an element it does not know. Each is a module of its own, keyed by
its file and its name, so a host controller, which is put behind a file, cannot
be put behind one yet.

**Definitions.** A file another `use`s that has no `scene`, or a `defs name
{ … }` block, is definitions: `let`s and a `palette` (per scheme too), with
`materials`, `use`s and `defs` of their own, read only qualified --
`style.press`, `phone.amber` -- and drawing nothing. Anything else in them, a
`model`, `props`, a `scene`, a `theme`, `lighting` or a `component`, is
refused at load, and one used as an element is reported and drawn as a
placeholder. Their scope is an instance's with no slots: the theme, the
prelude's palette, `t`, `window`, `text_scale` and their own definitions, and nothing of the
reader, so a value is the same wherever it is read, and one a caller should
vary is a prop or a theme role instead. They are evaluated once per pass over
the document, the first time anything reads them, and bound as a record by
the name they are used as, so `style.lable` is the check pass's "no field"
with a suggestion. A component written in a file reads the `defs` above it as
it uses the components above it, and moving either out of the file is the
braces' contents into a file and a `use` in its place.

The library's controls -- `button`, `switch`, `toggle`, `float_switch`,
`knob`, `slider`, `stacked_slider`, `response_slider`, `meter`,
`stereo_meter`, `scrollbar`, `sash`, `field_row`, `tree_row`, and the
furniture `panel`, `heading`, `cell` and `bar` -- are tabled, props and slots,
in the [primer](fairlightui-language-primer.md).

---

## A complete document: the compressor

The front panel of a compressor, everything live, controls from `uilib/`. It is
`crates/fairlightui-lang/examples/compressor.fui`, byte for byte bar its header
comment.

```fui
// compressor.fui

use uilib/button as lib_button
use uilib/heading as lib_heading
use uilib/panel as lib_panel
use uilib/knob as lib_knob
use uilib/slider as lib_slider
use uilib/response_slider as lib_response_slider
use uilib/stereo_meter as lib_stereo_meter

lighting {
  key_azimuth = -25deg
  key_elevation = 55deg
  key_intensity = 1.05
  ambient = 0.14
  exposure = 1.0
  normalize
}

palette {
  bg = { albedo = #343434, material = matte_plastic }
  // The meters' other two hues, which no control asks for by role.
  accent_gr = { albedo = #ff8a65 * 0.15, emission = #ff8a65 * 6, material = lens }
  accent_output = { albedo = #aed581 * 0.15, emission = #aed581 * 6, material = lens }
}

model {
  input: number = 0.5
  attack: number = 0.12
  release: number = 0.12
  knee: number = 0.2
  ratio: number = 0.08
  response: number = 0.5
  tab: int = 0
}

let db_scale = [
  { text = "+20", at = 0.0  }
  { text = "0",   at = 0.25 }
  { text = "-20", at = 0.5  }
  { text = "-40", at = 0.75 }
  { text = "-60", at = 1.0  }
]

let params = [
  { slot = "attack",  label = "ATK",   unit = "ms", range = { lo = 0.01, hi = 200 }  }
  { slot = "release", label = "REL",   unit = "ms", range = { lo = 10, hi = 2000 } }
  { slot = "knee",    label = "KNEE",  unit = "dB", range = { lo = 0, hi = 30 }   }
  { slot = "ratio",   label = "RATIO", unit = ":1", range = { lo = 1, hi = 40 }   }
]

// Meters are outputs, not controls, so they run off the clock until something
// drives them. A plugin replaces this with a read from its own model.
//
// `sin` takes an angle, so the clock is turned into one: `deg` is a unit like
// any other, and it survives the multiplication.
let level = sin(t * 34.3775deg) * 0.5 + 0.5

let meters = [
  { label = "IN",  accent = theme.accent,  level = level,              down = false }
  { label = "GR",  accent = accent_gr,     level = 1 - level * 0.6,    down = true  }
  { label = "OUT", accent = accent_output, level = level * 0.85 + 0.1, down = false }
]

scene {
  size = (840px, 340px)
  finish = theme.bg_backdrop

  row {
    w = 840px; h = 340px; gap = 1px
    clip
    finish = bg

    // Left: a knob on a panel.
    lib_panel {
      w = 200px
      column {
        pin = 0px; justify = center
        row {
          justify = center
          lib_knob {
            id = input
            slot = model.input
            label = "INPUT"
            accent = theme.accent
            diameter = 100px
            range = { lo = -36, hi = 36 }
          }
        }
      }
    }

    // Middle: meters in a recess. The recess is a negative elevation and a
    // groove, not a darker colour.
    stack {
      grow = 1
      finish = theme.bg_inset
      elevation = -1px; profile = groove(2px)

      row {
        pin = 0px; gap = 8px; padding = 6px; justify = center
        for m in meters {
          lib_stereo_meter {
            label = m.label; accent = m.accent
            left = m.level; right = m.level * 0.92
            top_down = m.down; marks = db_scale
          }
        }
      }
    }

    // Right: a panel of response controls.
    lib_panel {
      w = 200px
      column {
        pin = 0px; padding = 8px; gap = 4px; justify = center

        lib_heading { content = "RESPONSE"; type_size = 9px; tracking = 1px }

        for (i, p) in params {
          lib_slider {
            id = (cfg, i); slot = model[p.slot]
            label = p.label; unit = p.unit; range = p.range
          }
        }

        lib_response_slider { id = resp; slot = model.response }
      }
    }
  }

  // A row of mode buttons, one lit. Three buttons, one slot, one index each.
  row {
    at = (6px, 300px); gap = 4px
    for (i, name) in ["MAIN", "CONFIG", "FX"] {
      lib_button { id = (btn, i); slot = model.tab; value = i; label = name }
    }
  }
}
```

There is no callback, no property declaration, no component signature and no
`apply`: `slot = model.tab` with `value = i` is the whole mechanism by which
the tab row switches and looks pressed. The CONFIG and FX views would be an
`if model.tab == 1 { … }` around another column.

The other checked-in documents:

| document | what it shows |
| --- | --- |
| `crates/fairlightui-lang/examples/swatches.fui` | materials, profiles and emitters with no model and no controls: the file to copy when tuning a look |
| `crates/fairlightui-lang/examples/tiles.fui` | a 1920x1080 scene on a 30px module, placed by arithmetic on `at` and `size` |
| `crates/fairlightui-view/examples/showcase/showcase.fui` | every capability on five pages -- one `if` chain on `model.page`, five `lib_button` tabs, every table a `for` over records -- with a RIG page of sliders and a SHADING row of switches driving the rig; its `main.rs` only writes a waveform into the model |
| `crates/fairlightui-view/examples/nonogram/` | five documents and a Rust controller behind a component |
| `crates/fairlightui-inspector/src/inspector.fui` | the viewer's own sidebar, a component for each page, each with Rust behind it |
| `swatches/*.fui` | sheets for looking at the library, controls, cylinders, elevation, motion and appearance; `library.fui` is every uilib component and prelude role, with no rig or theme of its own |

`tests/documents.rs` parses, evaluates, lays out and drives the first three
with synthetic gestures, holds every page to the size it declares, and holds
the check pass silent against them. `tests/components.rs` exercises
components and `tests/uilib.rs` snapshots the library.

---

## The interpreter

### Where it sits

`fairlightui-lang` depends on `fairlightui-core` and `fairlightui-icons`;
the hosts depend on it. It carries no
document-format dependency: expressions are the core of the language, and
every general-purpose format -- KDL, RON -- makes them second-class strings
whose error offsets must be mapped back through the host format. What it uses
is `bcts`, a token and brace toolkit, so brace matching recovers and a unit
suffix and two tokens' adjacency are read off spans.

| type | crate | does |
| --- | --- | --- |
| `Document` | lang | the parsed files; `scene(t, metrics)`, `apply(action)`, `pointer(hover, pressed)`, `set_scheme`, `binding_of(id)`; `model` is public |
| `Hosted` | lang | a `Document` plus the last good scene and the controllers; `control(file, factory)`, `control_root(factory)`, `tell`, `frame`, `reload`, `back` |
| `DocumentApp` | host | `Hosted` as an `App`, for any host; `DocumentApp::hosting(hosted)` for one with controllers set |

```rust
use fairlightui_view::document::DocumentApp;

fn main() {
    fairlightui_view::run(|_| DocumentApp::open("compressor.fui").unwrap_or_else(|e| panic!("{e}")))
}
```

**A host that owns state the document shows** writes it into
`Document::model` before the scene is built, and reads a click back through
`Document::binding_of`, which maps an id to the slot and payload its `bind`
declared. That is how the showcase's waveform arrives. Opened alone, the
same file draws its defaults.

**Rust behind a component** is a `Controller` on every instance of a component
file:

```rust
let mut hosted = Hosted::new(Document::open("nonogram.fui")?);
hosted.control("board.fui", |path| Box::new(Board::new(/* ... */)));
```

| method | called |
| --- | --- |
| `start` | before the instance's first frame, and after a reload, which starts the model over: write what it shows |
| `apply` | on every intent on a control inside the instance, after the document has applied the binding |
| `changed` | when a slot the instance reads (not `out`) was written by something other than this controller |
| `laid_out` | after every frame built, with the scene: what only the layout knows, as how many lines of a list fit; a write that changes a slot builds the frame once more |
| `frame` | before every frame, with the time: what moves with the clock, as a meter's level; with `ticking`, which says it does, so a host builds a frame at every refresh |
| `message` | a message another thread sent on the host's `Link`: what that thread has for the model, which a frame is built after |

Each gets a `Scope`, which reads and writes the instance's slots by the
component's short names (`get`, `set`), names its controls
(`id("cells").indexed(i)`), says what the control an intent came from is
bound to by those names (`bound`) or what it says (`says`), and knows its path. The file says everything its
controller touches: a read of a name the component does not declare panics,
and so, when loaded strictly, does a write to one, or to an `in` slot.

Loaded to be edited, an edit to the file can make a controller that was right
wrong -- a slot renamed, made an input, or holding another type -- and a save
must not crash the host. So there a write to an undeclared name or an input
is said once and dropped, and a controller that panics, as one reading a
renamed slot does, is said, stopped, and made again by the next reload, when
the fix is being tried. The rest of the document goes on drawing. Instances talk through the slots they are passed -- the
nonogram's NEW button writes `model.fresh`, the board is passed it as its
`in fresh`, and its controller hears `changed("fresh")`. What a controller
writes in answer is delivered in rounds, and controllers still answering each
other after 32 rounds panic, naming the slots. A controller is made when its
instance is first drawn and lives as long as the `Hosted`, across the instance
going away and across reloads. The Rust side is [demos](fairlightui-demos.md)'s.

### What a frame is a function of

Inside `doc.rs`, a `Document` is three parts:

- a `Program`, what loading made: the modules, the prelude's theme, palette
  and rig per scheme, and the material table;
- the frame state: the model, the pointer, the focus, the window and its
  insets, the scheme;
- what the last frame said, which `apply` and `binding_of` read.

What evaluates and builds a frame is a `Pass`, which holds only `&Program`
and a `Said`, where everything it produces goes: warnings and the module each
is in, bindings, carves, instances seen, instance slots read at their
default. Everything else it reads, it reads from its `Env`. The frame state
reaches the `Env` as an `Inputs` -- model, `t`, scheme, the host's window,
the pointer -- and the `Env` hands it out only through methods: `t()`,
`viewport()`, `host()`, `pointer(id)`, `scheme()`, `theme()`, `slot`,
`slot_element`, `stored`, `held`. So whatever a frame's picture depends on is
something an `Env` was asked for, and the compiler holds the build code to
that: a `Pass` has no `Document` to reach past it with. Each pass's `Said` is
taken by the document when the pass ends; the warnings are rendered then.

This is the ground for building incrementally: an element's subtree is a
function of the reads its `Env` answered, so logging them there is complete
by construction, and replaying a `Said` is replaying all it did besides its
nodes. The focused field's text and caret are drawn after the build, in
`Document::fields`, and are not a pass's.

The logging is `env::Trace`, on while `Document::set_reuse` says to check.
Each element open on the build is a `Frame`, but for a leaf -- an element
with nothing inside it that is not a component's instance -- which is kept
only with the element around it, whose reads its are. A read goes to the
innermost,
with where it was made; when an element closes, each read of its own that is
from outside the element around it goes on to that one, which asks the same
questions of where it was made. An element writes a question down once a
pass, keyed by the question, and shares the read with the elements around
it. What a read is to an element:

- a name its own scope bound before it began -- the scope it began in, a
  local below the count it began at, or the file -- is `Read::Scoped`; one
  bound since, or in a scope made inside it, is its own and not traced;
- a name no scope the reader sees bound is `Read::Unscoped`, with the
  prelude palette's value if it has one, and whether the reader was the
  element's own scope, where a name bound since would be found;
- the model (by where a slot is stored, `Model` and `Held`), the clock, the
  viewport, the host's window, the pointer on an id, the scheme and the
  theme are read by everything open;
- a name read in a caller's scope -- what an instance's `children` are
  built in -- is the element's input `hop` callers up, if bound before the
  element began, and asked again there through `instance.children`;
- the model is read as narrowly as it was asked: a slot whole, one element
  of a list, a list's length, or whether a slot is there; and an instance's
  slot as the value it reads as, the stored one or else its default
  (`Defaulted`, and the default carried in `Element` and `Shape`), since the
  first intent stores every instance's defaults, which changes no value;
- a name read in a scope the element cannot reach, or every name there is,
  for a suggestion, makes the frame opaque: it cannot be asked again.

A definitions module is evaluated once a pass, so what evaluating it read
is kept with it and replayed into whoever uses it after. An element's
`Context` -- its path, the instance it is in, the module running, and the
key scope and seed the builder would give a node with none of its own --
must be the same too. `Env::still` asks a frame's reads again, without
tracing them. `Pass::element` keeps a record of each element for the next
pass, in build order (`Memo`): its context and reads, its range of the
tree's nodes, and its range of each of the pass's `Said` lists.

Under `Reuse::On`, a document's default, an element whose record still holds is not built.
`Pass::keep` splices its nodes from the builder's last tree
(`Builder::splice`, which keeps the tree before as well as the tree being
built), says again what it said, carries its record and those of everything
inside it forward with their ranges moved, and asks its reads again through
`Env::reask`, so the elements around it read them too -- and a kept element
that read the clock still tells the host the frame moves with it. What is
decided over the whole tree, the actions of unbound controls and carves that
name nothing, is undone once the frame is drawn, so the last tree is what
its elements built.

### The element table

`build::lookup` matches the eight names to constructors:

```rust
pub type Ctor = fn(&mut Builder, &Props, &Bound, Kids<'_>) -> Result<NodeId, Diag>;
```

`Props` is the property bag, `Bound` what `bind` resolved to (slot, payloads,
lit, pressed), and `Kids` builds the children in the evaluator's scope.
`schema::ELEMENTS` says which properties each name has, held by test to
`build::ELEMENTS`' order. The `Props` readers take a `schema::Prop`, so a
reader asking for a name the schema does not have fails to compile, and each
falls back to the schema's default with a diagnostic naming the property.
There is no table an application can add a Rust element to: a new element is
a component, with a controller where it needs behaviour.

### The check pass

`check.rs` walks the whole tree once at load and types the *expressions*,
where everything else reads a *value* when a property asks for one. So it sees
a branch nobody took, a loop over an empty list, and the units on both sides
of an operator.

It is bidirectional: `synth` infers a type, and `check` verifies an
expression against the `Want` its position declares. It has to be, because
four constructs have no type until a property receives them -- a bare name, a
tagged call, a record in a paint position, an empty list -- and because pushing
a want into both arms of an `if` refuses the wrong arm *at* the arm:

```text
Warning: `finish` takes a finish, and this is a bare colour
   ,-[arm.fui:5:78]
   |
 5 |     stack { w = 20px; h = 20px; finish = if model.on { theme.accent } else { #202020 } }
   |                                                                              ^^^|^^^
   |                                                                                 `----- a colour
```

What it knows comes from the document: a slot or a prop is typed as it says,
`theme` is a closed table, `let`s are inferred in order, and a `for` over a
literal table of records types its binding, so `p.rnage` is caught without the
loop running. A table of unlike things is one of them: `[sans, mono]` is one
of two words, and `{ e = ogee }, { e = none }` a record whose `e` is one of a
record and a word, each checked where it lands. A string's text is known where
it is written and cannot change, so `model[p.slot]` over a table of slot names
is typed as those slots, and named otherwise is refused; a slot's or a prop's string can change, so its text
is not kept. It checks:

- every element's properties against the schema; a required one missing; one written twice
- an element name neither built in nor used
- rig and material fields, and the theme's roles
- units in arithmetic and in a function's arguments, a function's numbers being numbers, and the wants of tagged values
- operations on the wrong kind, in the evaluator's words: a condition that is not true or false, a `for` over what is not a list, `and`, `or` and `not` on what is not a boolean, arithmetic and orderings on what is not a number, a field of what has none, an index into what is not a list, a model slot named by what is not a string or a string naming no slot
- what a bound control's slot holds: a bare number for one that is adjusted, a string for a `field`, the payload's type for a button
- a name in a string's hole that names nothing: `"{lable}"` would show the word "lable"
- component arguments: one the component does not take, one not of its parameter's type, a generic group given two types, a slot passed a plain value, a write to an `in` slot, a slot of another type than the caller's in the direction its flow forbids
- a palette name only one scheme gives
- a name read before the file binds it: a file binds its theme, its definitions, its palette, its props and its `let`s in that order, each seeing those before it, so a palette entry reading a `let`, or the theme reading definitions, would otherwise evaluate the bare word and fail far from where it is written. A colour a palette is made from goes in `defs`. When such a mistake fails the load, what the check pass said comes first in the error
- a `stack` with children, in a `row` or `column`, that neither gives itself nor is given a length on an axis -- a box of no size with its contents hanging off its corner; the cross axis only when the parent's `align` is not `stretch`, and nothing when it is placed by `pin`, `pin_x` or `at` or the `align` is computed; and the same of an instance whose component's top is such a stack, sized by neither the component nor the caller, since a top's own `pin` or `at` is dropped where it is used

Everything it finds is a warning, and the frame's reader of the same mistake
at the same span is then dropped as a duplicate. So the two word a mistake
alike and put it at the same span: a reader holds a tagged call's value and
not its arguments' spans, so a wrong argument -- `bevel(2)` -- is reported at
the call, in words about the argument ("a profile's width is a length"), with
the argument underlined beside it. **`Ty::Unknown` is
load-bearing**: a checker that reports what it is not sure of is worse than
none, so every rule goes quiet on it, and the checked-in documents load with
nothing said (`strict_says_nothing_about_the_checked_in_documents`).

**A complete check** is the other answer, for validating rather than editing:
it reports every expression it cannot type, where it first becomes
undecided and not again at what is built on it, and every union of types
used where only one will do. An `if` whose arms differ, or a list whose
elements do, is one of their types, a union, `if wide { 1px } else { 1deg }`
being a length or an angle, and a position holds each member to its rule.
What it cannot type: a number whose unit depends on its arguments, a slot
named by a computed string among slots one of which it cannot type, an empty
list, which says nothing of what it holds, and a word a prop or slot is typed
by its default as, or a string of text not written whole, landing where only
some words are taken -- a setting, a profile, a travel, a grain, a motion, a
length's `auto`, an edge's `none` -- since a caller may give any. The last
are what a binding's type is for: `p: flat | dome = flat`.
A document that loads completely and draws a frame is wrong, if at all, only
in ways no type says: an index past the end, a duplicate `key`.

Every check holds a value it can type to where it lands, wherever it came
from, as a literal written there is held: a name or call held in a `let` to
a profile's, a travel's, a grain's or a motion's forms; a material a finish
names, literal or held, to the materials in scope, said at the finish in
the reader's own words (`props::no_material`) so that a lenient load says it
once; a carve's fields to a carve's, and an outline's list to a width and a
finish. Each is certain, so normal mode says it too. The rules `satisfies`
lets through because a value *could* be right are exactly those a complete
check refuses (`check::could_be`); in gradual terms, the casts left in what
is meant to be the static fragment. [The core calculus](fairlightui-calculus.md) writes
all of this down as rules, with the theorems each mode is meant to satisfy.

### What a mistake costs

A diagnostic has a **scope**: what it damaged, and so what is still drawn.

| damage | scope | what is drawn |
| --- | --- | --- |
| a colour out of range, a name matching no material | value | the repaired value; the element whole |
| a rig or material field that does not exist or will not read | field | the rest of the block, as though the line were not there |
| a property whose value will not read, or a name the element does not have | property | the element without it, at the schema's default |
| a missing required property, an unknown element, a property whose expression will not evaluate, a bound box with no `id`, an instance with state and no `id` | element | a placeholder in the element's own box |
| a `let`, `if` or `for` that will not evaluate, a duplicate `key` | item | its siblings: no binding, neither arm, no repetitions; a duplicate is keyed by place |
| no `scene`, a scene `size` that will not evaluate, a palette entry or document `let` that will not evaluate | frame | the last good picture; one in the scheme not in force is said at load |
| a file or component that will not parse, a `use` that cannot be read or is a cycle, a model initial value that will not evaluate | load | the document does not open, or a reload keeps the old one |

A frame missing a property is a better answer than a frame from thirty seconds
ago, and the default is not invented: it is what the element would have had if
nobody had written the property. **An element-scope placeholder is marked**,
because an element that could not be built is not there and nothing else on
screen says so: a recess in `#3a2020`, built from the properties that did read,
so a row of three with a broken middle has the same three rects. It carries no
`id` and no `role`, so no gesture lands on it.

**Strict loading** -- `Document::parse_strict` and `open_strict` -- turns
every scope back into a refusal and reports all of them. The tests use it; the
viewer does not. **Complete loading** -- `parse_complete` and `open_complete`,
`Mode::Complete` -- is strict loading with a complete check. **`--check`**
loads the document, builds one frame at `t = 0`, prints every warning and
error and exits non-zero if there was any, or prints `fine`; with
`--complete` it loads completely. It needs no window and no GPU. What each
mode promises, and every type the checker has, is said plainly in [Types,
and how strictly a document is checked](types.md).

### The shape of a diagnostic

`Diag` is this crate's: a primary span and any number of secondary spans, each
with its message, plus notes (what else is true) and helps (what to do), as
rustc splits them. It is raised deep in a property reader that has a span and
no database handle. `bct::render`, which is ariadne, draws it on a terminal; an
editor integration reads the `Diag`. Two spans are what a unit mismatch and a
duplicate need:

```text
Warning: `radius` is written twice
   ,-[panel.fui:6:37]
   |
 6 |     stack { w = 20px; radius = 2px; radius = 4px }
   |                       ^^^|^^        ^^^|^^
   |                          `------------------ the one that is read
   |                                        |
   |                                        `---- this one is discarded
   |
   | Note: a property is read once, and the first is the one that counts
---'
```

---

## Hotloading

The retained thing is the AST. `Document` holds, for itself, each component
and the prelude, the AST and its source, and once for all of them the material
table, the seed rig, the model and the last frame's bindings. It never stats a
file. `DocumentApp::scene` stats every file the document was read from and,
when an mtime moved, hands a fresh `Document::open` to `Hosted::reload`, which
keeps the controllers and the scheme and has each controller `start` again.

| decision | why |
| --- | --- |
| **A reload is a fresh `open`**, and the model starts over | a document broken at startup should fail before a window opens, by the same path; the diagnostic is stable across frames |
| **Poll mtimes; no watcher** | a document that reads `t` is drawn every refresh and checks then; one that does not is woken every 250 ms. A `stat` is microseconds, and `notify` costs a dependency, a thread and the editor-writes-twice problem |
| **A file that will not parse keeps the previous document and scene** | the UI stays live and hit-tested; in an edit-look loop a syntax error is not an exception |
| **A frame that fails draws the last good scene** | said once on stderr, and `drawing again` when a frame next succeeds |

Each reload is said on stderr, `reloaded` or `changed, and will not parse`.
`SceneFile` does the same for a torn `.flui` read.

**There is no error overlay.** A diagnostic goes to stderr, and the window
holds the last good picture, so a mistake made with the terminal out of sight
looks like a scene that stopped following the file. The primitives exist:
`DisplayList` is `{ cmds, semantics, viewport }` with public fields, so an
overlay is a small flattened panel and `text`s appended to the last good
list's `cmds`, with `semantics` left alone so the controls underneath still
route.

**The window does not follow the scene's size.** It opens at the size of a
frame built before it exists, and keeps it. The fit does follow: every frame
re-reads the viewport of the newest scene built
(`crates/fairlightui-desktop/src/window/mod.rs`), so a document saved at a new
`size` is drawn at that size, in a window that may now be the wrong shape for
it.

---

## What a document gets for free

Everything downstream of `Scene` already has a harness:

| | |
| --- | --- |
| `--check` | a document checked in CI, no display server and no GPU |
| `--png` | golden images, no display server |
| `--dump` | a document compiled to `.flui` |
| `--zoom`, `--size`, `--frames` | the flags every fairlightui host answers |
| `display.snapshot()` | layout regression tests in microseconds |
| `fairlightui_test::Audit` | touch targets and legend sizes, on a UI nobody compiled |
| `Ui::event` over `Event`s | gestures against a document, headless |

The viewer's full set of flags is `crates/fairlightui-view/src/flags.txt`.

---

## What is deliberately not in the language

| left out | because |
| --- | --- |
| **User-defined functions, loops other than `for`, assignment** | this is where a UI description becomes a programming language; anything wanting more is Rust, computed into the model |
| **Logic** -- the model type and `apply` of a real application, DSP, parameter mapping, formatting beyond `fixed` and `signed` | a document is a *view*. A component's behaviour, where it has any, is a Rust controller behind it, which is why the nonogram's generator and solver are Rust |
| **Timelines** -- keyframes, sequences, state machines | `t` with `sin` and `cos` is enough for a meter to move; `transition` and `appear` say how an element gets to where the document says it is, which the document still says each time it is evaluated. A timeline, if wanted, is a property of the model |
| **A gradient on a light** | a gradient is paint; a light is one colour |
| **A bare colour as paint** | a colour says nothing about what it is for; a finish does |
| **Bare pixels** | `grow = 1` and `gap = 1` would look alike, and the reader would carry a rule the line does not say |
| **An inverted `travel`** | nothing has wanted one, and a control that reads backwards is more likely a mistake |
| **A font family** | layout is computed from metrics, and the machine's fonts would lay out differently everywhere |

---

## Open questions

- **How a document reaches a real signal.** The compressor's meters run off
  `t`. Another thread sends on the `Link` its host made the app with, and a
  controller hears it in `Controller::message`. An audio thread, which may
  not send, publishes to `fairlightui-rt`'s channels, which the host polls
  and offers to the controllers the same way; the mixer example's signal
  runs so (see [the real-time channels](rt.md)). What is open is a
  document saying what it reads from the audio thread, rather than a
  controller in Rust.
- **`f64` numbers.** `t` narrows to `f32` where it is read, so its step grows
  with uptime: about 1 ms at two hours, 7.8 ms at a day, 250 ms at a month. A
  `sin(t)` spinner in an editor left open for days would step. The fix is every
  `Value::Num` an `f64`, narrowed where it reaches a property. Wrapping `t` is
  not: that trades the slow decay for a jump at every wrap.
- **A `for` key that reaches component state.** An instance inside a keyed
  `for` keeps its state under its `id`, and an id indexes only by number, so
  `id = (cells, i)` moves state to its neighbour when the list reorders. An id
  indexed by the key would close it.
- **Drawing a document that will not parse.** An unclosed brace or a member
  that will not read still refuses the whole file; bcts's brace matcher and
  line splitter already recover, and `parse.rs` reads neither.
- **uilib's controls as `id = self`**, so `lib_button { id = fresh }` is
  pressed as `fresh` rather than `fresh/hit`. It moves every id the library's
  tests and the demos press.
- **A controller behind a component written in a file.** `control` takes a
  file; one written inside a file would want a name for it, `file#name`.
- **The window following the scene's size**, and whether growing `size`
  should grow the window. The other way about, the scene following the
  window, is `fill`.
- **Small ones from the check pass:** whether a bare `0` may take its position's
  unit (leaning no); how much to say about a table whose rows have different
  fields.
- **A typed binding to a Rust struct**, as a derive checked at load. Nothing
  has asked for it.
