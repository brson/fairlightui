# The `.fui` core calculus

A small formal account of what the check pass and the evaluator do, written
against the code rather than an ideal: each rule names the function it
mirrors, so the two can be held to each other. It is the first step towards
grounding the three loading modes in type theory, before any mechanization.

What it covers: expressions, the types the check pass gives them, the
positions properties put them in, bindings and their types, model slots and
how components share them, and the points where evaluation repairs rather
than fails. What it leaves out: layout, rendering, the material and lighting
model, and the inside of Rust controllers, which are the untyped side of the
boundary and appear only where they write.

## Where each part lives

| calculus | code |
| --- | --- |
| types `τ` | `check::Ty` |
| positions `ω` | `schema::Want` |
| synthesis `Γ ⊢ e ⇒ τ` | `check::synth` |
| checking `Γ ⊢ e ⇐ ω` | `check::check` |
| consistent subtyping `τ ≲ σ` | `check::fits` |
| acceptance `τ ▷ ω` | `check::satisfies` |
| the could-be rules | `check::could_be` |
| join `τ ⊔ σ` | `Ty::join` |
| widening `⌈τ⌉` | `Ty::widened` |
| a binding's type | `check::binding_type` |
| an instance's arguments | `check::instance` |
| values `v` | `value::Value` |
| evaluation `ρ ⊢ e ⇓ v` | `env::eval` |
| a position's reader `ω(v)` | `props::Props::read_declared` |
| a place and its default | `env::Slot` |
| the repair effect | `Pass::damaged`, `Props::recovered`, `Model::mistake` |
| a frame's inputs `I` | `env::Inputs` |

## Types

```
u ::= none | px | pct | deg | rad | ms | s | db      units
τ ::= num u | num ?                                   a number, its unit known or not
    | str | lit s                                     any string; the string s
    | word | ident n                                  any word; the word n
    | indexed                                         an id: cell[i], which is no word
    | bool | colour | finish | material | range
    | [τ]                                             a list of τ
    | { ℓ₁: τ₁, …, ℓₖ: τₖ }                           a record of exactly these fields
    | n(τ₁, …, τₖ)                                    a tagged call: bevel(2px)
    | τ₁ ∪ … ∪ τₖ                                     one of these (Either)
    | ?                                               not decidable here (Unknown)
```

Each type denotes a set of values `⟦τ⟧`. `⟦?⟧` is every value. `lit s` and
`ident n` are singletons, `str` and `word` the unions of all of them: these
are the set-theoretic types of Castagna and Frisch, and the singletons are
what lets `align = "center"` and `model[p.slot]` be checked. A record type is
a lower bound on fields (width subtyping); a list type is covariant, which is
sound because a list value is immutable.

`num ?` is a number whose unit the pass could not work out: a quantity is
one quantity, so it is not a union of units but a `?` confined to numbers.

`finish` denotes finishes built, `Value::Finish`, and never a record. A
record is written for one, `{ albedo = #3f3f3f }`, and is made one where it
is bound to a name typed `finish`: a theme role, a palette entry, or a prop
the pass types `finish`, written so or defaulted to one (`Module::finishes`,
`Pass::bind_document`). That is `{ … } ≲ finish` given a meaning as a
coercion, the usual elaboration of subtyping: the one place a value changes
form on its way into a type. So whatever is typed `finish` answers alike:
`.albedo` is `albedo`, `colour | gradient`, as written, which `*` scales
to an `albedo`, a gradient stop by stop; `.emission` a colour, black if
not written; `.material` its material; and `*`
scales its light. A record a `let` holds is a record until it lands where a
finish goes, so `t * 0.5` of one is refused.

`material` denotes references to material definitions, `Value::Material`.
A material's name is a binding, made where a file binds its materials
(`Module::materials`), so `material = lens` is a variable, resolved where it
is written, and a reference passed to a component is the caller's. A bare
name bound to nothing is `ident n`, which no material position takes: it is
certain, and said in the reader's words (`props::no_material`). A word is no
material either, and neither is a string (`props::material_string`), so the
`Material` position has no could-be rules.

## Positions

