# Proposal: `.fui` on datalove's syntax and bcts's brace tree

**Status: proposal, second draft.** Nothing here was built when it was written.

> **Built, but for recovery at parse time.** Both §8 landings are in
> (`abd214c`, then `1373fd1`): `lex.rs` is gone and the front end is
> `parse.rs` over `bcts`, now 0.7.1. What it turned out to be is in
> `fairlightui-progress.md` under "The front end is bcts, and adjacency
> separates nothing". §6's value, property and element scopes and its strict
> reading were built afterwards, by `proposal-static-check.md`, at evaluation
> rather than at parse. Three things this document got wrong or left out:
> **the recovery §5 calls the reason to do this at all is still not built** --
> the bracer and `split_lines` recover, but `parse.rs` reads neither, so an
> unclosed brace or a member that will not read refuses the whole file and the
> viewer keeps the last good frame; `--strict` (§6) is not a flag but
> `Document::parse_strict`; and the components §2.4 and §9 postpone arrived as
> `use "file.fui" as name`, loaded by `fairlightui-lang` itself rather than
> through bcts's `module_graph` (`proposal-components.md`).

The first draft was written against bcts 0.5.0 and offered two syntax options.
`brson/datalove:botdocs/report-fairlightui-on-bcts.md` answered it, bcts 0.6.0
was released for it, and the choice is made: **Option B — every element's
properties inside its own braces — with a line-oriented property parser**, the
way datalove reads a table between braces.

Everything measured below was run against `bcts 0.6.0` from crates.io, and the
output is pasted verbatim.

Three things are decided here that earlier drafts left open: numbers write
their units (§1), every member starts with a name so a `text` says
`content = ` (§1), and a document that is half-written is **drawn** rather than
withheld (§6). There is no migration: the parser is thrown away and the
documents are converted in bulk (§7).

## What changed since the first draft

| first draft said | now |
| --- | --- |
| "`and or not` — already matches" | **wrong.** `.fui` has `&&` and `\|\|` today (`parse.rs:427`); only `not` is a word. `&&` lexes as an `Error`, `\|\|` as two `Pipe` sigils |
| `<` `>` → `.<` `.>`, one row of a table | **understated.** `<` is `Sigil::AngleOpen`: `if a < b {` opens a branch that eats the rest of the file. Measured below |
| `0 .. 8` "unchanged" | unchecked. It was two `Dot` tokens in 0.5.0; `..` is `Sigil::DotDot` now |
| `%` needs adding upstream (open question) | done, `Sigil::Percent` — but `50pct` is the one that arrives as a unit, §3 |
| `#3f3f3f` "joined on adjacency" — how? | `glued_right()`, from `TreeToken::span` and `prev_end`/`peek_next` |
| `1.5px` "the parser reassembles" | `parser_util::eat_number` returns digits, fraction, exponent and **suffix** |
| "spans and diagnostics get rebuilt" as a cost | mostly written: `bcts::diagnostics!`, `DiagnosticBuilder`, `render::render_diagnostics` |
| both options need commas between properties | **no.** `split::split_lines` makes the newline a separator, which is why the shape below is possible at all |

The remaining bcts-side work is none. What follows is the `.fui` side.

---

## 1. The shape

A document is a sequence of **members**. A brace holds members. That is the
whole of it:

```
scene {
    size = (900px, 560px)
    finish = theme.bg_backdrop

    column {
        pin = 12px; gap = 10px
        clip

        text { content = "SHAPES"; size = 7px; weight = 700 }
    }
}
```

Four kinds of member, told apart by what follows the first token:

| written | is | example |
| --- | --- | --- |
| `name = value` | a property | `gap = 10px` |
| `name { … }` | a child element | `column { … }` |
| `name` alone | a flag | `clip` |
| `let` / `for` / `if` | a binding, a repeat, a branch | `for m in materials { … }` |

Every member starts with a name. There is no positional member: a `text`'s
string is `content = "SHAPES"` like any other property.

**A property whose value is a brace is still a property**, because it has the
`=`: `finish = { albedo = #3f3f3f, material = matte_plastic }` is a record and
`path { … }` is a child. One character tells them apart, and it is the same
character that tells them apart in datalit.

**Members are separated by a newline, a `;`, or a `,`** — the same three, at
every level, inside every kind of brace. A blank line separates nothing and is
nobody's mistake; a `;` or a `,` with nothing before it is an error with a
span, and bcts writes the complaint.

