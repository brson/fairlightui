# A check pass, and a document that draws anyway

> **Built**, in the five landings §8 stages: `schema.rs`, `check.rs` and the
> recovery in `props.rs` and `doc.rs`, over `diag.rs` on `bct::diagnostic`.
> What it turned out to be is in `fairlightui-progress.md` under "The property
> table was written down, and then it could be checked". Three things this
> document got wrong or left out, recorded here rather than edited away:
> **`--strict` is not a flag** -- it is `Document::parse_strict` and
> `Document::open_strict`, which the tests call and which nothing in the viewer
> can ask for; the rig and material tables were left out of landing two and
> had drifted by the time a review found them (§8); and the property-scope
> marking §5.2 puts behind a flag was not built, so a dropped property is
> marked by its warning and nothing else. Element scope's placeholder is as
> §5.2 describes it. The pass is one `check.rs`, now about 1300 lines rather
> than §8's 600. §10's questions are still open.

Two changes that only make sense together:

1. **One pass that checks what can be checked without running the document**,
   in one place, against one declared schema — rather than thirty getters each
   discovering their own property's type at the moment they read it.
2. **Most failures become warnings that recover**, by dropping to the schema's
   declared default, with `--strict` turning them back into errors so the test
   suite keeps its teeth.

§6 of `botdocs/proposal-datalove-syntax.md` designed the second half and
deliberately punted the first, naming exactly what it would need: "a declared
schema, check it once before anything is built, and let types flow through
expressions rather than through one `match` per reader." Neither half was built
when this was written. This proposal is both, because the schema is what gives
a recovering property something to recover *to*.

---

## 1. What is wrong now

Types are checked at the moment a value is read and nowhere else. A property's
type is not written down anywhere; it is implied by which getter `build.rs`
happens to call:

```rust
s.gap = p.len_or("gap", 0.0)?;        // `gap` is a length defaulting to 0px
s.grow = p.f32_or("grow", 0.0)?;      // `grow` is a bare number defaulting to 0
```

That is the only declaration there is. Four consequences, each verified against
the tree as it stands.

### 1.1 A branch nobody took is never checked

```fui
model { page = 0 }
scene {
    size = (10px, 10px)
    if model.page == 1 { stack { w = nonsense_here; radius = 4 } }
}
```

Loads clean and draws. `nonsense_here` names nothing and `radius = 4` is a bare
number in a length position, which is an error the moment the page is turned to
— and only then. The same holds for a `for` body over a list that happens to be
empty. `showcase.fui` has five pages behind one `if`, which is why
`every_page_of_the_showcase_fits_the_size_it_declares` has to click through all
five: there is no other way to find out whether page four parses.

### 1.2 Mixed units are silently wrong

```fui
stack { w = 10px + 5deg; h = 20px }
```

Draws twenty pixels wide by fifteen. `env.rs` takes the unit from whichever
operand had one, so an angle added to a length yields a length and the `deg` is
thrown away without a word. `50pct + 10px` is the same: `60pct`, which is not a
quantity that exists. Confirmed by rendering `w = 10px + 5deg` and `w = 15px`
and comparing — zero differing pixels.

> **As built.** The pass found a live instance of this in `showcase.fui`:
> `sin(t * 1.1rad + 0.4)`, five times over, adding a bare number to an angle
> for a meter's phase offset. It drew correctly, because the runtime takes
> whichever unit is there and that one was radians — which is to say the
> document was right by accident and did not say what it meant. Written
> `0.4rad` it is the same picture and now says so.

Units are the language's sharpest type, since §1 of the syntax proposal made
every unit written. They are also the only one nothing checks across an
operator.

### 1.3 An unread property reads as a property that does not exist

`radius` is in `COMMON`, so every element has it — but `corners()` is only
called when the element paints:

```
knob-30.fui:56:30: error: `stack` has no property `radius`
```

That is the message for a `stack` with a `radius` and no `finish`. The property
exists; nothing read it; `unused()` concluded it was unknown. The check is
"which names did no getter touch", which is the wrong question whenever a
getter is behind an `if`.

### 1.4 The same table is written out four times

The property vocabulary lives in four places that have to agree by hand:

| where | what |
| --- | --- |
| `build.rs` `COMMON` + per-element `OWN` | 36 + 38 names, for `unused()` only |
| `build.rs` call sites | the type and the default, one `p.len_or(...)` each |
| `props.rs` | 23 getters, each a `match` over `Value` |
| `doc.rs` `rig()` and `prepare()` | the 12 rig fields and 5 material fields, with their own `num`/`degrees`/`pixels` helpers |

`doc.rs:262` re-implements `opt_f32`, `opt_angle` and `opt_len` as three
closures because the rig is not an element and does not have a `Props`. They
have drifted already: the rig says "`ao_radius` is a length, as `2px`" and
`props.rs` says "`ao_radius` is a length, and this is a bare number".

One more asymmetry, found while writing this: `theme.bg_panel.material` is an
error — `Value::field` answers to `albedo` and `emission` but not `material` —
while `finish = { material = ... }` accepts one. Nothing declares the shape of
a finish in one place either.

---

## 2. The one place: a schema

A table, in a new `schema.rs`, declaring for every property what it is called,
what it accepts, whether it is required, and what it falls back to.

```rust
pub struct PropSpec {
    pub name: &'static str,
    pub want: Want,
    pub default: Default_,
}

pub struct ElementSpec {
    pub name: &'static str,
    pub own: &'static [PropSpec],
    /// Named in the element's own error, e.g. `path` wants a fill or a stroke.
    pub needs: &'static [Requirement],
}
```

Written out, the shape of it:

```rust
pub const COMMON: &[PropSpec] = &[
    prop("w",         Want::Dim,      Default_::Inherit),
    prop("gap",       Want::Length,   Default_::Len(0.0)),
    prop("grow",      Want::Ratio,    Default_::Num(0.0)),
    prop("padding",   Want::Edges,    Default_::Edges(Edges::ZERO)),
    prop("align",     Want::OneOf(ALIGNS), Default_::Name("stretch")),
    prop("profile",   Want::Profile,  Default_::Name("flat")),
    prop("finish",    Want::Finish,   Default_::None),
    prop("clip",      Want::Bool,     Default_::Bool(false)),
    // ... 36 of them
];

pub const KNOB: ElementSpec = ElementSpec {
    name: "knob",
    own: &[
        prop("id",     Want::Ident,  Default_::Required),
        prop("label",  Want::Str,    Default_::Str("")),
        prop("accent", Want::Finish, Default_::ThemeAccent),
        prop("value",  Want::Ratio,  Default_::FromBinding),
        prop("size",   Want::Length, Default_::Len(100.0)),
        prop("range",  Want::Range,  Default_::Range(0.0, 1.0)),
    ],
    needs: &[],
};
```

`lighting`, `materials` and the fields of a finish are `ElementSpec`s too, with
no children. That is what collapses `doc.rs`'s two hand-written tables.

**The schema is the source of truth, not a second copy of it.** The getters
stop choosing the type and start looking it up:

```rust
// today: the call site decides, and the schema does not exist
s.gap = p.len_or("gap", 0.0)?;

// after: the schema decides, and the call site asks for what it knows it gets
s.gap = p.length("gap");
```

`p.length` still returns `f32` and still cannot fail, because by the time
`build.rs` runs, the check pass has either confirmed the value or replaced it
with the declared default. That is the structural point: **the readers get
simpler, not duplicated**, and the 113 `?` exits in `build.rs`, `props.rs` and
`doc.rs` that §6 counted mostly stop existing.

### 2.1 Two vocabularies, and the judgment between them

A property does not want "a value of type T". It wants one of a small number
of *shapes*, several of which admit more than one type. That is `Want`:

```rust
pub enum Want {
    Ratio,                       // a bare number: grow, dim, weight, place_x
    Length,                      // px only
    Dim,                         // px or pct
    Angle,                       // deg or rad
    Decibels,
    Str, Bool, Ident, Colour, Finish, Range,
    Pair(&'static Want),         // size, at, pin_x
    Edges,                       // 1, 2 or 4 lengths
    OneOf(&'static [&'static str]),     // align, justify, cap, role
    Tagged(&'static [TagSpec]),  // profile: flat | dome | bevel(len) | groove(len)
    Travel,                      // vertical(len | own) | horizontal(...)
    List(&'static Want),
    Records(&'static [PropSpec]),// marks: [{ text = Str, at = Ratio }]
}
```