A position `ω` is what a property, a field or an argument takes: `Length`,
`Dim`, `OneOf(names)`, `Profile`, `Finish`, `Outline`, `Carve` and the rest
of `schema::Want`. A position is not a type. It denotes a set of values
`⟦ω⟧`, defined by its reader: `v ∈ ⟦ω⟧` exactly when `ω(v)` reads without a
diagnostic. `Profile`, for instance, is `{flat, dome} ∪ {dome(a), bevel(w),
groove(w), cylinder(…), edge(…)}` with each argument in its own position.

Keeping positions apart from types is what lets the reader be the
definition: there is one place that says what a `profile` is, and the check
pass is held to it rather than restating it.

## Relations

**Consistent subtyping**, `τ ≲ σ` (`fits`): an argument of type `τ` may be
given where `σ` was declared. `?` is consistent with everything on either
side, which is gradual typing's consistency (Siek and Taha); with it, the
rules are ordinary semantic subtyping:

```
? ≲ σ        τ ≲ ?
τ₁ ∪ … ∪ τₖ ≲ σ      if every τᵢ ≲ σ
τ ≲ σ₁ ∪ … ∪ σₖ      if some τ ≲ σᵢ
num u ≲ num u'       if u and u' are one quantity (deg, rad; ms, s)
num _ ≲ num ?        num ? ≲ num _
lit s ≲ str          str ≲ str          lit s ≲ lit s
ident n ≲ word       word ≲ word        ident n ≲ ident n
finish ≲ finish      { … } ≲ finish   (a coercion; see above)
material ≲ material
finish ≲ { ℓ: τ }    if every ℓ is albedo, emission or material
{ ℓᵢ: τᵢ } ≲ { ℓⱼ: σⱼ }   if every ℓⱼ is some ℓᵢ with τᵢ ≲ σⱼ
[τ] ≲ [σ]            if τ ≲ σ
n(…) ≲ n'(…)
```

The last rule is loose: two calls are consistent whatever their tags and
arguments. It has not mattered, since a call's own position checks it.

**Acceptance**, `τ ▷ ω` (`satisfies`): a value of type `τ` may land in
position `ω`. Every rule of acceptance is one of two kinds:

- **definite**: `⟦τ⟧ ⊆ ⟦ω⟧`, so every value of the type reads. `num px ▷
  Length`; `ident dome ▷ Profile`; `{ by: ident k, gap: num px } ▷ Carve`.
- **could-be**: `⟦τ⟧ ∩ ⟦ω⟧ ≠ ∅` but not `⊆`, so some values of the type read
  and others do not. These are the casts of a gradual system, left implicit.

The could-be rules, all of them as of `299f38e`:

| given | landing in | what reads |
| --- | --- | --- |
| `?` | anything | whatever the value is |
| `num ?` | a unit's position | a number in the unit |
| `word` | a setting, `Profile`, `Travel`, `Grain`, `Motion`, `Dim`, `Pair`, `Edge` | only some words |
| `str` | a setting | only some strings |
| `n(τ…)`, held in a `let` | `Profile`, `Travel`, `Grain`, `Motion` | the tag is checked; the arguments are not |
| `{ … }` | `Carve` | fields are checked; a missing `by` may be there |

`word ▷ Ident`, `str ▷ Ident`, `_ ▷ Slot` and `_ ▷ Payload` are not casts:
every value of those types reads there.

**Join**, `τ ⊔ σ` (`Ty::join`): the type of an `if` whose arms differ, or a
list whose elements do. Equal types join to themselves; a whole and a bare
number to a bare number; text to `str`; lists and same-field records
pointwise; a `num ?` with any number to `num ?`, and a `?` with anything to
`?`; and any other two, numbers of different units among them, to a union,
whose every member a position holds to its rule. It is an upper bound under
`≲`, not always the least one: `?` and `num ?` are where the pass gives up
precision.

**Widening**, `⌈τ⌉` (`Ty::widened`): what a binding that may change holds,
typed by what it starts as. `⌈lit s⌉ = str`, `⌈ident n⌉ = word`, a union of
words widens to `word`, and lists and records widen pointwise. This is
TypeScript's `let` against `const`.

## Bindings

```
let x = e          x : τ          where Γ ⊢ e ⇒ τ          (not widened: a let does not change)
prop x = e         x : ⌈τ⌉        where Γ ⊢ e ⇒ τ          (a caller may give another)
prop x: σ = e      x : σ          where e is held to σ     (against)
slot x = e         x : ⌈τ⌉, or σ if written                 (σ plain data)
```

