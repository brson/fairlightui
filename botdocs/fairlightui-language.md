# fairlightui — a declarative UI language

`.fui`: a text format that describes a fairlightui interface, loaded and
reloaded by the viewer without a Rust compile.

**Built, L0 through L5.** `crates/fairlightui-lang`, about 9100 lines with
tests. Both worked examples in this document are checked in at
`crates/fairlightui-lang/examples/` — byte for byte, bar a header comment —
together with `showcase.fui` (§5.1), and all three are exercised end to end by
`tests/documents.rs`: parsed, evaluated, laid out, and driven with synthetic
gestures. `uilib/knob-30.fui` is a fourth. `fairlightui-view` opens a `.fui`
path directly.

```sh
fairlightui-view compressor.fui
fairlightui-view compressor.fui --png out.png      # no display needed
fairlightui-view compressor.fui --dump out.flui
```

Where the built language departs from what is described below, the text says
so at the point of departure. The *language* has none left. What is outstanding
is host and API, and each is marked where it is described: the error overlay of
§9 is not built and a diagnostic goes to stderr instead, §8.2's extensible
registry is a `match` rather than a table an application can add to, §8.1's
host-owned model has no entry point, and §9's window still does not resize when
a scene's `size` is edited.

---

## 1. What it is, and why it can be small

`.fui` sits where `.slint` files sit today: above the widget layer, describing a
UI. It is not `.flui`, which is the binary transport for an already-rendered
scene and sits *below* the widgets. One is what you write; the other is what the
renderer eats.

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
`cargo run --release -p fairlightui-view --example stages`:

```text
 sliders   build us  layout us flatten us       cmds
      32         14        166          7        129
     128         59        592         25        513
     512        258       2883         97       2049
```

At 129 commands, already busier than the compressor front panel, building the
tree is 14 of 187 microseconds of frame CPU. An interpreter ten times slower
than the hand-written Rust builder takes a frame from 187us to 327us, which is
2% of a 60 Hz budget. Layout dominates, and layout is unchanged.

**No two-way binding.** The model is the single writer, and it is written by
exactly one mechanism: an `Action` produced by a gesture. Everything in a
document that looks like data flow is a read.

What is left is a tree, some expressions, and a table of widgets.

---

## 2. The smallest complete document

This is a whole program. There is no Rust.

```
// mine.fui

model { gain = 0.5 }

scene {
    size = (200px, 200px)
    finish = theme.bg

    column {
        pin = 0px; justify = center; align = center

        knob {
            id = gain; bind = model.gain; label = "GAIN"
            accent = theme.accent_input; size = 100px; range = -36db .. 36db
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
Compare the Rust it replaces, which is the example in
`botdocs/fairlightui-demos.md` §1: a struct, an `impl App` with a `scene` that
builds, solves and flattens, an `apply` that matches on `Action`, and a `main`.
Roughly thirty lines and a crate.

---

## 3. Surface syntax

### 3.1 Grammar

```text
document   := member*
member     := prop | element | flag | let | for | if
sep        := NEWLINE | ';' | ','

prop       := IDENT '=' expr
element    := IDENT '{' (member sep)* '}'
flag       := IDENT
let        := 'let' IDENT '=' expr
for        := 'for' pattern 'in' expr '{' (member sep)* '}'
if         := 'if' expr '{' (member sep)* '}' ('else' ('{' (member sep)* '}' | if))?
pattern    := IDENT | '(' IDENT ',' IDENT ')'

expr       := literal | path | call | list | record | range
            | unary | binary | cond | '(' expr ')'
path       := IDENT ('.' IDENT | '[' expr ']')*
call       := IDENT '(' (expr ',')* expr? ')'
list       := '[' (expr ',')* expr? ']' | '(' expr (',' expr)+ ')'
record     := '{' (IDENT '=' expr sep)* '}'
range      := expr '..' expr
cond       := 'if' expr '{' expr '}' 'else' '{' expr '}'
unary      := ('-' | 'not') expr
binary     := expr op expr
op         := 'or' | 'and' | '==' | '!=' | '.<' | '<=' | '.>' | '>='
            | '+' | '-' | '*' | '/'
literal    := number | string | bool | colour
number     := DIGITS ('px' | 'pct' | 'db' | 'deg' | 'rad')?
colour     := '#' hex6
```

**A member starts with a name, always**, and what follows the name says which
of the five it is. There are no positional members: a `text`'s string is
`content = "…"` like any other property, and a scene's size is `size =
(840px, 340px)`. That is what lets a bare name be a flag anywhere, with no
closed list of them, and it is what lets a line end a member.

The five top-level names -- `lighting`, `materials`, `palette`, `model` and
`scene` -- are elements whose contents the document knows how to read. A `let`
is the sixth member a document may hold.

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
a span. Nothing above reads that partial tree yet -- see §9.

Comments are `//` to end of line and `/* */`.

### 3.2 Values

| kind | written | notes |
| --- | --- | --- |
| number | `4`, `0.85`, `-1` | a quantity with no unit: a share, a ratio, a weight |
| length | `200px`, `50pct` | `pct` is a fraction of the parent's inner box |
| decibels | `-36db` | for ranges that are labelled in dB |
| angle | `55deg`, `1.5rad` | lighting, grain, and `sin`/`cos` |
| string | `"ATK"`, `"{db} dB"` | `{}` interpolates an expression |
| bool | `true`, `false` | |
| colour | `#3f3f3f` | a quantity of light and nothing else; it cannot paint on its own |
| finish | `{ albedo = #3f3f3f, material = matte_plastic }` | one surface: what it reflects, what it is made of, what light it makes |
| range | `0.01 .. 200`, `-36db .. 36db` | a value, so it can sit in a table |
| list | `[1, 2, 3]`, `(40px, 40px)` | brackets or parentheses; the comma separates |
| record | `{ label = "ATK", unit = "ms" }` | fields by name |
| name | `input`, `cfg[i]` | an identifier in an `id` position |

**A number that has a unit writes it.** `w = 200px`, never `w = 200`, and
`grow = 1`, never `grow = 1px`. A bare number used to mean logical pixels
wherever a length was wanted, which is a rule a reader has to carry rather than
something the line tells them, and it made `grow = 1` and `gap = 1` look alike.
A length position refuses a bare number and a bare-number position refuses a
unit, each by name:

```text
knob-30.fui:56:39: error: `radius` is a length, and this is a bare number
   |
56 |         size = (30px, 30px); radius = 15
   |                                       ^^
   = note: write the unit: `radius = 15px`
```