Fourteen shapes covering ninety-odd properties. `Want` is what the author is
told when they get it wrong, which is why it is spelled in the language's terms
(`Edges`, `Travel`) rather than the value representation's.

`Ty` is the other half — what an expression is known to be:

```rust
pub enum Ty {
    Num(UnitOf),          // UnitOf::Known(Unit) | UnitOf::Unknown
    Str, Bool, Colour, Finish, Range,
    List(Box<Ty>),
    Record(Vec<(String, Ty)>),
    Ident(String),        // a bare name that resolved to nothing
    Tagged(String, Vec<Ty>),
    /// Not decidable here. Never the subject of a diagnostic.
    Unknown,
}
```

`Ty::Unknown` is the load-bearing variant. **A checker that reports something
it is not sure of is worse than no checker**, because the first false positive
on a document that draws correctly is the end of anyone reading its output.
Every rule is written so that `Unknown` on either side yields silence.

### 2.2 The pass is bidirectional, and it has to be

Two mutually recursive judgments, which is the shape `datalove-datalit` already
uses on a sibling data language (§9):

```rust
fn synth(env: &Env, e: &Expr) -> Ty;                        // infer
fn check(env: &Env, e: &Expr, w: &Want) -> Result<(), Diag>; // verify
```

`check` has a rule per expression shape that can only be understood in a
position, and falls back to synthesis for everything else — the standard
subsumption rule, and the thing that keeps it small:

```rust
// check, last arm
_ => satisfies(w, &synth(env, e)),
```

**This language cannot be checked by synthesis alone**, because four of its
constructs have no type until a property receives them:

- **A bare name.** `center`, `dome`, `own`, `matte_plastic`. Synthesis can say
  no more than `Ident("center")`. What decides whether that is a word is the
  `Want::OneOf` it lands in, and the message — "`align` is stretch, start,
  center or end" — is a checking message with nowhere else to live.
- **A tagged call.** `bevel(2px)`, `vertical(own)`, `linear(90deg)`. The tag
  set, the arity and each argument's own `Want` all come from the position.
- **A record literal in a paint position.** `{ albedo = #202020 }` synthesizes
  to `Record { albedo: Colour }`; the property wants a `Finish`. Under
  synthesis that needs a coercion relation `Record ≤ Finish`; under checking it
  is one rule that validates the field names against `albedo`/`emission`/
  `material` and checks each value against the field's own `Want`. "a finish
  has no `glow`" is already that message, written by hand today.
- **An empty list.** `data = []` has no element type until something asks.

And one construct where checking is not required but is much better:

```fui
stack { pin = 0px; finish = if model.on { theme.accent_input } else { #202020 } }
```

With `model.on` true this loads, draws, and says nothing. With it false:

```text
z.fui:4:33: error: `finish` takes a finish, and this is a bare colour
  |
4 |     stack { pin = 0px; finish = if model.on { … } else { #202020 } }
  |                                 ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
```

Two things are wrong with that and checking fixes both. It arrives when the
slot flips rather than at load — a synthesis-only pass would not help, since it
would join `Finish` and `Colour`, get nothing, and stay quiet. And the span is
the whole conditional, because the only thing that failed was a property reader
looking at one already-evaluated value. Pushing `Want::Finish` into both arms
refuses the second one *at* `#202020`, at load, whichever way the slot is
pointing. Every `check` rule that recurses buys that: **the error lands on the
sub-expression, not on the line.**

### 2.3 Where the errors are written

```rust
fn satisfies(w: &Want, t: &Ty) -> Result<(), Diag>
```

One function, and it is where every "is a length, and this is a bare number"
message now lives — once, instead of at each of twenty-three getters.

> **As built.** Landing two gave `Want` its other half: `Props::read` is a
> match on it, so `Want::Length` *means* the pixels-only reader rather than
> labelling a table beside one. `satisfies` is the same shape over a `Ty`
> instead of a `Value`, which is the reason it was worth insisting the want
> pick the reader rather than merely agree with it.

---

## 3. What the pass can know