That one rule does the work three different mechanisms do today: the property
run, the record's optional commas, and the list's required ones.

### Every number that has a unit writes it

`w = 200` is two hundred logical pixels, and says so nowhere. The language doc
covers it with a sentence — "a bare number in a length position is logical
pixels" — which is a rule a reader has to carry rather than something a line
tells them. Under this proposal a number in a position that has a unit **must**
write it, and a number in a position that has none **must not**:

```
w = 200px          gap = 8px           pin = 0px          radius = 6px
size = (40px, 40px)                    at = (6px, 300px)  padding = 6px
key_azimuth = -25deg                   range = -36db .. 36db
w = 50pct          grow = 1            weight = 700       dim = 0.4
```

The positions divide cleanly, because the toolkit already knows which is which:

| unit | positions |
| --- | --- |
| `px` | `w` `h` `size` `min_w` `min_h` `max_w` `max_h` `at` `pin` `pin_x` `margin` `padding` `gap` `radius` `elevation` `tracking`, the widths in `bevel()` `groove()` `vertical()` `border` `stroke`, and `ao_radius` and `bloom_radius`, which `Lighting::scaled`'s own doc calls logical pixels |
| `pct` | the same length positions, where a fraction of the parent is meant |
| `deg`, `rad` | `key_azimuth` `key_elevation`, and the angle in `grain: linear()` |
| `db` | the ends of a `range` |
| none | `grow` `shrink` `aspect` `dim` `scale` `weight` `place_x` `place_y` `wheel` `value` `level` `left` `right`, every material term, and every intensity in the rig |

Both halves are checked. `grow = 1px` is as wrong as `w = 200`, and both are
worth a diagnostic that names the position rather than the value.

**Zero is not exempt.** CSS lets `0` stand for `0px` and this deliberately does
not: `pin = 0px`. An exemption that applies to one value of one type is the
shape of rule this repo has spent its time removing.

Units already survive arithmetic — `100px * 1.28` evaluates to `128px` today —
so a computed length carries its unit from whichever operand had one, and
`gap = GAP * s` needs nothing written on it.

**Two things fall out.** The first is that `deg` stops being a tag. `knob-30`
currently writes

```
// `sin` and `cos` take radians, and `deg` is only a tag on a literal rather
// than a conversion, so the conversion is written out.
let angle = (-240 + model.pos * 300) * 0.0174532925
```

where a number that carries `deg` can be converted by the function that
consumes it:

```
let angle = -240deg + model.pos * 300deg
```

The second is that `grain: linear(1.5708)` — a right angle, written in radians
as a bare float — becomes `linear(90deg)`.

### Why `content` is written out

An earlier draft of this section let a bare string be a `text`'s content, so
that `text { "SHAPES" }` worked. That needs a bare *name* to mean something
else — a flag — and then `text { m }`, where the string is computed, is a flag
named `m` rather than the content. The two collide in exactly two places across
the four documents, and two places is two places.

So there is no positional member. Every member starts with a name, a bare name
is a flag and nothing else, and a `text` says `content = `:

```
text { content = "SHAPES"; size = 7px; weight = 700 }
text { content = m; size = 6px }
```

It costs seven characters in each of the 73 `text` elements the documents
contain, and buys the fourth row of the table above going away. The
alternative was a rule keyed on token kind, which is mechanical and total and
still a rule someone has to know.

**Adjacent, and worth doing at the same time:** `button` calls its string
`text:` while `knob` and `slider` call theirs `label:`. Two names for a label.
Make them all `label`, and let `content` belong to the two elements — `text`
and `heading` — whose whole job is the string.

---

## 2. Worked examples

### 2.1 `uilib/knob-30.fui`, complete

Today, 78 lines:

```
model {
    pos: 0.35
}

let angle = (-240 + model.pos * 300) * 0.0174532925
let inner = 0.21
let outer = 0.42

lighting {
    key_azimuth:   -25deg
    key_elevation: 55deg
    key_intensity: 1.05
    ambient:       0.2
    exposure:      1.0
    ao_strength: 0.2
    ao_radius: 1.0
    bloom_strength: 0.11
    bloom_threshold: 1.0
    bloom_radius: 1.0
    normalize
}

palette {
    background: { albedo:#020202 material:mat_felt }
    control:    { albedo:#707070 material:mat_control }
    pointer:    { albedo:#aaaaaa }
}

materials {
    mat_felt {
        roughness: 1.0
        metallic: 0.0
        specular: 0.0
    }
    mat_control {
        roughness: 1.0
        metallic: 0.1
        specular: 0.5
    }
}

scene 30 x 30 finish:background {
    stack size:(30, 30) radius:15px
          finish:control
          elevation:2px profile:bevel(1px)
          id:pos bind:model.pos
          role:knob travel:vertical(120px) wheel:0.02 {

              path pin:0
                   d:"M {0.5 + cos(angle) * inner},{0.5 + sin(angle) * inner} L {0.5 + cos(angle) * outer},{0.5 + sin(angle) * outer}"
                   stroke:(1.5px, pointer) cap:round

          }
}
```

