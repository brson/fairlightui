# fairlightui — a declarative UI language (design sketch)

Not built. This is the thinking, written down so it can be argued with before
any of it is code.

The goal is a **faster loop for trying UI ideas**: edit a file, see the result,
no Rust compile. Everything below follows from that, and from two decisions
already made elsewhere that turn out to shrink this enormously.

---

## 1. The cheaper alternative, stated honestly first

The design doc's original plan was `libloading` hot reload of the Rust `view()`.
That keeps full expressiveness and needs no language at all. It is genuinely
cheaper and it should be said out loud before proposing a parser.

Reasons to want the language anyway:

- It is the thing that replaces `.slint`. Eventually something has to describe a
  UI without being a Rust crate.
- A dylib reload is a ~1s rebuild, not instant, and it drags the whole crate
  graph behind it.
- A document is inspectable, diffable and generatable. A `.so` is not.
- It can be edited by someone who does not build the toolkit.

But if the only goal were a fast loop, dylib reload would win. The language is
worth it because of the first reason.

---

## 2. Where it sits

```
compressor.fui  --parse-->  AST  --eval(model)-->  Tree
                                                     |
                                              layout::solve
                                                     v
                                               DisplayList  --> .flui --> pixels
```

`.fui` is source. `.flui` is the rendered artifact `--dump` already produces.
One is what you write, the other is what the renderer eats.

---

## 3. Why this is far smaller than Slint's language

Three things that language must do, which this one does not:

**No callbacks.** Intents mean a control declares an `id` and the application
decides what it means (§3.5 of the design doc). Slint needs callback
declarations, argument types, and generated Rust traits to implement. Here a
button is `button text:"MAIN" id:btn[0]` and nothing else. **No closure ever
enters the document**, which is the same property that keeps the display list
serializable.

**No reactivity.** Rebuild-per-frame means the document is simply re-evaluated
every frame. Slint needs a property dependency graph with change tracking and
invalidation. We need an interpreter that walks ~100 nodes. `examples/stages.rs`
says the build stage is 4% of a frame today; even a 10x slower interpreter
leaves it comfortable, and that bench is how we would check rather than assume.

**No two-way binding.** The model is the single writer. Bindings are *reads*.

Those three are a large fraction of what makes a UI language a compiler.

---

## 4. The payoff that makes a `.fui` file self-sufficient

Because intents address controls by **id**, a generic apply is

```rust
Action::SetValue { id, normalized } => model[id] = normalized,
Action::Activate { id }            => model[id] = 1.0,
```

So if the document also declares its own model:

```
model {
    input:  0.5
    attack: 0.12
    tab:    0
}
```

then **a `.fui` file is a complete, interactive UI with no Rust at all.** The
viewer loads it, drags work, buttons work. That is the experiment loop: one
file, one window, no build.

A real application replaces the generic apply with its own — mapping ids to
parameters, brackets to host gestures — and changes nothing about the document.

---

## 5. Syntax

### The choice

An off-the-shelf format (KDL, RON, TOML) costs no parser. KDL is the closest
fit, being a node tree with properties and children.

The argument against, and it is decisive: **expressions are the core of this
language**, and every general-purpose format makes them second-class — strings
you re-parse, with error offsets you must map back through the host format.
Roughly a third of the values in the compressor demo are expressions. Bad error
messages destroy exactly the loop this exists to create.

So: a small bespoke grammar. Small enough to judge:

```
document := item*
item     := element | control | model-block
element  := IDENT arg* prop* block?
prop     := IDENT ':' expr
block    := '{' item* '}'
control  := 'if' expr block ('else' block)?
          | 'for' pattern 'in' expr block
expr     := literal | path | call | unary | binary | '(' expr ')'
path     := IDENT ('.' IDENT | '[' expr ']')*
literal  := number | dimension | string | bool | color
dimension:= number ('px' | '%' | 'db')
color    := '#' hex
```

That is a day or two of recursive descent, and the error messages point at a
character in the file the user just typed.

### What it reads like

