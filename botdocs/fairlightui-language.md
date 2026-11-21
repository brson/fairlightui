# fairlightui — a declarative UI language

`.fui`: a text format that describes a fairlightui interface, loaded and
reloaded by the viewer without a Rust compile.

The language is `crates/fairlightui-lang`. Both worked examples in this
document are checked in at `crates/fairlightui-lang/examples/` — byte for
byte, bar a header comment — and with
`fairlightui-view/examples/showcase/showcase.fui` (§5.1) all three are
exercised end to end by `tests/documents.rs`: parsed, evaluated, laid out, and
driven with synthetic gestures, and the check pass is held silent against them
(§8.3). Components (§3.8) are exercised by `tests/components.rs`, the library
in `uilib/` by `tests/uilib.rs`, and the nonogram in
`crates/fairlightui-view/examples/nonogram/` is five documents and a Rust
controller. The viewer's own sidebar is a document too,
`crates/fairlightui-view/src/inspector.fui`. `fairlightui-view` opens a `.fui`
path directly.

The documents are indented by two columns, which is what `fairlightui-mode.el`
produces; the examples below are written the same way.

```sh
fairlightui-view compressor.fui
fairlightui-view compressor.fui --check            # say what is wrong, exit
fairlightui-view compressor.fui --png out.png      # no display needed
fairlightui-view compressor.fui --dump out.flui
```

What is not built is host and API rather than language, and each is marked
where it is described: there is no error overlay and a diagnostic goes to
stderr instead (§9), an application cannot add a Rust element (§8.2; a
component, §3.8, is how a new element is added), and the window does not
resize when a scene's `size` is edited (§9).

---

## 1. What it is, and why it can be small

`.fui` describes a UI. It is not `.flui`, which is the binary transport for an
already-rendered scene. One is what you write; the other is what the renderer
eats.

```text
compressor.fui --parse--> AST --eval(model, t)--> Tree
                                                   |
                                          layout::solve
                                                   v
                                          display::flatten
                                                   v
                                               Scene ----> renderer
                                                    \----> .flui   (--dump)
                                                    \----> .png    (--png)
```

Three properties the toolkit already has make this a small language rather than
a compiler:

**No callbacks.** A control declares an `id`; the router turns gestures into
`Action` values; the application decides what they mean. Nothing in a document
ever holds a closure, which is the same property that keeps a display list
serializable. Slint needs callback declarations, argument types and generated
Rust traits; there is nothing here for those to be.

**No reactivity.** `App::scene` takes `&self` and is called every frame, so a
document is simply re-evaluated every frame. There is no property dependency
graph, no change tracking and no invalidation, because there is nothing to
invalidate. This is affordable, and it is measured rather than assumed —
`cargo run --release -p fairlightui-view --example stages`, which builds a
grid of slider-shaped trees directly:

```text
 sliders   build us  layout us flatten us       cmds
      32         13        161          8        129
     128         60        655         26        513
     512        233       3012        126       2049
```

At 129 commands, already busier than the compressor front panel, building the
tree is 13 of 182 microseconds of frame CPU. An interpreter ten times slower
than building it directly takes a frame from 182us to about 300us, which is
2% of a 60 Hz budget. Layout dominates, and layout is the same whoever built
the tree.

**No two-way binding.** The model is written by exactly one mechanism in a
document: an `Action` produced by a gesture. Everything in a document that
looks like data flow is a read.

What is left is a tree, some expressions, and a table of elements.

---

## 2. The smallest complete document

This is a whole program. There is no Rust.

```
// mine.fui, beside uilib/

use "uilib/knob.fui" as lib_knob

model { gain = 0.5 }

scene {
  size = (200px, 200px)
  finish = theme.bg_panel

  column {
    pin = 0px; justify = center; align = center

    lib_knob {
      id = gain; slot = model.gain; label = "GAIN"
      accent = theme.accent; diameter = 100px; range = -36db .. 36db
    }
  }
}
```

```sh
fairlightui-view mine.fui
fairlightui-view mine.fui --zoom 3
fairlightui-view mine.fui --png mine.png     # no display needed
fairlightui-view mine.fui --dump mine.flui
```

The knob drags, the readout follows, and the value survives in `model.gain`.
Compare the Rust equivalent, which is the example in
`botdocs/fairlightui-demos.md` §1: a struct, an `impl App` with a `scene` that
builds, solves and flattens, an `apply` that matches on `Action`, and a `main`.

---

## 3. Surface syntax

### 3.1 Grammar

```text
document   := ((use | element | schemed | let) sep)*
schemed    := ('lighting' | 'palette' | 'theme') ('light' | 'dark') '{' (member sep)* '}' 
member     := prop | element | flag | let | for | if | children
sep        := NEWLINE | ';' | ','

use        := 'use' STRING 'as' IDENT
prop       := ('in' | 'out')? IDENT '=' expr     // a mark only in `model`
element    := IDENT '{' (member sep)* '}'
flag       := IDENT
let        := 'let' IDENT '=' expr
for        := 'for' pattern 'in' expr '{' (member sep)* '}'
if         := 'if' expr '{' (member sep)* '}' ('else' ('{' (member sep)* '}' | if))?
children   := 'children'                         // in a component's scene
pattern    := IDENT | '(' IDENT ',' IDENT ')'

expr       := literal | path | call | list | record | range
            | unary | binary | cond | '(' expr ')'
path       := IDENT ('.' IDENT | '[' expr ']')*
call       := IDENT '(' (expr sep)* expr? ')'
list       := '[' (expr sep)* expr? ']' | '(' expr (',' expr)+ ')'
record     := '{' (IDENT '=' expr sep)* '}'
range      := expr '..' expr
cond       := 'if' expr '{' expr '}' 'else' '{' expr '}'
unary      := ('-' | 'not') expr
binary     := expr op expr
op         := 'or' | 'and' | '==' | '!=' | '.<' | '<=' | '.>' | '>='
            | '+' | '-' | '*' | '/'
literal    := number | string | bool | colour
number     := DIGITS ('.' DIGITS)? EXPONENT? ('px' | 'pct' | 'db' | 'deg' | 'rad')?
colour     := '#' hex6
```

Binding, loosest first: `..`, then `or`, `and`, the six comparisons, `+` and
`-`, `*` and `/`, then the prefix `-` and `not`, then `.field` and `[index]`.
Binary operators associate to the left. A value-position `if` has exactly two
arms, each holding one value, and no `else if`. A call's parenthesis and an
index's bracket are written against what precedes them: `f(x)` is a call and
`f (x)` is a name followed by a value, and a name that is not one of the
functions of §3.2 is a *tagged value* — `bevel(2px)`, `vertical(own)` — whose
meaning is the receiving property's. A parenthesis holding one value groups
it; holding more it is a list, so `(40px, 40px)` and `[40px, 40px]` are the
same value.

**A member starts with a name, always**, and what follows the name says which
it is. There are no positional members: a `text`'s string is `content = "…"`
like any other property, and a scene's size is `size = (840px, 340px)`. That
is what lets a bare name be a flag anywhere, with no closed list of them, and
it is what lets a line end a member.

The seven top-level names -- `lighting`, `materials`, `palette`, `theme`,
`model`, `props` and `scene` -- are blocks whose contents the document knows
how to read, and all but `scene` hold only `name = value` properties. A `let`
and a `use` are the other two members a document may hold; a `for`, an `if`, a
`children` or a property at the top level is refused, as is any other element,
and so is a second `scene`. A repeated block of any other kind merges into the
first. `lighting`, `palette` and `theme` may also be given for one scheme,
`theme light { … }`, which no other block may and which only the top level
has (§3.5). A `use` goes only at the top level, `in` and `out` mark a slot only
inside `model`, and `children` means something only inside a component's
scene (§3.8). Inside the scene and its elements, `let`, `for` and `if` may
appear anywhere a child element may.

`.<` and `.>` are the comparisons. A bare `<` opens a bracket to the brace
matcher and would swallow the rest of the file, so the dot is the escape and
`<=` and `>=` need none.

The front end is `bcts`, which lexes, matches braces and splits a brace's
contents into lines, and has no opinion above that. Everything from a member's
shape upward is `crates/fairlightui-lang/src/parse.rs`, and every node carries
a span, because the whole point of a grammar of one's own rather than KDL or
RON is that an error in an expression points at a character in the file the
author just typed rather than at an offset in a re-parsed string.

Braces are matched once, before the parser runs, by a matcher that recovers:
an unclosed `{` still yields its subtree and a stray `}` is dropped, both with
a span. Nothing above reads that partial tree: an unbalanced brace is an error
for the whole file (§9).