Proposed:

```
model {
    pos = 0.35
}

let angle = -240deg + model.pos * 300deg
let inner = 0.21
let outer = 0.42

lighting {
    key_azimuth = -25deg
    key_elevation = 55deg
    key_intensity = 1.05
    ambient = 0.2
    exposure = 1.0
    ao_strength = 0.2; ao_radius = 1px
    bloom_strength = 0.11; bloom_threshold = 1.0; bloom_radius = 1px
    normalize
}

materials {
    mat_felt = { roughness = 1.0, metallic = 0.0, specular = 0.0 }
    mat_control = { roughness = 1.0, metallic = 0.1, specular = 0.5 }
}

palette {
    background = { albedo = #020202, material = mat_felt }
    control = { albedo = #707070, material = mat_control }
    pointer = { albedo = #aaaaaa }
}

scene {
    size = (30px, 30px)
    finish = background

    stack {
        size = (30px, 30px); radius = 15px
        finish = control
        elevation = 2px; profile = bevel(1px)
        id = pos; bind = model.pos
        role = knob; travel = vertical(120px); wheel = 0.02

        path {
            pin = 0px
            d = "M {0.5 + cos(angle) * inner},{0.5 + sin(angle) * inner} L {0.5 + cos(angle) * outer},{0.5 + sin(angle) * outer}"
            stroke = (1.5px, pointer); cap = round
        }
    }
}
```

Four things to notice, because they are the whole proposal:

- **`materials` gained an `=` and lost a nesting style.** `mat_felt { … }` was
  a child-shaped thing that was really a named value; `mat_felt = { … }` says
  so, and now reads identically to the `palette` entry three lines below it.
  Today those two blocks are written differently for no reason.
- **`scene 30 x 30 finish:background` became properties.** The `N x N` header
  was a special form in the grammar. It is `size = (30, 30)` now.
- **`;` keeps the line count.** One property per line is the default and the
  documents get longer without it; `elevation = 2px; profile = bevel(1px)` is
  the same grouping the original made with spaces.
- **The property run's indentation problem is gone.** The original aligns
  continuation lines under `stack size:` by hand, and the alignment is load
  bearing to a reader and invisible to the parser. Braces make it structural.

### 2.2 `swatches.fui`: lists, records, `for`, and a computed name

Today:

```
let materials = ["matte_plastic", "satin_paint", "anodised_aluminium",
                 "gloss_lacquer", "machined", "rubbery"]

let profiles = [
    { name: "flat"   p: flat },
    { name: "dome"   p: dome },
    { name: "bevel"  p: bevel(3px) },
    { name: "groove" p: groove(2px) },
]

scene 560 x 300 finish:theme.bg_backdrop {
    column pin:16 gap:14 {
        text "FINISH" size:7px weight:700 tracking:1.0 finish:theme.text_label
        row gap:8 {
            for m in materials {
                column gap:4 align:center {
                    stack size:(40, 40) radius:20px
                          finish:{albedo:theme.knob_surface.albedo material:m}
                          elevation:4px profile:dome
                    text m size:6px finish:theme.text_label
                }
            }
        }
    }
}
```

Proposed:

```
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

                    stack {
                        size = (40px, 40px); radius = 20px
                        finish = { albedo = theme.knob_surface.albedo, material = m }
                        elevation = 4px; profile = dome
                    }
                    text { content = m; size = 6px; finish = theme.text_label }
                }
            }
        }
    }
}
```

- **The lists lose their trailing commas and keep their commas.** A line break
  separates, and so does a `,` — the string list runs three to a line with
  commas inside the line and nothing at the end of it, and the record list runs
  one per line with no commas at all. Both are the same rule; neither needs the
  dangling `,` the current grammar requires and the `profiles` list writes.
- **Every `text` names its content.** `text m` is `text { content = m }` and
  `text "FINISH"` is `text { content = "FINISH" }`, which is the same member
  shape as every other line in the file.