```
// compressor.fui
scene 840 x 408 {
    row w:840 h:340 gap:1 clip {

        panel w:200 {
            column pin:0 justify:center {
                knob {
                    id:     input
                    label:  "INPUT"
                    value:  model.input
                    accent: theme.accent_input
                    size:   100px
                    range:  -36db .. 36db
                }
            }
        }

        meters grow:1 {
            for m in [in, gr, out] {
                stereo_meter label:m.name accent:m.accent level:m.level
            }
        }

        panel w:200 {
            column padding:8 gap:4 justify:center {
                heading "RESPONSE" size:9px

                for p in params {
                    slider {
                        id:    p.id
                        label: p.label
                        unit:  p.unit
                        value: model[p.id]
                        range: p.min .. p.max
                    }
                }
            }
        }
    }

    row at:(6px, 300px) gap:4 {
        for (i, name) in ["MAIN", "CONFIG", "FX"] {
            button text:name id:btn[i] selected:(model.tab == i)
        }
    }
}
```

Note what is absent: no `callback`, no `<=>`, no property declarations, no
component signature. `selected:(model.tab == i)` is the entire mechanism by
which a tab looks pressed.

---

## 6. The four things it must express

| | example | notes |
| --- | --- | --- |
| **structure and layout** | `row gap:4 padding:8 justify:center` | maps 1:1 onto `Style`'s builder, which already has `stack/row/column/gap/padding/align/justify/grow/clip/pin/at/size` |
| **widgets** | `knob { ... }` | a registry of name -> Rust constructor taking a property bag |
| **appearance** | `albedo:#3f3f3f material:anodised elevation:2px profile:dome` | the authoring model from `fairlightui-authoring.md`, unchanged |
| **data** | `value: model.input` | reads only |

The appearance row matters: the language must not invent a second way to
describe colour. `Albedo::hex` refuses to compile outside 0.02–0.9; the
interpreter must produce the same error at parse time, with the same wording.
A language that quietly accepts what Rust rejects would fork the model.

---

## 7. Expressions: the minimum, and where scope creep lives

Needed: arithmetic, comparison, boolean, field and index access, ranges,
string interpolation, and a small fixed set of functions —
`lerp`, `clamp`, `format`, `db_to_norm`, `norm_to_db`.

**This is where it turns into a programming language if unwatched.** The line I
would draw: no user-defined functions, no loops other than `for..in` over a
literal or model list, no mutation. Anything wanting more belongs in Rust,
computed into the model before the document sees it.

---

## 8. What stays in Rust

The `Model` type and `apply` for real apps, DSP, parameter mapping and unit
formatting, custom widgets, and the theme constants the document refers to by
name. The document is a *view*, and it should be hard to put logic in it.

---

## 9. Deliberately deferred: user-defined components

Slint has them and eventually this will want them. Not first, because they turn
a document format into a language with scoping, parameters, defaults and
instantiation semantics.

`row`/`column`/`stack` plus `for` covers the whole compressor — the four config
sliders are a loop, not a component. Reuse *across screens* is what forces the
issue, and there is one screen.

---

## 10. Errors belong in the window

A parse or evaluation failure must render **in the window, over the last good
scene**, never panic and never blank. In an edit-see loop the error is a normal
state, not an exception, and a viewer that dies on a typo is unusable.

---

## 11. Milestones

| # | content | exit criterion |
| --- | --- | --- |
| L1 | Parser and AST, static values only, fixed widget registry. | The compressor renders from a `.fui` with every value a literal. |
| L2 | Expressions and `model` reads, plus a `model` block. | Values track the model. |
| L3 | `if` and `for`. | The four sliders are a loop; the tab row is a loop. |
| L4 | Generic apply by id. | A `.fui` alone is interactive: drags and clicks work with no Rust. |
| L5 | File watch, reload, errors rendered in-window. | Save the file, see the change, and a typo shows a message rather than a crash. |

L4 is the one that makes it worth having; L5 is the one that makes it pleasant.

---

## 12. Open questions

- **Bespoke grammar or KDL?** Recommended bespoke, for expression ergonomics
  and error quality. KDL would get L1 working in a day instead of three.
- **Is the model dynamic or typed?** Dynamic (`Value` tree) keeps the loop fast
  and needs no codegen. A typed binding to a Rust struct could come later as a
  derive, checked at load rather than compile.
- **Does the document declare the widget set, or is it fixed in Rust?** Fixed
  first. See §9.
- **One file or many?** No `import` until there is a second screen.