The static environment is richer than it first looks, because the document
declares most of its own vocabulary.

| source | what is known |
| --- | --- |
| `model { x = 0.5 }` | `x: Num(None)` — the initialiser is a literal, so the slot's type is |
| `theme.bg_panel` | `Finish` — a closed table of ten |
| `palette { c = ... }` | inferred from the entry, which is an expression over the above |
| `let` | inferred in order, so a later one sees an earlier |
| `for x in xs` | the element type of `xs`, when `xs` is a literal list or a range |
| `for (i, x)` | `i: Num(None)` |
| `t` | `Num(None)` |
| `lerp(a, b, k)` | `Num(u)` where `u` is the first known non-`None` unit among the arguments — the rule `env.rs` already implements |
| `sin`, `cos`, `sqrt` | `Num(None)` regardless of input, and their argument must be an `Angle` for the first two |
| `if c { a } else { b }` | the join of the arms; `Unknown` if they disagree |
| `p.slot` | the field's type, when `p`'s type is a `Record` |
| `model[expr]` | the join of every model slot, or `Unknown` if they differ |

The interesting one is `for`. `compressor.fui` writes

```fui
let params = [
    { slot = "attack",  label = "ATK", unit = "ms", range = 0.01 .. 200 }
    { slot = "release", label = "REL", unit = "ms", range = 10   .. 2000 }
]

for (i, p) in params {
    slider { id = cfg[i]; bind = model[p.slot]; label = p.label; range = p.range }
}
```

The list is a literal of records with identical fields, so `p` is
`Record { slot: Str, label: Str, unit: Str, range: Range }` and every property
in the body is checkable without running the loop once. A table with one row's
`range` misspelled `rnage` is caught at load rather than at the row.

### 3.1 Units become real

With `Ty::Num(UnitOf)` flowing through `Binary`, the rule stops being "take the
first unit that is not `None`" and becomes a check:

| | today | with the pass |
| --- | --- | --- |
| `10px * 1.28` | `12.8px` | `12.8px` |
| `10px + 5px` | `15px` | `15px` |
| `10px + 5deg` | `15px`, silently | refused: a length and an angle |
| `50pct + 10px` | `60pct`, silently | refused: two lengths in different units |
| `10px * 2px` | `20px` | refused: a length times a length is an area |
| `model.x * 300deg` | `Num(deg)` | `Num(deg)` |

Multiplication and division keep the asymmetric rule — a quantity times a bare
number is that quantity — because that is what `size * 1.28` and
`(i + 1) / 4` mean and both are in the checked-in documents.

`pct` and `px` are worth a word: they are both lengths and they cannot be
added, because a percentage is of a parent box the expression has no access to.
Refusing the sum is the honest answer; today's answer is a number in the wrong
unit.

---

## 4. What it cannot know, and what stays dynamic

The pass is strictly additive. The runtime readers stay, thinner, because these
are not decidable at load:

- **A list's length**, when the list is computed. `padding` takes one, two or
  four lengths; `padding = model.pads` is a `List(Num(px))` of unknown length.
- **A name's membership**, when the name is computed. `for m in materials` over
  a list of strings gives `material = m` a perfectly good `Str`, and whether
  each string is in the material table is a runtime question. This is already a
  warning that recovers, and stays one.
- **A colour's magnitude.** The 0.9 albedo ceiling on a computed colour. Also
  already a warning that recovers.
- **Whether an `id` is unique**, across a `for` whose length is unknown.
- **Arithmetic that is fine until it is not** — `key_intensity = model.x * -1`
  is `Num(None)` whatever `model.x` holds, and negative only sometimes. §3.5 of
  the language doc already names this case.

So the shape is two layers, and the division is principled rather than
pragmatic: **the static pass owns shape, the runtime owns magnitude and
membership.**

---

## 5. Recovery

§6 of the syntax proposal established the scopes. They survive unchanged, and
the schema is what makes the second row implementable:

| damage | scope | what is drawn |
| --- | --- | --- |
| a colour out of range, a name matching no material | value | the repaired value; the element is whole |
| a property whose value is the wrong shape, or a name no element has | **property** | the element without it, **at the schema's default** |
| a missing required property, an unknown element | element | its siblings; the subtree is gone |
| the file will not read, there is no `scene` | frame | the last good picture, as today |