A unit is a value rather than a tag, so it survives arithmetic: `100px * 1.28`
is `128px`, `-240deg + model.pos * 300deg` is an angle, and `sin(t * 0.6rad)`
needs no conversion written on it. `sin` and `cos` take an angle and refuse a
bare number, which is what makes `cos(-240deg + model.pos * 300deg)` mean what
it reads as.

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

Before this was checked the rule was "take whichever unit is there", so
`w = 10px + 5deg` laid out at fifteen pixels and threw the `deg` away without
a word. See §8.3.

**Division is the operator whose unit is neither of its operands'**, and it got
the rule last. Like over like is a ratio, so `20px / 2px` is ten rather than ten
pixels; a measurement over a bare number keeps its unit; and the other two cases
have no answer to give. Taking "whichever unit is there" made `20px / 2px` ten
*pixels* and `2 / 10px` a length, neither of which is a quantity anything
downstream could have meant. The evaluator and the check pass carry this rule in
the same words, because a pass that typed `20px / 2px` as a ratio while the
evaluator made it a length would report a document that works.

**A colour cannot paint.** `#3f3f3f` says nothing about what it is for, and a
hex is as good a lamp as it is a paint, so nothing that draws will take one.
What draws takes a **finish** — a surface, whole:

```text
{ albedo = #3f3f3f }                          paint, and nothing else
{ albedo = #0a0a0a, emission = #4fc3f7 * 6 }  a dark window, a lamp behind it
{ albedo = #c8c8c8, material = polished_metal }  a colour and what it is made of
indicator(#4fc3f7)                            the window, the lens and the lamp
```

Each field names one term of the surface, and that is what decides how a colour
written in it is read. `albedo` is reflectance and is held to the physical
bound; `emission` is the light itself and has none. Both, either or neither: a
dark window with a bright lamp behind it is one surface and not two.

The bound is one-sided. Nothing returns more light than fell on it, so 0.9 is a
real ceiling, and there is nothing below — `{ albedo = #000000 }` is piano black,
not an error. A lamp has no ceiling at all, which is what `* 6` is doing above:
six times the light a diffuse white surface returns.

The ceiling is not negotiable, because a document that quietly took `#ff8a65`
as paint would fork the model. But a document is edited live, and refusing the
frame over one colour costs the author the picture. So the literal is pulled to
the nearest reflectance that exists, and the difference is reported as a
warning naming the hex that would not have needed one:

```text
compressor.fui:34:15: warning: #ff8a65 returns 1.0000 of the light that hits it,
    which is more than fell on it: no surface reflects above 0.9, about fresh snow
   |
34 |     warning = { albedo = #ff8a65 }
   |               ^^^^^^^^^^^^^^^^^^^^
   = note: the lightest hex that passes at this hue is #f38360; write that or darker
   = note: drawing it as #f38360 so the rest of the scene still shows
   = note: `albedo` is reflectance; a light this bright goes in `emission`,
           where there is no ceiling
```

The span is the finish the colour was written in, which is the thing the author
edits.

The clamp preserves hue, so the substitute is the author's own colour at the
nearest possible brightness rather than a stand-in. Each distinct warning is
printed once, not once per frame.

Functions, and this list is closed: `lerp`, `clamp`, `min`, `max`, `abs`,
`floor`, `round`, `sin`, `cos`, `sqrt`, `format`, `indicator`. Every one is
arity-checked. `t`, the time in seconds since the host started, is in scope
everywhere — which is also to say that `t` is not a name a document can use for
anything else, and `id = t` is an id of however many seconds have passed.

### 3.3 Elements and properties

Four structural elements, which are the layout modes plus a synonym:

```text
row       column       stack       scene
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

Three drawing leaves, covering the rest of the paint vocabulary:

```fui
text { content = "RESPONSE"; size = 9px; weight = 700; tracking = 1px
       finish = theme.text_label }
