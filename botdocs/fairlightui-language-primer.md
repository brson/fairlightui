# fairlightui — a `.fui` primer

How to write a document. The audience is someone laying out a control, not
someone working on the interpreter; for why the language is shaped this way,
and for the milestones it was built against, see
`botdocs/fairlightui-language.md`.

Everything here is checked against `crates/fairlightui-lang` as built. Where a
list is closed — materials, profiles, roles, flags, functions — the list in this
document is the whole list.

---

## 1. Running one

```sh
cargo run -p fairlightui-view -- uilib/button.fui
cargo run -p fairlightui-view -- uilib/button.fui --zoom 8
cargo run -p fairlightui-view -- uilib/button.fui --png out.png   # no display
cargo run -p fairlightui-view -- uilib/button.fui --dump out.flui
cargo run -p fairlightui-view -- uilib/button.fui --check     # no window
```

| flag | |
| --- | --- |
| `--zoom N` | open at N times the scene's natural size |
| `--size WxH` | open at exactly this size, overriding `--zoom` |
| `--png FILE` | render one frame, write a PNG, exit |
| `--dump FILE` | write the scene as a `.flui`, exit |
| `--check` | load the file and build one frame, print every complaint, and exit non-zero if there was one; no window and no GPU |
| `--caps` | report the graphics adapters, exit |
| `--sdr` | present in SDR even where the display offers headroom |
| `--display SPEC` | open on this monitor: an index, or part of its name |
| `--display list` | list the displays and exit; `--display ?` does the same |
| `--frames N` | exit cleanly after N frames |
| `--inspector` | open with the control sidebar: the rig, the shading and the zoom (the default) |
| `--no-inspector` | open without it, and rescale the scene to the window |
| `--pixels` | draw at 1:1 and enlarge, nearest-neighbour, for counting what a pixel holds; the zoom is physical pixels, ignoring display scaling; `N` in the window |
| `--ui-scale N` | how much room the sidebar's controls take, on top of the display's own scaling |
| `--layers MASK` | the six shading switches, one character each, 0 for off |
| `--rig K=V,...` | rig fields by their `lighting` names, e.g. `key_elevation=12deg` |
| `--gamma N` | scene-to-display exponent; 1.0, the default, changes nothing |
| `-h`, `--help` | the full usage |

`FAIRLIGHTUI_DISPLAY` is the standing preference behind `--display`, and
`FAIRLIGHTUI_UI_SCALE` behind `--ui-scale`. A flag the viewer does not know,
or one missing its value, is an error rather than something skipped.

`--check` is the quick answer to "is this file fine": it prints `FILE: fine`
and exits 0, or prints each warning and error and exits 1. A warning counts,
so a file that `--check` passes is one the viewer draws exactly as written.

The window reloads when the mtime of the file, or of any file it uses, moves —
polled, not watched — so the loop is: save, look. A mistake mid-edit is a
normal state rather than an exception, and almost none of them stop the
picture: **a property that will not read is dropped and the element drawn
without it**, at whatever it would have
been had you not written the property, and **an element that cannot be built at
all leaves a marked hole where it would have stood**, taking the layout
properties that did read with it so its siblings do not shuffle while you type.
What is left to cost you the frame is a file that will not parse, a file with no
`scene`, and the parts no subtree owns — the scene's own `size` is the one to
watch. Then the window keeps the last good scene and stays live.

Either way the complaint is printed **to the terminal**, once, not sixty times
a second. The in-window error overlay described in
`fairlightui-language.md` §9 is not built; watch stderr.

**Every save says something**, so the terminal is how you know the reload landed
rather than the editor having written somewhere else:

```text
button.fui: reloaded
button.fui: changed, and will not parse
Error: `w = …` ends here
   …
button.fui: reloaded
```

One line per save, whatever it was — including the same complaint twice running,
because the second save is new even when the mistake is not. Two other lines
turn up: `drawing again`, when a frame that had been failing stops (a document
whose failure comes and goes with `t` does this without anything being saved),
and a warning, which is a repair rather than a refusal and is printed once per
distinct complaint however many frames it survives.

```text
Warning: `radius` is a length, and this is a bare number
   ,-[panel.fui:4:39]
   |
 4 |         size = (30px, 30px); radius = 15
   |                                       ^|  
   |                                        `-- a bare number
---'
```

**Much of it arrives at load, before a frame.** A pass over the whole tree
types the expressions rather than the values, so it sees the branches you are
not looking at: a mistake on page four of a four-page document is reported
when the file is opened rather than when the tab is clicked. It is also what
catches `10px + 5deg`, which nothing else can — see §12.

Two consequences of the reload being a fresh `Document::open`: a document that
is broken when the viewer starts exits with the diagnostic before a window
opens, and **a successful reload starts the model over**, because preserving
values across an edited `model` block would mean guessing which slots are the
same ones.

---

## 2. The shape of a document

Nine kinds of thing at the top level. All are optional except `scene`:

```text
use "file.fui" as name  // a component, used as the element `name` (§13)
lighting { … }          // the rig
materials { … }         // extra entries in the material table
palette { … }           // named finishes
theme { … }             // the theme's entries replaced, for every component too (§5)
model { … }             // the state this document owns; `in`/`out` marks (§13)
props { … }             // what a caller may pass, used as a component (§13)
let name = expr         // a document-level binding, any number of them
scene { size = (W, H); … }
```

Every document is written over the **prelude**, `uilib/prelude.fui`: its
materials, its theme, its palette and its rig are what a document starts from
(§5, §6, §8). It is a file like this one, found at `FAIRLIGHTUI_PRELUDE` or in
the source tree, and editing it reloads whatever is open. A prelude holds
`materials`, `theme`, `palette` and `lighting` and nothing else, its
`lighting` gives every field of the rig, and it is evaluated once at load, so
nothing in it may read the model or the clock.

A second `scene` is an error, and so is anything else at the top level: a
`for`, an `if` or a bare property goes inside the scene. A repeated `lighting`,
`materials`, `palette`, `theme`, `model` or `props` block **merges** into the
first, and a name written twice takes the last — so a document may set a few
rig fields near what they affect and the rest at the top, and the two are one
rig.

Order does not matter to the parser, but the evaluator has one: `materials`
resolves once at load, then `model`'s initial values, then `theme`, then
`palette`, then `props`, then the `let`s in the order written, then
`lighting`, then the tree. A theme or palette entry can read the model; a `let`
can read the palette and any earlier `let`. A model slot's initial value is
evaluated before anything is bound, so it cannot read a `let`, a prop or
another slot.

Comments are `//` to end of line and `/* */`.

The smallest whole program:

```fui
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

The controls are components from `uilib/` (§13), so even the smallest program
uses one; the path is relative to the file that says it.

Everything inside a brace is a **member**, and a member starts with a name.
What follows the name says which of six kinds it is:

```text
name = value     a property
name { … }       a child element
name             a flag, which is `= true`
let name = expr  a binding
for … / if …     a repeat, a branch
children         where a component puts its caller's body (§13)
```

Inside a `model` block a property may also be marked `in` or `out` (§13).

Members are separated by a newline, a `;` or a `,` — the same three at every
level, inside every kind of brace. Nothing is separated by adjacency, so
`gap = 8px radius = 4px` is an error rather than two properties.

---

## 3. Elements

Three structural elements, which are the layout modes. Any of them can paint,
so a panel and a layout box are the same thing:

```text
row     column     stack
```

`scene` is laid out as a `stack` and paints like one, but it is the root
block rather than an element: there is one, at the top level, and it cannot
be nested. It fills the viewport, so it takes `size` and how it lays out its
children (`padding`, `gap`, `align`, `justify`, `wrap`, `clip`), its
`finish`, `elevation`, `profile` and `dim`, and reports anything else.

Three drawing leaves:

```fui
text { content = "RESPONSE"; size = 9px; weight = 700; tracking = 1px
       finish = theme.text_label }