- **The material names are snake_case.** `matte_plastic` is three tokens to
  bcts. This is the change that touches the most files and is worth doing on
  its own, first.

### 2.3 `compressor.fui`: widgets, bindings, ranges

Today:

```
scene 840 x 340 finish:theme.bg_backdrop {
    row w:840 h:340 gap:1 clip finish:theme.bg {
        panel w:200 {
            column pin:0 justify:center {
                row justify:center {
                    knob id:input
                         bind:model.input
                         label:"INPUT"
                         accent:theme.accent_input
                         size:100px
                         range:-36db .. 36db
                }
            }
        }

        stack grow:1 finish:theme.bg_inset elevation:-1px profile:groove(2px) {
            row pin:0 gap:8 padding:6 justify:center {
                for m in meters {
                    stereo_meter label:m.label accent:m.accent
                                 left:m.level right:m.level * 0.92
                                 top_down:m.down marks:db_scale
                }
            }
        }
    }

    row at:(6, 300) gap:4 {
        for (i, name) in ["MAIN", "CONFIG", "FX"] {
            button id:btn[i] bind:model.tab value:i text:name
        }
    }
}
```

Proposed:

```
scene {
    size = (840px, 340px)
    finish = theme.bg_backdrop

    row {
        w = 840px; h = 340px; gap = 1px
        clip
        finish = theme.bg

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
    }

    row {
        at = (6px, 300px); gap = 4px
        for (i, name) in ["MAIN", "CONFIG", "FX"] {
            button { id = btn[i]; bind = model.tab; value = i; text = name }
        }
    }
}
```

The knob is the honest case: six properties, one per line, inside a brace that
sits inside two layout braces that exist only to centre it. It was six lines
and is now eight. A widget written on one line — the `button` above — is
unchanged in length and reads better for the `=`.

### 2.4 `showcase.fui`, the deepest cell: what this costs, and why it is paid

Today, at nine levels of nesting:

```
row gap:8 align:center {
    stack size:(40, 40) finish:theme.bg_panel
          elevation:3px profile:bevel(2px)
    stack size:(40, 40) radius:8px finish:theme.bg_panel
          elevation:3px profile:bevel(2px)
    stack size:(40, 40) radius:20px finish:{albedo:theme.knob_surface.albedo material:anodised_aluminium}
           elevation:4px profile:dome
}
text "square, rounded, circle" size:7px valign:center
stack w:88px h:26px radius:6px finish:theme.bg
      border:(1px, theme.text_label)
```

Proposed:

```
row {
    gap = 8px; align = center

    stack { size = (40px, 40px); finish = theme.bg_panel; elevation = 3px; profile = bevel(2px) }
    stack { size = (40px, 40px); radius = 8px; finish = theme.bg_panel
            elevation = 3px; profile = bevel(2px) }
    stack {
        size = (40px, 40px); radius = 20px
        finish = { albedo = theme.knob_surface.albedo, material = anodised_aluminium }
        elevation = 4px; profile = dome
    }
}
text { content = "square, rounded, circle"; size = 7px; valign = center }
stack {
    w = 88px; h = 26px; radius = 6px
    finish = theme.bg
    border = (1px, theme.text_label)
}
```

This is the argument against, and it was worth reading before agreeing. Every
element gains two braces; at this depth each is 30-odd columns from the margin
already. The mitigations are real but partial: a short element fits on one line
(`stack { … }`), a two-line element closes on its own last line, and the `;`
groups what the old spaces grouped. What is gained here is not brevity — it is
that a reader can tell where an element's properties end without counting
indentation, and that the parser can too.

**Decided: the depth is accepted.** Not because it is free but because it is
the wrong thing to fix here, and two things fix it properly later.

#### What eventually answers it, and is not proposed now

**Components in their own files.** Nine levels is a single file doing the work
of several, and the real complaint is that `showcase.fui` has no way to say
"this cell lives over there". The language doc already names it twice — "the
case a `for` cannot express is the same subtree appearing in two unrelated
places. When a document has that, this is the first thing to add", and "the one
that will bite a component library first is imports: two documents cannot share
a `lighting` block or a `palette`". Extracting a cell to its own file takes its
nesting with it, and what is left behind is one line.

