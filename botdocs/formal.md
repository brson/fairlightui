# The Formal Model

How the check pass is modelled in Lean, what is proved of the model, and how
the model is held to the Rust. Explanation and how-to; written December 2026,
when the first part went in: the check pass's types and what a property
accepts. The layout follows datalove's formal model, which does the same for
its type checker.

## Contents

- [The problem](#the-problem)
- [The shape of the answer](#the-shape-of-the-answer)
- [What is modelled](#what-is-modelled)
- [What is proved](#what-is-proved)
- [Derivations](#derivations)
- [Text summaries](#text-summaries)
- [What it found](#what-it-found)
- [Running it](#running-it)
- [Keeping it true](#keeping-it-true)
- [What is not covered](#what-is-not-covered)

## The problem

[The core calculus](fairlightui-calculus.md) states what the check pass
promises. Its T2 is the promise the check pass is built around: what it says
is never wrong, since the first false positive on a document that draws
correctly is the end of anyone reading its output. Until this model, T2 was
tested only negatively, by the checked-in documents loading with nothing
said. A rule that refused a type some of whose values read, or a type all of
whose values read, would show up as a warning on a document that works.

The check pass and the evaluator also share a judgment: `conforms`, which
says whether a value is of a type, is what the evaluator holds a host's and
a controller's slot writes to, against a type the check pass worked out. A
type the pass gives a value that the value does not conform to is a panic
in a strict load and a mistake said in an editing one. A binding holds its
value as it was given, and an expression makes what it makes: no value is
changed to fit a type. The type `number` is any number with no unit, whole
or not, so a whole number is of it.

## The shape of the answer

Three pieces, each covering what the others cannot:

1. **A model in Lean 4** (`formal/`) of the check pass's types and of what
   a property accepts, transcribed from the Rust case for case, so that what
   it computes is what the Rust computes.
2. **Proofs about the model** (`formal/Fairlight/Proofs/`), which say a
   property holds for every type and every value, not only the ones a test
   tried.
3. **Differential tests** (`crates/fairlightui-formal-tests`), which run the
   model as an oracle and the Rust side by side on generated types, values
   and wants, and compare every answer. They are what make the proofs say
   something about the Rust: a proof is about the transcription, and the
   tests say the transcription is faithful.

Beside them, the **law tests** check the laws the model proves directly
against the Rust, with no Lean needed, so that they run in `just test`. A
law the Rust breaks is one the model cannot prove, and the law test finds it
faster than a failed proof says why.

The Rust is not translated into Lean mechanically; a hand transcription,
checked by testing, follows refactors without ceremony. The build fails on
any warning, and a `sorry` is one, so a proof left unfinished cannot pass
for a finished one. `formal/AxiomCheck.lean` collects the axioms of every
theorem and definition in a `Fairlight` module and fails on any but Lean's
three standard ones, `propext`, `Classical.choice` and `Quot.sound`: no
`native_decide`, no stray `sorryAx`, no `axiom` of the model's own.

## What is modelled

Each Lean definition names the Rust it transcribes.

| Lean | Rust | File |
|------|------|------|
| `Unit` | `unit::Unit` | `Fairlight/Ty.lean` |
| `Ty`, `UnitOf` | `check::Ty`, `check::UnitOf` | `Fairlight/Ty.lean` |
| `Value` | `value::Value` | `Fairlight/Ty.lean` |
| `Ty.isText`, `Ty.members`, `Ty.widened` | `Ty::is_text`, `Ty::members`, `Ty::widened` | `Fairlight/Ty.lean` |
| `Ty.join` | `Ty::join` | `Fairlight/Ty.lean` |
| `Ty.elem` | `Ty::elem`, what an element of a list of the type is | `Fairlight/Ty.lean` |
| `Ty.of` | `Ty::of` | `Fairlight/Ty.lean` |
| `fits` | `check::fits` of a complete check | `Fairlight/Fits.lean` |
| `binTy`, `Ty.mismatch` | `check::binary_ty`, `Ty::mismatch` | `Fairlight/Binary.lean` |
| `Expr`, `synth`, `unaryTy`, `fieldTy`, `indexTy`, `funTy`, `colourArgs` | `ast::Expr`'s literals, names, lists, tuples, records, fields, indexes, tagged values, calls of functions, `-`, `not`, operators and `if`; `check::synth` and `check::call` of them | `Fairlight/Expr.lean` |
| `evalAll`, `Outcome`, `fieldVal`, `indexVal`, `funVal`, `colourVal`, `unaryVal` | `env::eval` of them, every outcome a run could have, `Value::field`, `Value::index`, `env::call` and `env::colour_call` | `Fairlight/Expr.lean` |
| `evalBin`, `Value.mismatched` | `env::binary_values` and `env::binary`'s `and` and `or`, `Value::mismatch` | `Fairlight/Binary.lean` |
| `conforms` | `check::conforms`, what a binding holds and a run makes | `Fairlight/Ty.lean` |
| `Want` | `schema::Want`, the wants below | `Fairlight/Want.lean` |
| `satisfies` | `check::satisfies`, whether it is `Ok` | `Fairlight/Want.lean` |
| `reads`, `accepts` | `Props::read`, whether it is `Ok`, of the value as it was written | `Fairlight/Want.lean` |
| `tagWants`, `formOk`, `partReads` | `check::tagged`'s table of a form's arguments, which the profile and motion readers read by; the readers of a form's argument and a finish's field | `Fairlight/Want.lean` |
| `checkAt` | `check::check`, whether it says anything of an expression where a want is; at `.int`, also `check::count_end`, a `for`'s end | `Fairlight/Check.lean` |
| `keySays`, `Ty.keyless` | `check::repetition_key`, whether it says anything of a `for`'s key | `Fairlight/Check.lean` |
| `Value.isKey` | `Value::identity`, whether it is some: what names a repetition | `Fairlight/Check.lean` |

A `Value` keeps only what a modelled rule reads: a number's unit and not its
magnitude, that a whole number is one, a string's text, a list's, a
tuple's and a record's contents, a name. A whole number reaches a reader
as it was written, and every reader of a number but a count's, an id's
index and a carve's `by` takes it as a bare one. Every rule modelled
answers the same of any colour or finish, and of any magnitude but where
noted below.

The wants modelled are those `Props::read` reads: `Ratio`, `Int`, `Length`,
`Dim`, `Angle`, `Duration`, `Str`, `Bool`, `List`, `Ident`, `OneOf`, `Pair`,
`Edges` and `Corners`, which the reader reads by the value alone, and
`Motion`, `Profile`, `Finish` and `Material`. The reader holds the last
four's magnitudes to bounds -- a spring's time above zero and its bounce
below one, a rim angle between none and a right one, an edge's measures
not negative -- which the model, having no magnitudes, does not: `reads` is
whether the value is read for some magnitudes. A finish and a material are
the table's, which the model has as `Value.finish` and `Value.material`. A
name where a material goes is read as the default material and said, and
`satisfies` refuses one: what the reader says of a value it reads anyway is
a refusal in the model, and `formal::accepts` counts it one.
Besides these, `Colour`, `Albedo` and `Edge` are modelled as the wants a
form's argument or a finish's field is held to: no property is one, and
`formal::accepts` reads one with the accessor the whole's reader uses.
`Travel`, `Outline` and `Carve`, which `Props::read` does not read, are
modelled too, and `formal::accepts` reads each with its accessor:
`Props::control`, `build::outline_of` and `Props::carves`; `Extent` is a
travel's argument, a length, `own` or `own` less a length. A carve list's
length is held to `relief::MAX_CARVES`, which the model has. Left out is
a grain, which a material's table reads.

A tuple and a list are different values (`Value.tuple`, `Value.list`) of
different types. A tuple, `(1px, theme.bg)`, is as many as were written,
each of its type (`Ty.tuple`), so that it says it is two and which is the
width; two of as many join place by place, and of different lengths are
one of the two. A list, `[…]`, a name's declared `[px]` or `fill`'s, is
of any length, each of one type (`Ty.list`), a literal's the join of its
elements'. A pair, edges,
corners and an outline read a tuple of as many as they take, each element
held to its place's want, and refuse every list; a loop and an index read
a list and refuse every tuple.
A carve's list's element type that is a union is read member by member;
the model reads a union in a union the same way, which the check pass
never makes, so that the two agree on every type the check pass makes and
the model's theorems need no rule against unions in unions.

`check::check` holds most expressions to a want by their type, which
`satisfies` models, and some by how they are written, which `checkAt`
models: each arm of an `if`; a bare word where a setting, a motion or a
profile is wanted; a form, each argument to its place's want by the table
the readers read by; `linear(…)` where an albedo is; a finish's record,
field by field; a tuple where a pair, edges or corners are wanted, element by
element and by how many; a tuple of two where an outline is, a width and a
finish. `satisfies` holds a form's arguments, a
gradient's, and a finish's or an edge's fields to the same wants, by their
types, so a form or a record held in a binding is checked where it is read
as where it is written; the written rules add only what a type does not
say, such as which argument is which and how many a list has.

`Ty`'s lists are their own inductives, `Tys` and `Fields`, mutual with
`Ty`, so that `DecidableEq` derives for it (the deriving handler does not
take a nested inductive) and the rules over types are structural recursion.
`Value` is compared by nothing modelled, so it keeps Lean's `List`.

## What is proved

Under `formal/Fairlight/Proofs/`.

**No false alarms** (`no_false_alarm`, `Proofs/NoFalseAlarm.lean`). Where
`satisfies` refuses a type for a want, some value of the type is one the
reader refuses there:

```
t.wf → satisfies w t = false → ∃ v, conforms v t ∧ accepts w v = false
```

In the calculus's terms, `τ ⋫ ω` implies `⟦τ⟧ ⊄ ⟦ω⟧`: the check pass
refuses no definite rule. This is T2 at one property. Whatever expression
is in the property's position, if it can make that value, the frame that
reads it is refused there; whether some run does make it is the rest of T2,
which `prop_no_false_alarm` says of the expressions modelled (below).

It is *some* value, not *every* value, and that is the check pass's own
choice: a union is refused if any member is, so `if c { "a" } else { b }`
where a string is wanted is refused although its first branch reads. A
well-formed type (`Ty.wf`) has a member in
every union and names each of a record's fields once, which is every type
the check pass builds.

The proof gives each refused type a witness: the type's plainest value
(`Ty.sample`), which for a list of any length is empty; or for a tuple, or a
record of the four edges, its plainest value but at the element or the
edge refused, which is that element's or edge's witness.

**Laws of the types** (`Proofs/Laws.lean`):

- an unknown is silence: `satisfies w .unknown = true` (`satisfies_unknown`);
- widening keeps every value: `conforms v t → conforms v t.widened`
  (`conforms_widened`);
- a join has every value of either side (`conforms_join_left`,
  `conforms_join_right`), so it is an upper bound;
- every value is of its own type, `conforms v (Ty.of v)` (`conforms_of`),
  given each record in it names its fields once (`Value.WF`). This is what
  lets a host write back the value of a slot whose type is the one it
  started as.

**What a binding holds.** `conforms` is what a value of a type is: what a
binding of it holds, and what a run of an expression of it makes. A binding
holds the value it is given, unchanged, and `if c { 1 } else { 1.5 }`'s
first arm makes a whole number of the `if`'s type, since a `number` is any
number with no unit. So each law above, said of a binding, is said of the
value it holds, and the law tests hold the Rust to them so. A binding's
type is the one written on it: every prop and model slot says one, or the
file does not parse, so no type the model takes a name at is inferred from
a default.

**`fits` is sound** (`fits_sound`, `Proofs/Fits.lean`). `fits` is what the
check pass holds a component's arguments, the slots passed to it and a
binding's declared type to, so it is the boundary half of T1: what it lets
through, the component's parameter takes.

```
g.definite → fits g d → conforms v g → conforms v d
```

A *definite* type has no unknown in it and no number of unknown unit. Of
the others `fits` lets through what could be right, by design, as every rule
of the check pass does: an unknown fits anything, and a number of some unit
fits any number. With every prop and slot declared, the types it compares
are mostly definite.

**Unit arithmetic** (`Proofs/Binary.lean`). Of two numbers, of a known unit
or whole, and every arithmetic and comparison operator:

- where the check pass gives `x op y` a type and says nothing, every value
  of `x` and `y` evaluates, to a value of that type: the unit the check pass
  works out is the one the evaluator makes (`arith_sound`), the T1 of an
  operator;
- where it says something, the plainest values of `x` and `y` are refused
  (`arith_no_false_alarm`), its T2.

Whole-number arithmetic past an `i64` fails, which `evalBin`, having no
magnitudes, does not have: the one way an operator on numbers fails that no
type says. The expression model has it, as an outcome of its own (below),
and so too a colour, a finish's light or a gradient scaled by a factor
below 0 or endless (`scales`), which is refused.
The proofs split into the finitely many cases the units make and
compute each: `binTy` and `evalBin` match on string literals, which leaves
Lean without equations to rewrite them by, and a concrete case needs none.

The other operands -- strings, colours, lists, finishes, gradients, `and`
and `or` -- are held to the model by the differential tests only. Proving them sound
would meet a union let through where one of its members would do, which is
the check pass's design. Two other obstacles were the type system's, and
are gone: a record type named only the fields its values had at least, so
`==` compared fields no type named, and a tagged type said nothing of its
arguments, so `linear(1, 2) * 0.5` was a gradient to the check pass and a
refusal to the evaluator (see [Issues](issues.md#a-record-type-named-only-some-of-its-values-fields)
and [Issues](issues.md#a-tagged-type-said-nothing-of-its-arguments)).

**An expression evaluates to its type** (`expr_sound`, `Proofs/Expr.lean`),
T1 of an expression. Where the check pass says nothing of a plain
expression, each name holds a value of its type (`Holds`, by `conforms`)
and each name's type is well-formed, every run of the evaluator gives a
value of the type the check pass gave the whole, or is refused for a
magnitude:

```
Holds tys vals → (∀ n t, tys.lookup n = some t → t.wf) → e.plain tys → (synth tys e).2 = false →
  ∀ o ∈ evalAll vals e, o = .past ∨ ∃ v, o = .ok v ∧ conforms v (synth tys e).1
```

No value is changed to fit a type: `if c { 1 } else { 2.5 }` makes a whole
number one way and a bare number the other, both of its type, and a side of
a join makes what conforms to the join. Every type the check pass gives a
plain expression of well-formed names is well-formed (`synth_wf`), which the
proofs of T2 ask of the types they take values of.

"Every run": the model does not know whether a boolean is true or how big
a number is, so `evalAll` has both arms of every `if`, both ways of every
`and` and `or`, every element of a list indexed, and a sum of whole numbers
and its overflow. An outcome is a value, a refusal, or `past`: refused for
a magnitude, which no type says, an index past the end or below zero, a
whole number past an `i64`, a colour scaled below none or endlessly, a
count or a number of places past its bound,
or `floor` or `round` of what no `i64` holds, such as the root of a negative number. The text `fixed` and
`signed` write is a number's digits, which the model does not have: theirs
is any string, given as the empty one. How long `fill` makes a list is its
count: the model's list is empty, of one, or too long. That is the one exception T1 makes, and the
model has it rather than leaving it out.

The expressions are literals, names, lists, tuples, records, fields, indexes,
tagged values, calls of the seventeen functions, `-`, `not`, the
operators, `if`, strings with holes, and `theme.x`, `model.x` and
`model[i]`. A name no binding has is one the evaluator binds itself, `t`,
`window`, `pressed`, `hovered` or `enabled`, or else a bare word. What
`enabled` comes to, made of the `enabled`s of the elements and instances
around it, is not in the model, which has no elements: it is a bool, and
`fairlightui-lang/tests/enabled.rs`'s generated test holds the language to
when it is false, a control turned off just where something around it is. The theme's entries
and the model's slots are among the names, as `theme.x` and `model.x`,
which no binding can be called since no name the parser takes has a dot;
`model[i]` is the slot `model.s` of the text `s` that `i` makes. A string
with holes is any text, given as the empty one, as `fixed`'s is. *Plain*
(`Expr.plain`) is where the parts of each are of the types its rule is sure
of:

- an operand, of an operator, `-` or `not`, and a condition is a number of
  a known unit, a whole number or true or false: the operators' proofs
  cover these, and the others are the differential tests' (above);
- what a field is asked of, what is indexed and an index
  are *settled*: not unknown, not one of several, not a number of unknown
  unit; and an index is no `number`;
- a record names each field once, as the parser holds it to, and a record
  type it is asked of names each once;
- a list has an element: `[]` is a list of unknown elements;
- a function's arguments are settled, and none where a whole number is
  wanted is a `number` (`wholesSure`);
- a slot is named by a string of one known text, or by what is no string:
  `model[s]` of a string of unknown text is refused by design, since which
  slot it names is not known, though the one it names when it runs may be
  there, and of a union of texts a name may hold the one whose slot is not
  of the type at the place (see the union below);
- no hole of a string is a word no binding has, which the check pass says
  as a likely misspelling though it shows as itself.

A `number` is any number with no unit, whole or not. Where a whole number
is wanted -- an index, a count, `fixed`'s places, an `int` property, an
id's index, a carve's `by` -- a `number` is a could-be: the normal check
takes it and the frame checks that it is whole, and a complete check
refuses it. T2 is said of every value of the names' types, and a name typed
`number` may hold a whole number in every run, so the check pass cannot
refuse a `number` index and keep T2: that is why it is a could-be. T1 is
proved where no such could-be occurs, and there the normal and the
complete check agree: the plain expressions have no `number` index or
count, which `index_int`, `count_int`, `counts_int`, `fun_sound` and
`fun_some` take as a hypothesis, and at a property the model's
`satisfies .int` takes a `number`, as the normal check does, but
`Ty.sure .int` is false of one. The model's `fits` is the complete
check's.

A function's rules are the most of any construct's -- which arguments are
numbers, which are one quantity, which is a bare fraction, which are whole,
how many, and when the answer is whole -- and `mixed_eq` is what they come
to: of values of their types, the evaluator's units disagree just when the
check pass's do, since each compares units, and a quantity has one.

Where a part is said something of, the construct around it may be
anything, since the part's refusal is the whole's. What is left out is
the lenient: a part unknown, one of several types, a number of unknown
unit, or a `number` where a whole number is wanted, of which the check pass lets through what could be right, by design.

**Nor raises a false alarm** (`expr_no_false_alarm`), T2 of the same
expressions: where the check pass says anything of one, its names holding
values of their types and every list in them an element, some run is
refused for what a value is. The construct the check pass refuses is
refused of every value of its parts' types, so the run that reaches it is
refused, whatever the parts around it make: a field no record of the type
has (records being exact, and naming each field once), an index that is
not a whole number and what is not a list. A function's refusals are too: an argument no
number, a count no whole number, an angle that is not one, two arguments of
different quantities, a measured fraction, the wrong number of arguments.
What T2 takes of a part is a faithful run (`expr_faithful`): one that
makes a value of the part's type, with every list in it full.
The empty list is excluded since indexing one is
refused for its size whatever its type, and a run that never reaches the
refused part is no evidence of it.

**At a property** (`Proofs/Property.lean`), T1 and T2 where a frame reads
an expression: the expression's verdict and the property's put together.
Two lemmas about `satisfies` join the expression theorems to the reader.

Where `satisfies` lets a type through and is *sure* of it (`Ty.sure`), the
reader takes every value of the type (`satisfies_sound`):

```
t.sure w → satisfies w t → conforms v t → accepts w v
```

It is not sure where it lets through what could be right, by design: an
unknown, a number of unknown unit, a `number` where a whole number is
wanted, some word, a string where a setting's words are wanted (its text is
not known), and any carve, a record or a list (how many a list holds is not
known). A form, a gradient, a finish's or an
edge's record, and a tuple where a pair, edges, corners, an outline or an
id is wanted are sure where each argument's, field's or element's type is
sure of its place's want. Where an `if` is written, each arm is checked at
the want, and the `if` makes what an arm makes.
With `expr_sound`, that gives
`prop_sound`: where the check pass says nothing of a plain expression, nor
of its type at the property, and is sure of it, every run is read, or is
refused for a magnitude.

Where it refuses a *simple* type (`Ty.simple`), the reader refuses every
value of the type (`satisfies_strict`), not only the witness
`no_false_alarm` gives, but an empty list where a carve is wanted, which
the carve reader takes as no carves and a run of the faithful kind does not
make. Simple is no union, since a union is refused for a member some run
need not make. A `number` where a whole number is wanted, as a count or as
an id's index, `(cell, i)`, a carve's `by` among them, is not refused,
since it may be whole. A faithful run (`expr_faithful`) makes a value of
its type, so with it that gives `prop_no_false_alarm`:
where the check pass says anything of a plain expression or of its type at
the property, some run is refused, or makes a value the reader refuses.
Every list in the names' values has an element, as for
`expr_no_false_alarm`.

**A union at a property** (`Proofs/Union.lean`). `prop_no_false_alarm`
holds for whatever values the names hold, and of a union that is false: a
name of `px | str` refused at a length may hold a length in every run. What
holds is that some values of the names' types do make a refused run, which
is what a false alarm would deny: a component's caller, or a host writing a
slot, may give a name any value of its type. That is
`prop_no_false_alarm_some`, of a type each record type in which names its
fields once (`Ty.exact`), the names' types being
well-formed:

```
e.plain → (synth e).exact → ((synth e).2 ∨ ¬ satisfies w (synth e).1) →
  ∃ vals, Holds tys vals ∧ (.refused ∈ evalAll vals e ∨ ∃ v ∈ evalAll vals e, ¬ accepts w v)
```

It rests on two generalizations. A *place* in a type is a path through a
list's elements, a tuple's element in a place, a record's fields and a
union's members (`Ty.via`). `satisfies_bad`, of `satisfies_strict`: where
`satisfies` refuses a type, some place in it is such that the reader
refuses every value with a value of the place's type there -- a union
refused for a member, a list of a union for an element of that member, a
tuple for the element in its place. `expr_reaches`, of `expr_faithful`: for every
place in a plain expression's type, some values of the names' types make a
run with a value of the place's type there (`Made`). A name of a union
holds a value of the member wanted; an `if` takes the arm whose type has the place
(`join_via`: a place in a join is a place in one side); a list, a record, a
field, an index and `fill` reach through the part that has it. At a place
with no step from it, `leaf_bad` is `satisfies_strict` of the place's type,
but for a count, an id and a carve, which refuse every value of a leaf type
the check pass refuses there. An id's place is its name's, through unions
(`names_path`), or its index's.

**A union the expression makes** (`Proofs/Every.lean`). Where no name's
type has a union (`Ty.unionless`), every union in an expression's type is
one the expression makes -- both arms of an `if`, unlike elements of a
list, a finish's `albedo` -- and the model's runs have every member of it
for the same values of the names. So `prop_no_false_alarm_every` is T2 at a
property for every value, of a type with unions as of one without:

```
Holds tys vals → (∀ n t, tys.lookup n = some t → t.unionless) →
  e.plain → (synth e).exact → ((synth e).2 ∨ ¬ satisfies w (synth e).1) →
  .refused ∈ evalAll vals e ∨ ∃ v ∈ evalAll vals e, ¬ accepts w v
```

It rests on `expr_reaches_every`, `expr_reaches` with the values fixed:
a name of a type without unions has a value of every place's type there
(`holds_via`), each list having an element, and an `if` and a list have the
run that makes each part's value. The slots and the theme's entries are
among the names, so a slot of a union type is `prop_no_false_alarm_some`'s.

**An expression where a want is** (`Proofs/Check.lean`), T1 and T2 of
`checkAt`, which `prop_sound` and `prop_no_false_alarm` are the case of
for an expression held to a want by its type. Where the check pass says
nothing of a plain expression written where `w` is wanted, and is sure of
each type it holds to a want (`Expr.sureAt`), every run is read
(`check_sound`); where it says something, and each such type has no union
(`Expr.simpleAt`), some run is refused or makes a value the reader refuses
(`check_no_false_alarm`):

```
Holds tys vals → e.plain → checkAt w e = false → e.sureAt w →
  ∀ o ∈ evalAll vals e, o = .past ∨ ∃ v, o = .ok v ∧ accepts w v
Holds tys vals → e.plain → e.simpleAt w → checkAt w e →
  .refused ∈ evalAll vals e ∨ ∃ v ∈ evalAll vals e, ¬ accepts w v
```

What the written rules add is that a form, a gradient and a finish's record
are sure where `satisfies` is not of their types: a call's arguments and a
record's fields are held where they are written. A form's argument, a
gradient's and a finish's field are read by their place's want, which
`partReads_eq` says `reads` of; and how many arguments a form has is what
its reader refuses (`formOk`).

**A `for`'s key** (`Proofs/Key.lean`). The check pass holds a key to its
type: something wrong in it, or a member that is a colour, a finish, a
material, a list, a tuple, a record or a form, none of whose values names a
repetition (`keySays`). At a frame a key is a number, a string, true or
false, or a name (`Value.isKey`, `Value::identity`). Where the check pass
says nothing of a plain key, and no member of its type is unknown
(`Ty.unsure`), every run names a repetition (`key_sound`); where it says
something of one of a type with no union, some run is refused or names none
(`key_no_false_alarm`), and of a type with a union, some values of the
names' types make such a run (`key_no_false_alarm_some`):

```
Holds tys vals → e.plain → keySays e = false → ¬ (synth e).unsure →
  ∀ o ∈ evalAll vals e, o = .past ∨ ∃ v, o = .ok v ∧ v.isKey
Holds tys vals → e.plain → (synth e).simple → keySays e →
  .refused ∈ evalAll vals e ∨ ∃ v ∈ evalAll vals e, ¬ v.isKey
```

A union of key types is no mistake, every member's values naming a
repetition, so the key's rule has no could-be: a complete check says
nothing more of one than a normal check does. `Ty.keyless` and
`Ty.unsure` read a union in a union member by member, as the carve's rule
does, which the check pass never makes.

## Derivations

A second, concrete model sits beside this one: `formal/Fairlight/Derive/`,
the calculus of `crates/fairlightui-derive`, whose values carry how they
were made. Its operators are parameters (`Ops`), so what it proves holds for
every operator semantics and needs no floating point. It proves erasure,
replay, local edits, completeness, and that a replay reads only its
derivation's leaves; see `botdocs/plan-derivations.md` and the header of
`Proofs.lean`. The Rust crate's own tests check the same laws exhaustively
on small programs, and the oracle holds the Rust to the model: its `derive`
query runs the model with a semantics of whole numbers, booleans, lists and
records, and the builtins of whole numbers (`clamp`, `min`, `max`, `abs`),
that the Rust computes the same (`Derive/Concrete.lean`), and
`crates/fairlightui-formal-tests/tests/derive_oracle.rs` requires the same
value and the same leaves of generated programs with `let`, `if`, `and`,
lists, records, fields, builtins, indexing and loops, ten a seed; 20,000
agree. A mutant that made a field's leaves the whole record's, and not its
shape's, disagreed at the first seed.

A record is modelled as the Rust traces it: a literal is its names and its
values' chain (`Deriv.record`), so its names are part of its shape, as a
list literal's length is; a field read (`Deriv.field`) keeps where its name
was, and a replay reads it only where the record's names, found by `keys`
reading only the shape, still put it there, as an index read keeps its
element. `Ops` gains `entries` and `parts` (what a list or a record holds),
`Made` and `Agrees` a clause for a record's names, and `keys_congr` joins
`replay_congr` and `elements_congr`. A builtin is opaque, as an operator
is. Components are a `let` of their props around their body, whose
derivation is the body's, and are not modelled apart. A material is its
definition's record through an opaque call: the derivation crate binds a
document's materials before its `let`s (`Program::materials`), each made in
a scope that binds nothing as `How::Material` of the record, whose leaves
are the record's; the language explains a material's name the same way
(`How::Material` with its definition as its part). The model needs nothing
new: the concrete semantics makes material `i` with the builtin `8 + i`,
past `Builtin::ALL`, and the oracle writes each material as a `let` of
that call. 768 of the 20,000 programs make a value holding one, and agree;
a mutant that gave a material no leaves disagreed at the second seed, and
the crate's test against the language caught it too.

A bare word is a literal. Whether a name is bound is known before anything
is evaluated (the resolution law), so a name nothing binds is written in the
model as `Expr.lit s (.word n)`, `CLit.word` in the concrete semantics, and
a `.name` the model evaluates that nothing binds refuses; `Ops.word` is
gone. The laws are of any literal type, so they hold of words with no new
proof, and only the `.name` cases of `replay_made` and `local_edits` change,
each losing its unbound branch. What the model cannot say is the side
condition, which is the translation's: rewriting the word at a span to `w`
is an edit of a literal only where `w` too is bound to nothing there, and
otherwise reads the binding. The Rust's law tests rewrite each word to one
that names nothing and to `accent`, a palette entry every context sees, and
hold the laws only to the first; without that condition local edits breaks
on `dome` alone, which replays to the word and evaluates to the colour. The
oracle writes a name `resolve` says is a word as a word literal; 20,000
programs, with `dome` among the atoms and a loop's `n` a word where the loop
has no index, agree, and a mutant that gave a word no leaves disagreed at
the third seed.

The concrete `==` (`CVal.equals`) is a structural definition, not a
`partial` one, so it can be reasoned about: `CVal.equals_iff` proves it is
equality, `==` of lists and records included.

The colour functions, `oklch`, `linear_rgb`, `mix`, `lighten`, `darken`,
`saturate`, `desaturate` and `metal`, are in the model as the Rust has them: `colourArgs` is
`env::colour_function`'s wants, which `funTy` holds each argument to with
`satisfies`, as `check::call` does, and `colourVal` is `env::colour_call` in
the order it reads its arguments. A lightness or a fraction outside 0 to 1,
a chroma or a channel of light below 0 or endless, an endless amount to saturate by and a light
brighter than white given as a colour are magnitudes, so each is `past`
where the run reaches it. `colourVal_args` proves both
halves: of settled types, a call the check pass says nothing of makes a
colour or is past a bound, and one it says something of is refused. The
expression test writes colour calls at random and, per seed, eight whose
arguments are mostly what each wants; a mutant `colour_call` that took a
number as a colour disagreed on 224 of them, and a `check::call` that let
any hue through on 64.

### The two models, held to each other

The model of the check pass and the evaluator, and the derivation calculus
run concretely, are two models of one language, each with its own
expressions and each held to its own Rust by its own oracle test; nothing
held them to each other. `Fairlight/Bridge.lean` translates an expression
of the calculus into the checker's where both have it -- whole numbers and
booleans written, names bound to values, `-` and `not`, the operators but
`/`, `and` and `or`, `if`, lists and records written out, a field, an
index, and `clamp`, `min`, `max` and `abs` -- and a concrete value into the
kind of value the checker's evaluator makes. The oracle's `agree` runs an
expression both ways, of names bound to a whole number, a boolean, a list
and a record, and asks that what the calculus makes, of its kind, is among
the outcomes `evalAll` says a run could have, and that where the calculus
makes nothing `evalAll` has a refusal or a value past a bound. `evalAll`
has every magnitude's outcome and so may have more; that it has no fewer
is what is asked. `derive_oracle.rs`'s `the_two_models_agree` generates
expressions of the shared part, ten a seed and three deep, so that most
make something before they fail: 20,000 agree, 8,544 of them with a value.
A mutant concrete `<` that made a whole number rather than true or false
disagreed on 12. A theorem in place of the test would relate the two value
types and go by induction over the shared constructors; it is not written.

### Edits as their places take them

`formal/Fairlight/Places.lean` and `Proofs/Places.lean` are of the finish
page's edits (`literal::placed`). The one edit that changes what a literal
is, to the model, is a whole number made bare where the walk makes it a
fraction or a factor: the check model takes a bare number wherever a whole
one goes, but `evalAll` and the reader do not, an index, a count and an
`int` property taking only a whole one. `widens env S a e e'` is the walk's
rules as a judgment, `e'` being `e` with whole numbers made bare only where
the walk allows, and the names `S` holding one made bare used only there;
`widened_reads` proves that every run of such an edit is refused only where
a run of the original was, and makes only values the property takes, if the
original's did. It is proved of a relation between runs (`Sim`, `VRel`):
the operators and the measured functions keep "the same, or a whole number
made bare" (`evalBin_wid`, `funVal_wid`), and a product with what is not
bare, or a quotient by anything, makes the same of either
(`evalBin_int_right_eq`, `div_int_right_eq`), which is what lets a factor
be edited where the product is a length or a whole number.

The walk reads one run's derivation and `widens` reads the expression, so
where the walk asks whether a factor's value is bare, `widens` asks it of
every run (`nonBare`). `tests/places_oracle.rs` generates documents of one
property over names bound to literals, makes bare in the model's expression
every whole number the Rust would, and asks the oracle's `widens`; 3,000 agree.
A list's elements are made for what an index read of it is, every one of
them (`At.elems`), and a record's field `k` for what `r.k` is, its other
fields for nothing (`At.field`), through an `if` too: `VRel` relates two
lists element by element and two records at the field read, and the proof
goes through `index` and `field` with them (`indexVal_sim`,
`fieldVal_sim`). The generator writes reads of lists and records written
out, and of whichever of two an `if` makes. A container bound to a name is
edited as one written out: `widens` takes the names' values as written,
`env`, and as edited, `env'`, and a name is used only where what it holds
may become what it holds edited (`At.becomes`), element by element where
it is read by index and at the field where it is read by field, the others
the same; `At.becomes_vrel` takes that to `VRel`, so the proof goes through
a name as through what it holds. The generator binds lists and records of
whole numbers and of other names (`xs`, `ls`, `r`, `rs`), reads them by
index and field, alone and through an `if`, and gives the oracle what each
name holds before and after the edit; about one document in eight edits a
literal inside one. A
finish's record is made for what the finish wants of each field
(`fieldAt`), as the walk makes it, which is where the colour functions are
written; a colour function's arguments are made for
its wants (`argAt`), and since it reads of a number only whether it has a
unit, a whole number made bare makes it the same (`colourVal_wid`). The
generator writes colour calls in a finish's `emission`.

What a scene reads outside its properties is held too (`Outline::uses`):
an element-level `if`'s condition to true or false, each end of a `for`'s
count to a whole number, a `lighting` field to what the rig wants of it,
each `widens` at that want; and a `for`'s key, and every name read where
the frame built nothing -- the arm of an `if` not taken, the body of a
`for` that repeated nothing, an element drawn as a placeholder before its
properties read, and the scene of a component such an element would
instance, in a scope made from the component's defaults -- to what it is, `widens` at `.nothing`, of which
`widened_same` proves every run of the edit a run of the original: an edit
cannot change what such a block reads, so cannot make it refuse when a
later frame builds it. The list a `for` walks is held only in what decided
which list it is; each element is held where the loop's binding is used,
and so is each element of a list an `if` did not choose, which an edit of
the condition could bind. The generator wraps the property in an `if`
with an `else`, a counted `for` or a `for` over a list read through its
binding, with a key now and then, and writes a `lighting` block in a third
of the documents. In another third the names are bound in a definitions
file, `d.fui`, which the document and a component `part.fui` both name
again (`let a = d.a`), and the component, instanced inside a generated
`if`, reads one more value of them. The model binds such a name as any
other, which is faithful because a definitions module makes its names
apart: one that will not evaluate is left out alone, so reading `d.a`
depends on nothing it does not read, and the Rust's derivation of the
module, `How::Defs`, holds no field a read does not read, where a written
record's does. The model reads a binding as the list's first element,
which holds every element of the list to the use, as the walk does. An
element the frame did not build is asked at `.nothing`, which the test
tells from one built and refused by asking again of the document with each
such element a plain box. 3,000 documents, 7,077 uses, agree.

What is made where it is bound is held too, read or not, since a scope that
cannot make it refuses: a palette's or a theme's entry to a finish, a
prop's default the instance was not given to the type its component
declares, and a `let` nothing reads. A `let` something reads is held there,
through the name, which holds everything in it that could refuse; the walk
counts one read where its derivation is walked, or where it is a literal, or
a list, a record or a name every part of which is, since a read of a
container's element leaves the container out of its derivation. One
nothing reads may become anything that is still made, so it is walked as a
factor, the widest place the walk has: a whole number in it, or in a list
it indexes, may be made bare, and the index is held as it is. One made only
of literals, lists, records and names, which nothing in can refuse, is not
held at all. The model has that as `Expr.inert`, whose runs `inert_ok`
proves never refuse, and `unread`, an edit that is inert or `widens` at a
factor, of which `unread_sound` proves, from `widens_sim`, a run refuses
only where a run of the original did. The generator binds
`let u` after the scene in a third of the documents, made as a property's
value is, and asks the oracle's `unread` of it; dropping the hold is caught
in fifty seeds. A definitions module's names are not held so, since one
that refuses is left out alone. Walked as a factor, a `let` nothing reads
holds no more than a property of a number with no unit would: a list or a
record written in it, which nothing makes, still holds its parts, which an
`At` for what may become anything, in the model and the walk, would free.
At 500 seeds, 825 whole numbers go bare, 54 of them in containers bound to
names, where holding the `let` as it is made 771 and 46.

## Text summaries

The code editor's rope (`crates/fairlightui-buffer`, see
[the plan](plan-code-editor.md)) keeps a `TextSummary` at each node of its
sum tree and finds a place by bytes, chars, UTF-16 code units or lines by
adding the summaries before it. It cuts text into chunks wherever it
likes, so its sums are the text's only if the summary of two runs side by
side is the sum of theirs. `formal/Fairlight/Text.lean` models the
summary, and `formal/Fairlight/Proofs/Text.lean` proves that it is.

| Lean | Rust (`summary.rs`) |
|------|------|
| `Point`, `Point.plus` | `Point`, `Point::plus` |
| `Char.utf16Len` | `char::len_utf16` |
| `TextSummary` | `TextSummary` |
| `TextSummary.zero` | `TextSummary::default` |
| `TextSummary.of` | `TextSummary::of` |
| `TextSummary.add` | `<TextSummary as Summary>::add` |

Text is a `List Char`. `of` is the definition a char at a time: a fold of
`step` over the chars, carrying the summary and the chars of the line so
far, and `finish` for what follows the loop. The Rust's `of` was that loop
when the model was written; it now counts bytes, a line at a time, with a
path of its own for ASCII, which is several times faster. The model is
kept as the definition, and the oracle holds the faster Rust to it, as
does `a_summary_counts_what_a_char_at_a_time_does` in the rope's own
tests, against the same loop in Rust, where Lean is not installed.

**The homomorphism** (`of_append`). The summary of text cut anywhere is
the sum of the pieces':

```
of (a ++ b) = add (of a) (of b)
```

**The monoid.** `Point.plus` is associative with `Point.zero` its identity
(`Point.plus_assoc`, `Point.zero_plus`, `Point.plus_zero`). `add` is
associative with `zero` its identity on each side (`add_assoc`,
`zero_add`, `add_zero`), but only of summaries text has: `Wf`, that with
no `\n` the first and last lines are one, and neither is longer than the
longest. `wf_of` says every `of` is `Wf`, and `wf_add` that sums keep it.
Of every summary the laws fail: `add_zero_not_all` is one whose last line
is longer than its longest, and `add_assoc_not_all` three where the middle
one, with no `\n`, has a first line and a last line of different lengths.
When the model was written, the sum tree's `Summary` asked for the laws
outright, and `TextSummary`'s fields were public, so a summary built by
hand rather than by `of` and `add` could have broken the tree's sums. The
counterexamples changed both: `Summary` now asks for the laws on the
summaries items have and their sums, and `TextSummary`'s fields are
private to the crate, so that `of` and `add` are the only ways to make
one, and every one is `Wf`.

**What `of` counts**, against plain definitions rather than the loop:
`of_bytes`, `of_chars` and `of_utf16` are the sums of each char's size;
`of_row` is the count of `\n`; `of_column` is the UTF-8 length of
`lastLine`, the chars after the last `\n`; `of_first` and `of_last` are
the lengths of `firstLine` and `lastLine`; and `of_longest` is
`maxLength (splitLines text)`, the longest of the fragments between
`\n`s, of which `splitLines_length` says there is one more than there are
`\n`s.

The oracle's `summary` query takes text in pieces, each a list of code
points, and answers the summary of all of it, of each piece, and of the
pieces added from the left and from the right; `tests/text_oracle.rs`
holds the Rust to it (see [Running it](#running-it)).

## What it found

Modelling `check`'s rules for a form found the check pass and the readers
counting a form's arguments two ways: `bevel(2px, 3px)` was refused at load
and drawn at a frame, a false alarm; `bevel()`, `spring()` and an `edge` of
two sides loaded clean and were refused at a frame; and
`cylinder("horizontal")`, a setting written as a string, loaded clean and
was refused at a frame. Each half now refuses what the other does (see
[Issues](issues.md#a-forms-arguments-were-counted-two-ways)), and with any of
the three put back in the model, `check_sound` or `check_no_false_alarm`
fails.

Modelling the remaining wants found three more of the kind. `own` and
`own - 48px` were let through as any form's argument by how they were
written, so `profile = bevel(own)` loaded clean and was refused at every
frame; `travel = vertical(20px, 3px)` was refused at load and drawn
without its second argument; and a carve record held in a binding without
its `by` loaded clean and was refused at every frame. `own - 48px` is now
typed as what it evaluates to and a travel's argument held to a want of
its own, the travel reader refuses a second argument, and `satisfies`
refuses a carve without its `by` (see
[Issues](issues.md#own-was-let-through-as-any-forms-argument)).

Holding whole documents to `Holds` found the model's premise false of the
Rust: a `let` and a loop variable bound a whole number where their type
said a bare number, `let n = if c { 1 } else { 2.5 }`, so that `n + 1`
of the largest whole number was refused as past it. A prop and a slot held
theirs as their type did; the two others were made to as well, by the type
the check pass gave them (see
[Issues](issues.md#a-let-and-a-loop-variable-held-a-whole-number-of-a-bare-numbers-type)).

Counting where `Ty.sure` left `satisfies` unsure found it trusting what
was "checked where it was written": a form's arguments and a finish's or an
edge's fields went unchecked by type, so `let b = bevel("x"); profile = b`
loaded clean and was refused at every frame, and a name or a string where
a material goes was let through by `satisfies` and refused by `could_be`.
`satisfies` now holds each to the same table the readers read by, and
decides a material alone; `could_be` keeps only the complete check's words
(see [Issues](issues.md#a-form-or-a-record-held-in-a-binding-was-not-checked)).

Counting the rest found a list's type saying neither how many it held nor
which element was which: `let p = (1px, 2px, 3px); padding = p` and
`let b = (theme.bg_panel, 1px); border = b` loaded clean and were refused
at every frame. A list literal's type is now a tuple, and a list of any length is
refused where how many it holds is read; the outline's rule by its union's
members, and its four lemmas, are gone (see
[Issues](issues.md#a-list-held-in-a-binding-was-not-held-to-how-many-it-had)).

Telling a tuple from a list in the language as well as in the types,
`(a, b)` from `[a, b]`, made a list at a pair refused for every value and
not only for some lengths: the step from a list of any length to one of
three, the *firm* places that left it out, the list exclusions of the
every-value theorem and of `Ty.simpleFor`, and the three-element run the
model's `fill` had for them are gone. Taking a list literal's type as the
join of its elements' made its value one a whole number of a bare number's
type is made bare in, which the proofs, not the tests, found: `[1, 2.5]`
was typed a list of numbers and made a whole one (see
[Issues](issues.md#a-pair-and-a-list-were-one-kind-of-value)).

Taking the evaluator's `if`s, indexes, fields and calls as holding what
they make as their types made the model's two judgments of a value of a
type one for every run: no theorem of a run spoke of `conforms` then, only
of `holds`, and `expr_bare`, which found of each part a run that took a
join's bare side, and its lemmas, some 700 lines, went. It changed what
the Rust did: `(if c { 9223372036854775807 } else { 0.5 }) + 1` was a
whole number past an `i64` and refused, and became a number (see
[Issues](issues.md#an-if-made-a-whole-number-where-its-type-said-a-bare-one)).
`check_sound` at a count asked the `if`'s type be one a count is wanted as
(`int_quiet`): a whole number held as it was whole (`held_int`).

Holding was later dropped altogether, in the Rust and the model: the type
`number` became any number with no unit, whole or not, and no binding,
`if`, index, field, call or list changes a value to fit its type.
`holds`, `heldAs`, `Held.lean`, `Value.widened`, `Proofs/Widens.lean` and
the lemmas holding needed went with it, and the declarations the axiom
check counts fell from 2,669 to 2,393. A `number` index or count, which
holding had made a refusal, is a could-be (see
[What is proved](#what-is-proved)).

Writing the model turned up three crashes in the Rust, each now fixed with
a regression test in `tests/documents.rs`; see [Issues](issues.md#the-check-pass-and-the-evaluator-disagreed-about-types).

- `conforms` had no case for an indexed name, so a slot that started as
  `cell[0]` refused every write, its own value included: a panic in a
  strict load. Found stating `conforms_of`.
- `Ty::join` took a list of unknown elements for an empty list and gave the
  join the other side's element type. A list of mixed elements is a list of
  unknown elements too, so `[[1px, "a"], [2px]]` was typed `[[px]]`, which
  the value does not conform to: the same panic. Found the same way. The join
  now gives `[?]` there, which loses a little precision for
  `if c { [] } else { [1px] }`, and no test relied on it.
- `Props::read` for `Edges` checked that a record had four fields each named
  for an edge, and then assumed each edge was named: a record naming one
  twice reached an `.expect`. In the default, lenient load that is a panic
  from a document, against T3. Found by the differential tests once the
  generator named a field twice.

A value of a finish's type was a finish or a record, which kept finishes
out of both theorems at a property. A record given for a `finish` prop is
made a finish where it is bound, and that was the only place one met a
finish's type, but for a finish inside a declared type, `[finish]`, which
binding left a record and nothing used. It is refused now, a finish's type
holds only a finish, and a record given for a `finish` prop is checked as
a finish property checks it, where `fits` had taken any record
(`a_finish_is_a_props_whole_type`): a bad field was said at the frame that
read it, inside the component, and is said at load, at the call. With a
finish's type holding only finishes, `.albedo`, `.emission` and `.material`
of one joined the expressions modelled: `fieldVal` had always given every
outcome of each, `.albedo` a colour or a gradient, and the differential
tests now make finishes of both; left out, the gradient fails the proofs
and 28 of 650 expressions over 50 seeds.

Stating `fits_sound` found `fits` taking a finish for any record whose
fields were named `albedo`, `emission` or `material`, whatever their types:
a finish passed where `{ albedo: str }` was declared loaded, and its
`albedo` was no string. The rule dated from when a prop was typed by its
default, so that one defaulting to a record of a finish's fields could be
given a finish; a prop says `finish` now, nothing relied on it, and it is
gone (`a_finish_is_not_a_record_of_its_fields`). Put back, the proof fails
at exactly that case.

Tracing `binary_ty` beside `binary_values` found the check pass saying
nothing of `[1px] == [1deg]`, which the evaluator refuses: two numbers
compared were held to one quantity, but not two numbers inside lists,
records or calls compared. `Ty::mismatch` does over types what
`Value::mismatch` does over values
(`a_comparison_of_lists_holds_their_numbers_to_one_quantity`).

Extending the model to records, fields, indexes, ranges and tagged values
found three more things the check pass let through and the evaluator
refused or misread (see [Issues](issues.md#the-check-pass-let-through-an-id-indexed-a-range-of-anything-and-a-field-named-twice)):
an id indexed again, `cfg[0][1]`; a range of anything, `"a" .. 2`; and a
record naming a field twice, `{ a = 1, a = "x" }`, whose value is not of
its own type. Each is now refused at load. Put back, the first two break
T1's proof at their cases.

A number of unknown unit is one of the things `prop_sound` leaves out, since
`satisfies` lets it through wherever a number goes. Most came from a join of
two different units, `if wide { 1px } else { 1deg }`, and a number joined
with anything else was unknown: both are now a union, whose members a
position holds each to its rule (see [Issues](issues.md#a-join-of-different-units-was-a-number-of-some-unit)).
A union is sure where each member is, so `prop_sound` covers them.

T2 of a count or an index of a bare number's type could not be proved, and
was left out, while a name of that type could hold a whole number: a host
writing `3` into a `number` slot had it index, where the check pass said a
bare number is no index. Bindings were made to hold a whole number where a
bare number is said as the bare number it widens to, and the exclusions
went (see [Issues](issues.md#a-slot-typed-a-number-held-a-whole-number)).
With holding dropped, a `number` index or count is a could-be, and the
plain expressions leave it out again.

Stating `satisfies_sound` found the check pass letting an edges record
through by its fields' names alone: `padding = { left = "a", top = 1px,
right = 1px, bottom = 1px }` loaded strictly and was refused at every frame.
Each edge is now held to a length (see [Issues](issues.md#an-edges-records-edges-were-not-held-to-be-lengths)).
The differential tests had agreed with the model, which had the same rule;
put back in the Rust, they disagree.

Transcribing the readers also showed the pair reader refusing a bare
`auto`, which the check pass and the language reference both take; the
model transcribed the Rust faithfully, refusal and all, and the reader now
takes it.

The tests also caught a transcription mistake in the model's own `join`
(the record rule's key check, reversed), which held only while every
record's names were distinct; the generator now names a field twice now and
then, and makes types near a given one, since two types at random seldom
reach `join`'s rules for two alike.

Holding a complete check to the model (`complete_checks_agree`) found it
silent where the model is not sure, three ways a complete load took a
document whose frame refused it: a word as a form's argument,
`profile = cylinder(axis)` of a prop `axis: word`, where a complete check
asked `could_be` of a value the position read but not of a form's
arguments; a form held in a type, a prop `p: cylinder(word)` given
`cylinder(banana)`; and a list of carves held in a binding, whose length,
at most eight, is known only where it is written. A complete check now
says each (`a_complete_load_refuses_what_only_some_values_read`). It
found, too, `own` of anything taken as a travel's distance, `vertical(own())`
by every check, and the model the same: `own` is of one length, and
`satisfies` and the readers agree. And it found the model stricter than it
need be, which it is no longer: not sure of a word where an id is, which
every word names, nor of a carve's record, which is sure as a finish's
and an edge's are, field by field. In 201,624 plain checks over a thousand
seeds, the complete check said nothing the model is sure of and says
nothing of.

The first of the three, put back, went unseen: the generator wrote a form's
arguments as words and measures, and a name in scope only one time in a
hundred or so. A name is now as often an argument as a word, and a name
`word` one time in five, and the oracle sees it put back. Writing more of
them found the model unsure of a list of carves written, whose length
`checkAt` holds to a box's most where it is written; it is sure of one now
where its element type is (`carves_written_sound`).

Holding the element page's places to `widens` found two holes in
`literal::walk`. A literal used twice in one property took the place the
walk reached first, so `seed = floor(lerp(0, 4, c)) + c` let `c` be made a
fraction, and the seed one; `placed` met uses across properties but not
within one. And the branch of an `if` the explained run did not take was
not seen: `seed = if pressed { c } else { 2 }; grow = c` let `c` be made a
fraction, which the seed reads when pressed. The walk now meets every use,
and a derivation keeps what its run did not take (`Derived::untaken`),
which the walk reads and the leaves do not; `tests/explain.rs` holds both.

Giving containers a place in `widens` found three more of the kind. An
element an index read did not choose was not seen: in `seed =
[a, b][if pressed { 0 } else { 1 }]; grow = a`, `a` could be made a
fraction, which the seed reads when pressed. Nor was the same field of the
other record an `if` could make. And the fields a read does not read were
not seen, though a record written out makes every field: in `grow = ({ p =
[1, 2][a], q = a }).q`, `a` could be made bare where it is an index, and
the record refused. Each element a read could choose is now kept as what
it did not take (`Derived::untaken`) and made for what the read is, and
the fields it does not read for nothing in particular, which keeps each
what it was written as; `tests/explain.rs` holds all three. Generating
those documents also found the evaluator hanging, before any of this ran:
`oklch` of a chroma a division by nothing made, `l / (l * 0)`, sent the
gamut mapping halving an endless range for ever. Such a chroma is refused
now, and `Color::oklch` panics on one rather than hang.

The nightly run found a hole in a complete check (seed 87077, December
2026). A binding typed `(word, either[px])` loaded clean where a pair is
wanted, though a pair's element takes only some words: `could_be` looked
at a tuple's elements only where the tuple was written out, while the
model's `Ty.sure` holds each element of a held one to `Want.each` too. A
held tuple's elements are now held where a pair's, edges' or corners' are;
`a_complete_load_refuses_a_word_prop_where_only_some_words_go` holds it.

## Running it

Lean comes through elan; `formal/lean-toolchain` pins the version, which
elan fetches on first use.

```text
just formal-build              # check the proofs, build the oracle
just test-formal               # and hold the Rust to it, 200 seeds
just test-formal 1000 5000     # 5000 seeds from 1000
just test-formal-short         # 50 seeds, or a notice where Lean is not installed
```

Where it runs: `just test` ends with `test-formal-short`, so a change to a
modelled rule is held to the model before it is pushed, where Lean is
installed; CI's `formal` job asks the first thousand seeds on each push;
and the nightly `formal (long)` workflow asks ten thousand more, from a
seed each run moves on, so that the nights cover seeds no push asks. See
[Continuous integration](ci.md).

A generated case that hangs ends the run rather than stalling it: every
suite's seeds come from `env_seeds`, whose watchdog takes a seed that runs
past `FORMAL_CASE_SECONDS`, 60 by default, for a hang, writes which seed
it was and how to run it alone (`FORMAL_PLACES_SEED=1234
FORMAL_PLACES_COUNT=1`), and exits. `ask_seeds` draws its batches from
those seeds, and the time a batch takes the oracle is not counted against
its last seed. The `oklch` hang of an endless chroma
was found by bisecting seeds by hand.

`test-formal` asks 1,830 questions a seed, of nine kinds: `binary` and
`eval` for every operator, `fits`, `satisfies`, `accepts`, `conforms`,
`join`, `widened` and `of`. Besides values at random, each seed writes one as a
motion, a profile, a finish or a material is written, right or wrong in a
way the reader tells apart, and asks `satisfies` of its type and `accepts`
of it, each magnitude one the reader takes. A second test, `expressions_agree`, writes ten expressions a seed over
three names of generated types, each holding a value of its type, over a
model of two slots of generated types and a theme of one
entry, with `t`, `window`, `pressed`, `hovered`, `enabled` and a bare word among the
names, and asks each field of a finish, whose `albedo` is a colour or a
gradient and which random expressions seldom reach. A quarter of the
expressions are joins a run makes one side of, an `if`, an element of a
list of both and a field of one of two records, each side as often a
whole or a bare number, or a list or a record of one, as anything: where
a run makes a whole number of a bare number's type. It has the Rust parse, type and evaluate each,
and asks the model's `synth` and `evalAll`: the type and whether it is
refused must be the model's, and the Rust's outcome one of the model's, a
refusal for either reason being `null` to both. A call of `fixed` or
`signed` is written only as a whole expression; where one is, or a string
with holes, no string's text in the outcome is compared; and `fill` only with a count written out, `0`, `1` or one no
whole number: the model knows neither the text nor the length. A
thousand seeds of both take about twenty-five seconds. A third,
`checks_agree`, writes ten expressions a seed as a want's forms are written
-- words, forms of arguments right and wrong, `own` and `own` less a
length, sides of an edge, gradients, finish and carve records, lists of
measures, widths and finishes, `if`s of them, and expressions at random
-- over names of generated types, some a finish record held, and asks the
check pass and `checkAt` of each at every want, at a `for`'s end, and
`keySays` of each as a `for`'s key. A fourth, `complete_checks_agree`,
asks a complete check of the same expressions, over names of types a
complete load gives a name (none with an unknown or a number of unknown
unit, which a complete check says of a binding where it is bound), and of
the plain ones, which the theorems are of, holds it to saying something
just where `checkAt` does or `sureAt` is not sure -- `keySays` or
`Ty.unsure` of a key. Silence where the model is not sure is a hole in
what a complete load promises; something said where it is sure and says
nothing, a false alarm of a complete check.

What a suite skips or answers alike in every case it holds to nothing, so
the tests that skip or that a generator could make one-sided fail on too
little, each floor well under what was measured: `expressions_agree`
fails where under 30% make a value, or under a quarter are refused or not
refused (about 52% and 40% are); `checks_agree` where under 1% of checks
say nothing (about 4% do, which are where a hole would be);
`complete_checks_agree` where under half the expressions written are of
names a complete load gives (about 88%), under half its checks are plain
(about 77%), or under 1% of the plain ones say nothing (about 4%). The
derivation, places and binding tests fail the same way on too few values,
uses and documents loaded. The law tests run in `just test`; one,
`what_an_expression_makes_is_of_its_type`, is `expr_sound` of the Rust
alone, of every expression the generator writes, joins as often as not, not
only the plain ones:

```text
cargo test -p fairlightui-formal-tests --test law_tests
```

**The element page's places** (`tests/places_oracle.rs`, in
`just test-formal`): generated documents, each one property over names
bound to literals, at a ratio, a whole number, a length and a motion; every
whole number `literal::placed` would make bare is made bare in the model's
expression, and the oracle's `widens` must hold of the edit. A loop over a
list is the most likely wrapping, and its list half the time one an `if`
chose, since a loop's binding holding the list the `if` did not choose is
the rarest thing it asks: a thousand seeds hold about a hundred such
loops, and dropping that hold is caught in each half of them. A third of
the documents instance a component inside an `if`, about one in six not
built, and not reading such an instance's scene is caught in the first
five hundred seeds. Seeds come
from `FORMAL_PLACES_SEED` and `FORMAL_PLACES_COUNT`.

**Text summaries** (`tests/text_oracle.rs`, in `just test-formal`):
twenty texts a seed, each cut into up to eight pieces, a quarter of them
empty, of chars picked mostly from `\n`, `\r` and `a`, and otherwise one of
each UTF-8 length and either side of each boundary between them, up to
`\u{10ffff}`. The Rust's `TextSummary::of` of the whole and of each piece,
and its `add` of the pieces from the left and from the right, must be the
oracle's. Seeds come from `FORMAL_TEXT_SEED` and `FORMAL_TEXT_COUNT`.

**Whole documents** (`tests/binding_tests.rs`, in `just test`). Every
theorem starts from `Holds tys vals`: each name holds a value of its
type. The model has names and not the walk that binds them, so
the Rust is held to it here. Two thousand documents a run are generated,
each with `let`s at the top and in the scene, loops over lists and counts
with an index, an `if` with a `let` in an arm, and a component written in
the file whose props are declared and given arguments, every expression of
a type the generator chose over the names before it, numbers as often a
join of whole and bare as not. Each the check pass loads without a word is
drawn, and every binding the evaluator makes is matched with the type the
check pass gave it, by the expression it binds, which both read from one
AST: under the `formal` feature, `formal::recording` writes down both. The
value must be of the type (`check::conforms`, the model's `conforms`),
and every binding must have one. Seeds come from `FORMAL_DOCS_SEED` and
`FORMAL_DOCS_COUNT`.

The oracle can be asked by hand, one JSON query a line, as
`formal/Oracle.lean` documents:

```text
echo '{"satisfies": ["length", {"num": "pct"}]}' > /tmp/q.jsonl
formal/.lake/build/bin/fairlight-oracle /tmp/q.jsonl
```

To try a change to the model against the tests without the whole build,
rebuild the executable, `lake build fairlight-oracle`: `lake build Oracle`
builds the module and leaves the binary the tests run as it was, so a
mutant built that way is never asked anything.

## Keeping it true

A change to `check::Ty`, `fits`, `binary_ty`, `env::binary_values`, `Ty::join`, `Ty::widened`, `Ty::of`, `Ty::elem`, `conforms`, `whole`,
`satisfies` for a modelled want, or a reader in `props.rs` for one, changes
the model too:

1. Change the Lean, in the file the table above names.
2. `just formal-build`. A proof that breaks says which law the change
   broke; decide whether the law or the change is wrong.
3. `just test-formal`. A disagreement says where the transcription and the
   Rust differ.
4. A change to what `crates/fairlightui-buffer/src/summary.rs` counts
   changes `Fairlight/Text.lean` the same way, and `just test-formal`'s
   `text_oracle` holds the two to each other. A change to how it counts
   the same things changes nothing in Lean.
5. A new constructor in `Ty` or `Value` goes in `Fairlight/Json.lean`,
   `crates/fairlightui-formal-tests/src/lib.rs`'s encoding, and its
   generators.

The Rust side reaches what is private through `fairlightui_lang::formal`,
behind the `formal` feature, which only the test crate turns on.

`test-formal` was once only in CI and by hand, and the model drifted
unnoticed: 66dcfc0 made the Rust refuse a colour or a finish scaled by a
number with a unit, and the model went on taking one until the oracle tests
next ran, 111 of 370,000 answers later. `just test` now runs fifty seeds of
it where Lean is installed; run more, `just test-formal`, after a change to
a rule the table under [What is modelled](#what-is-modelled) names.

## What is not covered

- **A grain**, which a material's table reads.
- **A form's argument of several types**, at a property, for the union
  theorems: a call's arguments are no place (`Pick`), so `Ty.exact` asks a
  form's arguments to have no union, and `prop_no_false_alarm_some` and
  `_every` leave such a form out.
- **A count written as a number**, `steps = 0`, whose bounds `check` holds
  by the property's name: a magnitude, which the model has not.
- **A `for` loop**, and its count `a .. b`, the one place `..` is written:
  a loop binds names rather than making a value, and the binding tests
  hold its variables to `Holds` (see [Running it](#running-it)). Its
  ends are `checkAt .int`'s, and its key `keySays`'s, above.
- **A component's generic parameters**, held to their four uses and
  joined where passed on: the model has no components.
- **Operators on all but numbers**, and expressions with a part not plain,
  are held to the model by the differential tests only; see above.
- **A string's text where the model has none**: of a string with holes,
  of `fixed` and `signed`, and of a material's `name`, which only
  the table knows. The model gives each as the empty text, which is of the
  type the check pass gives it, `str`; no rule of the model reads a
  string's text but `model[i]`, which the plain expressions hold to a
  string of known text, and `==`, whose answer the model has as either.
- **A slot named by one of several texts**, `model[p.slot]` over a table
  of slot names: the name `p` holds one of them, and T2 of every value of
  the names fails where it holds the one whose slot is not of the type the
  check pass joined. A union of texts an expression makes,
  `model[if c { "a" } else { "b" }]`, would be `prop_no_false_alarm_every`'s,
  but the plain expressions are T1's and T2's too, which a name's union
  breaks.
- **A union at a property, for every value of the names, a name's type
  having one.** A name of a union type holds one value, which need not be
  the refused member's, so `prop_no_false_alarm_some` says that some values
  of the names make a refused run, not all; `prop_no_false_alarm_every` has
  every value where only the expression makes unions.
- **The element-level checks**: an unsized `stack`, a slot written by its
  input's controller, a bound element's `id`, two nodes of one id and the
  like. They are rules of thumb rather than
  rules of a type system.
- **Diagnostics' words.** The model says whether, not what.