Comments are `//` to end of line and `/* */`. A string interpolates `{expr}`
holes, each parsed as an expression with its own spans. In a string, `\`
escapes the character after it, with `\n` and `\t` the two that mean something
else and `\{` a literal brace, and `\u{301}` is a character by its code point,
one to six hex digits.

### 3.2 Values

| kind | written | notes |
| --- | --- | --- |
| number | `4`, `0.85`, `-1`, `1e3` | a quantity with no unit: a share, a ratio, a weight |
| length | `200px`, `50pct` | `pct` is a fraction of the parent's inner box |
| decibels | `-36db` | for ranges that are labelled in dB |
| angle | `55deg`, `1.5rad` | lighting, grain, gradients, a dome's rim, and `sin`/`cos` |
| time | `150ms`, `0.15s` | how long a `transition` takes |
| string | `"ATK"`, `"{db} dB"` | `{}` interpolates an expression; `+` joins two strings |
| bool | `true`, `false` | |
| colour | `#3f3f3f` | a quantity of light and nothing else; it cannot paint on its own |
| finish | `{ albedo = #3f3f3f, material = matte_plastic }` | one surface: what it reflects, what it is made of, what light it makes |
| range | `0.01 .. 200`, `-36db .. 36db` | a value, so it can sit in a table; `.lo` and `.hi` read its ends |
| list | `[1, 2, 3]`, `(40px, 40px)` | brackets or parentheses; the comma separates |
| record | `{ label = "ATK", unit = "ms" }` | fields by name |
| name | `dome`, `center`, `input`, `cfg[i]` | a bare identifier no binding claims; the property decides what it means |

A bare name that is not bound is not an error where it is written: it is a
`name` value, and a property that wants a setting (`align = center`), a
material (`material = lens`), a profile (`profile = dome`) or an identity
(`id = input`) reads it as one. A name subscripted, `cfg[i]`, is only ever an
id. Where a name is wrong, the property that receives it says so.

**A number that has a unit writes it.** `w = 200px`, never `w = 200`, and
`grow = 1`, never `grow = 1px`. Bare pixels would be a rule a reader has to
carry rather than something the line tells them, and would make `grow = 1` and
`gap = 1` look alike. A length position refuses a bare number and a
bare-number position refuses a unit, each by name:

```text
Warning: `radius` is a length, and this is a bare number
   ,-[panel.fui:4:35]
   |
 4 |     size = (30px, 30px); radius = 15
   |                                   ^|
   |                                    `-- a bare number
---'
```

It is a warning rather than an error because the property is drawn at its
default and the rest of the element is whole (§8.4).

A unit is a value rather than a tag, so it survives arithmetic: `100px * 1.28`
is `128px`, `-240deg + model.pos * 300deg` is an angle, and `sin(t * 0.6rad)`
needs no conversion written on it. `sin` and `cos` take an angle and refuse a
bare number, which is what makes `cos(-240deg + model.pos * 300deg)` mean what
it reads as. An angle written in degrees is held in degrees wherever it is
stored in degrees — a rig's `30deg` is exactly thirty — and converted only
where something wants radians.

**And arithmetic is checked, not merely propagated.** A sum is of two of the
same thing, and a measurement is scaled by a bare number:

| | |
| --- | --- |
| `10px * 1.28`, `(i + 1) / 4` | a length, and a bare number |
| `10px + 5px`, `model.x * 300deg` | a length, and an angle |
| `20px / 2px`, `20px / 2` | a bare number, and a length |
| `10px + 5deg` | refused: a length and an angle |
| `50pct + 10px` | refused: a percentage is of a box the expression cannot see |
| `10px * 2px` | refused: an area is not a quantity this language has |
| `2 / 20px`, `20px / 4deg` | refused: an inverse length is not one either |

**Division is the operator whose unit is neither of its operands'.** Like over
like is a ratio, so `20px / 2px` is ten rather than ten pixels; a measurement
over a bare number keeps its unit; and the other two cases have no answer to
give. The evaluator refuses those at the frame and the check pass at load, in
the same words, because a pass that typed `20px / 2px` as a ratio while the
evaluator made it a length would report a document that works. The sums and
products in the table are refused the same way: the check pass reports them at
load (§8.3), and the evaluator refuses the value, so `10px + 5deg` costs the
property rather than drawing fifteen pixels.

`==` and `!=` compare numbers ignoring their units, strings, booleans,
colours, names, finishes and ranges; lists and calls element by element; and
records field by field, by name, so `{ a = 1, b = 2 }` equals
`{ b = 2, a = 1 }`. The four ordering comparisons take two numbers. `and` and
`or` take booleans and do not evaluate their right side when the left decides,
and a value `if` evaluates only the arm it takes.

**A colour cannot paint.** `#3f3f3f` says nothing about what it is for, and a
hex is as good a lamp as it is a paint, so nothing that draws will take one.
What draws takes a **finish**: the paint, material and light of one surface.
Its shape -- `elevation`, `profile` -- is the element's, not the finish's.

```text
{ albedo = #3f3f3f }                          paint, and nothing else
{ albedo = #0a0a0a, emission = #4fc3f7 * 6 }  a dark window, a lamp behind it
{ albedo = #424648, material = anodised_aluminium }  a colour and what it is made of
{ albedo = #4fc3f7 * 0.15, emission = #4fc3f7 * 6, material = lens }
                                              an indicator: the window, the lens and the lamp
```

Each field names one term of the light the surface returns, `albedo *
irradiance + emission`, and that is what decides how a colour written in it is
read. `albedo` is reflectance and is held to the physical
bound; `emission` is the light itself and has none. Both, either or neither: a
dark window with a bright lamp behind it is one surface and not two. A finish
that names no `material` is in `default`, and one that names a material the
table does not have is shaded as though it named none, with a warning.

`albedo` also takes a gradient, `linear(angle, from, to)`: two colours, each
held to the bound as one alone is, running from `from` to `to` in the
direction the angle gives, across the box of whatever wears it: a node's box
for a face and its border alike, a label's box, a path's. Any surface takes
one. A gradient is paint only; a light is one colour.

The bound is one-sided. Nothing returns more light than fell on it, so 0.9 is a
real ceiling, and there is nothing below — `{ albedo = #000000 }` is piano black,
not an error. A lamp has no ceiling at all, which is what `* 6` is doing above:
six times the light a diffuse white surface returns. A colour times a bare
number is that colour scaled, which is how a light is written from a hue.

The ceiling is not negotiable, because a document that quietly took `#ff8a65`
as paint would fork the model. But a document is edited live, and refusing the
frame over one colour costs the author the picture. So the literal is pulled to
the nearest reflectance that exists, and the difference is reported as a
warning naming the hex that would not have needed one:

```text
Warning: #ff8a65 returns 1.0000 of the light that hits it, which is more than
         fell on it: no surface reflects above 0.9, about fresh snow
   ,-[palette.fui:2:13]
   |
 2 |   warning = { albedo = #ff8a65 }
   |             ^^^^^^^^^^|^^^^^^^^^
   |                       `-----------
   |
   | Note: the lightest hex that passes at this hue is #f38360; write that or darker
drawing it as #f38360 so the rest of the scene still shows
`albedo` is reflectance; a light this bright goes in `emission`, where there is no ceiling
---'
```

(The first line is wrapped here; the terminal prints it as one. The last two
notes do print unprefixed and against the margin, which is the renderer's.)

The span is the finish the colour was written in, which is the thing the author
edits. The clamp preserves hue, so the substitute is the author's own colour at
the nearest possible brightness rather than a stand-in. Each distinct warning
is printed once, not once per frame.

A finish answers to two of its fields: `theme.knob_surface.albedo` is the
colour without the metal (the first colour of a gradient), and `.emission` is
its light. That is the only way to take a colour out of a finish, and it is how
one colour is worn by several materials. `material` is not readable off one.

**Functions**, and this list is closed: `lerp`, `clamp`, `min`, `max`, `abs`,
`floor`, `round`, `sin`, `cos`, `sqrt`, `format`, `fixed`, `signed`, `fill`.
Every one is arity-checked bar `format`, which is variadic.

| | |
| --- | --- |
| `lerp(a, b, t)` | `a + (b - a) * t` |
| `clamp(v, lo, hi)`, `min(a, b)`, `max(a, b)` | the usual; `clamp` takes its bounds in either order |
| `abs(v)`, `floor(v)`, `round(v)` | the usual |
| `sin(angle)`, `cos(angle)` | an angle in, a bare number out |
| `sqrt(v)` | a bare number out |
| `format(a, b, …)` | every argument as interpolation would write it, joined |
| `fixed(v, places)`, `fixed(v, places, width)` | `v` with exactly `places` decimals, zero-padded to `width` |
| `signed(v, places)`, `signed(v, places, width)` | the same, always with its sign: `signed(12.34, 1, 6)` is `+012.3` |
| `fill(value, count)` | a list of `count` copies of `value`; `count` is a whole number |

The numeric functions but `sin`, `cos` and `sqrt` return the unit of the first
argument that has one, so `lerp(-180deg, 180deg, model.az)` is an angle.
`fixed` and `signed` take whole counts of places and widths up to 32, and
write the number without its unit. `fill` is how a grid's worth of state is
declared as one slot: `cells = fill(0, 100)`. Interpolation and `format` write
a number with at most three decimals and no trailing zeros, so `"{5.0} ms"` is
`5 ms`; `fixed` is for a readout that should keep its width as it changes.

**Names the language binds.** `t`, the time in seconds since the host started,
is in scope everywhere, and a bare `t` is always the clock — `id = t` is a
number of seconds, and refused as an id — unless a `let` or a `for` named `t`
shadows it. The host keeps it as an `f64`, but a document's numbers are
`f32`, so the `t` a document reads steps by a millisecond after two hours or
so and by eight after a day: plenty for `sin(t)` to move a meter, and nothing
to keep time with, which is Rust's job. `pressed` and `hovered` are the other
two: §3.6. `model` and
`theme` are namespaces: `model.x` and `model["x"]` read a slot (§3.5), and
`theme.accent` reads a role. A `let` or `for` binding named `model` or `theme`
shadows the namespace.

### 3.3 Elements and properties

Seven built-in elements, and no controls among them. Three are the layout
modes:

```text
row       column       stack
```

Any of them can paint, so a "panel" and a "layout box" are the same thing:

```fui
stack {
  w = 200px; h = 40px; radius = 4px
  elevation = 1px; profile = bevel(2px)
  finish = { albedo = #3f3f3f, material = matte_plastic }
  border = (1px, { albedo = #4a4a4a })
}
```

`row` and `column` lay their children along an axis and are sized by them;
`stack` lays its children over its own box, each placed by its own `pin`, `at`
or alignment, and takes no size from them. The `scene` block is a `stack`
filling the viewport (§3.5).

Four leaves cover the rest of the paint vocabulary:

```fui
text { content = "RESPONSE"; size = 9px; weight = 700; tracking = 1px
       finish = theme.text_label }
path { d = "M 0,1 C 0.3,1 0.35,0.1 0.6,0.1 L 1,0.1"
       stroke = (1.5px, { albedo = #aaaaaa }); cap = round }
columns { data = model.waveform; finish = theme.text_label }
icon { name = "rocket"; size = 16px }
```

`text` is set in one of the faces that ship with the toolkit: `face = sans`
(Roboto, the default, proportional) or `face = mono` (Roboto Mono,
fixed-width, for readouts and anything that should line up in columns).
Either falls back to the bundled colour emoji face (Twemoji) for any character
it lacks, so an emoji typed into `content` draws the picture with no markup.
`face = emoji` asks for the emoji form of the characters that have both, such
as digits and `©`. There is no family name to give, because layout is
computed from font metrics and a face resolved from the machine's installed
fonts would lay out differently on every machine.

Both text faces are variable in weight, so `weight` is any number on the
axis rather than a choice of files: 100 to 900 for `sans`, 100 to 700 for
`mono`, and the end of the axis past either end. `weight = 550` is as good as
`weight = 500`. Emoji have one weight and ignore it.

A `text` is one line unless it says `wrap = true`, the same flag a `row` uses
to wrap its children. Wrapped, it breaks where Unicode allows -- after spaces
and hyphens, never at a no-break space, always at a newline -- and a word
wider than the line breaks between letters. It takes the width its parent
gives it and is as tall as its lines; in a row, the narrowest it will go is
its widest word. `lines = 3` keeps at most three lines, and wraps the text
without needing `wrap`. What does not fit is cut at the box, `overflow =
clip`, or ends the last line that fits in an ellipsis, `overflow = elide`;
unsaid, a text with `lines` elides, so the cut shows, and one without clips.
`align` places each line on its own (`left`, `center`, `right`), so centred
text is centred line by line, and `valign` places the block of lines in the
box (`top`, `center`, `bottom`).

```fui
column { w = 220px
  text { content = "A paragraph that wraps to the column."; wrap = true }
  text { content = model.description; lines = 2; align = center }
}
```

`icon` draws one of the Lucide outlines, `size` square, 24px unless said.
Its `weight` is the line: a bare number is units of the icon's 24-unit grid,
so the line grows with the icon (Lucide's own is 2), and a length is pixels
whatever the size. An icon is placed by its parent and reads only its `name`,
`size`, `weight`, `finish`, `elevation`, `profile` and `dim`; a misspelled
`name` suggests the nearest icon.

A document adds element names of its own with `use`, each one a component in
another file (§3.8), and a `use` may not take a name a built-in already has.
The controls — `button`, `switch`, `knob`, `slider`, `stacked_slider`,
`response_slider`, `meter`, `stereo_meter`, and the furniture `panel`,
`heading`, `cell` and `bar` — are components in `uilib/`, written in the
language and used like any other.

The property vocabulary maps one-to-one onto `Style`, `Paint` and `Relief`,
which is what keeps the language from inventing a second model of anything. A
property that paints takes a `Finish` -- `albedo`, `emission` and `material`
are its *fields*, not properties of an element -- and `elevation`, `profile`
and `dim` describe the box and land on the node's `Relief`. See §3.4.

The whole vocabulary, with what each accepts and what its absence means, is
`crates/fairlightui-lang/src/schema.rs`. Every built-in element reads the
common properties below except where noted:

**Layout**

| property | takes | absent |
| --- | --- | --- |
| `w`, `h` | a length, `px` or `pct` | the layout decides |
| `size` | one or two lengths, `(w, h)` | the layout decides |
| `min_w`, `min_h`, `max_w`, `max_h` | a length, `px` or `pct` | unbounded |
| `at` | one or two lengths, `(x, y)`: placed by its top left, out of the flow | in the flow |
| `pin` | one, two or four `px` insets from the parent's edges, out of the flow | in the flow |
| `pin_x` | one or two lengths, `(left, right)`: inset from the parent's left and right, out of the flow, with no top given | in the flow |
| `margin`, `padding` | one, two or four `px` lengths | none |
| `gap` | a `px` length between children | `0px` |
| `align` | `stretch`, `start`, `center` or `end`, across the axis | `stretch` |
| `justify` | `start`, `center`, `end` or `space_between`, along it | `start` |
| `grow`, `shrink` | a bare number, a share of the room left over or lacking | `0` |
| `wrap` | a flag: children that do not fit start a new line | `false` |
| `aspect` | a bare number, width over height | free |
| `square` | a flag, `aspect = 1` | `false` |
| `place_x`, `place_y` | a bare number 0 to 1: where in the parent's box the centre goes, once sized | where the layout put it |
| `clip` | a flag: children are cut at the box | `false` |
| `visible` | a flag: takes no room and draws nothing when false | `true` |

Two lengths in an edge quantity are `(horizontal, vertical)`; four are
`(left, top, right, bottom)`, so `pin = (6px, 6px, 6px, 0px)` sits flush on
the bottom. `pin` wins over `at` when both are written, which no document
should do.

**Paint** — `finish`, a finish; `radius`, one `px` length or four in the
order top left, top right, bottom right, bottom left, `0px` unless said;
`border`, a width and a finish, `(1px, theme.bg_inset)`. A box with neither
`finish` nor `border` paints nothing. A `path` has `fill`, `stroke` and `cap`
instead (§6). A `text`, `columns` or `icon` with no `finish` is drawn in the
theme's `text_label`, whatever the document's `theme` block made it.

**Relief** — `elevation`, a `px` length, positive raised and negative sunk,
`0px` unless said; `profile`, `flat` unless said; `dim`, a bare number,
`1` unless said.

**Semantics** — `role` `label` `readout` `steps` `travel` `wheel`
`strokable`, for a control assembled by hand, which is every control, plus
`id` and `bind`, which are §3.6's. `label` is what the control is called and
`readout` is what it announces as its value, where the bare position would
say too little. `steps` is how many positions it stops at: a whole number,
2 or more, and a gesture writes only `k / (steps - 1)`, so the thumb snaps
and the wheel moves one step a notch; `0` or absent is continuous.
`strokable` is a flag for a button that a drag repeats (§3.6). A `row`,
`column` or `stack` also takes `value` and `alt_value`, which make it a button
assembled by hand (§3.6).

**`text`** adds `content` (a string, required), `weight` (a bare number,
`400`), `tracking` (a `px` length of letter spacing, `0px`), `face`, `lines`,
`overflow` and `valign`, and reads `size` as the type size (a `px` length,
`12px`) and `align` as where its glyphs sit (`left`). **`path`** adds `d`
(required), `fill`, `stroke` and `cap` (`butt`, `round` or `square`, `butt`).
**`columns`** adds `data` (required). **`icon`** adds `name` (required) and
`weight`, and reads `size` as its side (`24px`).

Not every element reads all of it, and which it reads is declared rather than
discovered: `text`, `path` and `columns` are not rounded rectangles, so
`radius` and `border` are not theirs, and `icon` reads a short list of its
own. The element says what it has, so the complaint about a name it does not
have can list the names it does without contradicting itself.

A property with no value is `true`, so `clip`, `square` and `wrap` read as
flags.

Members are separated by a newline, a `;` or a `,` — the same three at every
level, inside every kind of brace — so an element's properties may run down the
page or along a line, and the choice is only ever about reading:

```fui
column {
  pin = 8px; gap = 6px; align = center
  text { content = "GAIN"; size = 7px }
}
```

`role` is the `Role` enum spelled in snake case — `none`, `group`, `label`,
`button`, `knob`, `slider`, `meter`, `checkbox`, `text_field`,
`scroll_area`, `list`, `list_item`. It is the accessibility vocabulary and
nothing more: what a screen reader would announce, deciding nothing about how
the control behaves. Nothing yet announces it to a screen reader, but the
audit harness reads it to pick a minimum size.

`travel` and `wheel` are what do, and together they are the `Control` a node
declares. `travel` takes an axis and a distance, in the same call form
`profile` uses:

```fui
travel = vertical(200px)   // value rises as the pointer moves up, over 200px
travel = horizontal(own)   // ... moves right, over this node's own width
wheel = 0.05               // one notch, as a fraction of the range
```

Vertical rises upward and horizontal rises rightward; there is no inverted
form, because nothing has wanted one and a control that reads backwards is
more likely a mistake than a request.

`own` is the case a document cannot compute: the travel is this node's resolved
length along that axis, which only the layout knows. It is what makes a track's
thumb follow the pointer, and it is why the property is a rule rather than a
number.

`role` and `travel` are independent, so a control's feel is declared rather
than inferred from what it announces itself as. This is a rotary control that
announces itself correctly and sweeps over 120 px because it said so:

```fui
stack {
  size = (40px, 40px); radius = 20px
  elevation = 4px; profile = dome
  finish = { albedo = theme.knob_surface.albedo, material = anodised_aluminium }
  id = cutoff; bind = model.cutoff
  role = knob; travel = vertical(120px); wheel = 0.02
}
```

Omitting `travel` is meaningful rather than an oversight: the value is still
readable, still settable by a host and still announced, but the pointer will not
drag it. That is what a numeric readout is.

`profile` is `flat`, `dome`, `dome(25deg)`, `bevel(2px)` or `groove(1px)`. A
dome's argument is the angle its rim meets the plane at, between 0 and 90
degrees exclusive, and it is the one profile argument that is an angle rather
than a width. Sign lives on `elevation`, not on the profile: a bevel with a
negative elevation is a recess.

Scaling a finish scales its **light** and leaves its paint alone, because
that is what driving an indicator from a signal does — a lens is as dark as it
is whatever sits behind it:

```fui
finish = theme.accent            // the accent, lit
finish = theme.accent * 0.35     // the same lamp, turned down
finish = { emission = #4fc3f7 * 6 }    // six times diffuse white
```

There is no shorthand for an indicator: the prelude's accent is written out,
and a document wanting one of its own writes the record.

`dim` turns a whole subtree down — diffuse, specular and emission together — so
that a muted channel's indicator goes out with it. It multiplies down the tree.
Greying out is `dim = 0.4`, never a paler colour.

`seed`, a whole number, picks which variant of a textured material an element
wears. Without one, every element is seeded by where it is written in the
document, so two plates of one hammered metal are hammered differently and
each stays the same from frame to frame. Give two elements one `seed` to make
them match; on a component's instance it seeds everything inside it. A seed
picks a look and nothing else: two elements given one are still two (§3.7).

`transition` says how an element moves when what it is changes: `none`, or
`spring(time)`, or `spring(time, bounce)`. The time is how long the move takes
to look finished, `120ms` or `0.12s`; the bounce runs from 0, which arrives as
fast as it can without passing where it is going, up to 0.95, which rings.
Everything inside the element moves with it unless it says otherwise, which is
what keeps a label riding on a button that sinks rather than arriving first. On
`scene` it reaches every element, so one line animates a change of scheme.

What moves is what is drawn: position and size, elevation, dim, corner radii,
line widths, and the colour and light of every surface. A material is a
choice rather than a quantity and changes at once, and so does anything whose
shape changed -- a border that appears, a solid that becomes a gradient. An
element seen for the first time is drawn where it is. The document is not
built again while something moves; the host draws the scene it already has,
on its way, and a gesture still lands on where things are going.

`appear` says how an element comes and goes: `none`, `fade`, `rise` or `grow`,
timed by its `transition`, which it needs -- without one it appears and goes
at once. Every way in fades; `rise` also comes up out of the surface it sits
on, by its own elevation, and `grow` from half its size about its centre.
Leaving is the same backwards, drawn after the document has stopped
describing the element: the host keeps its last picture where it was and
lets it go. Like `transition` it reaches everything inside, which comes and
goes with it. So an `if` whose arms both say `appear = fade` crosses over
from one to the other, and a `for` with a `key` (§3.7) lets new rows in and
old ones out while the ones that stay make room. What is leaving cannot be
pressed, and its neighbours close the space it left at once rather than when
it has gone. Neither the first frame of a document nor the first after it is
reloaded brings anything in.

### 3.4 An element with two surfaces

Most elements draw one, and `finish` is it. Two draw a second: a box with
a `border`, and a `path`, whose `fill` and `stroke` are its interior and its
line. Every one of those slots takes a finish, so a second surface is described
exactly as the first is:

```fui
stack { finish = { albedo = #202020 }; border = (1px, theme.accent) }
path {
  d = "M 0,0.5 L 1,0.5"
  fill = { albedo = #202020 }
  stroke = (6px, { albedo = #aaaaaa, emission = #4fc3f7 * 6,
                   material = anodised_aluminium })
}
```

That is a lit ring around an unlit panel, and a brushed line that glows over an
interior that does not. Nothing is inherited and nothing is shared: two
surfaces, two finishes, each saying what it is. A lamp that is lit all over says
so twice, or names the same finish twice.

A `border` and a `stroke` are a width and a finish, because the width is the
one thing about a band that is not a property of its surface.

### 3.5 The top-level blocks

**`lighting`** is the rig, and it is evaluated per frame like everything else.
It starts from the prelude's rig, the studio rig, and each field it names
replaces that one.

```fui
lighting {
  key_azimuth = -15deg     // 0 lights from above, 90 from the right
  key_elevation = 30deg    // 90 is head-on and flattens every bevel
  key_intensity = 0.8
  ambient = 0.3
  exposure = 1.0
  normalize                // keep flat irradiance at exactly 1.0
}
```

| field | takes | studio rig |
| --- | --- | --- |
| `key_azimuth` | an angle | `-15deg` |
| `key_elevation` | an angle | `55deg` |
| `key_intensity` | a bare number | `1.0498662` |
| `key_color` | a colour with some light in it | `#ffffff` |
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
| `studio_sweep` | a bare number | `3` |
| `studio_floor` | a bare number | `0.2` |
| `studio_card` | a bare number | `1` |
| `studio_horizon` | an angle | `12deg` |
| `normalize` | a flag | absent |

`key_color` tints the key and nothing else. Only its hue is read: the
renderer takes it at unit luminance, so `#ffc890` and `#ffc890 * 3` are the
same key, its brightness is `key_intensity`'s, and a normalized rig still
returns a grey surface's albedo as its luminance. The ambient and the studio
stay neutral. Black, or a negative channel, is no light, and is reported and
left at the default.

The four `studio_` fields are what every surface reflects besides the key: a
bright sweep on the key's side, a floor on the other across a horizon tilted
`studio_horizon` toward the key, and a card behind the camera, which is what
a flat face seen head on reflects. Each brightness is in multiples of
`ambient`. A smooth surface shows the studio and a rough one its average; a
metal shows nothing else away from the key's highlight. `studio_card = 0` is
a black flag, and a polished flat face goes black under it.

The studio rig is normalized as written: its key is whatever brings a flat
surface to 1 under its ambient, `(1 - 0.14) / sin(55deg)`, so it needs no
`normalize`. A document's `lighting` block is the document's alone: a
component's is for opening it on its own and is ignored when it is used.

A field the rig does not have, or one whose value will not read, costs that
field and not the frame: it is lit as though the line were not there, and the
complaint arrives at load like any other. §8.4.

**A rig field may read the model**, which is what makes the shading chain
something a document drives rather than something a host wires up:

```fui
lighting {
  key_intensity = if model.key { 1.0499 } else { 0 }
  ambient = if model.amb { 0.14 } else { 0 }
}
```

Every one of those is a magnitude already, so switching a layer off is zeroing
it and there is nothing to add to the renderer. It is also a *read*: §3.6's
rule that a document writes the model only through a `bind` is untouched.
`showcase.fui`'s SHADING row is six switches and this block.

**Every field is drivable this way**, which is what `showcase.fui`'s RIG page
is: every numeric field of the rig on a slider bound to a slot, with the
ranges spelled out in the rig rather than carried into the model. Nothing
about a slider knows it is moving a light:

```fui
model { az = 0.4306; elev = 0.5625 }

lighting {
  key_azimuth = lerp(-180deg, 180deg, model.az)
  key_elevation = lerp(10deg, 90deg, model.elev)
}

lib_slider { id = az; slot = model.az;   label = "AZ"; unit = "deg"; range = -180 .. 180 }
lib_slider { id = elev; slot = model.elev; label = "EL"; unit = "deg"; range = 10 .. 90 }
```

The rig's angles are angles, so the ends of the sweep are written `-180deg`
and `180deg` and `lerp` hands back an angle. The slider's own `range` is what
its readout is labelled with and is a plain pair of numbers.

A rig field is a number and the property decides what it means, so the slot
holds 0..1 like every other control's and the document does the mapping. A
switch composes with a level rather than replacing it —
`if model.key { lerp(0, 2, model.key_i) } else { 0 }` is a layer that can be
taken out and put back without losing where its slider was.

Note what moving the elevation does to the exposure: a flat surface receives the
key by the sine of its elevation, so unless the rig is normalized the frame gets
brighter as the key rises. That is the physics, and why the studio rig is
normalized at the elevation it is written at, 55 degrees.

Three things follow from the rig moving per frame:

- **`normalize` decides what switching a layer does.** It rebalances the key
  against the ambient so a flat surface returns its albedo whatever the two
  are, which is what a fixed rig wants and exactly what a switchable one must
  not do: switch the key off under a normalized rig and the ambient is scaled
  up to take over the exposure, so the frame holds its brightness and the
  demonstration says nothing. A document that wants to *show* what a layer
  contributes leaves it out.
- **A bad value can arrive late.** A misspelled *field* is caught at load,
  because the block is checked there -- but `key_intensity = model.x * -1` is
  fine until a slider crosses zero. Either way it costs the field and not the
  frame: the rig is lit as though the line were not there, and the complaint
  says which line that was. The rig is the one block where every field has a
  default worth falling back to -- the prelude's, which must give every one --
  and that is what makes this the right answer rather than a merciful one.
- **`Document::lighting()` is the seed, not the answer.** It is the rig at
  `t = 0` with the initial model, which is what the document opens on and what
  a scene that never evaluated is lit by. The rig a frame was drawn with is on
  that frame's `Scene`.

`t` is in scope here as everywhere, so a moving key light is expressible. That
is not an invitation; §7's line about animation applies to the rig too.

**`materials`** adds to the prelude's table. Each entry is a record of up to
seventeen fields:

| field | takes | absent |
| --- | --- | --- |
| `roughness` | a bare number, 0 to 1 | `0.5` |
| `metallic` | a bare number, 0 to 1 | `0` |
| `specular` | a bare number | `0.5` |
| `anisotropy` | a bare number, 0 to 1 | `0` |
| `grain` | `radial`, or `linear(angle)`, the direction it runs | none |
| `clearcoat` | a bare number, 0 to 1, a gloss lacquer over it | `0` |
| `clearcoat_roughness` | a bare number, 0 to 1, the coat's own roughness | `0.08` |
| `sheen` | a bare number, 0 to 1, fibres over it, brightest at grazing | `0` |
| `sheen_roughness` | a bare number, 0 to 1, from a thin rim to a haze | `0.5` |
| `texture` | `none`, `noise`, `streaks` (drawn out along the `grain`), `dimples` or `pebbles` | `none` |
| `texture_scale` | a length, the largest features' size | `4px` |
| `texture_relief` | a length, how far the surface rises and falls | `0px` |
| `texture_tone` | a bare number, how much the albedo varies, as a fraction | `0` |
| `texture_gloss` | a bare number, how much the roughness varies | `0` |
| `texture_stretch` | a bare number, a streak's length over its width | `24` |
| `texture_detail` | a bare number, 0 to 1, each finer octave's share | `0.5` |
| `texture_seed` | a whole number, which variant | `0` |

```fui
materials {
  machined = { roughness = 0.35, metallic = 1.0, anisotropy = 0.6, grain = radial }
  soft_touch = { roughness = 0.88, specular = 0.4 }
  piano_black = { roughness = 0.5, clearcoat = 1 }
  satin_coat = { roughness = 0.7, clearcoat = 1, clearcoat_roughness = 0.35 }
  velvet = { roughness = 0.9, sheen = 1, sheen_roughness = 0.4 }
  brushed = {
    roughness = 0.35, metallic = 1, anisotropy = 0.7, grain = linear(0deg)
    texture = streaks, texture_scale = 3px, texture_tone = 0.08, texture_stretch = 40
  }
  cast = { roughness = 0.45, metallic = 1, texture = noise, texture_scale = 8px, texture_relief = 0.6px }
}
```

A material is a record, written the way a palette entry is, because that is
what it is: a named value in a table. The standard table is the prelude's
four: `default`, which a finish naming no material gets, `matte_plastic`,
`anodised_aluminium` and `lens`. A name already in the table is replaced where
it stands, keeping its id, so a document's `matte_plastic` is what every
finish naming `matte_plastic` gets -- the theme's included. There is one table
for the whole scene, so every file of a document adds to it, components
included, and two files both defining a name is refused, the prelude excepted.

Unlike the rig, the table is resolved once and cannot read the model. A
material id is baked into the display list, so the table is identity rather
than value, and there is nothing sensible for a frame to vary.

**`palette`** names finishes, so a document does not repeat itself. A palette
is a table of *surfaces* rather than of colours, which is what a design system
actually is: the panel colour and the plastic it is made of are one decision,
and an indicator is a window and a lamp:

```fui
palette {
  chassis = { albedo = #343434, material = matte_plastic }
  recess = { albedo = #2b2b31 }
  warning = { albedo = #ff8a65 * 0.15, emission = #ff8a65 * 6, material = lens }
}
```

An entry is a bare name in its file: `finish = chassis`. It is evaluated per
frame with the rig, and for the same reason: a palette that could only see the
model's initial values while `lighting` saw the current ones would be a
difference nobody could predict from the syntax. An entry may read the theme
and the entries above it. A colour outside the physical range is reported
once, at the line that wrote it, rather than at each use. `chassis.albedo` is
the colour without the plastic.

A prelude's palette is beneath every file's, and a file's own entry of the
same name shadows one. The standard prelude declares none, since no component
uses one; a prelude given by `FAIRLIGHTUI_PRELUDE` may.

**`theme`** replaces entries of the prelude's theme, and is what a palette is
not: shared. A palette is its own file's, and nothing outside the file sees it;
a document's `theme` block reaches every component the document uses, so a
component asks for `theme.bg_inset` as a role and the document it is used in
says what that role looks like. The roles are the prelude's eight:

| role | what asks for it |
| --- | --- |
| `bg_backdrop` | the backdrop behind everything |
| `bg_inset` | a recess: a track, a well, an unlit button |
| `bg_panel` | a panel's face |
| `knob_surface` | a knob's cap |
| `knob_pointer` | the line on a knob's cap |
| `text_label` | a label, and any `text`, `columns` or `icon` given no finish |
| `text_on_lit` | text on a lit accent |
| `accent` | an indicator: a dark window, the lens, and a lamp at six times diffuse white |

```fui
theme {
  bg_inset = { albedo = #303a48, material = matte_plastic }
  accent = { albedo = #ffb74d * 0.15, emission = #ffb74d * 6, material = lens }
}
```

It replaces and does not add: a name the prelude's theme does not declare is
refused, because a component that asked for `theme.danger` would depend on
whoever used it having said what that is. It binds before the palette, so a
palette entry reading `theme.bg_inset` sees the replacement, and in order, so
an entry may read one above it. A component's own `theme` block is for opening
it alone and is ignored when it is used, as its `lighting` is. What each role
looks like through the prelude's rig is
`crates/fairlightui-lang/tests/snapshots/swatches.txt`, regenerated by
`tests/swatches.rs`; primer §5.

**Schemes.** A document is drawn light or dark, and the host says which, as
it says what time it is: what the window system asked for, or what its user
picked. It is `Document::set_scheme`, and dark is the default, since every
document was written dark before there was a choice. A `lighting`, `palette`
or `theme` block may be given for one scheme, and counts only in it:

```fui
palette {
  face = { albedo = #343434, material = matte_plastic }
  edge = { albedo = face.albedo * 1.4 }
}
palette light { face = { albedo = #c8c8cc, material = matte_plastic } }
theme light { bg_panel = { albedo = #d0d0d4, material = matte_plastic } }
lighting light { bloom_threshold = 2.0 }
```

What a scheme sees is the shared blocks with its own written over them. A
palette or theme entry it gives is put where the shared one of that name
stands, so `edge`, below `face` and reading it, follows the light `face`
rather than having been worked out from the dark one first. A name the shared
blocks do not have follows them, and a palette name only one scheme gives is
reported, since a file reading it works until the host switches: give it in
both, or shared. A rig field a scheme gives replaces the shared one. Both
schemes are evaluated at load, so a misspelt field in the block not in force
is found when the file opens rather than when the host switches.

A component's `palette` follows the scheme of the document it is used in. Its
`theme` and `lighting` are ignored when it is used, whatever scheme they are
for. A scheme is not a model slot and a document does not choose it; a
control that switches it is the host's to wire, as a window's is.

Light is paint and not exposure: dimming a light panel keeps it
dark-on-light, so the polarity is in the albedos, and the prelude gives every
role in each scheme. Its light theme is lit by the same studio rig as the dark,
which holds up -- no surface blooms and the bevels read -- but an emitter does
not read the same way. SDR has nothing above white, so a lamp cannot be far
brighter than a light panel, and the cyan accent arrives darker than the panel
it sits on. On light hardware a lamp reads against its own dark window and by
its hue, which is what `tests/swatches.rs` holds the light accent to; text
written in an emitter, a knob's readout in `accent * 0.5`, is the place it
shows. The two sheets, `swatches.txt` and `swatches_light.txt`, are what each
role arrives as.

**The prelude**, `uilib/prelude.fui`, is what every document is written over:
its `materials` are the table, its `theme` declares the roles, its `palette` is
in every file's scope, and its `lighting` is the rig a document's block
overrides, which must give every field. Each may be given per scheme, and
then every scheme must have the same theme roles and every field of the rig.
It holds those four blocks and nothing else, is evaluated once per scheme when
a document is opened against an empty model at
`t = 0`, and is a file of the document like any other, so editing it reloads
what is open. It is found at `FAIRLIGHTUI_PRELUDE`, or in the source tree the
language was built from.

**`props`** declares what a caller may pass a document used as a component,
and is §3.8's.

**`model`** declares the state the document owns and its initial values. The
type comes from the value. Initial values are evaluated once, before anything
else is in scope, so they are literals or arithmetic on them -- `fill(0, 100)`
-- rather than reads of the palette or a `let`.

```fui
model {
  input = 0.5
  attack = 0.12
  tab = 0
  bypass = false
}
```

The model is dynamic: a flat table of slot name to value, typed by what each
slot is declared with. That keeps the loop fast and needs no codegen, and the
check pass gets what it needs from the declaration (§8.3).

A document with a `model` block is self-contained: the viewer loads it and
gestures work with no Rust. A document without one is a picture — still laid
out, still hit-tested, but nothing to write to. A slot is read as `model.x`,
or by a computed name as `model[p.slot]`; a name the model does not have is an
error with a suggestion.

Used as a component, the `model` block is the interface: each slot is one a
caller may pass a place for, and a slot may be marked `in fresh = 0` or
`out solved = false` to say which way it carries state (§3.8).

**`scene`** is what is drawn: a `stack` filling the viewport, with a `size`
that is required and in pixels, being the size the host opens at. It holds
the elements, `let`s, `for`s and `if`s of the picture, and reads only what a
root can use: how it lays them out (`padding`, `gap`, `align`, `justify`,
`wrap`, `clip`), its `finish`, `elevation`, `profile` and `dim`. Anything that
would size or place it among siblings, `visible`, `radius`, `border`, and the
semantic and gesture properties are reported, since it fills the viewport, has
no siblings, and is never routed to.

### 3.6 Binding: the one rule about data

> **`bind` names the model slot a control reads for its display and writes when
> the user acts. Nothing else in a document writes anything.**

That is the whole data model. Three consequences worth stating:

```fui
stack { id = input; bind = model.input; role = knob; travel = vertical(200px) }  // reads and writes model.input
stack { id = cfg[i]; bind = model[p.slot]; role = slider; travel = horizontal(own) }  // the slot can be computed
stack { id = btn[i]; bind = model.tab; value = i; role = button }   // activation writes `i`
stack { id = byp; bind = model.bypass; value = not model.bypass; role = button }   // a toggle
stack { id = c[i]; bind = model.cells[i]; value = 1; role = button } // one element
```

Every control is a box like these, the uilib components included, which a
caller binds by passing a place to its `slot`: `lib_slider { id = cfg[i]; slot
= model[p.slot] }`. A box with a `bind` must have an `id`, which is what a
gesture holds onto; one without is a placeholder and a warning.

A dragged control's slot holds a position from 0 to 1, whatever it is a
control of: a knob's dB, a slider's milliseconds and a rig's angle are each
labelled or mapped by the document, `range` on a uilib control, and never
stored. That is what lets one rule cover every control.

**A button needs `value` as well**, because "activate" does not carry one. This
is what makes a tab row work: three buttons bound to the same slot, each writing
its own index, and each lighting when the slot equals it. Radio groups and
toggles both fall out, and neither needs a callback.

**Interactivity follows from bindability.** A control with no `bind` declares
no `Actions::SET_VALUE` in its semantics, so the router will not grab it. A
read-only knob showing a computed value is not a special widget; it is a knob
that was not bound.

A control needs both halves — `bind` for what it writes, `travel` for how a
gesture reaches it — and they are genuinely separate questions. A bound node
with no travel is settable by the host and by the keyboard but not by
dragging, which is the right description of a numeric field. A bound box that
writes `value` is activated rather than dragged, and `value` is its payload: a
button assembled by hand. On either, `alt_value` is what a right click writes,
and a control without one ignores the right click. A `strokable` box acts on
the press, and a drag from it writes the same payload to each box along its
row or column that held what the first did. A gesture that is cancelled puts
back the value it started from.

**A list's element is a place too.** `bind = model.cells[i]` reads element `i`
of the slot `cells` and writes that element alone, which is how a nonogram's
board is one slot declared `cells = fill(0, 100)` rather than a hundred. The
element is numbered from 0 and checked against the list where the control is
built: one past the end is a mistake said there, and the control binds
nothing.

**`pressed` and `hovered`** are true inside a control while the pointer holds
it down or is over it. Any built-in element with an `id` binds them, for its
own properties and everything inside it, and they are `false` anywhere else, so
a box assembled by hand can sink when pressed as `uilib/button.fui` does:
`elevation = if pressed { -0.5px } else { 1px }`. They are not model state:
no gesture writes them and no controller hears of them. The host's router
hands them over before each frame through `App::pointer`, so a document under a
host that does not say is never pressed.

**`id` is identity, `bind` is storage,** and they are separate on purpose. The
id is what a gesture holds onto across frames, hashed FNV-1a by `Id::new`; the
slot is where the value lives. `cfg[i]` is `Id::new("cfg").indexed(i)`, and
inside a component instance whose id is `board` the same control is
`Id::new("board/cfg").indexed(i)` (§3.8).

### 3.7 `for`, `if` and `let`

```fui
for name in list { text { content = name } }
for (i, name) in list { text { content = name } }   // index and item
for i in 0 .. 8 { stack { w = 4px } }               // a range is iterable
for row in model.rows key row.id { … }              // each repetition named

if model.tab == 0 {
  text { content = "MAIN" }
} else if model.tab == 1 {
  text { content = "CONFIG" }
} else {
  text { content = "FX" }
}

let level = sin(t * 0.6rad) * 0.5 + 0.5
```

A `for` takes a list or a range; a range is half-open and counts in whole
steps, so `0 .. 8` is eight. The index of `for (i, x)` counts from 0. An `if`
takes a boolean, and anything else is a mistake rather than a truthiness.

Every element is identified by where it is written: its place in its block,
the `if` arm it is in, the component instance it is inside, and for a
repetition its place in the list. That identity is what keeps an element's
texture variant the same from frame to frame (§3.3), and it is the `Key` every
node the element builds carries into the display list, which is what anything
carried from one frame to the next attaches to. So a list that reorders moves
each repetition's identity to whichever row now sits there. `key` names each
repetition instead, by a number, a string or a name that is its own:
`for row in model.rows key row.id`. A row that moves then keeps its identity
and its texture. Two repetitions with one key are reported, and the second is
named by its place. A key does not reach a component instance's state, which
is kept under the `id` written on it, and `id = cells[i]` is still an index.

`else` continues the member the `if` began, so it follows the closing brace on
the same line. A newline there would end the `if` and start something new,
which is the same rule every other member is under and the only place it is
worth saying out loud.

`let` binds a name to an expression at document or block scope, for the rest
of that block. It is not a variable: there is no assignment, and the binding
is re-evaluated every frame like everything else, which is why `let level`
above animates. Document `let`s bind in order after the palette and the
props, so a later one may read an earlier one and a palette entry, and not
the other way round.

Lists of records are how a document carries a table, and a table plus a `for` is
much of what components would otherwise be needed for (§7). Where that is not
enough -- the same subtree in two unrelated places -- the subtree is a
component, which is §3.8.

### 3.8 Components

A component is a document that another document uses as an element. Nothing
marks a file as one: `uilib/button.fui` opens in the viewer on its own, and is
also what this does:

```fui
use "../uilib/button.fui" as lib_button

model { fresh = 0 }

scene {
  size = (200px, 40px)
  row { lib_button { id = fresh; slot = model.fresh; value = 1; label = "NEW" } }
}
```

The path is relative to the file that says it and is written out, with
nothing interpolated. Each file is loaded once however many use it, a file
that ends up using itself is refused with the chain that does it, and a file
with no `scene` cannot be used, a scene being what a component draws. The
alias may not be a built-in element's name or one already used in the file.

**The interface is the component's `props` and `model` blocks.** A prop is a
`let` the caller may override, a bare name inside the component, and its
default may read the palette, the model and the props above it -- `active =
model.slot == value` is `uilib/button.fui`'s. A prop may not take a
placement name. A model slot is a place: passed one, as `slot = model.fresh`,
`slot = model[p.slot]` or one element of a list, `slot = model.muted[i]`, the
instance reads and writes the caller's slot or that element of it; not passed
one, the slot is the instance's own, starting at its default. A model slot is
never passed a plain value.

An instance takes `id`, the props, the model slots and placement -- `w`, `h`,
`size`, the minimums and maximums, `aspect`, `square`, `grow`, `shrink`,
`margin`, `at`, `pin`, `pin_x`, `place_x`, `place_y`, `visible` and `dim` --
which replaces what the component's root says field by field, and so needs
the component to build one box at its top. How the root lays out its own
children and what it looks like stay the component's: any other property on
an instance is refused, with a note to declare a prop if callers should vary
it. See the primer's §13.

**Ids and state are scoped by the instance's `id`.** Inside an instance with
`id = fresh`, a control written `id = hit` is `fresh/hit`, paths nest, and the
instance's own slots live in the one model under the same path, `fresh/slot`.
An instance with state of its own must have an id, since that is where the
state is kept, and one without is a placeholder; an instance whose every slot
is passed, or that has none, needs none. An instance that an `if` stops
drawing keeps that state, and its controller (§8.1) still hears the slots it
was passed change, so it is as it was when it comes back.

**`in` and `out`** mark which way a model slot carries state. An `in` slot is
the caller's to write: a control inside the component bound to one, or an
inner instance passed one for a slot it writes, is a mistake said at load, and
a controller writing one panics. An `out` slot is the component's to write, and
its controller is not told when it changes, being what changes it. Unmarked is
both.

**What travels.** The component's palette, props and `let`s go with it, and
nothing of the caller's reaches in except through an argument, bar the theme
(§3.5), the prelude's palette and `t`. Its materials join the document's one
table (§3.5). Its `lighting`, its `theme` and its scene's `size` and `finish`
are for opening it alone. **`children`**, in a component's scene, is where the
caller's body goes, built in the caller's scope; in a document opened on its
own it builds nothing. A mistake in a component is reported against the
component's file, and a host watching a document watches every file it uses.

The primer's §13 is the reference for writing one.

---

## 4. A complete document: the compressor

The whole front panel of a compressor, and everything in it is live; its
controls are the library's, from `uilib/`. It is
`crates/fairlightui-lang/examples/compressor.fui`.

```fui
// compressor.fui

use "../../../uilib/button.fui" as lib_button
use "../../../uilib/heading.fui" as lib_heading
use "../../../uilib/panel.fui" as lib_panel
use "../../../uilib/knob.fui" as lib_knob
use "../../../uilib/slider.fui" as lib_slider
use "../../../uilib/response_slider.fui" as lib_response_slider
use "../../../uilib/stereo_meter.fui" as lib_stereo_meter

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
  input = 0.5
  attack = 0.12
  release = 0.12
  knee = 0.2
  ratio = 0.08
  response = 0.5
  tab = 0
}

let db_scale = [
  { text = "+20", at = 0.0  }
  { text = "0",   at = 0.25 }
  { text = "-20", at = 0.5  }
  { text = "-40", at = 0.75 }
  { text = "-60", at = 1.0  }
]

let params = [
  { slot = "attack",  label = "ATK",   unit = "ms", range = 0.01 .. 200  }
  { slot = "release", label = "REL",   unit = "ms", range = 10   .. 2000 }
  { slot = "knee",    label = "KNEE",  unit = "dB", range = 0    .. 30   }
  { slot = "ratio",   label = "RATIO", unit = ":1", range = 1    .. 40   }
]

// Meters are outputs, not controls, so they run off the clock until something
// drives them. A plugin replaces this with a read from its own model.
//
// `sin` takes an angle, so the clock is turned into one: `rad` is a unit like
// any other, and it survives the multiplication.
let level = sin(t * 0.6rad) * 0.5 + 0.5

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
            range = -36db .. 36db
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
            id = cfg[i]; slot = model[p.slot]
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
      lib_button { id = btn[i]; slot = model.tab; value = i; label = name }
    }
  }
}
```

Note what is absent: no `callback`, no `<=>`, no property declarations, no
component signature, and no `apply` anywhere. `slot = model.tab` with
`value = i` is the entire mechanism by which a tab row switches tabs and looks
pressed.

The CONFIG and FX views are not written; they would be
`if model.tab == 1 { ... }` around another column of sliders, which is the
case `if` exists for.

---

## 5. A complete document: materials and lighting

The other thing a document is for, and the one that pays for itself soonest.
Palette and relief work is an edit-look loop, and a document is that loop with
no Rust rebuild in it. This one has no model, no controls and no bindings, and
it is enough to tune a theme. It is
`crates/fairlightui-lang/examples/swatches.fui`.

```fui
// swatches.fui

lighting {
  key_azimuth = -25deg
  key_elevation = 55deg
  key_intensity = 1.05
  ambient = 0.14
  exposure = 1.0
  normalize
}

materials {
  machined = { roughness = 0.35, metallic = 1.0, anisotropy = 0.6, grain = radial }
  rubbery = { roughness = 0.92, specular = 0.35 }
  gloss_lacquer = { roughness = 0.08, specular = 0.85 }
}

// The grey the material chips share: light enough to be a metal's, since a
// metal's colour is what it reflects and none reflects less than half.
palette {
  chip = { albedo = #bcbcbc }
}

let materials = [
  "default", "matte_plastic", "anodised_aluminium"
  "gloss_lacquer", "machined", "rubbery"
]

let profiles = [
  { name = "flat",   p = flat }
  { name = "dome",   p = dome }
  { name = "bevel",  p = bevel(3px) }
  { name = "groove", p = groove(2px) }
]

scene {
  size = (560px, 300px)
  finish = theme.bg_backdrop

  column {
    pin = 16px; gap = 14px

    text { content = "FINISH"; size = 7px; weight = 700; tracking = 1px
           finish = theme.text_label }
    row {
      gap = 8px
      for m in materials {
        column {
          gap = 4px; align = center

          // One colour worn by six substances. `.albedo` reads that
          // term off the palette's finish, which is the only way to
          // take a colour out of one: a finish is the unit, and a
          // colour on its own has no meaning until a field gives it
          // one.
          stack {
            size = (40px, 40px); radius = 20px
            finish = { albedo = chip.albedo, material = m }
            elevation = 4px; profile = dome
          }
          text { content = m; size = 6px; finish = theme.text_label }
        }
      }
    }

    text { content = "RELIEF"; size = 7px; weight = 700; tracking = 1px
           finish = theme.text_label }
    row {
      gap = 8px
      for r in profiles {
        column {
          gap = 4px; align = center

          stack {
            size = (40px, 40px); radius = 6px
            finish = theme.bg_panel
            elevation = 3px; profile = r.p
          }
          text { content = r.name; size = 6px; finish = theme.text_label }
        }
      }
    }

    // Multiples of diffuse white, straddling what SDR can pay for.
    text { content = "EMISSION 0.25x - 2x"; size = 7px; weight = 700
           tracking = 1px; finish = theme.text_label }
    row {
      gap = 3px
      for i in 0 .. 8 {
        // Scaling a finish turns its lamp down and leaves its window
        // alone, which is what driving an indicator from a signal is.
        stack {
          size = (22px, 22px); radius = 4px
          finish = theme.accent * ((i + 1) / 4)
          elevation = 1px; profile = bevel(2px)
        }
      }
    }

    // The same row, dimmed, which is what greying out is.
    row {
      gap = 3px; dim = 0.4
      for i in 0 .. 8 {
        stack {
          size = (22px, 22px); radius = 4px
          finish = theme.accent * ((i + 1) / 4)
          elevation = 1px; profile = bevel(2px)
        }
      }
    }
  }
}
```

A material name given as a string, `material = m` with `m` a string from the
list, is read as the name it spells. Save the file; the window updates. A
material name that is not in the table, or an albedo outside the physical
range, is a warning on stderr and the rest of the scene still draws.

`swatches/library.fui` is the same idea for the whole library: every
component in `uilib/` and every material and theme role in the prelude, with
no `lighting`, `materials` or `theme` of its own, so an edit to the prelude or
a component shows up there on save.

### 5.1 The reference sheet

`fairlightui-view/examples/showcase/showcase.fui` is every capability the
toolkit has on five tabbed pages: SHAPES, SURFACE, LAYOUT, CONTROLS and RIG.
It is the widest use the language has, and the honest measure of it: the five
pages are one `if` chain on one model slot, `model.page`, the tabs are five
`lib_button`s bound to that slot, and every table on every page is a `for`
over a list of records. The Rust beside it, `main.rs`, is only the signal: it
writes 2048 columns of a stand-in waveform into the model slot `series` and
256 points of it into `wave` before each frame, and the document draws
whatever is there. `cargo run -p fairlightui-view --example showcase`.

Its SHADING row is six `lib_switch`es, one per layer of the shading chain,
each bound to a slot the `lighting` block reads, writing `not` that slot and
told `active = model[l.slot]` -- a toggle's payload is never what its slot
holds, so the component cannot work out for itself which way round it looks.
The RIG page is every numeric field of the rig on a `lib_slider`, with a
strip of specimens — relief, metal, emitters, steps — to watch while they
move. Neither took vocabulary of its own, which is the point of them, and both
are why the rig is evaluated per frame: switching a layer off is zeroing a
magnitude the rig already had. With all six off the frame goes dark rather
than flat -- with no key and no ambient there is no light to return, and only
the things that make their own are left. The row goes dark with it and still
routes, which is what "hit-testing reads the semantics plane" means, and
`the_shading_row_switches_the_rig_the_showcase_declares` drives exactly that.
Its `lighting` block leaves out `normalize`, for §3.5's reason.

Every page of it is held to the size the scene declares, as every checked-in
document is, by `every_page_of_the_showcase_fits_the_size_it_declares` and
`the_checked_in_documents_fit_the_size_they_declare`: a declared viewport is
the size the host opens at, so content past the edge is simply lost.

#### The separator, and why juxtaposition is not one

Juxtaposition and infix operators cannot both separate. `[0.02 -0.05]` is
either two samples or one subtraction, and every reading of it is a guess.
A parser that took the comma as optional turned a hundred and twenty-eight
samples into sixty-odd and rendered the waveform as noise with nothing to
point at.

The language settles it by having nothing be separated by adjacency at all.
A member ends at a newline, a `;` or a `,`, and inside a list an element ends
the same way, so `[0.02 -0.05]` is one element and `[0.02, -0.05]` is two --
but the file says which, rather than the reader inferring it. The same rule
reaches members: `gap = 8px radius = 4px` is two members run together and
says so.

```text
Error: `gap = …` ends here
   ,-[panel.fui:3:21]
   |
 3 |   stack { gap = 8px radius = 4px }
   |                     ^^^|^^
   |                        `----
   |
   | Note: a newline, a `;` or a `,` separates one member from the next
---'
```

A call's arguments are separated the same way, so `clamp(0.5 + 0.42 *
sin(t * 1rad), 0, 1)` stays readable, and every function is arity-checked --
"`clamp` takes 3 arguments, given 2".

---

## 6. Paths, series and the rest of the drawing vocabulary

Two leaves need more than a property list.

**`path`** takes an SVG-ish `d` in a normalized 0-to-1 viewbox, 0 at the top,
which is the convention `PathCmd` uses and which is mapped onto the node's
resolved rect. Fill and stroke are independent, as in SVG:

```fui
path {
  d = "M 0,1 C 0.3,1 0.35,0.1 0.6,0.1 L 1,0.1"
  stroke = (1.5px, theme.accent); cap = round
  h = 80px
}

path {
  d = "M 0,1 L 0.5,0 L 1,1 Z"
  fill = theme.text_label; stroke = (1px, { albedo = #aaaaaa })
  size = (10px, 10px)
}
```

Supported commands are `M`, `L`, `Q`, `C` and `Z`, matching `PathCmd`, with
their numbers separated by spaces or commas and the letter allowed against
the first of them, `M0,1`. Every coordinate is absolute: a lower-case letter
is read as its upper case. `d` is a string, so it may be built with
interpolation from the model, as `showcase.fui`'s `wave` is.

The interior and the line are two surfaces, and each takes a whole finish of
its own — §3.4. A path has no `finish` for either to fall back to: writing one
is refused rather than ignored, because a finish with nowhere to go looks
exactly like one that worked, and a path needs a `fill`, a `stroke` or both.
That is how a waveform's line glows over a body that does not.

**`columns`** is a min/max series, and it is the one place where the obvious
choice is the expensive one:

```fui
columns { data = model.waveform; finish = theme.text_label; h = 80px; elevation = 1px }
```

`data` is either a flat list of numbers or a list of `{ lo = …, hi = … }`
records. A flat list is a series about the baseline: each sample is -1 to 1,
and a positive one draws up from the centre line and a negative one down. A
record is one column of an envelope, its two edges given as fractions of the
box's height from the top. The engine decides how many columns to draw from
the width it ends up with, so the cost is flat in sample count. The same data
as a stroked path is linear in points and a 4096-sample frame costs most of a
60 Hz budget. **A waveform is a column series, not a path**; paths are for
curves that are genuinely curves.

Relief applies to both, and to text and icons. A filled path can be engraved
and a waveform can sit proud of its inset, which is easy to forget for
anything that is not a rectangle. Relief is the node's, unlike paint and
light: a stroke sits on the plane its path sits on.

---

## 7. What is deliberately not in the language

**Components defined inside a document.** A component is a file, used by
another through `use "button.fui" as lib_button`, because the same subtree in
two unrelated places is the case that needed one, and a file is also what
opens on its own in the viewer. A small component local to the file that uses
it is not in the language.

**User-defined functions, loops other than `for`, and mutation.** This is where
a UI description becomes a programming language if it is not watched. Anything
wanting more belongs in Rust, computed into the model before the document sees
it.

**Logic.** The `Model` type and `apply` for real applications, DSP, parameter
mapping, unit formatting beyond `fixed` and `signed`, and any control that
needs more than a component can draw. A document is a *view*, and it should be
hard to put anything else in it. Components did not change that: a
component's behaviour, where it has any, is a Rust controller behind it
(§8.1), and the nonogram's generator, solver and verdict are Rust for exactly
this reason.

**Animation beyond `t` and `transition`.** `sin` and `cos` over the clock are
there so a meter can move and a demo can look alive, and `transition` (§3.3)
moves an element from what it was to what it is. Neither is a timeline:
keyframes, sequences and state machines are not in the language, and if they
are ever wanted they are a property of the model. A transition is not one
either -- where something is going is still the document's to say, every
frame, and the transition is only how it gets there.

---

## 8. The interpreter

### 8.1 Where it sits

`fairlightui-lang` depends on `fairlightui-core`, `fairlightui-icons` (for
`icon`) and `fairlightui-io` (for `Scene`); `fairlightui-view` depends on it.
No cycles.

It carries **no document-format dependency**. Expressions are the core of this
language and every general-purpose format — KDL, RON — makes them second-class
strings with error offsets that must be mapped back through the host format,
so the grammar is this repository's.

What it does depend on is `bcts`, which is a *token and brace* toolkit rather
than a format: it lexes, matches braces and splits a brace's contents into
lines, and stops there. What it buys is that brace matching is done once, by
something that recovers from the unmatched ones, and that a number's unit
suffix and two tokens' adjacency are read off spans rather than reconstructed.

Hosting is one line, and a document is an `App` like any other:

```rust
use fairlightui_view::document::DocumentApp;

fn main() {
    fairlightui_view::run(DocumentApp::open("compressor.fui"))
}
```

`DocumentApp` is the reload loop and lives in the view crate, because it stats
files -- the document and every component it uses; `lang::Hosted` is the half
that does not, and is what keeps the last good picture when a frame fails and
what holds the controllers below. A `Document` on its own is
`scene(t, metrics)`, `apply(action)` and `pointer(hover, pressed)`, which is
`App` bar the file.

**An application that owns state the document shows** writes it into
`Document::model`, which is public, before the frame reads it. That is how
the showcase's waveform arrives and how the viewer's sidebar,
`inspector.fui`, is driven: the viewer writes the rig and the zoom into the
sidebar's model every frame, and reads a click back as which control it was
through `Document::binding_of`, which maps an id to the slot and payload its
`bind` declared. The document is the same file whether a host does this or
not; opened alone it draws its model's defaults.

**Rust behind a component** keeps the document unchanged in the same sense:
the component opens and draws on its own at its model's defaults, and the
same file with Rust behind it is driven. A host puts a controller behind every
instance of a component file:

```rust
let mut hosted = Hosted::new(Document::open("nonogram.fui")?);
hosted.control("board.fui", |path| Box::new(Board::new(/* ... */)));
```

`Controller` has three methods. `start` writes what the instance shows, before
its first frame is drawn and again after a reload, which starts the model over;
`apply` hears every intent on a control inside the instance, after the
document has applied the control's binding; and `changed` hears a slot the
instance reads -- anything not `out` -- that something other than this
controller wrote. Each is handed a `Scope`, which reads and writes the
instance's slots by the component's short names (`get`, `set`), names its
controls (`id("cells").indexed(i)`), and knows its path. A name the component
does not declare, or a write to an `in` slot, panics: the file says everything
its controller touches.

`changed` is how instances talk, through the slots they are passed: the
nonogram header's NEW button writes `model.fresh`, the board is passed it as
its `in fresh`, and the board's controller hears `changed("fresh")` and deals a
new puzzle. What a controller writes in answer is delivered in turn, round by
round, and controllers still answering each other after 32 rounds panic,
naming the slots. A controller is made when its instance is first drawn and
lives as long as the `Hosted`, across the instance going away and across a
reload. See primer §13.

A host and a controller write the model, which §3.6's rule does not forbid:
the rule is about the document, and nothing in a document writes anything but
a `bind`. Which slots a controller may write is what `in` and `out` say
(§3.8).

### 8.2 The element table

The seven built-in names resolve through `build::lookup`, a `match` on the
name returning a constructor:

```rust
pub type Ctor = fn(&mut Builder, &Props, &Bound, Kids<'_>) -> Result<NodeId, Diag>;
```

`Props` is the property bag, `Bound` is what `bind` resolved to -- the slot,
the payloads, whether the control is lit and whether it is pressed -- and
`Kids` builds the element's children in the evaluator's scope. A name that is
not built in and not a `use` alias is a placeholder and a suggestion.

`schema::ELEMENTS` is what says which properties each name has, and a test
holds it to the same order as `build::ELEMENTS`. `Props` is typed extraction
with a span on every failure — `props.opt_f32(Prop::Steps)`,
`props.opt_finish(Prop::Finish)`, `props.opt_id(Prop::Id)`,
`props.control()` — each reporting a diagnostic that names the property and
points at it, and each falling back to what `schema.rs` declares the default
to be. The readers take a `schema::Prop` rather than a string, so a reader
asking for a name the schema does not have fails to compile.

There is no table an application can add a Rust element to. What an
application adds is a component (§3.8), which is a new element name written in
`.fui` rather than in Rust, with a controller behind it where it needs
behaviour.

### 8.3 What is checked before anything is drawn

`check.rs` walks the whole tree once at load and types the *expressions*, where
everything else in the crate reads a *value* at the moment a property asks for
one. The difference is what it can see: a branch nobody took, a loop body over
an empty list, and the units on both sides of an operator.

It is bidirectional. `synth` infers a type from an expression; `check` verifies
an expression against the `Want` its position declares and falls back to
synthesis for anything it has no rule of its own for. It has to be, because
four of this language's constructs have no type until a property receives them
-- a bare name, a tagged call, a record in a paint position, and an empty list
-- and because pushing a want into both arms of an `if` refuses the wrong one
*at* the arm:

```text
finish = if model.on { theme.accent } else { #202020 }
```

is one diagnostic on `#202020` at load, rather than one on the whole
conditional the first time the slot goes false. (Tagged `text` rather than
`fui`, being a mistake rather than an example.)

What it knows comes from the document. A `model` slot is typed by the value
it is declared with, `theme` is a closed table, a `let` is inferred in order,
and a `for` over a literal table of records gives its binding a record type --
so `for (i, p) in params { lib_slider { range = p.rnage } }` is caught without
the loop running once. It checks the rig's and every material's fields, every
element's properties against the schema, a required property left out, a
property written twice, and an element name that is neither built in nor
used. It reads the components a document uses the same way: an argument a
component does not take, a model slot passed a plain value, and a control or
an inner instance writing an `in` slot are all said at load.

One rule is about layout rather than types. A `stack` lays its children over
its own box and takes no size from them, so one with children inside a `row` or
`column` that gives it no length on an axis, and that gives itself none, is a
box of no width or no height with its contents hanging off its corner:

```text
this `stack` has no width: it takes none from what is in it, and the `row`
around it gives it none unless it grows
```

The other axis is complained of only when the parent says an `align` other
than `stretch`, and a stack placed by `pin`, `pin_x` or `at`, or in a box whose
`align` is computed, is left alone: the rule says only what the source makes
certain.

Everything it finds is a warning, reported at load, and the frame's own reader
of the same mistake is then dropped as the same complaint at the same span.

**`Ty::Unknown` is the load-bearing case.** A checker that reports something it
is not sure of is worse than no checker, because the first false positive on a
document that draws correctly is the end of anyone reading its output. Every
rule goes quiet on it, and the checked-in documents load with nothing said:
`strict_says_nothing_about_the_checked_in_documents`.

### 8.4 What a mistake costs

A diagnostic has a **scope**: what it damaged, and therefore what is still
drawn.

| damage | scope | what is drawn |
| --- | --- | --- |
| a colour out of range, a name matching no material | value | the repaired value; the element is whole |
| a field the rig or a material does not have, or one that will not read | field | the rest of the block; the frame is lit as though the line were not there |
| a property whose value will not read, or a name no element has | property | the element without it, **at the schema's default** |
| an element with no `content`, a `path` with no `d`, an unknown element, a property whose *expression* will not evaluate, a bound box with no `id`, a component instance with state of its own and no `id` | element | a placeholder in the element's own box — see below |
| a `let`, an `if` or a `for` that will not evaluate | item | its siblings: no binding, neither arm, or no repetitions |
| there is no `scene`, the scene's own `size` will not evaluate, a palette entry or `let` that will not evaluate | frame | the last good picture |
| the file or a component will not parse, a `use` that cannot be read or is a cycle, a model slot's initial value will not evaluate | load | the document does not open, or a reload keeps the old one |

A document under edit is worth more than a strict refusal, and a frame missing
a property is a better answer than a frame from thirty seconds ago. The
default is not invented: it is the one the schema declares, which is the value
the element would have had if nobody had written the property at all.

```text
Warning: `radius` is a length, and this is a bare number
   ,-[panel.fui:4:35]
   |
 4 |     size = (30px, 30px); radius = 15
   |                                   ^|
   |                                    `-- a bare number
   |
   | Help: write the unit: `radius = 15px`
   |
   | Note: drawing this `stack` without it, which is the default
```

That is the property reader's report. A mistake the check pass can also see,
which this one is, is reported first at load, and the reader's report is then
dropped as the same complaint at the same span -- so what is printed is §3.2's
form, without the help or the note.

**Element scope is a placeholder, and it is marked.** Nothing fails after
attaching a node, and every item in a block recovers on its own, so a failed
element is simply a different node to attach, built from the properties that
*did* read — a half-typed `text` still has its `w`, its `pin` and its place in
a column — so the hole stands exactly where the element would have and a row
of three with a broken middle has the same three rects as a row of three that
is whole.

It is *marked*, unlike every repair above it in the table, because a box that
lost its `radius` is still a box while an element that could not be built is
*not there* and nothing else on screen says so: a recess, `#3a2020`, a red
dark enough to be a surface that could exist. The reporter is subject to the
rules it reports on. It carries no `id` and no `role`, because a hole is not a
control and a gesture that landed on one would route to something nobody
wrote.

**Strict loading turns every scope back into a refusal**, and reports all of
them rather than the first -- a pass that runs before anything is drawn has no
reason to stop early. `Document::parse_strict` and `open_strict`; the document
tests use them, and the viewer does not. Without it, making local mistakes into
warnings would cost the test suite its teeth.

**`fairlightui-view FILE --check`** is the same question asked from a
terminal: it loads the document, builds one frame at `t = 0`, prints every
warning and error and exits non-zero if there was any, or prints `fine` and
exits zero. It needs no window and no GPU.

### 8.5 The shape a diagnostic has

`bct::render`, which is ariadne: the frame, the underlines, the connectors and
the colour on a terminal are all its work. What is this crate's is `Diag`,
which is the same shape without a database -- a complaint is raised deep in a
property reader that has a span and a string and no salsa handle.

A diagnostic carries a primary span and any number of secondary ones, each with
its own message, which is what a unit mismatch needs and one span cannot say:

```text
Warning: a length and an angle are not the same quantity
   ,-[panel.fui:5:17]
   |
 5 |     stack { w = 10px + 5deg; h = 5px }
   |                 ^^^^^|^^^|^
   |                      `------- a length
   |                          |
   |                          `--- an angle
   |
   | Note: `+` needs both sides measured the same way
```

Two spans are also what a duplicate needs, and it is the one complaint where
neither of them is wrong on its own:

```text
Warning: `radius` is written twice
   ,-[panel.fui:12:41]
   |
12 |         stack { w = 20px; radius = 2px; radius = 4px }
   |                           ^^^|^^        ^^^|^^
   |                              `------------------ the one that is read
   |                                            |
   |                                            `---- this one is discarded
   |
   | Note: a property is read once, and the first is the one that counts
```

A property bag is a list of names by the time a reader sees it, and `find` takes
the first — so this is the check pass's to report, being the only thing that
sees the properties as they were written.

Notes say what else is true and helps say what to do about it, which is rustc's
split. An editor integration reads the `Diag` rather than this text: the spans
and the messages are the interface, and the drawing is for a person at a
terminal.

---

## 9. Hotloading

### The retained thing is the AST

It is retained in three pieces, split by what each of them knows about:

```rust
// fairlightui-view: the part that touches a file.
pub struct DocumentApp {
    path: PathBuf,
    hosted: RefCell<Hosted>,
    /// When every file the document was read from was last saved.
    stamp: RefCell<Vec<Option<SystemTime>>>,
    title: String,
    /// The last diagnostic said, so a broken file reports once.
    reported: RefCell<Option<String>>,
    /// What to print, raised where it is decided and drained by `scene`.
    notices: RefCell<Vec<String>>,
}

// fairlightui-lang: the part that does not.
pub struct Hosted {
    pub doc: Document,
    last: RefCell<Option<Scene>>,
    error: RefCell<Option<String>>,
    /// What makes a controller, by the component file it is for.
    factories: Vec<(PathBuf, Factory)>,
    /// The controllers made so far, in the order they were.
    controllers: Vec<Controlled>,
}
```

`Document` holds, for itself, for each component it uses and for the prelude,
the AST and the source it was parsed from, and once for all of them the
material table, the seed rig, the model and the bindings the last frame
recorded. It never stats anything: `scene()` evaluates, and
`DocumentApp::scene` stats every file the document was read from first and,
when any of their mtimes moved, hands a freshly opened `Document` to
`Hosted::reload`, which keeps the controllers and has each write its
instance's state into the new model. Reparsing is therefore a *reload* rather
than a patch, which is what makes the model start over — see the primer §1 —
and it is why the diagnostic is stable across frames rather than recomputed.
Each reload is said on stderr, `reloaded` or `changed, and will not parse`.

**A reload is a fresh `Document::open`.** Parsing a few kilobytes per frame would
not actually hurt, but a document that is broken at startup should fail before a
window opens, and that is the same code path.

**Poll the mtime; do not add a watcher.** A document that reads `t` is drawn
every refresh and checks its files then. One that does not is woken every
quarter second to compare their timestamps, and drawn only if one moved. A
`stat` is microseconds, and `notify` costs a dependency, a thread and the
editor-writes-the-file-twice problem.

### A broken file is a normal state

Most mistakes are not failures at all, which §8.4 is about: a property that
will not read costs the property, and an element that will not build costs the
element. What is left here is the file.

- **It will not parse.** Keep the previous document and the previous scene,
  report the diagnostic, and keep hit-testing the previous display list so the
  UI stays live while the file is broken. In an edit-look loop a syntax error
  is not an exception, and a viewer that dies on a typo is unusable.
- **It was caught half-written.** The same, and `SceneFile` does it for
  `.flui`: a torn read shows the last good scene for one frame rather than a
  flicker.
- **A frame fails.** `Hosted` draws the last good scene, says the error once,
  and says `drawing again` when a frame next succeeds.

**There is no error overlay.** A diagnostic goes to stderr, printed once
rather than once a frame, and the window holds the last good picture with
nothing written on it — so a mistake made with the terminal out of sight looks
like a scene that stopped responding to the file. The primitives for one
exist: `DisplayList` is `{ cmds, semantics, viewport }` with public fields and
`cmds` in painter's order, so an overlay is a small flattened tree of one
panel plus a `text` per line, appended to the last good list's `cmds` with
`semantics` left alone so the controls underneath still route. Its panel
would obey the language's rules, as §8.4's placeholder does.

### The window does not follow the scene's size

`run_with` reads the scene's viewport **once**, from a frame built before the
window opens, and the host keeps it as the scene's natural size for the
process lifetime (`crates/fairlightui-view/src/lib.rs`). Edit a scene's `size`
to another one and the window will not resize: the new viewport is fitted as
though it were the old one, so without the inspector sidebar it is
letterboxed into the old size and everything silently shrinks, and with the
sidebar it keeps its zoom but is placed on the canvas as though it were still
the old size. The host needs to re-read `scene.display.viewport` each frame
and update its natural size when it changes; whether growing a scene's `size`
should also grow the window is a judgement nobody has had to make.

---

## 10. What a document gets for free

Everything downstream of `Scene` already exists and already has a harness, so a
document inherits all of it the moment it can produce one:

| | |
| --- | --- |
| `--check` | a document checked in CI, no display server and no GPU |
| `--png` | golden images in CI, no display server |
| `--dump` | a document compiles to `.flui` |
| `--zoom`, `--size`, `--frames` | the flags every fairlightui host answers |
| `display.snapshot()` | layout regression tests over a document, in microseconds |
| `fairlightui_test::Audit` | touch targets and legend sizes checked on a UI nobody compiled |
| `Ui::event` over a `Vec<Event>` | gestures against a document, headless |

The last two are the interesting ones: the UX-audit harness and the interaction
tests become usable by someone who does not build the toolkit. The viewer's
full set of flags is `crates/fairlightui-view/src/flags.txt`; an unknown flag
or a flag missing its value is an error.

---

## 11. Open questions

- **How does a document reach a real signal?** §4's meters run off `t`. A
  host can write slots before each frame (§8.1), and a controller behind a
  component writes them through a `Scope` with `in` and `out` declaring which
  side writes what, so the model's other writers are declared in the file
  rather than quiet. What is open is the audio-thread case: no plugin hosts a
  document yet, and how its meter values cross from the audio thread into the
  model each frame is unbuilt.
- **A palette shared between two documents that do not use one another** is
  not expressible: a palette is its own file's, and what is shared is the
  `theme` (§3.5). Nothing has asked for it.
- **A typed binding to a Rust struct** could come later as a derive, checked
  at load rather than at compile time. Nothing has asked for it.