Worth recording because it is the reason to stop worrying about §2.4, and
because **bcts already carries the machinery**: `module_graph` has interned
`ModuleId`s keyed by path, `Module`s over a `Source` each, a dependency-ordered
`ModuleGraph` and a builder for it, and `package2`/`package_resolve2` above
them. The thing that eventually makes deep nesting somebody else's problem is
sitting in the crate this proposal already depends on. Designing it is a
separate piece of work with scoping and parameters in it, and none of that
belongs here.

**A short form for a childless element.** `text { content = "x"; size = 7px }`
is a brace around an element that has no children, and the braces are doing
nothing but ending the property list — which the *line* already does:

```
row {
    gap = 8px
    text content = "square, rounded, circle", size = 7px
}
```

A fifth member form, `name` followed by properties rather than by `=` or `{`,
running to the end of its line. It is unambiguous for the same reason
everything else here is: the separator is the line — and §2.6's checker
refuses that block, correctly, with `not a property, element or flag: text
content = "square, rounded, circle"`, because §1 has four forms and this is a
fifth. That is the first draft's
Option A surviving as a per-element choice rather than as the whole language,
and it is cheap to add later precisely because nothing about §1 has to change
to allow it. Not now: one shape at a time, and the brace form is the one that
has to be right.

### 2.5 A finish, written both ways

The record and the element now read the same, which is the point of the `=`:

```
stack {
    finish = { albedo = #3f3f3f, material = matte_plastic }
}

stack {
    finish = {
        albedo = #3f3f3f
        material = matte_plastic
    }
}
```

Both parse — measured. The second is the line-oriented rule applying inside a
value exactly as it applies inside an element.

### 2.6 These examples parse

Not as a figure of speech. Every proposed-syntax block above was extracted from
this file, run through `bcts 0.6.0`, and walked by the rule §1 states — a
member is `name = value`, `name { … }`, a bare flag name, or a
`let`/`for`/`if` form, with `split_lines` then `split_commas` deciding where
one ends:

```
ok   §1's sketch      7 properties,  3 elements, 1 flags, 1 content, 0 forms
ok   knob-30         43 properties,  7 elements, 1 flags, 0 content, 3 forms
ok   swatches        10 properties,  4 elements, 0 flags, 1 content, 3 forms
ok   compressor      26 properties,  9 elements, 1 flags, 0 content, 2 forms
ok   showcase cell   26 properties,  6 elements, 0 flags, 1 content, 0 forms
ok   finish, twice    6 properties,  2 elements, 0 flags, 0 content, 0 forms
```

125 properties across all of them — five of which are a `content` — 33
elements, 3 flags, 10 keyword forms, and nothing the rule could not name. Not
one member failed to start with a name, which is the whole of §1's old fourth
row going away. The checker is 150 lines over `TokenStreamExt`, which is the
size of the thing being proposed.

One block above is deliberately *not* in that list: §2.4's short form, which
the checker rejects because it is a fifth member kind and this proposal has
four. That it fails is the evidence that it is future work rather than
something already allowed by accident.

A second pass reads `eat_number` on every property whose name is in §1's unit
table, both ways round — a length without `px` or `pct`, a scalar with any
unit, an angle without `deg` or `rad`. Every example above passes, and the pass
is not vacuous:

```
BAD  gap = 8            gap = <no unit> wants px
     grow = 1px         grow = <px> wants no unit
     key_azimuth = -25  key_azimuth = <no unit> wants deg
```

That check is worth keeping whatever happens to the syntax. It is the rule in
§1 written down once, against a table the language already has in `props.rs`.

---

## 3. What the lexer forces

Measured against 0.6.0. The first is the one that decides the staging.

### `<` and `>` are braces

```
input:   x = if model.gain < 0.5 { 1 } else { 0 }

errors: [(10..30, AngleOpen)]
x = if model . gain <AngleOpen closed=false>
```

The `<` opens a branch and swallows the rest of the document. There is no
gradual adoption: `.<` and `.>` land in the same commit as `:` → `=`, or
nothing parses. With them:

```
input:   x = if model.gain .< 0.5 { 1 } else { 0 }
         y = a and b or not c

x = if model . gain .< 0 . 5 <BraceOpen closed=true> else <BraceOpen closed=true>
y = a and b or not c
```

`&&` is an `Error` token and `||` is two `Pipe` sigils, so `and` and `or` come
in the same commit. `(|`, `{|`, `[|` and `<|` are earmuff-brace opens, so a `(`
written against a `|` is a bracket — worth knowing before someone writes a
closure-ish thing.

### Numbers keep their units

`parser_util::eat_number` on one property per line:

```
w       = 200px   neg=false digits="200" frac=None      suffix=Some("px")
gap     = 8px     neg=false digits="8"   frac=None      suffix=Some("px")
radius  = 1.5px   neg=false digits="1"   frac=Some("5") suffix=Some("px")
azimuth = -25deg  neg=true  digits="25"  frac=None      suffix=Some("deg")
low     = -36db   neg=true  digits="36"  frac=None      suffix=Some("db")
grow    = 1       neg=false digits="1"   frac=None      suffix=None
dim     = 0.4     neg=false digits="0"   frac=Some("4") suffix=None
half    = 50%     neg=false digits="50"  frac=None      suffix=None
```

Every unit the language has arrives in the field named for it, and a number
with none arrives with none — which is what makes §1's rule checkable in one
place rather than at each property. `1 . 5` — a number written with spaces — is
answered by `Number::complaint()`, in the words datalove uses, which is one
fewer dialect of the same complaint.

**This settles `%` against `pct`.** Look at the last line: `50%` comes back
with `suffix=None`, because `%` is `Sigil::Percent` and not letters written
onto the digits. It would need the colour's adjacency check, as its own case,
to mean anything. `50pct` arrives in the `suffix` field beside `px`, `deg` and
`db`, and costs the reader one character. Take `pct`.

### Colours are a pair, and adjacency is evidence

```
f = #3f3f3f    colour #3f3f3f glued=true
g = # 3f3f3f   colour #3f3f3f glued=false
```

`#` is `Sigil::Hash` and the digits are a `Word`; `glued_right()` says whether
they were written against each other. So `#3f3f3f` is a colour, `# 3f3f3f` can
be told it is not, and the `#rrggbb` every designer knows survives.

### The rest

| written | lexes as | consequence |
| --- | --- | --- |
| `matte_plastic` | `Word` `Sigil(Minus)` `Word` | **rename the material table to snake_case** |
| `0 .. 8` | `Sigil::DotDot` | ranges unchanged |
| `50%` | `Word` `Sigil::Percent` | lexes, but outside `eat_number`; `50pct` is a suffix like the rest — see above |
| `// …` | a `Comment` token | in the stream, not skipped; `split` drops it from groups |

---

## 4. The parser

`split_lines` at each brace level, then the members:

```rust
fn parse_members<'db>(
    db: &'db dyn bcts::Db,
    text: Text<'db>,
    tokens: impl IntoIterator<Item = TreeToken<'db>>,
) -> Vec<Member<'db>> {
    let groups = split::split_lines(db, tokens);

    // A `;` with nothing before it separates nothing.
    for written in split::stray_delimiters(&groups) {
        split::stray_delimiter_error(db, text, &written, "properties")
            .code("U010")
            .emit_parse();
    }

    split::nonempty_groups(groups)
        .into_iter()
        .flat_map(|line| split::split_commas(line, 1))
        .filter(|g| !g.is_empty())
        .map(|g| parse_member(db, text, g.tokens))
        .collect()
}

fn parse_member<'db>(db, text, line) -> Member<'db> {
    let mut s = Stream::new(db, line, text);

    // Every member starts with a name.
    let Some(name) = s.eat_name() else { … };

    if s.eat_sigil(Sigil::Equals) {
        return Member::Property { name, value: parse_value(&mut s) };
    }
    if let Some(inner) = s.eat_branch(Sigil::BraceOpen) {
        return Member::Element { name, members: parse_members(db, text, inner) };
    }
    if s.peek().is_none() {
        return Member::Flag { name };
    }
    …
}
```

`eat_name`, `eat_sigil`, `eat_branch`, `glued_right` and `eat_number` are
`TokenStreamExt`. `Stream` implements six methods — `db`, `peek`, `peek_next`,
`next`, `prev_end`, `source_text` — over a `Vec<TreeToken>`; datalove's two
parsers each have one worth copying.

Values keep our own precedence-climbing expression parser. bcts has no opinion
above the brace tree, which is why it is a fit where a document format is not.

## 5. Recovery, which is the reason to do this at all

An element left open mid-edit, two levels deep:

```
input:   column {
             gap = 10px

             stack {
                 finish = theme.bg_panel

errors: [(2..22, BraceOpen), (12..22, BraceOpen)]
column <BraceOpen closed=false>
  gap = 10px
  stack <BraceOpen closed=false>
    finish = theme . bg_panel
```

Both unclosed braces are recorded with spans, and **the tree is still there** —
`column` contains `gap` and `stack`, `stack` contains its finish. A stray `}`
is dropped and recorded in `removed_closes` the same way. A stray `;`:

```
input:   stack {
             gap = 10px;; radius = 4px
         }

STRAY `;` at 23..24
stack <BraceOpen closed=true>
  gap = 10px
  radius = 4px
```

Today the viewer keeps the last good frame, because a file is unbalanced for as
long as someone is typing a block and our parser has nothing to hand back. This
is the capability we do not have and cannot cheaply build — and §6 is what it
is for.

## 6. Drawing what was understood

The first draft left this open and the second draft is deciding it: **draw the
partial document.** A frame that is missing a property is a better answer than
a frame from thirty seconds ago, and the language already works this way
wherever it has bothered to.

### It is already the policy, in three places

`opt_albedo` pulls an impossible colour back to the ceiling and reports it;
`opt_material` shades a misspelled name as though none were given and reports
that; a palette entry out of range is repaired where it is written. Three call
sites, and two tests that exist to pin the behaviour —
`a_repaired_albedo_still_paints_the_element` and
`a_misspelled_material_shades_as_though_none_were_asked_for`.

Against those three: **113 `return Err` and `?` exits** across `build.rs`,
`props.rs` and `doc.rs`, every one of which costs the whole picture. A
misspelled material keeps drawing and a misspelled *property* does not, and
nothing about the two mistakes justifies the difference.

### A diagnostic has a scope

Not a severity — a scope. What it costs is what it damaged:

| damage | scope | what is drawn |
| --- | --- | --- |
| a colour out of range, a name that matches no material | **value** | the repaired value; the element is whole |
| a property whose value is the wrong kind, or a name no element has | **property** | the element without it, at its default |
| an element with no name, a `path` with no `d`, an unknown element | **element** | its siblings; the subtree is gone |
| the file will not read, there is no `scene` | **frame** | the last good picture, as today |

Only the last row loses the frame, and it is the row that has nothing to draw.

### The shape in §1 is what makes this cheap

A member is a line. A line that does not parse is one member, and the next line
is where parsing resumes — the separator is also the resynchronisation point,
which is the thing hand-written recovery normally has to guess at. Under a
comma-separated property run there is no such point: a bad property runs into
the next one and the parser has to decide how much to throw away.

So the three layers each recover at their own grain, and none of them invents
a rule for it:

- the **bracer** recovers braces, measured in §5: a half-typed element still
  yields its subtree, with the unclosed span recorded;
- **`split_lines`** recovers members: the bad line is dropped, the rest of the
  brace is read;
- the **property readers** recover values, which is what the three existing
  call sites already do.

### What the viewer does

`Document::scene` returns `Result<Scene, String>` today, so the host has one
bit and the last-good-frame path is its only move. It becomes a scene *and* a
list of diagnostics; `DocumentApp` keeps its fallback for the frame scope and
prints the rest, which it already does for warnings and already deduplicates so
a broken file reports once rather than sixty times a second.

**And a `--strict` flag, which is not optional.** If every local mistake
becomes a warning, the document tests stop catching anything: `error(src)` in
`tests/documents.rs` asserts on a `Result::Err` in dozens of places. Strict
turns the first diagnostic of any scope back into a failed frame. Tests and CI
run strict; the viewer does not. That way the suite keeps its teeth and the
person editing a file keeps their picture.

### What is deliberately not here

**A typechecker.** Each property still checks itself where it is read, with the
same dynamic `Value` it reads today — the change is that the check carries a
scope instead of a `?`. Punted, and worth naming so the boundary is clear: a
real overhaul would give each element a declared schema, check it once before
anything is built, and let types flow through expressions rather than through
one `match` per reader. §1's units rule is the first thing such a checker would
want, since `px`, `pct`, `deg`, `db` and "no unit" are five types the language
now writes down and still checks one property at a time.

Nothing in this section depends on that, and none of it is wasted by it: the
scopes are where the diagnostics get emitted either way.

### The honest risk

A document that draws wrongly and prints a warning is easier to ignore than one
that refuses to draw. That is the whole cost, and `--strict` is the whole
mitigation — plus the fact that a dropped property leaves an element at its
default, which is usually visible. Whether the viewer should *mark* the damaged
elements is a separate and cheap question: they are still in the tree, with
their ids, and the diagnostics carry spans.

## 7. What it costs

There is no migration path and none is wanted. The parser is thrown away, the
four documents are converted in bulk, and nothing reads the old syntax
afterwards — so the cost is one conversion rather than a sequence of them, and
the language does not have to hold two shapes at once at any point.