### 5.1 The replacement value is the declared default

This is the question the user asked and the schema answers it: when
`radius = 4` is refused, the element is built with `Default_::Len(0.0)` — the
same value it would have had if the property were absent. Nothing invents a
number, and nothing needs a second table of fallbacks, because the defaults are
already in the schema for the absent case.

Three defaults are not constants and the schema says so rather than hiding it:
`Default_::Inherit` (a `Dim` the layout decides), `Default_::FromBinding` (a
control's `value`, which comes from its `bind` when unwritten), and
`Default_::Required` (there is no default; the damage is element-scope).

### 5.2 Marking the damage

§6 left this open, and the answer turned out to depend on the scope.

For **property** scope, marking should be behind a flag and off: a box that
lost its `radius` is still a box, a document under edit is damaged somewhere
most of the time, and a permanently magenta screen is ignored as thoroughly as
a warning is.

For **element** scope the argument inverts and marking is the default. An
element that could not be built is *not there*, and nothing else on screen says
so — the hole is the only evidence. So the placeholder is drawn as what it is,
a recess in a red dark enough to be a surface that could exist, which is the
same rule §9's error overlay is held to: the reporter obeys the language it
reports on.

### 5.3 `--strict`

Strict turns every diagnostic of any scope back into a failed load. Three notes
on what changes from §6's sketch:

- **It fails at load with all of them, not at the first.** A static pass has no
  reason to stop early, so a document with five mistakes reports five. Today
  `Document::parse` returns `Result<_, String>` and the viewer prints one, then
  another on the next save.
- **Tests run strict.** `tests/documents.rs` uses `error(src)` fifteen times,
  `warnings(src)` thirteen and `Document::parse` nineteen; the first becomes
  `parse_strict` and the second stays lax, which is the split those helpers
  already draw.
- **The viewer runs lax**, which is the point of the whole exercise.

---

## 6. What the diagnostics look like

The messages are the ones that exist, moved. What is new is that they arrive at
load, all at once, and say what was drawn instead:

```text
showcase.fui:517:83: warning: `radius` is a length, and this is a bare number
    |
517 |         size = (44px, 44px); radius = s.r
    |                                       ^^^
    = note: write the unit: `radius = 5px`
    = note: drawing this `stack` with no radius, which is the default
    = note: `s.r` is a bare number, from `{ p = flat, e = 3px, r = 5 }` at line 515
```

The third note is the one a per-property reader cannot produce: the pass knows
where the type came from, because it inferred it through the `for` and the
record. That is the ordinary payoff of inference over a reader and it is worth
more than the error itself.

The unit case:

```text
panel.fui:12:14: warning: `w` is a length, and this adds an angle to one
   |
12 |     w = 10px + 5deg
   |         ^^^^^^^^^^^
   = note: `10px` is a length and `5deg` is an angle
   = note: drawing this `stack` with no width, which the layout decides
```

And the branch nobody took:

```text
showcase.fui:341:22: warning: `nonsense_here` is not a name in scope
    |
341 |     if model.page == 1 { stack { w = nonsense_here } }
    |                                      ^^^^^^^^^^^^^
    = note: this is inside `if model.page == 1`, which is false at load
```

That last note matters: a warning about a branch the author cannot see is
confusing unless it says why they cannot see it.

---

## 7. What it costs

- **`schema.rs`, ~250 lines**, of which ~95 are the declarations themselves:
  36 common, 38 element-own, 12 rig, 5 material, 3 finish. Mostly transcription
  from the `OWN` lists and the `p.x_or(...)` call sites that already encode it.
- **`check.rs` and `synth.rs`, ~600 lines**: the two judgments over `ExprKind`
  (12 variants), the static environment, the walk over `Item`, and
  `satisfies`. Bidirectionality is about a hundred lines more than
  synthesize-and-compare would have been, and §2.2 is why it is worth them.
- **`diag.rs` goes**, −259 lines, replaced by `bct::diagnostic` and
  `bct::render` — no new dependency, since ariadne is already in the graph
  under `bcts` (§9.1). Thirty lines of Levenshtein move down into `bcts`.
- **`props.rs` shrinks.** Twenty-three getters become a handful of accessors
  over an already-checked bag. Net negative, probably −200.
- **`build.rs` loses most of its `?`.** The `unused()` call in each of the
  fourteen constructors goes, replaced by one schema-driven check.
- **`doc.rs` loses `rig()`'s three closures and `prepare()`'s material match**,
  both becoming `ElementSpec`s.
- **`tests/documents.rs`**: fifteen `error(src)` call sites become strict, and
  every assertion on rendered text is rewritten once for the new renderer.
- **Nothing in `fairlightui-core` moves.** This is all `fairlightui-lang`.

Net roughly +400 lines against a crate of 4400, and one new module in the
dependency order `parse → check → build`.

### The honest risks

**A false positive ends the feature.** The mitigation is `Ty::Unknown`
short-circuiting every rule, plus an acceptance test that is not negotiable:
the four checked-in documents produce zero diagnostics, and the showcase still
renders pixel-for-pixel on all five pages.

**A schema drifts from the readers if both survive.** The mitigation is that
they must not both survive — if `build.rs` keeps calling `len_or("gap", 0.0)`
alongside a schema entry for `gap`, there are two truths again within a month.
The refactor of the getters is not optional garnish; it is the reason to do
this at all. A test that walks every `ElementSpec` and asserts each property is
read by its declared want would pin it, and is cheap.

**Inference over `for` can be wrong about heterogeneous tables.** A list whose
records differ in shape must join to `Unknown` rather than to the first row's
type. Worth a test per row of the join table.

---

## 8. Staging

Five landings, each useful alone, and landings 1 and 2 have no behaviour change at
all — which is what makes this safe to do incrementally rather than as one
1000-line commit.

0. **Adopt `bct::diagnostic` and `bct::render`.** *Done.* Independent of
   everything below and useful on its own: `Diag` carries labelled spans and
   separates notes from helps, `did_you_mean` is `bct::suggest`'s, and the
   drawing is `bct::render`'s. Two bugs in it fell out -- §9.1.

1. **`schema.rs`, declared and asserted, nothing reading it.** *Done.* A test walks
   every element and checks the schema's names against `COMMON`/`OWN` and the
   defaults against the `unwrap_or` at each call site. Pure addition; the
   document tests do not move.

2. **Drive the readers from the schema.** *Done.* `props.rs` looks the want up
   instead of being told it; `doc.rs`'s rig and material tables become
   `ElementSpec`s. Behaviour identical, diagnostics identical, four documents
   pixel-identical. This is where the drift risk is closed, before anything
   depends on the schema being right.

   > The rig and the material table were the half of this that did not land
   > when the rest did, and were found by a review rather than noticed. They
   > have their own vocabulary and types from the schema now and recover like
   > everything else, and the drift the delay cost -- `key_intensity` declared
   > `1.0509` against `Lighting::STUDIO`'s `1.0509038` -- is pinned by a test
   > that holds every one of the twelve to it.

3. **The pass, reporting only.** *Done,* as one `check.rs` rather than two
   files -- this crate is flat and the split datalit wants at 1780 lines is
   not worth it at 600. It runs after parse and files what it finds as
   warnings; nothing recovers and nothing is dropped, so a document that
   loaded yesterday loads today. The bar was zero diagnostics on the four
   documents and one each on §1's cases; it found a fifth thing on the way,
   which is in §1.2's family and was in `showcase.fui`.

4. **Recovery and `--strict`.** *Done, all four scopes.* A property that will
   not read is dropped to the schema's default and reported; a name no element
   has is the same; an element that cannot be built at all is drawn as a
   placeholder in its own box; and `Document::parse_strict` refuses all of it
   and reports every one at once. §6 of the syntax proposal is discharged.

   Element scope turned out not to need the builder to unwind anything. The
   problem was that a container fails *after* attaching its node, and the fix
   is that it no longer can: every item recovers on its own, so the `kids`
   closure always succeeds. A placeholder is then just a different node to
   attach, built from the properties that did read so it stands in the box the
   element would have had -- which is better than dropping, since the siblings
   do not shuffle on every keystroke.

Between 3 and 4 the pass is already worth having: it is a linter, and a linter
that finds `10px + 5deg` pays for itself the first time.

---

## 9. Datalove's two typecheckers, and what to take from them

`brson/datalove` has two, and they are worth different things.

`datalove-datafun-tycheck` is 6900 lines for a *programming* language:
functions, statements, modules, type parameters, ownership. Its type system has
no overlap with a document language's beyond the primitives.

`datalove-datalit/src/tycheck` is 1780 lines for a **data** language, which is
what `.fui` is, and it is the one to read. Its module list is the design:

```
api.rs  check.rs  context.rs  synthesize.rs  types.rs
```

and its own doc comment states the reason: "The typechecker uses bidirectional
typing: it can either synthesize a type from an expression or check an
expression against an expected type."

### 9.1 What to share: the diagnostics, and they are already paid for

`diag.rs` is 259 lines and a strict subset of `bct::diagnostic`:

| | `fairlightui-lang::diag` | `bct::diagnostic` |
| --- | --- | --- |
| severity | error, warning | error, warning |
| message | one | one, plus a code |
| spans | **one** | primary and secondary **labels, each with its own message** |
| notes | yes | notes and helps, separately |
| suggestions | no | `Suggestion`, with `insertion_suggestion` |
| collecting many | no | salsa accumulators, via `diagnostics!` |
| rendering | hand-rolled, 40 lines | ariadne, multi-source |
| `did_you_mean` | **yes**, Levenshtein | no |

The one that matters for this proposal is **secondary labels**. Every good
diagnostic the check pass can produce wants two spans:

```text
panel.fui:12:9: warning: `w` is a length, and this adds an angle to one
   |
12 |     w = 10px + 5deg
   |         ----   ^^^^ an angle
   |         |
   |         a length
```

`Diag` cannot say that; `bct::diagnostic` can. And the second one that matters
is collecting many: §5.3's "fails at load with all of them, not at the first"
wants an accumulator, which `diagnostics!` writes.

**The cost is zero new dependencies.** `ariadne 0.4.1` is already in
`fairlightui`'s graph -- `cargo tree -p fairlightui-lang` shows it under `bcts`,
which has depended on it since 0.6.0. The crate is compiled today and nothing
in the tree calls it.

> **As built.** Landing zero is done, and the renderer went with the rest.
> `Diag` is `bct::diagnostic`'s shape without a database -- every complaint is
> raised deep in a property reader that has a span and a string and no salsa
> handle, about a hundred and fifty such places, so a `Diag` is built from
> spans and `Diag::render` is the one place that needs a database, which it
> makes and drops. `did_you_mean` is `bct::suggest::closest`. The drawing is
> `bct::render`.
>
> I nearly kept a private renderer over the frame's shape -- `,-[file:line:col]`
> is not what an editor jumps to -- and that argument does not survive the
> observation that an editor integration reads the structure and not the text.
> The spans and the messages are the interface; the rendering is for a person
> at a terminal, which is far too small a thing to fork over.
>
> Adopting it found two silent holes in `bct::render`, both now fixed there:
>
> - **A label with no message was not drawn at all** -- no underline, the
>   source line quoted and left unmarked. ariadne renders a label only if it
>   has a message, so `primary_span` and `secondary_span` had been no-ops since
>   they were written. That is *most* diagnostics in a document language, where
>   the headline has already said it.
> - **Every note but the last was dropped**, and every help but the last.
>   `Diagnostic` holds a `Vec` of each; ariadne's report holds one of each and
>   `with_note` sets rather than appends. The out-of-range-albedo warning
>   explains itself in three notes and was printing the third.
>
> Neither would have been found by datalove, which supplies a message on every
> label and rarely more than one note. That is the argument for sharing stated
> better than the sharing itself: a second user is a second set of eyes on the
> same code, and a private renderer would have left both bugs in place for the
> language that does hit them.

### 9.2 What to copy but not share: the skeleton

The five-module split above, verbatim, including the file names, so that
someone who has read one recognises the other. Specifically worth copying:

- **`Context` owns the errors and looks spans up on demand.** Datalit's
  `TypeContext` holds `db`, `source` and `errors: Vec<TypeError>`, and
  `get_span` consults a separate span table rather than the AST carrying
  spans. fairlightui's AST already carries spans, so this is simpler here —
  but the "errors live in the context, not in the return type" part is the
  bit worth taking, and it is what makes recovery expressible at all.
- **The API takes an optional expected type.** `type_check_with_expected(db,
  expr, resolved, Option<Type>)` is one entry point that picks checking or
  synthesis. fairlightui's equivalent is `check_document`, with every property
  entering in checking mode because every property has a `Want`.
- **Rules are commented with their names.** `// Rule: Syn-List`,
  `// Rule: Check-Some`. That is how the file stays readable at 400 lines of
  `match`, and it costs nothing.

### 9.3 What not to share: the type representations

Datalit's `Type` has twenty-five variants — `U8` through `I64`, `Index`,
`Offset`, `F32`, `F64`, `Int`, `Tensor`, `Table`, `Map`, `Set`, `Option`,
`Result`, `Atom`, `Term`, `Enum`, `Data`, `Error`. `.fui` has none of those
and needs three things datalit does not have: a unit on every number, a
`Colour`/`Finish` distinction, and `Tagged`. The intersection is `Bool`,
`String`, `List` and `AnonStruct`≈`Record` — four variants, none of which
carries any logic worth extracting.

A generic `bct::tycheck` offering a `Context` trait and a bidirectional driver
would be about forty lines of trait and would make both languages read worse.
Not worth it. **The sharing here is a shape, a diagnostic layer, and thirty
lines of Levenshtein.**

### 9.4 Where fairlightui would lead rather than follow

**Recovery.** Neither datalove checker does what §5 asks for:

- **datalit does not recover at all.** `add_error` is called exactly twice, in
  `api.rs`, at the top; everything below is `?`. The first type error unwinds
  the whole expression tree, so a document with five mistakes reports one.
  There is no `Type::Unknown` and no poisoned value to carry on with.
- **datafun recovers at the statement boundary.** `check_statement(ctx, stmt)`
  returns `()` and the loop over a body calls it for every statement, so errors
  accumulate one per statement. Its `RecoveryHint` is a *suggestion* — "insert
  `@` here to widen" — not a continuation.

So datafun already establishes that the recovery granularity is a per-language
choice, and picks the statement. fairlightui's is finer — the property, which
is §5's middle row — and finer is available here because a property has a
declared default to fall back to and a statement does not.

If it works, datalit is where it would be wanted next: it is a data language,
and a data file with one bad field should not become no data file. That is the
same argument as "a frame missing a property beats a frame from thirty seconds
ago", one domain over.

---

## 10. Still open

- **Should the pass be a salsa query?** `bcts` brings salsa and the front end
  already holds a `Database`; datalit's `type_check` is `#[salsa::tracked]`.
  Per-frame the pass does not run at all, so incrementality buys nothing today
  — it would buy something for an editor checking on keystroke. Not a reason to
  do it now, a reason not to design against it, and adopting `bct::diagnostic`
  (§9.1) puts the accumulators in place either way.

- **Should `Want` know about `pct` resolution?** `w = 50pct` is a length whose
  pixels only layout knows. The pass treats `pct` and `px` as distinct units
  that both satisfy `Want::Dim` and neither satisfies `Want::Length` — which is
  what `opt_len` and `opt_dim` already do. Whether that distinction should have
  better names in the messages than "length" for both is a wording question I
  have not settled.

- **Should a literal `0` take the unit of its position?** Bidirectionality
  makes it possible — `check(Num(0, None), Want::Length)` could succeed, since
  zero is zero in any unit. §1 of the syntax proposal says every unit is
  written and I would keep it that way: `padding = 0` reading as `0px` is the
  bare-number rule creeping back in one literal at a time. Worth naming because
  the checker is where someone will be tempted.

- **How much should the pass say about a `Record` it cannot join?** A
  heterogeneous table is usually a mistake — a missing field in one row — and
  the pass will have noticed the exact field and row. Reporting it is tempting
  and is also how a checker starts generating noise about deliberately ragged
  data. Leaning toward a note only when a *use* of the joined type fails.

- **Does `theme.X.material` become legal?** It is an asymmetry today and the
  schema makes a finish's three fields explicit, at which point answering to
  all three is the obvious reading. Small, and not really part of this.