path { d = "M 0,1 C 0.3,1 0.35,0.1 0.6,0.1 L 1,0.1"
       stroke = (1.5px, { albedo = #aaaaaa }); cap = round }
columns { data = model.waveform; finish = theme.text_label; h = 80px }
```

**`path` is painted by `fill` and `stroke`, and takes no `finish`.** Writing
one is an error rather than a no-op, because a finish with nowhere to go looks
exactly like one that worked. `fill` paints the interior, `stroke` is a width
and a finish together, and a path needs at least one of them.

Each is a surface of its own and takes a whole finish, so the interior and the
line can differ in any of their three terms:

```fui
path {
  d = "M 0,0.5 L 1,0.5"
  fill = { albedo = #202020 }
  stroke = (2px, { albedo = #808080, emission = #4fc3f7 * 6,
                   material = anodised_aluminium })
}
```

That is an anodised line that glows over an interior that does not. Nothing is
inherited between them: two surfaces, two finishes, each saying what it is. A
`border` on a `stack` is the same pairing — the face and the band.

`elevation`, `profile` and `dim` belong to the box rather than to any one
surface of it, and work on a path as they do anywhere else.

And the Lucide icons from `fairlightui-icons`:

```text
icon
```

Those seven names are the whole built-in vocabulary. There are no built-in
controls: a knob, a slider, a meter, a button, a panel and a heading are
components in `uilib/`, and a document adds to the vocabulary only by `use`,
which names a component (§13). Anything else is `` `foo` is not an element ``.

### Properties every element understands

**Layout** — `w` `h` `size` `min_w` `min_h` `max_w` `max_h` `at` `pin` `pin_x`
`margin` `padding` `gap` `align` `justify` `grow` `shrink` `wrap` `aspect`
`square` `place_x` `place_y` `clip` `visible`

**Paint** — `finish` `radius` `border`, and on a `path` `fill` and `stroke`

**Relief** — `elevation` `profile` `dim`

**Semantics** — `role` `label` `readout` `steps` `travel` `wheel` `strokable` `id` `bind`

`readout` is what a bound control announces as its value: `"30ms"` where it
would otherwise say the bare position, `0.3`. A control says it here, which is
how the uilib controls say theirs.

`steps` is how many positions a control stops at: a gesture writes only
`k / (steps - 1)`, so a page slider over 34 pages stops on each and its thumb
snaps, and one notch of the wheel is one step. Two or more, whole; 0, the
default, is continuous. `uilib/slider.fui` passes it through.

Understood by every element, less two: `text`, `path` and `columns` are not
rounded rectangles, so `radius` and `border` are not theirs, and `icon` reads
its own short list.

| property | takes | notes |
| --- | --- | --- |
| `w`, `h` | a length | unsaid, the layout decides |
| `size` | one or two lengths | `size = 40px` is a square; on a `text` it is the type size, never the box |
| `min_w` `min_h` `max_w` `max_h` | a length | bounds on what the layout decides |
| `at` | `(x, y)` | absolute, from the parent's top left |
| `pin` | 1, 2 or 4 lengths | absolute on all four edges: `pin = 0px` fills the parent |
| `pin_x` | `(left, right)` | absolute horizontally only |
| `padding`, `margin` | 1, 2 or 4 lengths | `(8px, 4px)` is x then y; four are left, top, right, bottom |
| `gap` | a length | between children along the axis, default 0px |
| `align` | `stretch` `start` `center` `end` | across the axis, default `stretch`; on a `text` it is `left` `center` `right` for the glyphs |
| `justify` | `start` `center` `end` `space_between` | along the axis, default `start` |
| `grow`, `shrink` | a bare number | a share of the line's leftover space, and of its overflow given back; both default to 0, so nothing shrinks unless it says so |
| `wrap` | flag | a `row` or `column` whose children do not fit starts a new line; on a `text`, see below |
| `aspect` | a bare number | width over height, fixed |
| `square` | flag | `aspect = 1` |
| `place_x`, `place_y` | a bare number | where the box's centre goes along that axis, as a fraction of the parent, kept inside it: `place_x = 1` puts the right edge flush |
| `clip` | flag | cuts what is inside off at this box's edge |
| `visible` | bool | default `true` |
| `finish` | a finish | what the box is painted with (§5); unsaid, a box paints nothing |
| `radius` | a length, or four | one for every corner, or four going round from the top left: `(12px, 2px, 12px, 2px)` |
| `border` | `(width, finish)` | |
| `elevation`, `profile` | a length; a profile | relief (§7) |
| `dim` | 0..1 | turns a whole subtree down, diffuse and specular and emission together, and multiplies down the tree. Greying out is `dim = 0.4`, never a paler colour |
| `transition` | `none`, `spring(time)`, `spring(time, bounce)` | moves the element, and everything inside it, from what it was to what it is: position, size, elevation, dim, radii and colour. `spring(120ms)` is a button's press. Bounce is 0 to 0.95. On `scene` it reaches everything |
| `appear` | `none`, `fade`, `rise`, `grow` | how it comes and goes, by its `transition`: fading, and also rising from the surface or growing from half size. Reaches everything inside. An `if` whose arms both fade crosses over; a keyed `for` lets rows in and out |
| `role` `label` `id` `bind` `travel` `wheel` `strokable` | | what a control is and how it is driven (§9) |

**A length writes its unit.** `w = 200px`, never `w = 200`; `pct` is a fraction
of the parent's inner box, and only `w`, `h`, a box's `size`, the four `min_`
and `max_`, `at` and `pin_x` take it — `gap`, `padding`, `margin`, `pin`,
`radius` and the rest are pixels. A bare number in a length position is an
error naming the property, and a unit in a bare-number position — `grow = 1px`
— is the same error the other way round.

### What each element adds

| element | its own properties |
| --- | --- |
| `row`, `column`, `stack` | `value`, `alt_value`: a click's payloads, which make a box a button (§9) |
| `text` | `content` (required; a string, though a bare name or a number reads as its own text); `size` (type, default 12px), `weight` (400; anywhere from 100 to 900, mono stopping at 700), `tracking` (0px), `align` (`left` `center` `right`, default `left`), `valign` (`top` `center` `bottom`, default `top`), `face` (`sans` `mono` `emoji`, default `sans`; emoji fall back from either text face on their own), `wrap` (flag, default off: one line), `lines` (a whole number, 1 or more; caps wrapped lines, ends the last in an ellipsis, and wraps on its own), `overflow` (`clip` or `elide`: what is cut where the text does not fit; unsaid, a text capped by `lines` elides and any other clips) |
| `path` | `d` (required), `fill`, `stroke = (width, finish)`, `cap` (`butt` `round` `square`, default `butt`). Needs a fill, a stroke, or both |
| `columns` | `data` (required) |
| `icon` | `name` (required: one of the Lucide icons, `"rocket"`; a name it does not know is an error that suggests the nearest), `size` (24px, the square it fills), `weight` (the line: a bare number is units of the icon's 24-unit grid, Lucide's own is `2`, and a length is pixels whatever the size, `1.5px`), `finish`, `elevation`, `profile`, `dim` |

`path`'s `d` is an SVG-ish string in a normalized 0-to-1 viewbox mapped onto the
node's resolved rect. Supported commands are `M`, `L`, `Q`, `C` and `Z`, and
nothing else.

`columns`' `data` is a flat list of numbers — a series about the baseline, so a
positive sample draws above the centre line — or a list of `{ lo = …, hi = … }`
records for an envelope. The engine picks the column count from the width it
ends up with, so cost is flat in sample count. **A waveform is a column series,
not a path**: the same data stroked is linear in points and a 4096-sample frame
costs most of a 60 Hz budget.

---

## 4. Values

| kind | written |
| --- | --- |
| number | `4`, `0.85`, `-1` |
| length | `200px`, `50pct` |
| decibels | `-36db` |
| angle | `55deg`, `1.5rad` |
| string | `"ATK"`, `"{model.gain} dB"` — `{}` interpolates an expression; `\n`, `\t`, and `\u{301}` for a character by its code point, which is how a combining mark, a joiner or a variation selector is written so it can be read; a backslash before anything else writes that character, so `\"`, `\\` and `\{` |
| bool | `true`, `false` |
| colour | `#3f3f3f` |
| range | `0.01 .. 200`, `-36db .. 36db` |
| list | `[1, 2, 3]`, `(40px, 40px)`; a parenthesis holding one value is only grouping |
| record | `{ label = "ATK", unit = "ms" }` |
| name | `dome`, `own`, `center`, `matte_plastic`, `input` |

The seven units are `px`, `pct`, `db`, `deg`, `rad`, `ms` and `s`, and a number
that has one writes it. A unit survives a sum or a product if either side carried one, so
`size * 1.28` stays pixels and `-240deg + model.pos * 300deg` stays an angle.
`sin` and `cos` take an angle and refuse a bare number, which is why
`sin(t * 0.6rad)` says `rad` rather than converting.

**Division has a rule of its own**, because a quotient's unit is not one of its
operands'. Like over like is a ratio — `20px / 2px` is ten, not ten pixels — a
measurement over a bare number keeps its unit, so `(i + 1) / 4` stays bare and
`20px / 2` is `10px`, and anything else is refused: a bare number over a
measurement is an inverse of it, and `20px / 4deg` is nothing at all.

Operators, loosest first: `..`, then `or`, then `and`, then `==` `!=` `.<` `<=`
`.>` `>=`, then `+` `-`, then `*` `/`, then unary `-` and `not`, then `.field`
and `[index]`. `and` and `or` take booleans and short-circuit; `==` and `!=`
compare values of any kind. `+` on two strings concatenates. `*` between a
colour and a number scales the colour, which is how a light is written from a
hue, `#4fc3f7 * 6`; between a finish and a number it scales the finish's
emission and nothing else (§5).

`.<` and `.>` are the two that look odd. A bare `<` opens a bracket to the
brace matcher and would swallow the rest of the file, so the dot is the escape;
`<=` and `>=` need none.

`if c { a } else { b }` is also an expression, and both arms are required.

**The functions, and this list is closed:** `lerp` `clamp` `min` `max` `abs`
`floor` `round` `sin` `cos` `sqrt` `format` `fixed` `signed` `fill`. All are
arity-checked. `lerp(a, b, f)` is `a + (b - a) * f`, `clamp(v, lo, hi)`,
`min(a, b)` and `max(a, b)` take numbers, and `abs`, `floor`, `round` and
`sqrt` take one; each but `sqrt` gives back the unit its arguments were in, so
`lerp(-180deg, 180deg, model.az)` is an angle, and `sin`, `cos` and `sqrt`
give a bare number. `fill(0, 100)` is a list of a hundred zeros,
which is how a grid's worth of state is declared; the count is a whole number.
`format` is variadic and concatenates its arguments' display forms, which are
as short as they can be: `12.0` is `12`. `fixed(v, places)` writes a number
with that many places whatever it is, so a readout that changes every frame
keeps its width, and `signed` always writes the sign; a third argument pads
the whole, sign included, with leading zeros, so `signed(12.34, 1, 6)` is
`+012.3`.

Three names are bound everywhere without being declared. `t` is the time in
seconds since the host started, and `pressed` and `hovered` are booleans about
the enclosing control — §9. None of the three is available as a bare word, so
`id = t` is the time rather than an identifier and is reported as a number. A
`let` or a `for` named `t` shadows the clock, as it would any other binding.

A call that names no function is a **tagged value** — `bevel(2px)`,
`vertical(own)`, `linear(90deg)` — and the receiving property decides whether
it means anything.

---

## 5. Colour, and why it cannot paint on its own

A colour is a quantity of light. `#3f3f3f` does not say whether it is paint or
a lamp, and the difference is the one the whole toolkit is built on, so nothing
that draws will take a bare colour. What draws takes a **finish**: the paint,
material and light of one surface. Its shape -- `elevation` and `profile`,
§7 -- is the element's, not the finish's.

```text
{ albedo = #3f3f3f }                          paint, and nothing else
{ albedo = #424648, material = anodised_aluminium }  a colour and what it is made of
{ albedo = #0a0a0a, emission = #4fc3f7 * 6 }  a dark window, a lamp behind it
{ albedo = #4fc3f7 * 0.15, emission = #4fc3f7 * 6, material = lens }
                                              an indicator: window, lens and lamp
{ albedo = linear(90deg, #9898a8, #2b2b31) }  paint running from one colour to another
```

`albedo` may be a gradient, `linear(angle, from, to)`: the angle is the
direction the paint runs from `from` to `to`, and each end is paint, held to
the ceiling below as one colour alone is. Read back, `.albedo` of a gradient is
its first colour.

Three fields, any subset, in any order. `albedo` is reflectance — the fraction
of incident light the surface returns. `emission` is the light it makes, in the
same units, and adds rather than replaces: `radiance = albedo * irradiance +
emission`, which is why the third line is an indicator and not a compromise
between the two. `material` is what it is made of; see §6.

**The ceiling is on `albedo` and nowhere else.** Nothing returns more light
than fell on it, so anything above 0.9 linear is pulled back and reported —
that is where the language will not be convenient, because a document that
quietly accepted `#ff8a65` as paint would fork the model. A lamp has no ceiling
at all; six times diffuse white is an ordinary indicator.

There is no floor. `{ albedo = #000000 }` is piano black, and it renders as black:
the SDR transform is the identity below its knee, so what you author is the
pixel, all the way down. A very dark surface loses its diffuse shading, relief
and occlusion — all of which scale with albedo — and reads entirely in its
specular highlight, which is what piano black does in life. Give a dark panel
a glossy material rather than a lighter colour.

**Scaling a finish scales its light**, and leaves its paint where it is: a lens
is as dark as it is whatever sits behind it, so a driven indicator and an idle
one differ in exactly one term.

```fui
finish = theme.accent            // the accent, lit
finish = theme.accent * 0.35     // the same lamp, turned down
finish = { emission = #4fc3f7 * 6 }    // six times diffuse white
```

The reference drives are 0.5 for a dim or idle indicator, 6 for a lit one, 12
for an alarm. The prelude's accent is lit at 6 behind a window of 0.15 of
the hue in `lens`, which is what makes an idle indicator a dark tinted window
rather than a flat colour; there is no shorthand, so one of your own is that
record written out.

### The theme namespace, as the prelude declares it

Every entry is a finish, because a role says what a surface is made of as
well as its colour: the panel colour and the plastic it is made of are one
decision. The prelude's `theme`
block is what says which roles exist and what they look like.

| name | what it is |
| --- | --- |
| `theme.bg_backdrop` | `#27272d`, matte plastic |
| `theme.bg_inset` | `#2b2b31`, matte plastic |
| `theme.bg_panel` | `#3f3f3f`, matte plastic |
| `theme.knob_surface` | `#424648`, anodised aluminium |
| `theme.knob_pointer` | `#f3f3f3`, the default material |
| `theme.text_label` | `#9898a8`, the default material |
| `theme.text_on_lit` | `#343434`, the default material |
| `theme.accent` | a `#4fc3f7` indicator: window, lens and lamp |

Those eight, and nothing else resolves. The values are the dark scheme's; the
prelude gives each a light one too, and the host says which is in force. They are exactly the roles the
components in `uilib/` ask for: a colour only a document uses, a second
indicator hue or a metal, belongs in that document's `palette`, and a control
lit in something other than the accent is handed it, `accent = warning`. An
entry's colours are readable — `theme.knob_surface.albedo` is the colour
without the anodising, and `.emission` is the lamp — which is how one colour is
worn by several materials. Its `material` is not readable back.

`palette` names your own finishes:

```fui
palette {
  chassis = { albedo = #343434, material = matte_plastic }
  warning = { albedo = #ff8a65 * 0.15, emission = #ff8a65 * 6, material = lens }
}
```

Palette entries are evaluated per frame and may read the model.

**A prelude's palette is in every file's scope**, beneath the file's own. The
standard prelude has none, since no component uses one, but a prelude given by
`FAIRLIGHTUI_PRELUDE` may.

**A `theme` block replaces entries of the theme**, for the document and for
every component it uses:

```fui
theme {
  bg_inset = { albedo = #303a48, material = matte_plastic }
  accent = { albedo = #ffb74d * 0.15, emission = #ffb74d * 6, material = lens }
}
```

It replaces and does not add: a name the prelude does not declare is a mistake,
since a component that asked for `theme.danger` would depend on whoever used it
having said what that is. An entry not replaced is the prelude's. The block
binds before the palette, so `chassis = theme.bg_inset` follows it, and an
entry may read one above it.

That is the difference from a palette. A palette is a file's own and nothing
outside the file sees it; the theme is shared down the tree, so a component
asks for `theme.bg_inset` as a *role* and the document it is used in says what
that role looks like. A component's own `theme` block is for opening it alone
and is ignored when it is used, as its `lighting` is: one picture has one
theme. An element given nothing to draw in follows the block too: a `text`,
`columns` or `icon` with no `finish` is the theme's `text_label`.

---

## 6. Materials

A finish's `material` takes a bare name from the table, which is the
prelude's `materials` block and then any of your own. **The prelude's, in
full:**

| name | roughness | metallic | specular | |
| --- | --- | --- | --- | --- |
| `default` | 0.60 | 0 | 0.50 | what a finish that names none gets, emitters and text included |
| `matte_plastic` | 0.75 | 0 | 0.50 | the backgrounds and panels |
| `anodised_aluminium` | 0.40 | 0 | 0.50 | the knob; a dielectric on purpose: the oxide is what you see, not the metal under it |
| `lens` | 0.15 | 0 | 0.60 | an indicator's window |

Four names: what the theme is made of, and nothing more. Any other substance
is a document's own, declared below. A misspelling is a diagnostic that lists
every name the table has.

**A metal has no diffuse term.** For a `metallic = 1` material the node's
colour *is* its specular reflectance, so a dark albedo on a metal comes out
near black. Metals want a light colour, near the 0.9 ceiling, and one whose
brightest channel is below 0.5 in linear light (about `#bcbcbc`) is reported,
since no metal reflects that little. A dark metallic look is a coating, which
is a dielectric: `anodised_aluminium`, or a material with `metallic = 0`. The showcase's
`materials` block has a set of them -- cast, bare, polished, brushed and
turned -- to copy from.

`anisotropy` spends the highlight's width along the grain rather than adding to
it, which is the difference between a bead-blasted panel and a brushed one.

### Adding your own

```fui
materials {
  machined = { roughness = 0.35, metallic = 1.0, anisotropy = 0.6, grain = radial }
  soft_touch = { roughness = 0.88, specular = 0.4 }
  ruled = { roughness = 0.40, anisotropy = 0.5, grain = linear(35deg) }
}
```

An entry is a record, written the way a palette entry is, because that is what
it is: a named value in a table.

**A name already in the table is replaced where it stands**, so
`matte_plastic = { … }` restyles every surface made of matte plastic, the
theme's included. Two files of one document both defining a name is
reported, and the one loaded first, the document before its components, is
used, since one table serves the whole scene; the prelude is the exception,
being the thing replaced.

The fields are `roughness`, `metallic`, `specular`, `anisotropy`, `grain`,
`clearcoat`, `clearcoat_roughness`, `sheen`, `sheen_roughness`, and the
texture's eight: `texture` (`none`, `noise`, `streaks`, `dimples` or
`pebbles`), `texture_scale`
and `texture_relief` (lengths), `texture_tone`, `texture_gloss`,
`texture_stretch`, `texture_detail` and `texture_seed`; nothing else. Defaults for an entry you declare are roughness 0.5, metallic 0,
specular 0.5, no grain, no coat and no sheen. `clearcoat`, 0 to 1, is a clear
gloss lacquer over the surface: a matte paint under one is still matte, with
a sharp reflection of the key and the studio on top, and
`clearcoat_roughness`, 0.08 unless said, makes it satin. `sheen`, 0 to 1, is
fibres over everything, velvet or soft-touch rubber, brightest at grazing, and
`sheen_roughness`, 0.5 unless said, spreads it from a rim to a haze. `grain` is `radial` or `linear(angle)`, the angle
anticlockwise from the x axis and written `deg` or `rad` like any other; it is
an orientation rather than a heading, so it is periodic in a half turn.
A texture is a pattern across the face: `tone` varies the albedo, `gloss` the
roughness and `relief` the height, which is lit; `streaks` draws it out along
the grain, as brushing lines or as a lathe's rings; `dimples` are a hammer's
bowls and `pebbles` a leather's grain. Detail finer than a pixel is not drawn
but is not lost either: relief too fine to show makes the surface rougher.

Unlike the rig, the table is resolved once at load and **cannot read the
model**: a material id is baked into the display list, so the table is identity
rather than value.

---

## 7. Relief

```fui
elevation = 4px; profile = dome
```

`profile` is `flat`, `dome`, `dome(angle)`, `bevel(width)`, `groove(width)`,
`cylinder(axis)` or `cylinder(axis, angle)`, where the axis is `horizontal` or
`vertical`, and that is the whole list. **Sign lives on `elevation`, not on the profile**:
a bevel with a negative elevation is a recess. The house elevations, as
`uilib/` uses them, are 1px for a panel, bar or button, 4px for a knob, -1px
for an inset panel, and -0.5px for a meter or a slider's track.

### A dome's rim

Plain `dome` is a half-ellipsoid, and **its rim is vertical whatever its
height** — `sqrt(1 - (r/R)²)` has an infinite tangent where it meets the plane.
That is worth having: at a shallow aspect the wall is a pixel or two and reads
as a crisp edge, catching a bright line on the key side. It is also why a *tall*
dome has a dark rim that no elevation softens — past the key's terminator a wall
returns ambient and nothing else, which is a flat dark band rather than shading.

`dome(angle)` says what the rim should be instead, and the angle is honoured
exactly: the curve becomes `1 - (r/R)ⁿ` with `n` solved for that tangent.

```fui
stack {
  size = (30px, 30px); radius = 15px
  elevation = 3px; profile = dome(20deg)
}
```

| written | what you get |
| --- | --- |
| `dome` | a half-ellipsoid; a wall at the rim, and an edge highlight with it |
| `dome(angle)` near `atan(elevation/radius)` | a cone: one slope over the whole face |
| roughly twice that | a paraboloid |
| steeper | a flat top with a rolled edge |

The angle is between 0 and 90 degrees exclusive — 0 would be flat and 90 is the
wall that plain `dome` already is — and it cannot go below the cone, so an angle
under `atan(elevation/radius)` is met with the cone rather than a spike in the
middle.

**This is the property most likely to be the answer when relief looks wrong at
an edge.** A dome and a bevel beside each other are two slopes, `dome`'s rim and
`elevation/width`, and if one of them is past the terminator and the other is
not you get a dark ring against a light one. Matching them is arithmetic, and
`dome(angle)` is the half of it that plain `dome` cannot say.

### A cylinder

`cylinder(horizontal)` runs its axis along x and rises across y;
`cylinder(vertical)` the other way. In a box with square corners it is an exact
half-cylinder, cut off flat at the ends. Rounded corners turn it on a lathe:
at each point along the axis the cross-section is the half circle spanning the
box's edges there, so the solid narrows and lowers into a corner rather than
pinching. A pill is a capsule with round caps, and a circle is a `dome`. Its
rim, like plain `dome`'s, is vertical.

`cylinder(horizontal, 20deg)` gives the rim an angle exactly as `dome(angle)`
does, with the same range and the same floor at the cone, and the angle holds
all the way round: where a corner narrows the solid it lowers it in
proportion. A capped cylinder's caps are close to a capped dome but not the
same surface -- each cross-section is the curve the dome would make across its
own width.

```fui
stack {
  size = (120px, 24px); radius = 12px
  elevation = 4px; profile = cylinder(horizontal)
}
```

**`elevation` is always relative to the parent, profile or no profile.** It
accumulates down the tree, and a profile ramps between the parent's plane and
this element's elevation above it — so a `dome` at `-6px` dishes six pixels into
whatever it is sitting on, and one at `0px` is flush with it. Read `elevation`
as how far this shape stands proud of the thing under it, never as a height
above the backdrop.

A recess is a negative elevation and a groove, not a darker colour:

```fui
stack {
  grow = 1; finish = theme.bg_inset
  elevation = -1px; profile = groove(2px)
}
```

Relief applies to text, paths and column series too, so a filled path can be
engraved and a waveform can sit proud of its inset.

---

## 8. The rig

```fui
lighting {
  key_azimuth = -15deg     // 0 lights from above, 90 from the right
  key_elevation = 30deg    // 90 is head-on and flattens every bevel
  key_intensity = 0.8
  ambient = 0.3
  exposure = 1.0
  normalize
}
```

The full set of fields, and what they are when you do not write them. Anything
else is reported at load with these listed, and the frame lit as though the
line were not there.

| field | default | |
| --- | --- | --- |
| `key_azimuth` | `-15deg` | clockwise from the top; 0 lights from above, 90 from the right |
| `key_elevation` | `55deg` | 90 is head-on and flattens every bevel; low angles rake |
| `key_intensity` | `1.0498662` | irradiance from the key at a surface facing it squarely |
| `key_color` | `#ffffff` | the key's colour; only its hue is read, at unit luminance, so `key_intensity` stays the brightness and a grey surface keeps its luminance; the ambient and studio stay neutral, so a warm key gives warm lit faces over neutral shadows |
| `key_softness` | `30deg` | the angle the key subtends; a shadow's edge blurs in proportion to its distance from what casts it, and a glossy surface shows the key as a disc this wide, dimmer the larger it is; 0 is a hard-edged shadow and a key the size of the sun |
| `shadow_strength` | `0.4` | how dark the key's shadows are, 0 to 1; 0 turns them off and 1 leaves a shadow only the ambient |
| `ambient` | `0.14` | uniform from every direction, so a surface facing away is not black; also the brightness of the studio every surface reflects, a sweep on the key's side, a floor opposite and a card behind the camera |
| `exposure` | `1.0` | overall gain after shading, the equivalent of a camera stop |
| `specular` | `1.0` | multiplier on the material's own sheen and its reflection of the studio; 0 leaves only diffuse |
| `relief` | `1.0` | multiplier on the elevation field; 0 makes every normal face front |
| `ao_strength` | `1.4` | how hard the relief darkens the ambient light around it; 0 turns AO off |
| `ao_radius` | `5px` | the smallest radius AO measures at; it also measures at four doublings of it |
| `bloom_strength` | `0.05` | how much light above the threshold spreads; 0 turns bloom off |
| `bloom_threshold` | `1.0` | multiples of diffuse white above which a surface glows |
| `bloom_radius` | `4px` | how far a glow spreads |
| `studio_sweep` | `3.0` | the studio every surface reflects, on the key's side, in multiples of `ambient` |
| `studio_floor` | `0.2` | the studio on the side away from the key |
| `studio_card` | `1.0` | the card behind the camera, which a flat face seen head on reflects; 0 is a black flag |
| `studio_horizon` | `12deg` | how far the line between sweep and floor is tilted toward the key; past zero, a flat face reflects the floor's side and a face tilted toward the key the sweep |
| `normalize` | *off* | see below |

The block starts from the prelude's, which gives every field, and overrides
what it names, so a document that omits `lighting` entirely gets the studio rig
the prelude spells out. That rig is normalized as written, so it leaves
`normalize` out: under it a flat surface facing the viewer returns its albedo,
`key_intensity * sin(key_elevation) + ambient` being 1. `normalize` is the exception to the defaults: it is an instruction
rather than a value, and it happens only if you write it.

**A step casts a shadow `h / tan(key_elevation)` long**, so an 8px plate under
the studio's 55-degree key throws one about 6px long, and under a 30-degree key
about 14px. Its edge is crisp where the step meets the floor and blurs with
distance from it, by `key_softness`, so a taller step's shadow is both longer
and softer. The shadow darkens the key and nothing else, by `shadow_strength`.

**Ambient occlusion darkens the ambient light and nothing else**, by how far a
point sits below the average height around it, measured from `ao_radius` out
to sixteen times that. Around a taller step it spreads further and softer.
Under a rig whose ambient is small, as the studio's is, it is subtle by
nature; if relief looks flat, set `shadow_strength` and `ao_strength` to 0
before suspecting the key, since that separates "the light is wrong" from "the
occlusion is eating it", and those have different fixes.

**A rig field may read the model**, and it is evaluated per frame, so switching
a shading layer off is zeroing a magnitude the rig already had:

```fui
lighting {
  key_intensity = if model.key { 1.0499 } else { 0 }
  key_azimuth = lerp(-180deg, 180deg, model.az)
}
```

`normalize` scales the key and the ambient together, keeping their ratio, so a
flat surface returns its albedo whatever the two are. That is what a fixed rig
wants and exactly what a switchable one must not do — switch the key off under
a normalized rig and the ambient scales up to take over the exposure, so the
frame holds its brightness and the demonstration says nothing. A document that
wants to *show* what a layer contributes leaves `normalize` out.

---

## 9. Model, binding and control

```fui
model {
  input = 0.5
  tab = 0
  bypass = false
}
```

> `bind` names the model slot a control reads for its display and writes when
> the user acts. Nothing else in a document writes anything.

That is the whole data model.

```fui
stack { id = input; bind = model.input; role = knob; travel = vertical(200px) }  // reads and writes model.input
stack { id = cfg[i]; bind = model[p.slot]; role = slider; travel = horizontal(own) }  // the slot can be computed
stack { id = btn[i]; bind = model.tab; value = i; role = button }   // activation writes `i`
stack { id = byp; bind = model.bypass; value = not model.bypass; role = button }   // a toggle
stack { id = c[i]; bind = model.cells[i]; value = 1; role = button } // one element of a list
```

Those are controls assembled by hand, which is all a control is; the uilib
components are boxes like these, and are bound by passing a place to their
`slot` (§13): `lib_slider { id = cfg[i]; slot = model[p.slot] }`.

`id` is identity — what a gesture holds onto across frames — and `bind` is
storage. They are separate on purpose. `cfg[i]` is an indexed id, which is how a
`for` over a table of parameters addresses each control it builds. An element
with a `bind` must have an `id`, since an id is what a gesture holds onto while
the display list is rebuilt; anywhere else an `id` is optional.

**Interactivity follows from bindability.** A control with no `bind` declares
no adjustable action, so the router will not grab it; a read-only knob is not a
special component, it is a knob that was not bound.

A **button needs `value`** as well, because "activate" carries no value of its
own. Three buttons bound to one slot, each writing its own index, is a tab row,
and each lights when the slot equals its payload. A toggle whose payload is
`not` its slot therefore never lights on its own — say `active` out loud for
that one.

**A list's element is a place too.** `bind = model.cells[i]` reads element `i`
of the slot `cells` and writes only that element, which is how a grid is one
slot declared with `cells = fill(0, 100)` rather than a hundred. An element
past the end of the list is a mistake, said where it is bound. A component's
model slot may be passed one too (§13).

A model slot written by a gesture receives a normalized 0..1 number. Where a
control shows display units, the range is the control's business:
`range = -36db .. 36db` labels the knob, and the slot still holds 0..1. A
range answers to its ends, `range.lo` and `range.hi`, which is how a component
given one labels a readout with it.

### A control assembled by hand

`role` and `travel` are independent. `role` is what a screen reader would
announce; `travel` is how a gesture reaches the value.

```fui
stack {
  size = (40px, 40px); radius = 20px
  elevation = 4px; profile = dome
  finish = theme.knob_surface
  id = cutoff; bind = model.cutoff
  role = knob; travel = vertical(120px); wheel = 0.02
}
```

`travel` is `vertical(distance)` or `horizontal(distance)`. Vertical rises
upward and horizontal rises rightward; there is no inverted form. The distance
is a length, or `own` for the node's own resolved length along that axis — which
is what makes a track's thumb follow the pointer, and is the case a document
cannot compute for itself. `wheel` is one notch as a fraction of the range.

Omitting `travel` is meaningful rather than an oversight: the value is still
readable, still settable by a host, still announced, but the pointer will not
drag it. That is what a numeric readout is.

A box that writes `value` instead is a button assembled by hand, and `value`
is its payload exactly as it is `button.fui`'s: a click writes it to the bound
slot. Since the payload is an expression, it may read the slot it writes,
which is how one click steps a cell around three states:

```fui
stack {
  size = (30px, 30px); finish = if model.c == 1 { ink } else { hole }
  id = cell; bind = model.c; role = button
  value = if model.c == 2 { 0 } else { model.c + 1 }
}
```

`row`, `column` and `stack` all take it. There is no `active` on a box,
because a box draws whatever its own `finish` says and can read the slot
for that itself.

`alt_value` is the payload a right click writes, and a control without one
ignores the right click. Only a `row`, `column` or `stack` takes either; no
component in `uilib/` passes `alt_value` through, so a right-clickable control
is assembled by hand. A nonogram cell is both: the left
button toggles a fill and the right a mark, and either replaces the other.

```fui
value = if model.c == 1 { 0 } else { 1 }
alt_value = if model.c == 2 { 0 } else { 2 }
```

`strokable` makes such a box one of a grid painted with a stroke. A press acts
at once rather than on release, and dragging with the button held carries on
along the row or column the stroke leaves in -- whichever way it first moved
further -- even if the hand wanders off it. Each box the stroke reaches gets
what the first box got, if it held what the first box held: a stroke that
began by filling an empty cell fills the empty ones and passes over the rest,
and one that began by emptying a filled cell empties only the filled ones.

**`pressed` and `hovered`** are true inside a control while the pointer holds
it down or is over it. They are bound by any element with an `id`, for its own
properties and everything inside it, and are `false` anywhere else -- a
component instance's `id` binds neither, since what is pressed is a control
inside it -- so a box
assembled by hand can answer a press the way `button` does:

```fui
stack {
  id = hit; bind = model.go; value = model.go + 1; role = button
  elevation = if pressed { -0.5px } else { 1px }
}
```

A button is pressed while it is held and the pointer is still on it, so one
slid off springs back, as releasing there would do nothing; a knob or slider
is pressed for the whole drag. Neither is model state: no gesture writes it,
nothing undoes it, and a controller never hears of it. The host's router knows
it and hands it over before each frame (`App::pointer`), so a document opened
by a host that does not is never pressed. Inside a component the ids are the
instance's, as everywhere else: `button.fui`'s `hit` asks about `fresh/hit`.

**The roles, in full:** `none` `group` `label` `button` `knob` `slider` `meter`
`checkbox` `text_field` `scroll_area` `list` `list_item`, and `none` is the
default. The last five are accessibility vocabulary that no component in
`uilib/` uses yet.

---

## 10. `for`, `if` and `let`

```fui
for name in list { text { content = name } }
for (i, name) in list { text { content = name } }   // index and item
for i in 0 .. 8 { stack { w = 4px } }               // a range, half-open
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

`else` continues the member the `if` began, so it follows the closing brace on
the same line: a newline there would end the `if` and start something new.

A repetition is identified by its place in the list unless `key` names it by
something of its own -- a number, a string or a name -- so a row that moves
keeps its texture variant and its identity from frame to frame. Every element
is otherwise identified by where it is written, which an `if` before it does
not change.

`let` is not a variable: there is no assignment, and the binding is
re-evaluated every frame like everything else, which is why `let level`
animates. Lists of records are how a document carries a table, and a table plus
a `for` is how one control is repeated down a list of parameters; a subtree
wanted in two unrelated places is a component (§13):

```fui
let params = [
  { slot = "attack",  label = "ATK", unit = "ms", range = 0.01 .. 200  }
  { slot = "release", label = "REL", unit = "ms", range = 10   .. 2000 }
]

for (i, p) in params {
  lib_slider {
    id = cfg[i]; slot = model[p.slot]
    label = p.label; unit = p.unit; range = p.range
  }
}
```

A list's elements are separated by the same three things a brace's members are,
so the rows above need no trailing comma: the newline between them is the
separator.

---

## 11. Things that bite

**A component takes placement and its props, and no other properties.**
`lib_panel { w = 200px }` places it, which is how the compressor's two side
panels are sized; `lib_panel { finish = … }` is reported, since what a panel is
made of is the panel's business and `inset` and `clip` are the choices it
offers. `padding`, `gap`, `align` and `justify` are how a component lays out
its own children, and are not a caller's either unless the component declares
them as props, as `cell.fui` and `bar.fui` do: a `lib_panel`'s body is
usually one `column` pinned to its edges, padded and spaced as it likes.

**A `stack` is not sized by what is in it.** It lays its children over its own
box, each where its own `pin` or `at` puts it, filling the box if it says
nothing, so it has only the size it is given. In a `row` that is no width at
all unless it says `w` or `grows`, and no height either when the row says
`align = center`, since then the row does not stretch it; in a `column` it is
the same with the axes swapped. What is inside still
draws, hanging from the empty box's corner, which in a centred header is a
title sitting below the middle of the buttons beside it. Wrap a text in a `row`
or `column`, which is sized by what is in it, and keep `stack` for layering on
a box with a size. The check pass says so where it can be sure, as "this
`stack` has no height: it takes none from what is in it, and the `row` around
it, at `align = center`, does not stretch it".

**A property written twice is read once**, and the first is the one that counts.
Both are underlined, one as the one that is read and one as the one that is
discarded. This is the mistake an edit made by copying a line down the page
produces.

**An `else` goes on the same line as the `}` it follows.** A newline before it
ends the `if`, and `else` on its own line is not a member of anything: it is
reported as "an `else` continues the `if` above it". It is a parse error, so
the window keeps the last good picture until it is moved.

**Content past the declared viewport is lost.** A scene's `size` is what the
host opens at; a row hanging twelve pixels off the bottom is gone, not scrolled
to.

**`size` on a `text` is the type size**, never the box. A `text` that wants a
box says `w` and `h`.

**Two members on one line need something between them.** `gap = 8px radius =
4px` will not parse, and `[0.02 -0.05]` parses as one element, the
difference, without a word: nothing in this language is separated by
adjacency, so the newline, the `;` or the `,` is doing the work. Write
`[0.02, -0.05]` for two numbers and `[(0.02 - 0.05)]` for the difference.

**A length writes its unit and a bare number does not take one.** `radius = 15`
and `grow = 1px` are both reported, each naming the property and the unit it
wanted, and the property is drawn at its default. This is the rule most likely
to catch an edit made from memory.

**A sum is of two of the same thing.** `10px + 5deg` is refused rather than
quietly becoming fifteen pixels, and so are `50pct + 10px` and `10px * 2px`.
A measurement is scaled by a bare number, divided by a bare number or by its own
kind, and added to its own kind.

**An undefined name is not an error where you wrote it.** A bare identifier
evaluates to itself, because that is how `dome`, `own` and `matte_plastic`
reach the property that interprets them. A misspelled `let` name therefore
surfaces as "no material named `anodissed`" or as a wrong-kind error at the
property, not as "no such variable".

A name that reaches `material` and a name that reaches a length are both
reported and both drawn past. If a surface looks wrong and nothing stopped,
read the warnings — there will be one.

---

## 12. What is checked, and what it costs you

Two layers, and the division is about what each can see.

**Before anything is drawn**, a pass walks the whole tree and types the
expressions. It sees what no frame does — the branches that are false, the
loop bodies over empty lists — and it is the only thing that sees both sides
of an operator at once. What it catches:

- a length added to an angle, a percentage added to a length, a length times a
  length, a length divided by an angle;
- a slot, a theme entry, a record field, a setting or a call form that does not
  exist;
- a property the element does not have, a property written twice, a required
  property that is missing, and a value of the wrong shape, wherever they are
  written;
- an argument a component does not declare, a model slot passed a value
  rather than a place, and an `in` slot that something inside the component
  would write (§13);
- a `stack` with something in it that a `row` or `column` leaves without a
  size (§11).

A missing required property is decidable from the schema, so it is decidable for
the pages nobody has turned to: `text` with no `content` on page four is
reported when the file is opened, not when the tab is clicked.

**While a frame is drawn**, the property readers catch what only a value can
show: a colour brighter than any real surface, and a material name that missed
the table. Both of those are repaired and reported rather than refused.

### Nothing here stops the picture

A mistake costs what it damaged and no more. A property that will not read is
dropped to the default it would have had if you had not written it; an element
that cannot be built is a marked hole standing where it would have stood; and
almost nothing reaches the frame:

| what went wrong | what you get |
| --- | --- |
| a colour out of range, a material that is not in the table | the repaired value; the element is whole |
| a property that will not read, a name the element does not have | the element without it, at its default |
| a rig field or a material field that will not read | the frame lit as though the line were not there |
| a `text` with no `content`, a `path` with no `d`, a bound element with no `id`, an element nobody knows, a property whose *expression* will not evaluate, a component instance with state of its own and no `id` | a placeholder in its place: a dark red recess, in the element's own box, routing nothing |
| a `let`, an `if` or a `for` that will not evaluate | that item and nothing else: no binding, neither arm, no repetitions |
| the file will not parse, or has no `scene`, or the scene's own `size` will not evaluate, or a model slot's initial value will not, or a `use` names a file that is missing, uses itself, has no `scene`, takes a built-in's name or an alias already used, or a component declares a prop with a placement name | the last good picture |

The placeholder is marked, and deliberately: a box that merely lost its `radius`
is still a box, but an element that is *not there* has nothing else on screen to
say so. It is drawn as a recess in a red dark enough to be a surface that could
exist, which is the rule the rest of the language is under. A gesture cannot
land on one — a hole is not a control, and routing to it would route to
something you did not write.

### Strict loading, which is for tests and not for you

`Document::parse_strict` and `Document::open_strict` refuse everything the
above repairs, and report all of it rather than the first. The document tests
use them; the viewer does not. Without it, making local mistakes into warnings
would mean a test suite that no longer catches anything.

The viewer's `--check` is the nearest thing to it from the command line: it
loads the file the way the viewer does and builds one frame, but prints every
warning as well as any error and exits non-zero if there was either, so a
file it passes is one nothing was repaired in. The window itself is
deliberately the other way, because a frame missing a property is a better
answer than a frame from thirty seconds ago.

---

## 13. Components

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

`use` goes at the top level. The path is relative to the file that says it,
and the name after `as` is the element. A name a built-in already has is
refused, so `use "…" as text` is an error rather than a quiet replacement, and
so is one alias written twice in a file. The file used must have a `scene`,
since that is what an instance draws. Each file is loaded once however many
files use it, and a file that ends up using itself is refused with the chain
that does it. The uilib components are conventionally used as `lib_` and
their file's name, `lib_knob`, but the alias is the caller's choice.

**The interface is two blocks.** `props` holds values and `model` holds
places:

```fui
props {
  label = "OK"
  value = 1
  active = model.slot == value
}

model {
  slot = 0
}
```

A prop is a `let` the caller may override. Inside the component it is a bare
name, as a `let` is (`content = label`), and its default may read the model
and the props above it. A model slot is state. Passed a place --
`slot = model.fresh`, or `model[p.slot]` -- it reads and writes the caller's
slot. Passed one element of a list, `slot = model.muted[i]`, it reads and
writes that element alone, and a controller behind the instance hears only
that element change; inside, the slot is the element, and has no elements of
its own to index. Not passed, it is the instance's own, starting at its
default. Passing a model slot a plain value is a mistake, said as one, and the
slot stays the instance's own.

An instance takes `id`, the props, the model slots, a body for its
`children` (below), and **placement**: how its box takes part in the layout
around it. Placement is `w`, `h`, `size`, `min_*`, `max_*`, `aspect`,
`square`, `grow`, `shrink`, `margin`, `at`, `pin`, `pin_x`, `place_x`,
`place_y`, `visible` and `dim`, and the caller owns it. Each one written
replaces what the component's root says for that field and leaves the rest:

```fui
lib_switch { id = a; slot = model.a; label = "A" }                 // 58x20, as the switch says
lib_switch { id = b; slot = model.b; label = "B"; w = 74px }       // 74x20
lib_switch { id = c; slot = model.c; label = "C"; grow = 1 }       // the leftover of the row
```

`dim` multiplies the root's own, as it does down the tree. What is left of the
box vocabulary -- `padding`, `gap`, `align`, `justify`, `wrap`, `clip` -- is how
the component lays out its own children, and its finish, relief and semantics
are what it looks like and is; those are the component's, and an instance
given one is told so. A component that wants callers to vary one declares a
prop for it. A prop may not have a placement name, since every instance takes
those anyway.

So the root is where a component says its natural size: `button.fui`'s
`size = (60px, 28px)`. That is a default, which a caller may replace, and is
not the scene's `size`, which is only the window the file opens in on its own.
A component placed by its caller builds one box at its top, everything else
inside it; one that builds two is told it has no one box to place. It is the
split CSS draws between a flex item's properties and a flex container's, and
Compose draws with a `modifier` applied to a composable's root.

**What travels.** The component's palette, materials, props and `let`s go with
it, and nothing of the caller's reaches in except through an argument -- bar
the theme, which is the document's and reaches every component in it, and `t`,
which is everyone's. Its `lighting`, its `theme` and its `scene`'s own
properties, `size` and `finish` among them, are for opening it alone, and are
ignored when it is used: one picture has one rig and one theme. Materials join
the scene's one table, so two files cannot both define a `chrome`: the second
is reported, and the first is used.

**Ids and state are scoped by `id`.** Inside an instance with `id = fresh`, the
control written `id = hit` is `fresh/hit`, which is the id a test presses or a
host routes. Paths nest: a choice whose id is `level[2]`, holding a button
whose id is `pick`, has its control at `level[2]/pick/hit`. The instance's own
slots are in the one model under the same path, `fresh/slot`, which is where a
Rust host reads them. An instance with state of its own must have an `id`,
since that is where the state is kept; one with none -- a layout component, or
one with every slot passed -- may go without.

**`children`** is where a component puts its caller's body, built in the
caller's scope:

```fui
// setting.fui
props { label = "SIZE" }
scene {
  size = (420px, 28px)
  row {
    gap = 12px
    row { w = 80px; h = 28px; align = center; text { content = label } }
    column { gap = 12px; children }
  }
}

// and where it is used
setting { label = "LEVEL"; row { for (i, name) in levels { choice { … } } } }
```

A mistake in a component is reported against the component's file. Every host
that watches a document for edits watches every file it uses, so saving
`button.fui` redraws everything with a button in it.

**Which way a slot flows.** A model slot may be marked `in` or `out`:

```fui
model {
  n = 10                 // both: the caller chooses it, the board corrects it
  in fresh = 0           // the caller's to write; nothing inside may
  out solved = false     // the component's to write; the caller reads it
  marking = false        // not passed by anyone, so the instance's own
}
```

What the marks constrain is the component and its controller (below). A
control inside it bound to an `in` slot, or an instance inside it passed one
for a slot that instance writes, is a mistake said at load; its controller
writing one panics. Unmarked is both ways, which is what a button's `slot` is.

**Rust behind a component.** A host can put a controller behind every
instance of a component file: `hosted.control("board.fui", |path| …)`. It is
made when an instance with an `id` is first drawn, writes the instance's state
before that frame is shown, and hears of its instance three ways: `start`,
`apply` for every intent on a control inside the instance, and `changed` for
a slot it reads -- anything not `out` -- that something else wrote. It reads
and writes its slots by their short names through a `Scope`, which for a
passed slot is the caller's place, and only those the component declares.

`changed` is how instances talk. The nonogram's header has a NEW button
writing `model.fresh`, which is passed to the board as its `in fresh`, and the
board's controller hears `changed("fresh")` and deals a new puzzle. Only a
change is heard, so a button that means "again" counts its presses:
`value = model.fresh + 1`. A controller is not told of a value it wrote
itself, and what it writes in answer is delivered in turn, round by round,
until nothing changes. Controllers that keep answering each other are a bug,
and panic after 32 rounds naming the slots.

### What `uilib/` holds

`uilib/` is where shared components live, and it is where the controls are:
there are none built in. Each is held to a snapshot of what it draws and what
it announces by `crates/fairlightui-lang/tests/uilib.rs`, so a control that
changes how it looks changes there on purpose.

A control's bound slot is `slot`, as any component's is, and holds 0 to 1
where it is continuous; a `range` only labels it. The control inside each is
`hit`, so a slider placed as `atk` is pressed as `atk/hit`. A knob's size is
`diameter` and a heading's type size `type_size`, since `size` is the
caller's. The meters are not controls: they take a value, `level =
model.left`, rather than a place.

| component | props, with their defaults | model | |
| --- | --- | --- | --- |
| `button.fui` | `label = "OK"`, `value = 1`, `active = model.slot == value` | `slot = 0` | 60x28; a click writes `value` to `slot`, lit in `theme.accent * 0.35` while `active`, and sits below the panel while held |
| `switch.fui` | `label = "ON"`, `value = true`, `active = model.slot == value` | `slot = false` | 58x20; a button's shape lit at a quarter of a button's strength, for "this is switched on" |
| `knob.fui` | `label = "GAIN"`, `accent = theme.accent`, `diameter = 100px`, `range = 0 .. 1` | `slot = 0.5` | a domed body with a pointer, a signed dB readout above and the label below; 200px of vertical travel for the whole range, and 1.28 times `diameter` wide |
| `slider.fui` | `label = "ATK"`, `unit = ""`, `range = 0 .. 1`, `steps = 0` | `slot = 0.3` | label, track and readout in a row; fills the width it is given, 18px tall |
| `stacked_slider.fui` | `label = "LEVEL"`, `unit = ""`, `range = 0 .. 1` | `slot = 0.3` | the label and readout on a line of their own above the track, for a narrow column; 23px tall |
| `response_slider.fui` | none | `slot = 0.5` | a FAST-to-SLOW track with five detent dots, `dot[0]` to `dot[4]`; 40px tall |
| `meter.fui` | `accent = theme.accent`, `level = 0.6`, `top_down = false`, `width = 24px` | none | a sunk track lit `level` of the way up it, or down it if `top_down`; as tall as its caller makes it |
| `stereo_meter.fui` | `label = "IN"`, `accent = theme.accent`, `left = 0.6`, `right = 0.5`, `top_down = false`, `marks = [{ text = "0", at = 0 }, { text = "-60", at = 1 }]` | none | two `meter.fui`s with each mark's `text` centred `at` of the way down between them, and the label below |
| `panel.fui` | `inset = false`, `clip = false` | none | a raised plate in `theme.bg_panel`, or a recess when `inset`, with its caller's body stacked over it; no size of its own |
| `heading.fui` | `content = "HEADING"`, `type_size = 9px`, `tracking = 1px`, `finish = theme.text_label` | none | a bold line centred across whatever width it is given |
| `cell.fui` | `caption = "CELL"`, `across = false`, `pad = 8px`, `gap = 6px`, `align = stretch`, `justify = start` | none | a caption over an inset panel whose contents go down a column or, `across`, along a row, padded `pad`; no width of its own |
| `bar.fui` | `gap = 5px`, `align = center` | none | a raised row padded 5px, which is what a tab row and a toolbar are; as tall as what it holds, so its caller gives it no height |

Every one of them opens in the viewer on its own, which is how one is looked
at while it is edited.

---

## 14. What the language does not have

No functions of your own, no gradient on a light (only paint may run
between two colours), no taking a string apart, and no
animation beyond `t` with `sin` and `cos`, and `transition`, which moves an
element to where the document says it now is and is not a timeline. A document is a *view*; anything that wants more belongs in
Rust, computed into the model -- by the host, or by a component's controller
(§13) -- before the document sees it.

Components are files and only files: there is no way to define a small one
inside the document that uses it. A `for`'s `key` names its repetitions but
not the state of a component instance inside one, which is kept under its
`id`: `id = cells[i]` follows the index, so a list that reorders moves state
between the instances it builds. Material names are not namespaced, so two components
cannot both define one. What else is not done yet is listed at the end of
`botdocs/fairlightui-progress.md`.

---

## 15. Where the worked examples are

`crates/fairlightui-lang/examples/`:

- `swatches.fui` — materials and relief, no model and no controls. The file to
  copy when tuning a look.
- `compressor.fui` — a whole front panel, fully interactive, no Rust.
- `tiles.fui` — a 1920x1080 scene on a 30px tile module, positioned by
  arithmetic on `at` and `size`; `fairlightui-view/examples/tiles.rs` measures
  what it costs.

`swatches.fui` and `compressor.fui`, with the showcase below, are parsed,
evaluated, laid out and driven with synthetic gestures by
`crates/fairlightui-lang/tests/documents.rs`, so they are also the answer to
"is this still valid syntax"; for any other file, `--check` is.

`uilib/` holds the prelude and the shared components of §13; each opens in
the viewer on its own.

`swatches/` at the top of the repository holds six sheets for looking at
the library rather than at an example: `library.fui` is every uilib component
and every material and theme role of the prelude as it stands, with no rig or
theme of its own, so an edit to the prelude or to a component shows there on
save; `controls.fui` is the buttons and switches under a rig and a theme
written out in full; `elevation.fui` is one plate raised and sunk by 2 to
8 pixels; and `cylinders.fui` is the cylinder profile on both axes, with
every kind of corner, a range of rim angles, and sunk; and `motion.fui` is
`transition` on everything it moves -- position by bounce and by duration,
elevation, colour, size and corners, a staggered cascade and `dim` --
flipping itself every two seconds while its AUTO switch is on; and
`appear.fui` is `appear` in the places a UI needs it: tabs, a disclosure,
notifications, a keyed list, a warning badge, a dialog, an empty state
filling in, and a tooltip.

`crates/fairlightui-view/examples/showcase/showcase.fui` is the elements,
finishes, relief and the rig on five tabbed pages, including a RIG page that
drives the fourteen numeric lighting fields from sliders. Its groups are
`uilib/cell.fui`, placed by `w` or `grow`, and its waveform is written into the
model by the Rust beside it, which is all of the example that is Rust.

`crates/fairlightui-view/examples/nonogram/` is the worked example of
components with state and Rust behind them: `nonogram.fui` uses `button.fui`
and `heading.fui` and the components `setting.fui`, `choice.fui` and
`board.fui`, which uses `clue.fui`, and replaces the whole theme in a `theme`
block. `board.fui` is a grid of hand-assembled
buttons bound to the elements of one list, stroked and right-clicked, with
`in` and `out` slots and a Rust controller, `Board` in `main.rs`, behind it.
`cargo run -p fairlightui-view --example nonogram` runs it.

The other examples in `crates/fairlightui-view/examples/`, each run with
`cargo run -p fairlightui-view --example NAME`: `mixer` is four channel
strips and a master bus whose levels the Rust beside it writes into the
model; `typography` is everything the toolkit does with text, on four pages;
and `glyphs` is every Lucide icon and Twemoji emoji, a page at a time, in
several finishes.