A slot is shared with the host, which writes it and reads it back as it
wrote it, so its type is **plain data**: no part of it is `finish` or
`material`, which are the document's own (`check::slot_type`). Its default
is evaluated with nothing bound, so no other type can arise from it either.
A record in a slot is a record, and becomes a finish where it lands in one.

Every prop and slot is annotated: one that is not is a diagnostic (since
December 2026, [Declared types at the boundary](declared-types.md)), and is
meanwhile typed by its default, widened, so that an editing load can go on.
That recovery is gradual type *inference* (Siek and Vachharajani; Garcia
and Cimini), not gradual typing: an unannotated binding is not `?`, and the
language has no way to write `?`. The consequence is below, under the
gradual guarantee. A type variable, `value: T`, makes a parameter generic by
declaration; undeclared, genericity is still inferred, as the recovery of an
interface without types.

Generic props and slots, those only passed along, compared and
interpolated, are grouped by union-find (`check::generics`) and each group
held to one type at an instance: Standard ML's equality type variables,
without let-polymorphism.

## Places

A model slot is a reference. A **place** is a stored name and, when the
caller passed one element of a list, an index; with it goes the place's
**default**, what it reads as until something stores it:

```
place  p ::= (name, index?)
slot     ::= (p, default?, flow, held)
read(p)  = model(name)[index]   if stored
         = default[index]       otherwise
```

The default is the place's, not the slot's: the component's own default
for a slot the instance owns, and the caller's for one the caller passed
(`Slot::default`, since `3255580`); a slot of the file's model is stored when
it loads and has none. Reading a passed slot by the callee's default was a
bug, found by the totality property.

A slot argument's variance follows its flow, since a reference read is
covariant and one written is contravariant (Java's covariant arrays are the
standard counterexample):

| flow | the component | rule at the instance |
| --- | --- | --- |
| `in` | only reads | `caller ≲ declared` |
| `out` | only writes | `declared ≲ caller` |
| both | reads and writes | both |

At run time a write is held to the type of the place it lands in (`held`),
not the slot's, which a component's may be wider than.

## Evaluation and repair

Evaluation is `ρ ⊢ e ⇓ v` over an environment of bindings and the frame's
inputs `I = (model, t, viewport, host, pointer, scheme, theme)`; a frame is a
function of `I` and nothing else (`env::Inputs`). Where a value will not do,
evaluation does not get stuck: it performs the **repair effect**

```
repair(scope, diagnostic, substitute)
```

at one of a fixed set of points, each with its scope -- what it damaged --
and what stands in:

| scope | where | substitute |
| --- | --- | --- |
| value | a colour out of range; a material named that none in scope is | the repaired value; no material |
| field | a rig or material field that will not read | the field's default |
| property | a property whose value `ω(v)` will not read (`Props::recovered`) | absent: the schema's default |
| element | a required property missing; an unknown element; an expression that will not evaluate; a bound box with no `id` | a marked placeholder in its box |
| item | a `let`, `if` or `for` that will not evaluate; a duplicate `key` | no binding, neither arm, no repetitions; keyed by place |
| frame | no `scene`; a scene `size` or document `let` that will not evaluate | the last good frame |
| load | a file that will not parse; a `use` that cannot be read | the document does not open, or a reload keeps the old one |
| boundary | a host's or controller's write of the wrong type (`STORED`), to no slot or to an `in` slot (`DROPPED`); a controller that panics | stored; dropped; the controller stopped, and the document drawn without it |

A mode is a handler for the effect:

- **lenient** (`Mode::Lax`): say the diagnostic once, use the substitute.
- **strict** (`Mode::Strict`): refuse the load or the frame, or panic at the
  boundary.
- **complete** (`Mode::Complete`): strict, and the check pass refuses every
  `?` it cannot decide and every could-be rule.

This is the structure of Hazel's marked lambda calculus (Zhao et al.): a
total semantics in which errors are marked and evaluation continues around
them. A placeholder is a non-empty hole; a property at its default, a marked
expression.

## Theorems

Each is stated as the code is meant to satisfy it, with what tests it now
and what is open.

