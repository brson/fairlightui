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
u ::= none | px | pct | deg | ms | db                units, one per quantity
τ ::= num u | num ?                                   a number, its unit known or not
    | int                                             a whole number
    | str | lit s                                     any string; the string s
    | word | ident n                                  any word; the word n
    | bool | colour | finish | material
    | [τ]                                             a list of τ
    | (τ₁, …, τₖ)                                     a tuple: as many as written, each its own type
    | { ℓ₁: τ₁, …, ℓₖ: τₖ }                           a record of exactly these fields
    | n(τ₁, …, τₖ)                                    a tagged call: bevel(2px)
    | τ₁ ∪ … ∪ τₖ                                     one of these (Either)
    | ?                                               not decidable here (Unknown)
```

Each type denotes a set of values `⟦τ⟧`. `⟦?⟧` is every value. `lit s` and
`ident n` are singletons, `str` and `word` the unions of all of them: these
are the set-theoretic types of Castagna and Frisch, and the singletons are
what lets `align = "center"` and `model[p.slot]` be checked. A record type
names exactly the fields its values have; a list type is covariant, which is
sound because a list value is immutable.

`num ?` is a number whose unit the pass could not work out: a quantity is
one quantity, so it is not a union of units but a `?` confined to numbers.

`finish` denotes finishes built, `Value::Finish`, and never a record. A
record is written for one, `{ albedo = #3f3f3f }`, and is made one where it
is bound to a name typed `finish`: a theme role, a palette entry, or a prop
declared `finish` (`Module::prop_types`, `Pass::bind_document`). That is
`{ … } ≲ finish` given a meaning as a coercion, the usual elaboration of
subtyping: the one place a value changes form on its way into a type. So whatever is typed `finish` answers alike:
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
num u ≲ num u
num _ ≲ num ?        num ? ≲ num _
int ≲ int            int ≲ num none     int ≲ num ?        num ? ≲ int
num none ≲ int       (a could-be: normal mode only)
lit s ≲ str          str ≲ str          lit s ≲ lit s
ident n ≲ word       word ≲ word        ident n ≲ ident n
finish ≲ finish      { … } ≲ finish   (a coercion; see above)
material ≲ material
{ ℓᵢ: τᵢ } ≲ { ℓⱼ: σⱼ }   if they are as many and every ℓⱼ is some ℓᵢ with τᵢ ≲ σⱼ
[τ] ≲ [σ]            if τ ≲ σ
(τ₁, …, τₖ) ≲ (σ₁, …, σₖ)   if every τᵢ ≲ σᵢ
n(τ₁, …, τₖ) ≲ n(σ₁, …, σₖ)   if every τᵢ ≲ σᵢ
```

A tuple and a call are consistent only with one of as many, and a call only
with one of its own name.

**Acceptance**, `τ ▷ ω` (`satisfies`): a value of type `τ` may land in
position `ω`. Every rule of acceptance is one of two kinds:

- **definite**: `⟦τ⟧ ⊆ ⟦ω⟧`, so every value of the type reads. `num px ▷
  Length`; `ident dome ▷ Profile`; `{ by: ident k, gap: num px } ▷ Carve`.
- **could-be**: `⟦τ⟧ ∩ ⟦ω⟧ ≠ ∅` but not `⊆`, so some values of the type read
  and others do not. These are the casts of a gradual system, left implicit.

The could-be rules, all of them: the first two are what a complete check
refuses as undecided (`Ty::undecided`), the rest `could_be`'s:

| given | landing in | what reads |
| --- | --- | --- |
| `?` | anything | whatever the value is |
| `num ?` | a unit's position | a number in the unit |
| `word` | a setting, `Profile`, `Travel`, `Extent`, `Grain`, `Motion`, `Dim`, `Pair`, `Edge` | only some words |
| `str` | a setting | only some strings |
| `num none` | an `Int` position: an index, a count, `int`, an id's index, a carve's `by` | only the whole numbers |

`word ▷ Ident`, `str ▷ Ident`, `_ ▷ Slot` and `_ ▷ Payload` are not casts:
every value of those types reads there.

**Join**, `τ ⊔ σ` (`Ty::join`): the type of an `if` whose arms differ, or a
list whose elements do. Equal types join to themselves; a whole and a bare
number to a bare number; text with `str` to `str`; lists and same-field
records pointwise, and tuples of as many place by place; a `num ?` with any
number to `num ?`, and a `?` with anything to `?`; and any other two, numbers of different units among them, to a union,
whose every member a position holds to its rule. It is an upper bound under
`≲`, not always the least one: `?` and `num ?` are where the pass gives up
precision.

**Widening**, `⌈τ⌉` (`Ty::widened`): what a value says of the type of a list
or a record holding it, and what a generic parameter an instance does not
pass holds, typed by its default. `⌈int⌉ = num none`, `⌈lit s⌉ = str`,
`⌈ident n⌉ = word`, a union of words widens to `word`, and lists, tuples
and records widen pointwise. This is TypeScript's `let` against `const`.

## Bindings

```
let x = e          x : τ          where Γ ⊢ e ⇒ τ          (not widened: a let does not change)
prop x: σ = e      x : σ          where e is held to σ     (against)
slot x: σ = e      x : σ          where e is held to σ     (σ plain data)
```

A slot is shared with the host, which writes it and reads it back as it
wrote it, so its type is **plain data**: no part of it is `finish` or
`material`, which are the document's own (`check::slot_type`). Its default
is evaluated with nothing bound, so no other type can arise from it either.
A record in a slot is a record, and becomes a finish where it lands in one.

Every prop and slot is annotated: one that is not is a parse error (since
December 2026, [Declared types at the boundary](declared-types.md)), in
every load, so no binding's type is inferred from its default. A type
variable, `value: T`, makes a parameter generic, and only by declaration.

A generic prop or slot is opaque: the body may write it into a slot through
a control, compare it, interpolate it, or pass it whole to a generic
parameter of a component it uses, and any other use is said where it is
made. Those that share a variable are grouped by union-find
(`check::generics`), and those passed on to one of a callee's groups are
joined into one here, since the callee holds that group to one type
(`Uses::instance`); a variable's parameter passed to a group that is also
given a value or a parameter of a type of its own is used at that type.
Each group is held to one type at an instance: Standard ML's equality type
variables, without let-polymorphism.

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
| `out` | writes, and its expressions read | both |
| both | reads and writes | both |

`out` was once `declared ≲ caller` alone, as if only written. Its controller
does not hear of a change to it, but the component's own expressions read
it, so a caller's `number` passed to an `out c: int` was read inside as
whole, and a complete load took what a frame then refused. Found by the
document generator; the regression test is
`an_out_slot_is_held_to_just_its_callers_type`.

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
end, a duplicate `key`, and the other magnitudes no type says, such as a
whole number past an `i64` or a count past its bound. *Tested* by the
soundness property in `fairlightui-gen/tests/sound.rs`, over generated documents with mistakes made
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
(Dialyzer): what is said is never wrong. *Proved at a property* in the
[formal model](formal.md): where `τ ⋫ ω`, some value of `τ` is one the reader
refuses in `ω`, so `⟦τ⟧ ⊄ ⟦ω⟧` (`no_false_alarm`); and of the expressions
modelled, some run makes a value the reader refuses or is refused
(`prop_no_false_alarm`, `check_no_false_alarm`). The model is held to the
Rust by differential tests. *Tested* otherwise only negatively: the
checked-in documents load strictly with nothing said. *Open*: what the
model leaves out, such as a grain, which a material's table reads, and
expressions with a part of a type the check pass is lenient about.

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
does not apply, since `?` cannot be written, nor does the form that would,
removing an annotation, since a binding without one does not parse. What
does hold, and is the statement to prove, is weaker: replacing an annotation by one it is consistent with and
at least as wide never adds a diagnostic inside the component.

## What is not typed, on purpose

- **A list's length.** Hosts write lists of varying length (the view's
  sidebar), so a length in the type would be wrong; a tuple, `(a, b)`, is
  the value whose type says how many it holds. An index past a list's end
  is in `P`.
- **Duplicate keys**, which depend on what `for` repeats.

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

The mechanization is in for the expression language: types, `≲`, `▷`,
`⊔`, widening, the type of a value, `synth`, evaluation and `check`, with
T1 and T2 of an expression and at a property, and the laws of `⊔` and
`of`, proved. See [The Formal Model](formal.md).