path { d = "M 0,1 C 0.3,1 0.35,0.1 0.6,0.1 L 1,0.1"
       stroke = (1.5px, { albedo = #aaaaaa }); cap = round }
columns { data = model.waveform; finish = theme.text_label }
```

And the widget registry, which is the whole of `fairlightui-widgets` today:

| in a document | in Rust |
| --- | --- |
| `panel` | `panel_with` |
| `knob` | `knob` |
| `slider` | `config_slider` |
| `response_slider` | `response_slider` |
| `meter` | `meter_bar` |
| `stereo_meter` | `stereo_meter` |
| `button` | `toolbar_button` |
| `heading` | `heading` |

The property vocabulary maps one-to-one onto `Style`, `Paint` and `Relief`,
which is what keeps the language from inventing a second model of anything. A
property that paints takes a `Finish` -- `albedo`, `emission` and `material`
are its *fields*, not properties of an element -- and `elevation`, `profile`
and `dim` describe the box and land on the node's `Relief`. See §3.4.

**Layout** — `w` `h` `size` `min_w` `min_h` `max_w` `max_h` `at` `pin` `pin_x`
`margin` `padding` `gap` `align` `justify` `grow` `shrink` `wrap` `aspect`
`square` `place_x` `place_y` `clip` `visible`

**Paint** — `finish` `radius` `border`, and on a `path` `fill` and `stroke`

**Relief** — `elevation` `profile` `dim`

**Semantics** — `role` `label` `travel` `wheel`, for a control assembled by hand
rather than taken from the registry, plus `id` and `bind`, which are §3.6's.

Not every element reads all of it, and which it reads is declared rather than
discovered: `text`, `path` and `columns` are not rounded rectangles, so `radius`
and `border` are not theirs; a widget reads its own properties and none of the
box; and `panel` is the exception in both directions, reading the whole layout
vocabulary and no paint at all. The element says what it has, so the complaint
about a name it does not have can list the names it does without contradicting
itself.

A property with no value is `true`, so `clip`, `square`, `wrap` and `top_down`
read as flags. Edge quantities take one, two or four lengths:
`padding = 6px`, `padding = (8px, 4px)`, `pin = (6px, 6px, 6px, 0px)`.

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
`button`, `knob`, `slider`, `meter`, and the post-MVP `checkbox`, `text_field`,
`scroll_area`, `list`, `list_item` that no widget builds yet. It is the
accessibility vocabulary and nothing more: what a screen reader would announce,
deciding nothing about how the control behaves. (Nothing consumes it that way
yet — see the design doc's accessibility risk — but the audit harness already
reads it to pick a minimum size.)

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

**A hand-assembled control is now a real thing, not a role impersonation.**
Before, sensitivity was inferred from `role`, so a `stack` that wanted a knob's
feel had to *say* it was a knob and a control with a novel feel could not exist
at all. `role` and `travel` are independent, so this is a rotary control that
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
dome's argument is the angle its rim meets the plane at, and it is the one
profile argument that is an angle rather than a width. Sign lives on
`elevation`, not on the profile: a bevel with a negative elevation is a recess.

Scaling a finish scales its **light** and leaves its paint alone, because
that is what driving an indicator from a signal does — a lens is as dark as it
is whatever sits behind it:

```fui
finish = theme.accent_input            // the accent, lit
finish = theme.accent_input * 0.35     // the same lamp, turned down
finish = indicator(#4fc3f7)            // a lamp of your own, at the same drive
finish = { emission = #4fc3f7 * 6 }    // written out: six times diffuse white
```

`indicator(c)` is the one shorthand, and it earns its place: an indicator is a
dark tinted window, a lens, and a light behind it, and writing the three out
means getting three numbers right. Everything else is the record.

`dim` turns a whole subtree down — diffuse, specular and emission together — so
that a muted channel's indicator goes out with it. It multiplies down the tree.
Greying out is `dim = 0.4`, never a paler colour.

### 3.4 An element with two surfaces

Most elements draw one, and `finish` is it. Two draw a second: a `stack` with
a `border`, and a `path`, whose `fill` and `stroke` are its interior and its
line. Every one of those slots takes a finish, so a second surface is described
exactly as the first is:

```fui
stack { finish = { albedo = #202020 }; border = (1px, theme.accent_input) }
path {
    d = "M 0,0.5 L 1,0.5"
    fill = { albedo = #202020 }
    stroke = (6px, { albedo = #aaaaaa, emission = #4fc3f7 * 6,
                     material = brushed_metal })
}
```

That is a lit ring around an unlit panel, and a brushed line that glows over an
interior that does not. Nothing is inherited and nothing is shared: two
surfaces, two finishes, each saying what it is. A lamp that is lit all over says
so twice, or names the same finish twice.

A `border` and a `stroke` are a width and a finish, because the width is the
one thing about a band that is not a property of its surface.

### 3.5 The four top-level blocks

**`lighting`** is the rig, and it is evaluated per frame like everything else.

```fui
lighting {
    key_azimuth = -25deg     // 0 lights from above, 90 from the right
    key_elevation = 55deg    // 90 is head-on and flattens every bevel
    key_intensity = 1.05
    ambient = 0.14
    exposure = 1.0
    normalize                // keep flat irradiance at exactly 1.0
}
```

The full set: `key_azimuth` `key_elevation` `key_intensity` `ambient`
`exposure` `specular` `relief` `ao_strength` `ao_radius` `bloom_strength`
`bloom_threshold` `bloom_radius` `normalize`.

A field the rig does not have, or one whose value will not read, costs that
field and not the frame: it is lit as though the line were not there, and the
complaint arrives at load like any other. §8.4.

**A rig field may read the model**, which is what makes the shading chain
something a document drives rather than something a host wires up:

```fui
lighting {
    key_intensity = if model.key { 1.0509 } else { 0 }
    ambient = if model.amb { 0.14 } else { 0 }
}
```

Every one of those is a magnitude already, so switching a layer off is zeroing
it and there is nothing to add to the renderer. It is also a *read*: §3.6's
rule that the model has exactly one writer is untouched. `showcase.fui`'s
SHADING row is six buttons and this block.

**Every field is drivable this way**, which is what `showcase.fui`'s RIG page
is: twelve `slider`s bound to twelve slots, with the ranges spelled out in the
rig rather than carried into the model. Nothing about a `slider` knows it is
moving a light:

```fui
model { az = 0.4306; elev = 0.5625 }

lighting {
    key_azimuth = lerp(-180deg, 180deg, model.az)
    key_elevation = lerp(10deg, 90deg, model.elev)
}

slider { id = az;   bind = model.az;   label = "AZ"; unit = "deg"; range = -180 .. 180 }
slider { id = elev; bind = model.elev; label = "EL"; unit = "deg"; range = 10 .. 90 }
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
brighter as the key rises. That is the physics, and it is the argument for the
studio angle sitting at 55.

Three things follow from the rig moving per frame:

- **`normalize` is now load-bearing.** It rebalances the key against the
  ambient so a flat surface returns its albedo whatever the two are, which is
  what a fixed rig wants and exactly what a switchable one must not do: switch
  the key off under a normalized rig and the ambient is scaled up to take over
  the exposure, so the frame holds its brightness and the demonstration says
  nothing. A document that wants to *show* what a layer contributes leaves it
  out. `Lighting::STUDIO`'s numbers are normalized as written.
- **A bad value can arrive late.** A misspelled *field* is caught at load,
  because the block is evaluated once there against the model's initial values
  -- but `key_intensity = model.x * -1` is fine until a slider crosses zero.
  Either way it costs the field and not the frame: the rig is lit as though the
  line were not there, and the complaint says which line that was. The rig is
  the one block where every field has a default worth falling back to, which is
  what makes this the right answer rather than a merciful one.
- **`Document::lighting()` is the seed, not the answer.** It is the rig at
  `t = 0` with the initial model, which is what the document opens on and what
  a scene that never evaluated is lit by. The rig a frame was drawn with is on
  that frame's `Scene`.

`t` is in scope here as everywhere, so a moving key light is expressible. That
is not an invitation; §7's line about animation applies to the rig too.

**`materials`** adds to the standard table. Names from `theme` are already in
scope; these are extra.

Unlike the rig, the table is resolved once and cannot read the model. A
material id is baked into the display list, so the table is identity rather
than value, and there is nothing sensible for a frame to vary.

```fui
materials {
    machined = { roughness = 0.35, metallic = 1.0, anisotropy = 0.6, grain = radial }
    soft_touch = { roughness = 0.88, specular = 0.4 }
}
```

A material is a record, written the way a palette entry is, because that is
what it is: a named value in a table.

**`palette`** names finishes, so a document does not repeat itself. A palette
is a table of *surfaces* rather than of colours, which is what a design system
actually is: the panel colour and the plastic it is made of are one decision,
and an indicator is a window and a lamp:

```fui
palette {
    chassis = { albedo = #343434, material = matte_plastic }
    recess = { albedo = #2b2b31 }
    warning = indicator(#ff8a65)
}
```

It is evaluated per frame with the rig, and for the same reason: a palette that
could only see the model's initial values while `lighting` saw the current ones
would be a difference nobody could predict from the syntax. A colour outside
the physical range is reported once, at the line that wrote it, rather than at
each use.

An entry's terms are readable: `chassis.albedo` is the colour without the
plastic, which is how one colour is worn by several materials. There is no
other way to take a colour out of a finish, and that is deliberate — a colour
on its own cannot paint.

**`model`** declares the state the document owns and its initial values. The
type comes from the literal.

```fui
model {
    input = 0.5
    attack = 0.12
    tab = 0
    bypass = false
}
```

A document with a `model` block is self-contained: the viewer loads it and
gestures work with no Rust. A document without one is a picture — still laid
out, still hit-tested, but nothing to write to. An application that supplies its
own model omits the block and binds against that instead (§8.1).

### 3.6 Binding: the one rule about data

> **`bind` names the model slot a control reads for its display and writes when
> the user acts. Nothing else in a document writes anything.**

That is the whole data model. Three consequences worth stating:

```fui
knob   { id = input;  bind = model.input }      // reads and writes model.input
slider { id = cfg[i]; bind = model[p.slot] }    // the slot can be computed
button { id = btn[i]; bind = model.tab; value = i }   // activation writes `i`
button { id = byp; bind = model.bypass; value = not model.bypass }   // a toggle
meter  { level = model.meters.in }              // no bind, so read-only
knob   { id = ratio; value = model.a * model.b }   // displays; not dragged
```

**A button needs `value` as well**, because "activate" does not carry one. This
is what makes a tab row work: three buttons bound to the same slot, each writing
its own index, and each lighting when the slot equals it. Radio groups and
toggles both fall out, and neither needs a callback.

**Interactivity follows from bindability.** A control with no `bind` declares
no `Actions::SET_VALUE` in its semantics, so the router will not grab it. A
read-only knob showing a computed value is not a special widget; it is a knob
that was not bound.

For a registry widget that is the whole story, since a `knob` carries its own
`Control` and a `slider` carries its own. A control assembled by hand needs
both halves — `bind` for what it writes, `travel` for how a gesture reaches
it — and they are genuinely separate questions. A bound node with no travel is
settable by the host and by the keyboard but not by dragging, which is the
right description of a numeric field and used to be inexpressible. A bound box
that writes `value` is activated rather than dragged, and `value` is its
payload as it is a `button`'s: a button assembled by hand. On either, `alt_value`
is what a right click writes, and a control without one ignores the right
click. A `strokable` box acts on the press, and a drag from it writes the same
payload to each box along its row or column that held what the first did.

**`id` is identity, `bind` is storage,** and they are separate on purpose. The
id is what a gesture holds onto across frames, hashed FNV-1a by `Id::new`; the
slot is where the value lives. `cfg[i]` is `Id::new("cfg").indexed(i)`.

### 3.7 `for`, `if` and `let`

```fui
for name in list { text { content = name } }
for (i, name) in list { text { content = name } }   // index and item
for i in 0 .. 8 { stack { w = 4px } }               // a range is iterable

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
the same line. A newline there would end the `if` and start something new,
which is the same rule every other member is under and the only place it is
worth saying out loud.

`let` binds a name to an expression at document or block scope. It is not a
variable: there is no assignment, and the binding is re-evaluated every frame
like everything else, which is why `let level` above animates.

Lists of records are how a document carries a table, and a table plus a `for` is
what user-defined components would otherwise be needed for (§7).

---

## 4. A complete document: the compressor

This is `crates/fairlightui-view/src/demo.rs` — 350 lines of Rust — as a
document. It is the whole front panel, and everything in it is live.

```fui
// compressor.fui

lighting {
    key_azimuth = -25deg
    key_elevation = 55deg
    key_intensity = 1.05
    ambient = 0.14
    exposure = 1.0
    normalize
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
    { label = "IN",  accent = theme.accent_input,  level = level,              down = false }
    { label = "GR",  accent = theme.accent_gr,     level = 1 - level * 0.6,    down = true  }
    { label = "OUT", accent = theme.accent_output, level = level * 0.85 + 0.1, down = false }
]

scene {
    size = (840px, 340px)
    finish = theme.bg_backdrop

    row {
        w = 840px; h = 340px; gap = 1px
        clip
        finish = theme.bg

        // Left: a knob on a panel.
        panel {
            w = 200px
            column {
                pin = 0px; justify = center
                row {
                    justify = center
                    knob {
                        id = input
                        bind = model.input
                        label = "INPUT"
                        accent = theme.accent_input
                        size = 100px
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
                    stereo_meter {
                        label = m.label; accent = m.accent
                        left = m.level; right = m.level * 0.92
                        top_down = m.down; marks = db_scale
                    }
                }
            }
        }

        // Right: a panel of response controls.
        panel {
            w = 200px
            column {
                pin = 0px; padding = 8px; gap = 4px; justify = center

                heading { content = "RESPONSE"; size = 9px; tracking = 1px }

                for (i, p) in params {
                    slider {
                        id = cfg[i]; bind = model[p.slot]
                        label = p.label; unit = p.unit; range = p.range
                    }
                }

                response_slider { id = resp; bind = model.response }
            }
        }
    }

    // A row of mode buttons, one lit. Three buttons, one slot, one index each.
    row {
        at = (6px, 300px); gap = 4px
        for (i, name) in ["MAIN", "CONFIG", "FX"] {
            button { id = btn[i]; bind = model.tab; value = i; label = name }
        }
    }
}
```

Note what is absent: no `callback`, no `<=>`, no property declarations, no
component signature, and no `apply` anywhere. `bind = model.tab` with
`value = i` is the
entire mechanism by which a tab row switches tabs and looks pressed.

The unported CONFIG and FX views are `if model.tab == 1 { ... }` around another
column of sliders, which is the case `if` exists for.

---

## 5. A complete document: materials and lighting

The other thing a document is for, and the one that pays for itself soonest.
Palette and relief work is an edit-look loop, and today every iteration is a
Rust rebuild. This document has no model, no controls and no bindings — it is
the L0 slice of §12 — and it is enough to tune a theme.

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
}

let materials = [
    "matte_plastic", "satin_paint", "anodised_aluminium"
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
                    // term off the theme's finish, which is the only way to
                    // take a colour out of one: a finish is the unit, and a
                    // colour on its own has no meaning until a field gives it
                    // one.
                    stack {
                        size = (40px, 40px); radius = 20px
                        finish = { albedo = theme.knob_surface.albedo, material = m }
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
                    finish = theme.accent_input * ((i + 1) / 4)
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
                    finish = theme.accent_input * ((i + 1) / 4)
                    elevation = 1px; profile = bevel(2px)
                }
            }
        }
    }
}
```

Save the file; the window updates. A material name that is not in the table, or
an albedo outside the physical range, is a message in the window and the last
good scene stays on screen.

### 5.1 The reference sheet, and the three things it cannot say

`showcase.fui` is `fairlightui-view/examples/showcase.rs` — 1100 lines of Rust,
every capability the toolkit has on four tabbed pages — as a document, with a
fifth page of its own. It is the widest use the language has had, and the honest
measure of it: the five pages are one `if` chain on one model slot, the tabs are
five buttons bound to that slot, and every table on every page is a `for` over a
list of records.
`cargo run -p fairlightui-view -- crates/fairlightui-lang/examples/showcase.fui`.

The SHADING row is here too, and so is that fifth page the Rust demo does not
have: RIG, which is every field of the rig on a slider with a strip of
specimens — relief, metal, emitters, steps — to watch while they move. It took
no new vocabulary, which is the point of it; it is the `slider` page four uses,
bound to slots §3.5's `lighting` block reads. Both are the reason the rig is
evaluated per frame: six buttons write six slots, the `lighting` block reads them, and
switching a layer off is zeroing a magnitude the rig already had. With all six
off the frame goes dark rather than flat -- with no key and no ambient there is
no light to return, and only the things that make their own are left. The row
goes dark with it and still routes, which is what "hit-testing reads the
semantics plane" means, and
`the_shading_row_switches_the_rig_the_showcase_declares` drives exactly that.

Two of the Rust demo's cells have no document form, and they are the language's
open edges rather than oversights:

- **Gradients.** A finish's `albedo` is one colour, and nothing in the language
  reaches `Brush::Linear`.
- **Per-corner radii and elided text.** `radius` is uniform, and a `text` has
  no `overflow`.
- **Gradients on a border or a stroke.** A finish literal's `albedo` is a
  colour, and `Brush::Linear` has no spelling anywhere in the language.

One thing it needs that a widget cannot give it: a `button` lights when its slot
holds its value, and a toggle whose payload is `not` its slot therefore never
does, so the row says `active = model[l.slot]` out loud. Assembling the toggle
by hand instead is not yet possible -- `bind` plus `value` only becomes an
activation on a `button`, so a `stack` that wanted to be one would be adjustable
rather than activatable.

Four smaller things it settled by being written:

- **A separator is a separator, whatever it looks like.** A newline, a `;` and
  a `,` all end a member, and `[0.02 -0.05]` is one element holding a
  subtraction under every one of them. What used to be a rule about lists is
  now a rule about members, and it applies the same way everywhere: two things
  on one line need something between them. See "the separator, and why
  juxtaposition is not one" below.

- **A flat `data` list is a series about the baseline**, so a positive sample
  draws above the centre line and a negative below. The two bounds used to be
  emitted in declaration order, which meant every positive column asked for a
  negative height and collapsed to `MIN_COLUMN_SPAN`: half of a waveform was a
  hairline. `a_baseline_series_straddles_its_baseline`.
- **`align` on a `text` is where the glyphs sit**, not where children sit. Read
  as a layout property, `align = right` was an error offering `stretch start
  center end` on an element that cannot have children.
  `align_on_a_text_is_where_the_glyphs_sit`.
- **`normalize` stopped being a no-op.** It confirmed the default while a rig
  was fixed; a rig that reads the model is not fixed, and then it decides
  whether switching the key off goes dark or the ambient takes over. §3.5.

#### The separator, and why juxtaposition is not one

Juxtaposition and infix operators cannot both separate. `[0.02 -0.05]` is
either two samples or one subtraction, and every reading of it is a guess.
Under the first parser the comma was optional, so a hundred and twenty-eight
samples came out as sixty-odd and the waveform rendered as noise with nothing
to point at.

The language settles it by having nothing be separated by adjacency at all.
A member ends at a newline, a `;` or a `,`, and inside a list an element ends
the same way, so `[0.02 -0.05]` is one element and `[0.02, -0.05]` is two --
but the file says which, rather than the reader inferring it. The same rule
reaches the thing that used to need its own: `gap = 8px radius = 4px` is two
members run together and says so, where `gap:8 radius:4` once parsed.

```text
showcase.fui:92:23: error: `gap = …` ends here
   |
92 |     stack { gap = 8px radius = 4px }
   |                       ^^^^^^
   = note: a newline, a `;` or a `,` separates one member from the next
```

A call's arguments still take the comma, so `clamp(0.5 + 0.42 * sin(t * 1rad),
0, 1)` stays readable, and every function is arity-checked -- "`clamp` takes 3
arguments, given 2".

> **As built.** This sheet said `size = (560px, 260px)` until it was first laid out, and
> its last row hung twelve pixels off the bottom. A declared viewport is the
> size the host opens at, so content past the edge is simply lost; the
> checked-in examples are now guarded by
> `the_checked_in_documents_fit_the_size_they_declare`. Note also that `size`
> on a `text` is the *type* size and never the box -- §3.3 lists `size` under
> Layout and then uses it for type in every example, and reading it as a box
> gave each label a square the size of its own font.

---

## 6. Paths, series and the rest of the drawing vocabulary

Two leaves need more than a property list.

**`path`** takes an SVG-ish `d` in a normalized 0-to-1 viewbox, which is the
convention `PathCmd` already uses and which is mapped onto the node's resolved
rect. Fill and stroke are independent, as in SVG:

```fui
path {
    d = "M 0,1 C 0.3,1 0.35,0.1 0.6,0.1 L 1,0.1"
    stroke = (1.5px, theme.accent_output); cap = round
    h = 80px
}

path {
    d = "M 0,1 L 0.5,0 L 1,1 Z"
    fill = theme.text_label; stroke = (1px, { albedo = #aaaaaa })
    size = (10px, 10px)
}
```

Supported commands are `M`, `L`, `Q`, `C` and `Z`, matching `PathCmd`.

The interior and the line are two surfaces, so either can be given a whole
finish where a colour is asked for and the other keeps the element's — §3.4.
That is how a waveform's line glows over a body that does not.

**`columns`** is a min/max series, and it is the one place where the obvious
choice is the expensive one:

```fui
columns { data = model.waveform; finish = theme.text_label; h = 80px; elevation = 1px }
```

`data` is a flat list of numbers, taken as a baseline series, or a list of
`{ lo = …, hi = … }` records for an envelope. The engine decides how many columns to draw
from the width it ends up with, so the cost is flat in sample count. The same
data as a stroked path is linear in points and a 4096-sample frame costs most of
a 60 Hz budget. **A waveform is a column series, not a path**; paths are for
curves that are genuinely curves.

Relief applies to both, and to text. A filled path can be engraved and a
waveform can sit proud of its inset, which is easy to forget for anything that
is not a rectangle. Relief is the node's, unlike paint and light: a stroke sits
on the plane its path sits on.

---

## 7. What is deliberately not in the language

**User-defined components.** Slint has them and this will eventually want them.
Not first, because they turn a document format into a language with scoping,
parameters, defaults and instantiation semantics. `row`/`column`/`stack` plus
`for` over a table covers the compressor completely, and covers the mixer's four
channel strips — its master strip is a *different* strip and would be written
out. The case a `for` cannot express is the same subtree appearing in two
unrelated places. When a document has that, this is the first thing to add.

**User-defined functions, loops other than `for`, and mutation.** This is where
a UI description becomes a programming language if it is not watched. Anything
wanting more belongs in Rust, computed into the model before the document sees
it.

**Logic.** The `Model` type and `apply` for real applications, DSP, parameter
mapping, unit formatting, custom widgets. A document is a *view*, and it should
be hard to put anything else in it.

**Imports.** Not until there is a second screen.

**Animation beyond `t`.** `sin` and `cos` over the clock are there so a meter
can move and a demo can look alive. Easing curves, transitions and state
machines are not, and if they are ever wanted they are a property of the model.

---

## 8. The interpreter

### 8.1 Where it sits

A new crate, `fairlightui-lang`, depending on `fairlightui-core` and
`fairlightui-widgets`; `fairlightui-view` depends on it. No cycles.

It carries **no document-format dependency**. Expressions are the core of this
language and every general-purpose format — KDL, RON — makes them second-class
strings with error offsets that must be mapped back through the host format,
so the grammar is this repository's.

What it does depend on is `bcts`, which is a *token and brace* toolkit rather
than a format: it lexes, matches braces and splits a brace's contents into
lines, and stops there. The grammar above it is unchanged by its arrival. What
it buys is that brace matching is done once, by something that recovers from
the unmatched ones, and that a number's unit suffix and two tokens' adjacency
are read off spans rather than reconstructed.

Hosting is one line, and a document is an `App` like any other:

```rust
use fairlightui_view::document::DocumentApp;

fn main() {
    fairlightui_view::run(DocumentApp::open("compressor.fui"))
}
```

`DocumentApp` is the reload loop and lives in the view crate, because it stats a
file; `lang::Hosted` is the half that does not, and is what keeps the last good
picture when a frame fails. A `Document` on its own is `scene(t, metrics)` and
`apply(action)`, which is `App` bar the file.

An application that owns its own state binds the document against that instead
of the `model` block, which is the path a plugin takes:

```rust
impl App for Plugin {
    fn scene(&self, t: f32, metrics: &mut dyn TextMeasure) -> Scene {
        self.doc.eval(&self.params, t, metrics)
    }
    fn apply(&mut self, action: Action) {
        // The binding is the `bind` path the document declared for this
        // control, and the payload a `button` carries.
        if let Some(b) = self.doc.binding_of(action.id()) {
            self.params.write(&b.slot, action);   // begin/end bracket the host gesture
        }
    }
}
```

The document changes not at all between those two, which is the point of §3.6.

> **As built.** The second of those is the shape, not the signature: there is no
> `eval` taking a model, because a `Document` evaluates against the `Model` it
> owns. `binding_of` is real and is what routes an intent to a slot and a
> payload, and `Document::model` is public, so a host can write the slots it
> owns before the frame reads them — but the argument that a document is
> unchanged between the two paths is still an argument rather than a test. It is
> what the plugin work will settle.

### 8.2 The widget registry

Names resolve through a registry, and it is extensible from the start:

```rust
pub type Ctor = fn(&mut Builder, &Props) -> Result<NodeId, Diagnostic>;

pub struct Registry { by_name: HashMap<&'static str, Ctor> }

impl Registry {
    pub fn standard() -> Registry;                        // the eight in §3.3
    pub fn insert(&mut self, name: &'static str, c: Ctor);
}
```

A `HashMap` and a function pointer. What makes it work is that a widget
constructor is already `fn(Build, Spec) -> NodeId` with no state of its own, so
there is nothing to lift. An application registers its own widgets and still
authors in `.fui`, which is the difference between a demo toy and something the
wavetable editor could eventually use.

`Props` is the other half, and it is where most of the work is: typed extraction
with a span on every failure — `props.opt_f32("value")`,
`props.opt_finish("accent")`, `props.opt_id("id")`, `props.opt_range("range")`,
`props.control()` — each reporting a diagnostic that names the property and
points at it, and each falling back to what `schema.rs` declares the default to
be.

> **As built.** `build::lookup` is a `match` on the name returning a `Ctor`, and
> `Ctor` is `fn(&mut Builder, &Props, &Bound, Kids<'_>) -> Result<NodeId, Diag>`
> — the bound slot and the children's builder are both wanted, and neither was
> foreseen above. There is no `Registry` value, so an application cannot add a
> widget yet; the table it would be built from exists, though, since
> `schema::ELEMENTS` is what says which properties each name has and a test
> holds it to the same order as `build::ELEMENTS`.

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
finish = if model.on { theme.accent_input } else { #202020 }
```

is one diagnostic on `#202020` at load, rather than one on the whole
conditional the first time the slot goes false. (Tagged `text` rather than
`fui`, being a mistake rather than an example.)

What it knows comes from the document. A `model` slot is typed by the literal
it is declared with, `theme` is a closed table, a `let` is inferred in order,
and a `for` over a literal table of records gives its binding a record type --
so `for (i, p) in params { slider { range = p.rnage } }` is caught without the
loop running once.

**`Ty::Unknown` is the load-bearing case.** A checker that reports something it
is not sure of is worse than no checker, because the first false positive on a
document that draws correctly is the end of anyone reading its output. Every
rule goes quiet on it, and the bar this pass had to clear was the four
checked-in documents saying nothing.

It found one in them on its first run, which is the honest measure of the
thing: `sin(t * 1.1rad + 0.4)`, five times in `showcase.fui`, adding a bare
number to an angle. It drew correctly because the runtime took whichever unit
was there and that one was radians -- the document was right by accident and
did not say so.

### 8.4 What a mistake costs

A diagnostic has a **scope**: what it damaged, and therefore what is still
drawn.

| damage | scope | what is drawn |
| --- | --- | --- |
| a colour out of range, a name matching no material | value | the repaired value; the element is whole |
| a field the rig or a material does not have, or one that will not read | field | the rest of the block; the frame is lit as though the line were not there |
| a property whose value will not read, or a name no element has | property | the element without it, **at the schema's default** |
| an element with no `content`, a `path` with no `d`, an unknown element, a property whose *expression* will not evaluate | element | a placeholder in the element's own box — see below |
| a `let`, an `if` or a `for` that will not evaluate | item | its siblings: no binding, neither arm, or no repetitions |
| the file will not parse, there is no `scene`, the scene's own `size` will not evaluate | frame | the last good picture |

A document under edit is worth more than a strict refusal, and a frame missing
a property is a better answer than a frame from thirty seconds ago. The
default is not invented: it is the one the schema declares, which is the value
the element would have had if nobody had written the property at all.

```text
Warning: `radius` is a length, and this is a bare number
   ,-[panel.fui:4:39]
   |
 4 |         size = (30px, 30px); radius = 15
   |                                       ^| 
   |                                        `-- a bare number
   | 
   | Help: write the unit: `radius = 15px`
   | 
   | Note: drawing this `stack` without it, which is the default
```

**Element scope is a placeholder, and it is marked.** Keeping an element's
siblings looked like it needed the builder to unwind a node it had already
pushed. It did not: the problem was that a container could fail *after*
attaching one, so nothing fails after attaching any more, and every item in a
block recovers on its own. A failed element is then simply a different node to
attach, built from the properties that *did* read — a half-typed `text` still
has its `w`, its `pin` and its place in a column — so the hole stands exactly
where the element would have and a row of three with a broken middle has the
same three rects as a row of three that is whole.

It is *marked*, unlike every repair above it in the table, because a box that
lost its `radius` is still a box while an element that could not be built is
*not there* and nothing else on screen says so: a recess, in a red dark enough
to be a surface that could exist. The reporter is subject to the rules it
reports on.
It carries no `id` and no `role`, because a hole is not a control and a gesture
that landed on one would route to something nobody wrote.

**`--strict` turns every scope back into a refusal**, and reports all of them
rather than the first -- a pass that runs before anything is drawn has no
reason to stop early. `Document::parse_strict` and `open_strict`; the document
tests use them, and the viewer does not. Without it, making local mistakes into
warnings would cost the test suite its teeth.

### 8.5 The shape a diagnostic has

`bct::render`, which is ariadne: the frame, the underlines, the connectors and
the colour on a terminal are all its work. What is this crate's is `Diag`,
which is the same shape without a database -- a complaint is raised deep in a
property reader that has a span and a string and no salsa handle, and there are
about a hundred and fifty of those.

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
    mtime: Cell<Option<SystemTime>>,
    /// The last message printed, so a broken file reports once rather than
    /// sixty times a second.
    reported: RefCell<Option<String>>,
}

// fairlightui-lang: the part that does not.
pub struct Hosted {
    pub doc: Document,
    last: RefCell<Option<Scene>>,
    error: RefCell<Option<String>>,
}
```

`Document` holds the AST, the source it was parsed from, the material table, the
seed rig, the model and the bindings the last frame recorded. It never stats
anything: `scene()` evaluates, and `DocumentApp::scene` stats the file first and
replaces the whole `Hosted` when the mtime moved. Reparsing is therefore a
*reload* rather than a patch, which is what makes the model start over — see the
primer §1 — and it is why the diagnostic is stable across frames rather than
recomputed.

**A reload is a fresh `Document::open`.** Parsing a few kilobytes per frame would
not actually hurt, but a document that is broken at startup should fail before a
window opens, and that is the same code path.

**Poll the mtime; do not add a watcher.** The host already runs an unthrottled
redraw loop, a `stat` is microseconds, and `notify` costs a dependency, a thread
and the editor-writes-the-file-twice problem. If polling ever shows up in
`stages.rs`, revisit.

### A broken file is a normal state

Two failure modes, handled the same way -- and most of what used to be a
failure is not one any more, which §8.4 is about: a property that will not read
costs the property, and an element that will not build costs the element. What
is left here is the file.

- **Parse failed.** Keep the previous AST and the previous scene, report the
  diagnostic, and keep hit-testing the previous display list so the UI stays
  live while the file is broken. In an edit-look loop a syntax error is not an
  exception, and a viewer that dies on a typo is unusable.
- **The file was caught half-written.** The same, and `SceneFile` already
  demonstrates it for `.flui`: a torn read shows the last good scene for one
  frame rather than a flicker.

The overlay is cheap because the primitives exist. `DisplayList` is
`{ cmds: Vec<Cmd>, semantics, viewport }` with public fields and `cmds` is in
painter's order, so it is: flatten a small tree of one panel plus a `text` per
line, append its `cmds` to the last good list, and leave `semantics` alone so
the controls underneath still route. About thirty lines and no renderer work.

The overlay's own panel obeys the language's rules — a dark red like `#3a2020`,
not `#200000`, because that is not a possible surface. The error reporter being
subject to the thing it reports on is a good sign.

> **As built.** The overlay is not built. A diagnostic goes to stderr, printed
> once rather than once a frame, and the window holds the last good picture with
> nothing written on it — so a mistake made with the terminal out of sight looks
> like a scene that stopped responding to the file. The `#3a2020` rule did land
> anyway: it is what §8.4's placeholder is painted, which is the same argument
> at element scope, and it is the reason the overlay is worth less than it was.

### One wrinkle to fix in the host

`run_with` computes the window's natural size **once** and `Host` holds it for
the process lifetime:

```rust
let natural = app.scene(0.0, &mut metrics).display.viewport;   // view/src/lib.rs, run_with
...
let fit = Fit::contain(self.natural, target);                  // view/src/lib.rs, Host::redraw
```

Edit a scene's `size` to another one and the window will not resize: the new
viewport is letterboxed into the old one and everything silently shrinks.
`Host` needs to re-read `scene.display.viewport` each frame and update `natural`
when it changes. Small, belongs in `fairlightui-view` rather than in the
language, and obvious exactly once.

---

## 10. What a document gets for free

Everything downstream of `Scene` already exists and already has a harness, so a
document inherits all of it the moment it can produce one:

| | |
| --- | --- |
| `--png` | golden images in CI, no display server |
| `--dump` | a document compiles to `.flui` |
| `--zoom`, `--size`, `--frames` | the flags every fairlightui host answers |
| `display.snapshot()` | layout regression tests over a document, in microseconds |
| `fairlightui_test::Audit` | touch targets and legend sizes checked on a UI nobody compiled |
| `Ui::event` over a `Vec<Event>` | gestures against a document, headless |

The last two are the interesting ones: the UX-audit harness and the interaction
tests become usable by someone who does not build the toolkit.

---

## 11. What had to change in the existing code first

A document turns call-site conventions into published contracts. Four of them
should not have been published as they stood, and all four are now fixed. Kept
because the *reasons* are the argument for the language's shape, and because
three of them improved the Rust API on their own merits.

**~~Sensitivity is inferred from `role`.~~ Done.** The router used to switch on
the role enum to decide how far a drag had to travel, so a document could only
have asked for a feel by claiming a role — and a control wanting a feel the enum
did not name could not have existed. `Semantics` carries a `Control` now, `role`
is descriptive, and §3.3's `travel` and `wheel` map onto it directly. This was
the one item on the list that would have been baked into the *language* rather
than into a widget signature, so it was the expensive one to leave.

**~~Labels are `&'static str`.~~ Done.** `Knob::label`, `ConfigSlider::label`
and `unit`, `StereoMeter::label` and its `marks: &[(&'static str, f32)]` all
required a literal that outlives the program, and a document's strings are read
at runtime. They are `Str` now, and `marks` is an owned `Vec<(Str, f32)>`. `Str`
was there for exactly this and does not allocate for a literal, so nothing was
paid for it. Mechanical, and a hard prerequisite.

**~~`value` means two different things.~~ Done.** `Knob::value` was normalized
0..1 with `min_db`/`max_db` only labelling it, while `ConfigSlider::value` was in
*display* units with `min`/`max` as the range — which is why `demo.rs` called
`to_range` at the slider call sites and passed `m.input` raw to the knob. In Rust
that is a two-line inconsistency; in a document it is a rule to memorise per
widget. Every control takes a normalized value and a display range now, which is
the mapping the widgets already did internally, and it is what lets §3.6 say a
bound slot holds 0..1 whatever the control is.

**~~`Albedo::hex` panics rather than reporting.~~ Done.** It is `const fn`, so
its range check is a compile error in Rust and a runtime panic otherwise, which
is exactly what an interpreter must not do. There are three entry points now and
they share one message: `hex` raises, `checked_hex` returns a `Result`, and
`coerced_hex` clamps and hands back what it clamped, which is what §3.2's warning
is built from. `the_two_range_checks_say_the_same_thing` is what keeps the
wording from drifting.

One smaller thing is still open: `knob` formats its readout with `readout_of(db)`
and has no `unit`, so nothing but a dB control can be a knob. That is why a
`slider` takes a `unit` in a document and a `knob` does not — a difference the
vocabulary has to carry because the widget does. Fine while the only UI is a
compressor; not fine as a published vocabulary.

---

## 12. Milestones

All six milestones are done; the exit criteria are the tests named beside them
in `crates/fairlightui-lang/tests/documents.rs`.

| # | content | exit criterion |
| --- | --- | --- |
| **L0** | Parser, `lighting`/`materials`/`palette`, structural elements and drawing leaves, literal values only. No expressions, no model, no widgets. | **Discharges M1d** — "a palette or rig change is visible without a rebuild". §5's document renders and reloads. Two or three days, and it needs only the `Str` fix from §11. |
| L1 | The widget registry and the property bag. | The compressor renders from a `.fui` with every value a literal. |
| L2 | Expressions, `let`, `t`, the `model` block and `bind` reads. | Values track the model and the meters move. |
| L3 | `for` and `if`. | The four config sliders are a loop; the tab row is a loop; CONFIG and FX are an `if`. |
| L4 | Writes: `SetValue` into the bound slot, `Activate` with `value`. | §4's document is fully interactive with no Rust at all. |
| L5 | mtime reload, error overlay, viewport tracking. | Save the file and see the change; a typo shows a message rather than a crash or a blank window. |

L5 is the one that landed short of its description: the reload is built and a
typo does report rather than crash, but the message is on stderr and the
viewport is still read once. §9 says so at both points.

The estimate was 2000 lines and one to two weeks, split as: lexer and parser
with spans ~600, values and evaluation ~400, the property bag ~300, widget
adapters ~400, the style vocabulary ~200, model and writes ~150, viewer
integration ~200 — with **the parser a fifth of it** and the registry and the
property bag where the work actually was. The shape of that was right and the
size was not: it is about 9100 lines with tests, and the two largest files are
the parser and the property bag, with the check pass a close third. `check.rs` is
§8.3 and was proposed after the fact. The property bag came in at four times its
estimate and the parser at twice, which is the same answer twice over: what costs
the lines is not reading a document, it is what a reader says when the document
is wrong.

**And the sequencing was not followed.** This section used to say the language
should not be next: spike M4a — baseview pinned to `raw-window-handle` 0.5
against wgpu 24's 0.6 — ship the plugin, build L0 during the pixel and palette
work, and leave L1 through L5 until after. L0 through L5 were built first and
M4a is still the one open unknown in the project, which
`botdocs/fairlightui-progress.md` records. Recorded here rather than quietly
dropped, because the argument for the order was a good one and it lost anyway.

---

## 13. Open questions

- **~~Is the model dynamic or typed?~~ Dynamic.** A flat table of slot name to
  `Value`, typed by the literal each slot is declared with, which keeps the loop
  fast and needs no codegen and is what §3.6 assumes. The check pass gets what it
  needs from the declaration, so "dynamic" costs less than it sounds: `for (i, p)
  in params { slider { range = p.rnage } }` is caught at load. A typed binding to
  a Rust struct could still come later as a derive, checked at load rather than
  at compile time; nothing has asked for it.
- **Should an edit resize a live window, or only re-fit it?** §9 requires the
  viewport to be re-read per frame either way. Whether growing a scene's `size`
  should grow the window is a judgement nobody has had to make.
- **How does a document reach a real signal?** §4's meters run off `t`. A
  plugin's meters come from the audio thread, so a document needs read-only
  values pushed into its environment by the host. `model` is the obvious place,
  written by the application rather than by an intent, but that quietly gives
  the model a second writer and the wording of §3.5 would need care.
- **Does `palette` belong in the document or beside it?** A shared palette
  across several documents is the first thing that would want `import`, which
  §7 defers.