**T1, complete soundness.** If `D` loads completely, then for any inputs
reached from its initial ones by intents, the frame performs no repair
except one of the declared partial operations `P`: an index past a list's
end, a duplicate `key`, and the length of a list that reaches a pair, edges
or corners through a `let`. *Tested* by the soundness property in
`fairlightui-gen/tests/sound.rs`, over generated documents with mistakes made
on purpose: 20000 seeds hold. Its findings so far were each a could-be rule
complete mode did not refuse, or a semantics bug. *Open*: the generator
writes only some of the language, so the property is as strong as its
coverage. The could-be rules above are complete as far as `satisfies` and
`synth` go, both audited by probing each rule; `fits`, which holds an
instance's arguments, is not mode-aware. A record held by a prop typed
`finish` once answered as a record, so `f * 0.5` and `f.emission` loaded
completely and failed in the frame; such a record is now made a finish where
it is bound.

**T2, no false positives.** If normal mode says a certain diagnostic at `e`,
every run that evaluates `e` repairs there. This is success typing's promise
(Dialyzer): what is said is never wrong. *Proved at a property* for the
wants read by the value alone (`no_false_alarm` in the [formal
model](formal.md)): where `τ ⋫ ω`, some value of `τ` is one the reader
refuses in `ω`, so `⟦τ⟧ ⊄ ⟦ω⟧`; the model is held to the Rust by
differential tests. *Tested* otherwise only negatively: the checked-in
documents load strictly with nothing said. *Open*: that an expression of
type `τ` can make the refused value, which needs `synth` and evaluation
modelled; and the wants read with the material table or the theme.

**T3, lenient totality.** Every document that parses opens or says why not,
and every frame of it draws, or keeps the last good one, without a panic --
whatever the host and its controllers write. *Tested* by the totality
property: 20000 seeds. Controllers' panics are caught (`catch_unwind`), so
this is a statement about the document's side.

**T4, trace soundness.** If an element's every recorded read has the same
answer in frame `n + 1` as in `n`, and it begins in the same context,
building it again makes the same nodes and says the same things. This is
the correctness of self-adjusting computation (Acar) for the reuse of
`Reuse::On`. *Tested* by `Reuse::Verify`, which builds every frame again
without reuse and compares node for node, on every frame the generator's
tests and `reuse.rs` draw.

**T5, the gradual guarantee** (Siek et al. 2015): making a program less
precisely typed never makes a working program fail. In its standard form it
does not apply, since `?` cannot be written. In the form that would --
removing an annotation -- it **does not hold**, by design, and removing one
is now itself a diagnostic: the binding is
then typed by its default, which may be narrower than the annotation. With
`g: px | pct = 4px`, a caller passing `20pct` is fine; with `g = 4px` the same
caller is told `g` is a number in px. What does hold, and is the statement to
prove, is weaker: replacing an annotation by one it is consistent with and
at least as wide never adds a diagnostic inside the component.

## What is not typed, on purpose

- **A list's length.** Hosts write lists of varying length (the view's
  sidebar), so a length in the type would be wrong; it would take a kind of
  slot whose length is fixed, enforced on every write. Until then, an index
  past the end is in `P`.
- **Duplicate keys**, which depend on what `for` repeats.
- **A call's arguments held in a `let`**: the tag is checked where it lands,
  the arguments only where the call is written.

## Towards mechanization

The calculus is small: no functions as values, no recursion, no mutation but
slot writes. A Lean 4 development of types, `≲`, `▷`, `⊔`, the repair effect
and T1 for the expression language is realistic; layout and rendering are
out of reach and out of scope. The cost is keeping it in step with a
language that is still changing, so the order is:

1. Keep this document in step with `check.rs`, and the could-be table in
   step with `could_be`.
2. Make the generator type-directed: grow values from the acceptance rules
   rather than the hand-written `GENERATED` list, so every rule, could-be
   ones included, is exercised, and the property tests and the calculus
   cannot drift apart.
3. Add the property T2 lacks.
4. Mechanize T1 once the language settles.

The first part of the mechanization is in: types, `▷` for the wants read by
the value alone, `⊔`, widening and the type of a value, with T2 at a
property and the laws of `⊔` and `of` proved. See [The Formal
Model](formal.md).
