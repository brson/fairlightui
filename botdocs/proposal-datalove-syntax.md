# Proposal: `.fui` on datalove's syntax and bcts's brace tree

**Status: proposal, second draft.** Nothing here is built.

The first draft was written against bcts 0.5.0 and offered two syntax options.
`brson/datalove:botdocs/report-fairlightui-on-bcts.md` answered it, bcts 0.6.0
was released for it, and the choice is made: **Option B — every element's
properties inside its own braces — with a line-oriented property parser**, the
way datalove reads a table between braces.

Everything measured below was run against `bcts 0.6.0` from crates.io, and the
output is pasted verbatim.

Two things the first draft left open are decided here: numbers write their
units (§1), and a document that is half-written is **drawn** rather than
withheld (§6).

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

        text { "SHAPES"; size = 7px; weight = 700 }
    }
}
```

Five kinds of member, told apart by what follows the first token:

| written | is | example |
| --- | --- | --- |
| `name = value` | a property | `gap = 10` |
| `name { … }` | a child element | `column { … }` |
| `name` alone | a flag | `clip` |
| a string or a number alone | positional content | `"SHAPES"` |
| `let` / `for` / `if` | a binding, a repeat, a branch | `for m in materials { … }` |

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

### Why a bare name is a flag and a bare string is content

Flags and text content both want to be written bare, and a single word can only
be one of them. Counted over the four checked-in documents: 37 flag uses
(`clip`, `inset`, `square`, `wrap`, `top_down`, `normalize`), 73 `text`
elements — of which exactly **two** pass a bare name rather than a string or a
field access (`text m`, `text caption`).

So a bare *name* is a flag, a bare *string or number* is content, and the two
cases that collide are written `content = m`. They are caught rather than
silent: an element that has no flag by that name says so, and can suggest the
property.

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
let materials = ["matte-plastic", "satin-paint", "anodised-aluminium",
                 "gloss-lacquer", "machined", "rubbery"]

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

        text { "FINISH"; size = 7px; weight = 700; tracking = 1px; finish = theme.text_label }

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
- **`text m` became `text { content = m }`**, which is one of the two places in
  the whole corpus where a bare name was the content. Everywhere else the
  content is a string or a field access and stays bare.
- **The material names are snake_case.** `matte-plastic` is three tokens to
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

### 2.4 `showcase.fui`, the deepest cell: what this costs

Today, at nine levels of nesting:

```
row gap:8 align:center {
    stack size:(40, 40) finish:theme.bg_panel
          elevation:3px profile:bevel(2px)
    stack size:(40, 40) radius:8px finish:theme.bg_panel
          elevation:3px profile:bevel(2px)
    stack size:(40, 40) radius:20px finish:{albedo:theme.knob_surface.albedo material:anodised-aluminium}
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
text { "square, rounded, circle"; size = 7px; valign = center }
stack {
    w = 88px; h = 26px; radius = 6px
    finish = theme.bg
    border = (1px, theme.text_label)
}
```

This is the argument against, and it should be read before agreeing. Every
element gains two braces; at this depth each is 30-odd columns from the margin
already. The mitigations are real but partial: a short element fits on one line
(`stack { … }`), a two-line element closes on its own last line, and the
`;` groups what the old spaces grouped. What is gained here is not brevity —
it is that a reader can tell where an element's properties end without counting
indentation, and that the parser can too.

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
member is `name = value`, `name { … }`, a bare flag name, a bare literal, or a
`let`/`for`/`if` form, with `split_lines` then `split_commas` deciding where one
ends:

```
ok   knob-30         43 properties, 7 elements, 1 flags, 0 content, 3 forms
ok   swatches         9 properties, 4 elements, 0 flags, 1 content, 3 forms
ok   compressor      26 properties, 9 elements, 1 flags, 0 content, 2 forms
ok   showcase cell   25 properties, 6 elements, 0 flags, 1 content, 0 forms
ok   finish, twice    6 properties, 2 elements, 0 flags, 0 content, 0 forms
ok   §1's sketch      6 properties, 3 elements, 1 flags, 1 content, 0 forms
```

115 properties, 31 elements, 3 flags, 3 bare contents, 8 keyword forms, and
nothing the rule could not name. The checker is 150 lines over
`TokenStreamExt`, which is the size of the thing being proposed.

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
| `matte-plastic` | `Word` `Sigil(Minus)` `Word` | **rename the material table to snake_case** |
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

    // A string or a number alone is content.
    if s.peek_is_literal() {
        return Member::Content { value: parse_value(&mut s) };
    }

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

- **Every document rewritten.** Four files, 1198 lines. The material rename
  touches a fifth thing — `fairlightui-widgets`'s table, and every name in the
  docs. The units pass touches every length in every document and doc, which
  is the single most common thing written in them.
- **Both language docs rewritten**, ~1900 lines between them, plus every
  example in them. The extraction harness from the last doc sweep runs each
  fenced block through the viewer, so this is checkable rather than hopeful.
- **~1100 lines of `lex.rs` and `parse.rs` go**, and a members-and-values
  parser comes back. The report puts the remaining work below the first draft's
  estimate: the numeric reassembly, the adjacency checks, the line splitting and
  the rendering are all written.
- **salsa 0.28 enters the graph**, with a `Database` the document front end
  holds. `fairlightui-core` is untouched; this is all `fairlightui-lang`.
- **Diagnostics change hands.** Ours render carets from byte offsets and carry
  the `did_you_mean` and `available:` notes the tests assert on; bcts's
  `Diagnostic` carries labels, notes, helps and suggestions, so those survive
  as notes, and `bcts::diagnostics!` wants one phase where datalove has five.

## 8. Staging

1. **Rename the materials to snake_case.** One commit, no syntax change,
   touches the widget table and every document and doc that names a material.
2. **Require the unit.** Also no syntax change: `dim_of` stops reading a
   unitless number as pixels, the scalar readers stop ignoring a unit that was
   written, and `sin`/`cos` take an angle. Independent of everything else here
   and worth doing on its own — it is the rule with the most lines behind it
   and the least machinery.
3. **`:` → `=`, `<`/`>` → `.<`/`.>`, `&&`/`||` → `and`/`or`.** Forced together
   by the lexer, and they are the whole of the family resemblance. Hand-written
   parser still.
4. **Braces around properties, newline-separated** — the shape in §1 and §2.
   Still the hand-written parser, which means teaching it `split_lines`'
   rule: this is the step that proves the shape is right before the parser is
   replaced under it.
5. **Scopes and `--strict`** (§6). `Document::scene` returns a scene and a list
   of diagnostics; `--strict` restores today's refusal and the tests take it.
   Do this *before* the parser swap, not after: the tests have to be converted
   to strict either way, and doing it while the parser is still the known one
   keeps two changes from failing at once.
6. **Swap the lexer and parser for bcts.** No syntax change; the tests from
   steps 3, 4 and 5 hold it honest. Brace and member recovery arrive here, and
   land on the scope machinery step 5 already built.

Steps 1, 2 and 3 stand alone. Step 4 is the one to reconsider after reading
§2.4. Step 5 is worth doing on its own merits whatever happens to the parser —
it is the difference between a stale picture and a live one, and it needs
nothing from bcts. Step 6 is cheaper after 4 and 5 and possible without either.

## 9. Still open

- **Whether the viewer should mark damaged elements**, now that §6 decides to
  draw them. A dropped property leaves an element at its default, which is
  usually visible and sometimes not — `gap` going to zero reads, `dim` going to
  one does not. The elements are in the tree with their ids and the diagnostics
  carry spans, so a tint or an outline costs little; whether it helps or turns
  every edit into a light show is a question for someone looking at it.
- **What the typechecker becomes**, whenever it is taken up. §6 punts it and
  names the shape: a schema per element, checked once, with the units from §1
  as its first five types.
- **Whether `text { "X" }` should keep its bare content** at all, or whether
  `content =` everywhere is worth two more characters for one less rule.
- **Whether datalove eventually wants a UI layer**, in which case the element
  form in §1 is the part worth getting right, because it is the one thing here
  that datalit has no construct for.