- **`lex.rs` and `parse.rs` are deleted** — 1130 lines — and a members-and-values
  parser over `TokenStreamExt` replaces them. `props.rs`, `build.rs` and
  `doc.rs` keep their shape and change where they read from.
- **The four documents are converted**, 1198 lines. Mechanically, mostly: `:`
  becomes `=`, every element gains a brace, every length gains a unit, every
  `text` gains `content = `. Worth a script for the first three and eyes on the
  result, since the indentation is what changes most.
- **Both language docs are rewritten**, ~1900 lines between them. The
  extraction harness runs every fenced block through the viewer, so this is
  checkable rather than hopeful — and this proposal's own examples are checked
  the same way (§2.6).
- **~60 document tests change their source strings**, and the `error(src)`
  helper becomes `--strict` (§6).
- **salsa 0.28 enters the graph**, with a `Database` the document front end
  holds. `fairlightui-core` is untouched; this is all `fairlightui-lang`.
- **Diagnostics change hands.** Ours render carets from byte offsets and carry
  the `did_you_mean` and `available:` notes the tests assert on; bcts's
  `Diagnostic` carries labels, notes, helps and suggestions, so those survive
  as notes.

What is *not* a cost, because there is no back-compat: no dual parsing, no
deprecation window, no flag to select a syntax, and no period during which a
document means two things.

## 8. Staging

Two landings, and the split is not about caution — it is that the first one is
Rust-side and would otherwise be noise inside the second.

1. **Rename the materials to snake_case**, and `button`'s `text:` to `label:`.
   Touches `fairlightui-widgets`'s table, the four documents, and every doc
   that names a material. No syntax change; the current parser still runs.

2. **Replace the front end.** bcts in, `lex.rs` and `parse.rs` out, the shape
   in §1, units required (§1), scopes and `--strict` (§6), the four documents
   and both language docs converted. One landing, because every part of it
   invalidates the same tests and there is no value in a tree that parses half
   of a syntax.

   Within it the order of work is: parser and member shape → the property
   readers, which is where units and scopes live → the documents → the docs.
   The document tests are the harness for the middle two, and they are
   converted first so there is something to run against.

Nothing in either step is waiting on a decision. §2.4's — whether the braces
are worth what they cost at nine levels of nesting — is made: they are, and
the depth is a modularity problem to be solved by modularity.

> **Both landed.** Step one is `abd214c`; step two is the commit after it,
> with one thing held back: **§6's scopes and `--strict` are not built**. A
> document that fails to parse or to evaluate is still refused whole, as it
> was, rather than drawn as far as it was understood. The brace matcher
> recovers and hands over the partial tree — that half is there — but nothing
> above it reads one, and the `error(src)` helper in `tests/documents.rs` is
> unchanged. §6 is the next piece of this proposal to build, and it is
> independent of everything else in it.
>
> Since built, except at parse time: see the note at the top.
>
> The four documents render pixel-for-pixel identical, all five showcase pages
> included. `showcase.fui` went from 943 lines to 1423, which is the brace cost
> §2.4 priced and accepted.

## 9. Still open

Three questions, and none of them blocks §8. Deliberately *not* in this list:
the typechecker (§6), components in their own files and the short element form
(§2.4) — those are named, sized and postponed rather than undecided.

- **Whether the viewer should mark damaged elements**, now that §6 decides to
  draw them. A dropped property leaves an element at its default, which is
  usually visible and sometimes not — `gap` going to zero reads, `dim` going to
  one does not. The elements are in the tree with their ids and the diagnostics
  carry spans, so a tint or an outline costs little; whether it helps or turns
  every edit into a light show is a question for someone looking at it.
  *Answered by §5.2 of `proposal-static-check.md`:* an element that could not
  be built is drawn as a dark red recess, and a dropped property is not marked.
- **Whether datalove eventually wants a UI layer**, in which case the element
  form in §1 is the part worth getting right, because it is the one thing here
  that datalit has no construct for.
- **Whether a document's modules are datalove's modules.** §2.4 postpones
  components to their own files and notes that bcts's `module_graph` is already
  there. If `.fui` files become modules in that graph, they are the same kind
  of thing as a `.dfm`, and whatever import syntax datalove settles on is the
  one to take rather than to invent. *Answered, for now, the other way:*
  components are `use "file.fui" as name`, and `fairlightui-lang` loads the
  graph itself; see `proposal-components.md`.
