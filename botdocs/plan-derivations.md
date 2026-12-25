# Derivations: every literal behind a value, editable

A proposal and plan: values that carry how they were made, an editor that
shows that structure and edits every literal in it, and a formal model and
test suite that say it is right. Written December 2026, after the finish
page gained drafted edits; nothing here is built yet.

## Contents

- [The problem](#the-problem)
- [What it would be like](#what-it-would-be-like)
- [Grounding](#grounding)
- [The design](#the-design)
- [What is proved and what is tested](#what-is-proved-and-what-is-tested)
- [The plan](#the-plan)
- [Progress](#progress)
- [Risks and open questions](#risks-and-open-questions)
- [Decisions](#decisions)

## The problem

The element page edits a value only when the value *is* a literal, reached
through names. A colour evaluates to `Value::Colour(c, Some(Lit))`
(`value.rs`), the `Lit` travels with the value through `let`s, `defs`,
lists, loops, props and theme roles, and the page rewrites the literal it
names. Arithmetic drops it. So `finish = { albedo = base * 5 }` has no
editable albedo: the page says "made by arithmetic" and stops, although
`base` is a literal two names away and `5` is written right there.

The same wall stands in front of the rig (a field that reads the model, or
`normalize` rescaling what was written), of numbers in materials written as
expressions, and of every layout number. A document written well -- named
constants, a few derived from others -- is exactly the one the editor can
do least with.

In the vocabulary below: what the toolkit has is *where-provenance*, the
literal a value was copied from. What it needs is *how-provenance*: the
expression that made the value, down to every literal that fed it.

## What it would be like

Pick a surface, and each property of its finish is shown as the expression
that made it, with the value of every part beside it, down to literals:

```
albedo     base_color * 5                       #55ffaa
             base_color = palette.teal           #11331f     theme.fui:12
               teal = #11331f       [edit]       used by 14 surfaces
             5                      [edit]
roughness  0.4                      [edit]                    doc.fui:7
emission   if model.on { glow } else { #000 }   #ffcc00
             model.on               true         live state
             glow = #ffcc00         [edit]
```

- The inner values are what give the leaves their meaning: the `* 5` is
  visibly why the teal is bright.
- Every literal is editable in place, as a colour or a number, keeping its
  unit, through the existing drafts, undo and commit.
- Each literal says how many surfaces in the frame it reaches, and whether
  it is in another file -- the prelude, a component -- whose edit reaches
  other documents.
- The property itself keeps a slider. Moving it solves back along the
  expression for one chosen literal: lighter albedo, with `base_color`
  absorbing the change, so `base_color` becomes `target / 5`. Today's
  element page is the case where the path is the identity.

Model state, `t` and host values are shown and not edited. An `if` shows
its condition and the branch taken. A literal reached twice is shown once
and then as "(as above)". Structural edits stay with a text editor, except
one: *make this a literal here*, which replaces a subexpression by its
present value, so one surface stops sharing a constant.

The rig is the same thing: `normalize` is a node in the expression, and a
field the document does not write is a leaf in the prelude with an
*override here* that inserts it. So is the browser's property list, whose
`written`/`value` pairs (`source::Field`) become expandable trees.

## Grounding

This is well-trodden ground; the design takes its shape and its laws from
these, cited from memory and to be checked against the papers when they are
fetched. Each is added to the [bibliography](fairlightui-bibliography.md).

- **Sketch-n-Sketch.** Chugh, Hempel, Spradlin, Albers, *Programmatic and
  Direct Manipulation, Together at Last*, PLDI 2016. The nearest prior art:
  a program draws SVG, every number carries a trace of the literals and
  operations that made it, and a drag on the output solves the trace for one
  literal, picked by heuristics or by freezing the others. Followed by Mayer,
  Kunčak, Chugh, *Bidirectional Evaluation with Direct Manipulation*, OOPSLA
  2018, which pushes output edits back through the whole evaluator. Their
  experience says where it is hard: which literal absorbs a change, and edits
  that change control flow.
- **Programs that explain their work.** Perera, Acar, Cheney, Levy,
  *Functional Programs that Explain Their Work*, ICFP 2012: evaluation
  traces, sliced backward from part of an output to the program and input it
  needed, and forward from part of an input to what it determines, the two
  slices a Galois connection. Ricciotti, Stolarek, Perera, Cheney, ICFP 2017,
  extend it to effects; Perera et al., *Linked Visualisations via Galois
  Dependencies*, POPL 2022 (the Fluid language), apply it to charts linked to
  their data, which is the browser and the element page with proofs.
- **Data provenance.** Buneman, Khanna, Tan, *Why and Where: A
  Characterization of Data Provenance*, ICDT 2001: where-provenance, which
  `Lit` is. Green, Karvounarakis, Tannen, *Provenance Semirings*, PODS 2007:
  how-provenance as the expression that combined the inputs, which a
  derivation is.
- **Dependency.** Abadi, Banerjee, Heintze, Riecke, *A Core Calculus of
  Dependency*, POPL 1999, and Cheney, Ahmed, Acar, *Provenance as Dependency
  Analysis*, DBPL 2007: the form of the completeness law below, that what a
  derivation leaves out cannot affect the value -- noninterference. Dynamic
  program slicing, after Weiser, *Program Slicing*, ICSE 1981, is the same
  idea for imperative code.
- **Lenses.** Foster, Greenwald, Moore, Pierce, Schmitt, *Combinators for
  Bidirectional Tree Transformations*, POPL 2005 and TOPLAS 2007. Evaluating
  along one path is `get`, solving for the chosen literal is `put`, and the
  laws that make dragging trustworthy are GetPut and PutGet.
- **Small scopes.** Jackson's small scope hypothesis (Alloy), and Runciman,
  Naylor, Lindblad, *SmallCheck and Lazy SmallCheck*, Haskell Symposium
  2008: most bugs show on small inputs, so check every input up to a bound.

## The design

### A value carries its derivation

`Lit` generalises to an optional handle on a **derivation**, a node in a
small DAG built as the value is computed:

```
Derivation
  Literal { site, ty, unit }      a literal written in a file: editable
  Op      { op, span, args }      an operator, a builtin call, a field, an index
  Name    { name, span, of }      a name as written, and what it is bound to
  Cond    { span, test, taken }   the condition and the branch taken
  Model   { path }                a model slot's live value
  Time | Host | Opaque { why }    `t`, what a host put there, anything else
```

Each arm of `env::eval` that makes a value makes its node from its operands'
nodes. A bound name holds the value it was given, derivation and all, so a
`let`, a `defs` entry, a loop variable (an element of a list), a prop (the
caller's argument, in the caller's scope, or the default, in the
component's), a theme role and a record field all lead back where they
should, by the evaluator's own rules. This is how `Lit` works today and the
reason to keep that shape: the alternative, resolving names again from the
AST after the fact, is a second resolver that has to agree with `eval` on
shadowing, scopes, instances and the prelude palette, and would drift.

The derivation-building in the real evaluator is kept as dumb as possible:
each arm makes its node and does nothing else. Everything clever -- solving,
ranges, counting uses, rendering -- is in a crate that consumes derivations,
so the evaluator need only be a faithful producer, which is what the
differential tests can hold it to.

Derivations are built only on frames an editor asked for, the frames that
already carry `Scene::sources`, in an arena per frame. Values compare equal
whatever their derivations, or memoising and reuse would see every frame as
changed. A frame not explaining pays an empty pointer per value.

### What the editor is sent

The editor names the node it is looking at, as it turns sources on now, and
the scene's `Sources` carries that node's properties as derivation trees,
cut off at a depth and with a long list shown as "element i of [...]". The
element explained, and the elements around it whose props it reads, are
built afresh on that frame rather than reused, so the trees are of this
frame.

### Editing a leaf

An edit is a `SourceEdit` of the literal's site, through `Revision::Edit`:
drafted, undoable, written on commit, all as now. A colour gets the L*C*h
sliders, a number a slider, and units stay as written. Its range is:

- the schema's, where the path from literal to property is the identity, as
  for material fields now;
- the property's range carried backward through the path where every step
  inverts: an albedo channel in [0, 1] makes `base` in `base * 5` lie in
  [0, 0.2];
- otherwise a relative scrubber: logarithmic for a factor, additive for a
  term.

How many surfaces a literal reaches is counted from the frame's own
derivations, so it is exact for the frame and costs nothing more.

### Driving the result

The property's own slider moves the result, and one literal, chosen by the
user from the leaves (the nearest editable one by default), absorbs the
change. Each step of the path is inverted locally: `* k` divides, `+ k`
subtracts, a colour's channels separately, `mix` is linear in each
argument, and sRGB's transfer function is monotone. A monotone step with no
inverse written is solved by bisection. A step that does not invert -- `min`,
`max`, the test of an `if` -- stops the solve there, and the leaves past it
cannot be chosen.

A solve is previewed by *replaying* the derivation with the new leaf, which
needs no reparse, and confirmed by the scene the drafted edit makes.
Replaying is only right while the edit does not change which way an `if` or
a loop goes; see the laws.

## What is proved and what is tested

### A core calculus, self-contained

A crate of its own, `fairlightui-derive`, with:

- **values**: numbers with units, colours, booleans, strings, lists,
  records;
- **expressions**: literals, names, `let`, a field, an index, `if`, unary
  and binary operators, the builtins that matter (`mix` and the colour
  functions), a loop over a list, and components as calls with named
  arguments, defaults and a body;
- **a resolver**: each use of a name to its binder -- a `let`, a loop's
  variable, a prop and whether it was passed, a file binding, the prelude's
  palette, `theme.x`, `model.x` -- by the language's shadowing rules;
- **a reference evaluator** to a value and its derivation, and **replay**;
- **local inverses** for each operator and builtin, and the solve along a
  path.

What it leaves out is everything that does not bear on where a value came
from: elements, layout, drawing, the model's writes and memoising. Model
reads and `t` enter as opaque leaves.

### The laws

Over the calculus, in Lean, as a second model beside the check pass's:

1. **Erasure.** Tracing does not change values: the value of
   `evalD e ρ` is `eval e ρ`. What makes it safe to trace on editor frames.
2. **Replay.** A derivation makes its value again: `replay d = value`.
3. **Completeness**, as noninterference. Changing any literal that is not a
   leaf of `d` does not change the value. What makes "every literal that
   matters is shown" a theorem. An `if`'s test is in its node, so a literal
   that could turn it is a leaf; the branch not taken is not, and nothing in
   it changes the value.
4. **Local edits.** Where an edit to leaf `l` leaves every `if` and loop
   going the way it went (the *trace validity* of Perera et al.),
   re-evaluating the edited program is replaying `d` with `l` changed. What
   lets a drag be previewed without a reparse. What is proved
   (`local_edits`) is the half that says the two agree where both make a
   value; that the replay succeeds wherever the decisions hold is not, and
   neither replay nor theorem says the edited program still makes a value:
   one may refuse in a `let` the value never reads, which only the reload
   finds.
5. **The lens laws** of solving. PutGet: solve for target `v`, re-evaluate,
   and get `v`. GetPut: solving for the present value changes nothing. Over
   ℚ, with sRGB's transfer function an opaque monotone bijection stated as
   axioms. Over `f32` they hold within a tolerance, which is a test's claim
   and not a theorem's.
6. **Equality ignores derivations**, so memoising and reuse are unchanged.
7. **Resolution.** The resolver is a function of the program alone, and
   every use of a name it resolves is bound where the evaluator binds it.

### How it relates to the check pass's model

The model in `formal/` is *abstract*: no magnitudes (`.hex` is `.colour`),
every outcome some run could have, and an environment that is a flat list
of names already bound -- no `let`, no scopes, no loops, no components. The
binding tests in `fairlightui-formal-tests` stand in for the walk that binds
names. That model is right for what it proves, that the check pass never
complains of a document that works, and cannot be stretched to this:
derivations need concrete values, and they are most interesting exactly at
loops and components, which it has not.

So the derivation model is a second, concrete one. What the two can share is
the **resolver**: it is syntax and scoping, with no values in it. Built once
for the concrete model, it can later be put in front of the abstract model
to give the check pass's model `let`, loops and components, with the same
scoping rules held to the Rust once. A further theorem then becomes
statable: a concrete value conforms to the type the abstract model gives the
same expression, through loops and components, which `formal.md` lists as
not covered. That is optional, and the derivation work does not wait on it.

### The tests

- **Exhaustive, to a bound.** Every program up to depth 4 over two literals
  of each kind, two names, every operator and builtin, one `if`, one loop
  and one component, each checked against laws 1 to 7; law 3 by perturbing
  every literal in turn and law 4 by editing every leaf. In `just test`,
  with the bound low enough to run in seconds and a larger bound behind an
  environment variable.
- **Generated, beyond the bound**, with shrinking.
- **Three ways, differentially**, on the same programs: the Lean model as
  oracle, the core crate, and `fairlightui-lang`'s evaluator with
  derivations on, agreeing on values, on leaves and on solves. The existing
  oracle harness and JSON bridge (`formal/Fairlight/Json.lean`) carry over,
  and the binding tests' document generator already writes `let`s, loops,
  `if`s and props.
- **Law tests in plain Rust**, so a law the Rust breaks fails `just test`
  without Lean, as the check pass's laws already do.

### The gap no proof closes

The theorems are about the calculus. That the shipped evaluator builds the
same derivations as the calculus, on what they share, rests on the
differential tests, as the check pass's model's guarantees already do. The
producer being dumb is what keeps that gap small.

## The plan

Each phase ends with `just test` passing and its laws holding; none needs
the next to be useful.

1. **The core calculus in Rust.** `fairlightui-derive`: values, expressions,
   the resolver, the evaluator with derivations, replay. Exhaustive and
   generated tests of laws 1, 2, 3, 6 and 7. No Lean yet, no viewer changes.
   This is the phase that finds out whether the shape is right.
2. **The concrete Lean model.** The calculus transcribed, with proofs of
   laws 1 to 4 and 7, and the oracle wired into `fairlightui-formal-tests`
   against the core crate. Documented in `formal.md`.
3. **Solving.** Local inverses, the solve along a path, ranges carried
   backward; laws 5 tested in Rust, then proved over ℚ in Lean.
4. **Derivations in the real evaluator.** `Lit` folded into derivations;
   `eval`'s arms make nodes; the explained node opts out of reuse; the
   three-way differential tests. Measured: how much slower an editor frame
   is with derivations on, on the compressor and on a generated large
   document.
5. **The browser, read-only.** The selected element's properties as
   expandable trees. The first thing a user sees, and it edits nothing.
6. **The element page on derivations.** Leaves edited in place, blast radius,
   *make this a literal here*, and the property sliders driving the result.
   The element page's present literal-only path removed.
7. **The rig and layout numbers** on the same machinery, the rig's `override
   here` inserting a field the document does not write.
8. **Optional: the shared resolver in front of the abstract model,** giving
   the check pass's model `let`, loops and components, and the conformance
   theorem across them. Components' generics after that, if wanted.

## Progress

- **Phase 1, done.** `crates/fairlightui-derive`: the calculus, the
  evaluator with derivations, the resolver, replay. Its laws -- erasure,
  replay, completeness, local edits, that a replay reads only leaves,
  equality ignoring derivations, resolution -- are checked on every
  expression up to three nodes (four with `DERIVE_SIZE=4`, about a million
  programs) in five contexts, and on generated deeper programs
  (`DERIVE_COUNT`). Each check was shown to catch a deliberately broken
  derivation. Two design points came out of it:
  - **Replay is lazy.** A container's elements are found reading only what
    decides its shape, and only the element read is replayed, so a replay
    reads no literal that is not a leaf.
  - **An index is a decision**, like an `if`'s test: a replay whose index
    names another element diverges. This keeps replay structural, which the
    Lean model needs, and costs nothing an editor uses.
  It also found a bug in itself: an index or loop over a model list panicked,
  its elements having no derivation.
- **Phase 2, mostly done.** `formal/Fairlight/Derive/`: the calculus with
  scalars, `let`, `if`, `and`/`or`, builtins, lists, records, indexing,
  fields and loops, with the operators as parameters, so the laws hold for
  any operator semantics. Proved, on the standard axioms alone: erasure,
  replay, local edits, congruence of replay on leaves and of `elements` and
  `keys` on shape, and completeness. Not in the model: components (a `let`
  around a body, not modelled apart) and the resolution law.
- **Phase 3, begun: ranges carried backward, by replay.** No local
  inverses yet. `fairlightui_lang::replay` makes a derivation again with one
  literal written otherwise, each operator and function applied by the
  evaluator itself (`eval` of the operator over names bound to the parts
  made again), a read of the model or the host read back from what the
  derivation says it came to (which it writes exactly, and a page rounds
  to show: a colour as the hex literal that is it, or else, a light or a
  colour scaled, as `linear_rgb(r, g, b)`, the language's one exact
  spelling of a colour, which is what it was added for: `tests/read_back.rs`), and nothing where the edit would change a decision: an `if`
  taken the other way, an element read by an index the edit moved, or an
  element or a field the read did not take but the frame makes all the
  same refusing (`{ a = base * 2, b = [1][floor(base)] }.a`). `replay::span` steps out from where the
  literal is written, doubling, and halves back, to where what it feeds
  leaves the place's span or a decision changes; a side that never does
  ends where the slider's guess would. `literal::spans` uses it for every
  number below an operator or a function under a place with a span, so
  `exposure = base * 2` slides `base` from 0 to 2. `tests/explain.rs`
  `a_solved_span_keeps_what_it_feeds_within_its_place` holds the replay to
  the evaluator: each literal is written at nine points across its solved
  span and a frame built of each, whose field must be within the place's.
  `replay::solve` finds where the chosen literal makes what it feeds come
  to a target, stepping toward it, doubling while it comes nearer, halving
  where a step would change a decision, and halving back once past it, or
  the nearest it found where nothing reaches it. The lighting page gives a
  field made of arithmetic a slider of its own over the field's span, which
  moves the chosen literal so: `key_intensity = 0.5 * 2` dragged to 1.76
  writes `0.88 * 2`. `tests/explain.rs`
  `solving_for_a_field_moves_the_literal_to_what_makes_it` holds the lens
  laws to the evaluator: GetPut, that solving for what a field comes to
  gives what is written, and PutGet, that a frame made with what solving
  for a target gives comes to it, where any number does.

  Not done: a field's own slider on the element page, whose properties are
  colours, which solving one number at a time does not reach (see "Solving
  for a colour" below); the
  heuristics for which literal absorbs a change, which is the one chosen;
  and any proof (law 4 is held to the replay by test; see phase 4). A replay sees no refusal outside the expression it makes
  again, such as a `let` nothing it reads reads. A solved literal is
  written to as few places as keep what it feeds within a ten-thousandth of
  the slider (`literals::solve_edit`), which `tests/solve_edit.rs` holds to
  a frame. Solving a span costs about 2.4 ms a scene on the
  compressor, in release, beside 3.7 ms placing its literals and a 6 ms
  frame; measured again on a busier machine after a replay learned to see
  a read's other elements and fields refuse, 3.7 ms, where the replay
  before it took 4.7 ms on the same tree.
- **Phase 4, first cut done.** The language explains each property the
  browser is told of (`source::Field::derived`, a `source::Derived` tree),
  in `crates/fairlightui-lang/src/doc/explain.rs`. Rather than put a
  derivation on every `Value`, it builds one beside the evaluator: every
  value and every choice it shows is the real evaluator's, in the same scope,
  so only the structure can be wrong; a scope keeps each name's derivation
  beside its value (`Env::push_explained`). Completeness is held against the
  language itself by rewriting each literal of a document and checking what
  it is no leaf of (`crates/fairlightui-lang/tests/explain.rs`), a check
  shown to catch a broken derivation.

  The core crate against the language: `crates/fairlightui-derive/tests/
  language.rs` writes generated programs of the fragment both have (a
  document's `let`s, and expressions without the calculus's `let`, `for`
  and components) out as documents, and requires the same leaves of each
  either way, in both directions, so a leaf the language shows that does
  nothing is caught as a missing one is. 70,000 programs, 21,000 of which
  made a value both ways, found no difference in the leaves. It found one
  in the language's semantics: a colour, a finish or a gradient scaled by a
  length (`#804020 * 4px`), which the language took and the calculus
  refused. The language now refuses it too, in the evaluator and the
  checker. The language's checker warns of an ill-typed part of an `and`
  or an `if` that is not taken, as the calculus does not; the test reads
  that as no difference.

  The language's replay against the language: in the same test file,
  `the_language_replays_what_an_edited_document_makes` writes every leaf of
  a generated program, and every literal of an element or a field it read
  and did not take, as other literals of its kind, and requires the replay,
  wherever it makes something, to come to what the document written so
  makes. This is law 4 held to the replay an editor drags with, which the
  Lean model's `local_edits` is not about: that is of the core crate's
  replay over its own derivations. Its programs favour decisions over
  literals, and it was shown to catch a replay that ignores an `if`'s test,
  an index, an untaken element that refuses, or a record's names. It also
  counts where the replay makes nothing and the document something; that
  count found the replay made no list, tuple or record at all, so it now
  does (`How::Tuple` is apart from `How::List` for it). What it still gives
  up on is a changed decision or a material. Of 3,000 programs, 2,701
  edits replayed as the document made them and none otherwise; 410 the
  document made and the replay gave up on.

  The core crate against the Lean model: the oracle's `derive` query (see
  `formal.md`) and `fairlightui-formal-tests/tests/derive_oracle.rs`, run
  by `just test-formal`. 20,000 programs of whole numbers, booleans, lists,
  records, `let`, `if`, `and`/`or`, fields, indexing, loops and the
  builtins of whole numbers agree in value and leaves. So the chain is
  closed for that fragment: the laws are proved of the model, the Rust core
  is the model where they meet, and the language's leaves are the core's.
  Materials are in it, as a record through an opaque call. Not in it:
  components (in Rust, not Lean), and numbers with units,
  colours and the builtins that make fractions (no concrete semantics in
  Lean).

  Cost, measured on `crates/fairlightui-lang/examples/compressor.fui` in
  release: a frame that does not explain is unchanged (about 0.2 ms); one
  that does takes about 2 ms, ten times as long, since `explain`
  re-evaluates at every node and so is quadratic in an expression's depth.
  The prelude's theme and palette are explained the first time a frame
  explains, per scheme (`Program::prelude_explained`), not at load; at load
  they cost about 37 µs, under 2% of opening that document, so this is
  tidiness more than speed. A document nothing inspects makes no derivation
  at all.
- **Phase 5, first cut done.** The browser shows, beneath each property not
  written as a literal, what it was made of, down to each literal and where
  it is written. Read-only, all of it open, bounded at 16 lines a property.
- **Phase 6, first cut done: direct editing, no solving.** The element page
  (`crates/fairlightui-inspector/src/picker.rs`) shows what the picked finish
  was made of, from the `finish` property's derivation in the outline,
  each literal a switch. The chosen literal gets the first sliders: L*, C*
  and hue for a `#rrggbb`, one VALUE slider for a number, its unit kept,
  over a range set from its value when chosen (0 to twice it, at least 1)
  and held while it is dragged. The albedo's literal is chosen until
  another is. Every edit is a drafted literal edit, so undo, redo, revert
  and commit work as before, and a literal shared with other places
  changes them too. A choice is held by the literal's site, moved by the
  page's own edits, so it survives a tree that reorders under it.
  `tests/element_page.rs` drives `albedo = base * gain` end to end. The
  scene's own properties are now in the outline, so the backdrop's finish
  has a tree as well.

  The page scrolls (a `scroll = vertical` box; the viewer's layers were not
  drawn scrolled until this, see `Layers::drawings`). A literal that other
  elements are made of too says how many (`doc.fui:1, in 2 more`), not
  counting the elements the picked one is inside, since an instance that
  passed it down as a prop is the same use.

  Literals are read and written by the language, not the page
  (`fairlightui_lang::literal`): `Literal::read` parses a site's text with
  the real parser, and `Literal::write` writes one that reads back as the
  same kind, unit and value, which its tests hold of every kind over random
  values. The page matches on the kinds with no catch-all. A number is
  written as finely as the slider's steps (thousandths) or as it was
  written, whichever is finer, so a slider that did not move writes
  nothing.

  Each literal is edited as its place takes it (`literal::placed`). A
  derivation's made nodes say their operator or function (`How::Op`,
  `How::Call`), and the walk goes down from each property's schema want:
  a colour function's fraction arguments (the table in
  `env::colour_function`, which the checker reads too), `lerp`'s third, a
  factor of a product, a finish's fields, forms' arguments, both arms of an
  `if` and its test as a boolean. Every property of the outline is walked
  and a literal's places are met over all its uses, so a name used as a
  factor and as a seed stays whole. The page then gives `1` where `darken`
  takes a fraction a 0-to-1 slider and writes it as `0.75`; a boolean gets
  TRUE and FALSE switches, one undo step. The checker's wants carry no
  bounds, which is why `Place::Fraction` comes from the colour-function
  table and not from `Want`.

  `tests/explain.rs` `an_edit_as_a_place_takes_it_says_nothing_new`
  rewrites every literal of a document as its place takes it and holds
  each to a complete load and a frame per scheme. It caught a product of
  two bare numbers placed as factors under `seed`, and the name used two
  ways.

  Proved in Lean of the one edit that changes a literal's kind, a whole
  number made bare where a fraction or a factor goes
  (`formal/Fairlight/Proofs/Places.lean`, `widened_reads`). The check
  model cannot tell `2` from `2.5`, as `satisfies .int` takes a bare number,
  but its evaluator and reader can: an index, a count and a whole-number
  property take only a whole number. The walk's rules are `widens`, and the
  theorem says an edit it allows makes no run refused and no value the
  property refuses that the expression as written did not; it would have
  caught the `seed = 2 * 3` product. Every other edit keeps a literal's
  kind, which the model does not tell from the one it was.
  `crates/fairlightui-formal-tests/tests/places_oracle.rs` holds the Rust
  walk to it: generated documents, every whole number `placed` would make
  bare made bare, and the oracle asked whether `widens` holds. It found two
  holes in the walk, both fixed: a literal used twice in one property took
  the place of the first use reached rather than meeting both
  (`seed = floor(lerp(0, 4, c)) + c` let `c` be a fraction), and the branch
  of an `if` a run did not take was not seen, though the test, or an edit
  of it, can change which is taken. A derivation now keeps what the run
  did not take in `Derived::untaken`, which the walk reads and the leaves
  do not.

  A prop given to an instance is placed by the type its component declares
  it, which the outline's `Field::declared` carries as written and
  `parse::parse_type` reads back; one it is not declared, `pin` or `grow`,
  is its box's and takes the schema's common want. Which side of a product
  scales is read from `Derived::bare`, set from the value, not its text.

  A material named in a file is a part of the tree like a literal
  (`How::Material`, with the names of the materials in scope there, from
  `Env::materials_named`): chosen, the page lists those names as switches
  where the sliders go, and writes the one chosen where the name is, one
  step to undo. The calculus has no materials, so the differential tests
  are unchanged; the edit test holds every name offered to a complete load.

  The core calculus has materials too (`Program::materials`,
  `Data::Material`, `How::Material`), so the language's leaves of a
  material are held to the core's (`tests/language.rs`) and the core's to
  the Lean model's (`derive_oracle.rs`); see `formal.md`.

  A material is made of its definition: the name's one part is its entry
  in a `materials` block, explained as a record of its fields in the scope
  load evaluated it in (`explain::definition`). So a material's numbers
  are leaves of every finish that names it, placed by `schema::MATERIAL`'s
  wants and, for the fields from 0 to 1, as fractions
  (`schema::MATERIAL_FRACTIONS`, a bound the checker does not hold, as a
  colour function's fraction is), which the page's sliders read too, so a
  fraction's slider runs from 0 to 1 because the schema says so
  (`picker::Field::bounds`). There is no second route: the page's
  and the browser's material sliders and lines read the definition off the
  finish's tree (`literal::material`), and `Sources::materials` is gone.
  The page shows a material's numbers as its labelled sliders and its
  tree stops at the name. A finish that names no material has no material
  sliders, where it had the prelude's `default`'s, an edit of which
  changed every surface that names none.

  Uses outside properties are held as well as the properties
  (`Outline::uses`): an element-level `if`'s condition, a `for`'s count,
  list and key, the `lighting` block, and every name read in a block the
  frame did not build or drew as a placeholder.

  A component that a block the frame did not build would instance has its
  scene read too, in a scope made from its defaults (`Pass::unbuilt_scene`),
  quietly: what making that scope warns of is dropped, and a definitions
  module first evaluated there is evaluated again by the first instance
  built.

  A definitions module makes its names apart, leaving out alone one that
  will not evaluate, so its record (`How::Defs`) holds none of its names
  to a read of another, where a written record holds every field a read
  does not read, since those are made with it and may refuse.

  What is made where it is bound is held, read or not (`UseOf::Finish`,
  `Default` and `Bound`): a palette's or a theme's entry to a finish, a
  prop's default to the type declared, and a `let` that nothing else reads
  as a factor, the widest place the walk has, so that it is still made,
  unless it is made only of literals, lists, records and names.

  Gaps: a list or a record written in a `let` nothing reads holds its
  parts, as one in a factor does, though nothing makes it.

  Bare words such as `vertical` are leaves, `How::Word`, which the
  inspector switches among the words their place takes, less those bound
  where the word is written (`How::Word::bound`), since written there one
  would read the binding. In the calculus a word is a literal, `Lit::Word`,
  and the laws hold of it where the word written is bound to nothing; see
  `formal.md`. The language's replay of an edited word, and its leaves
  against the calculus's, are held in `crates/fairlightui-derive/tests/
  language.rs`.

  Rough edges: strings are shown but not edited; a shared literal says how
  many it feeds and not which.

- **Phase 7, first cut done.** The lighting
  page (`crates/fairlightui-view/src/lighting_page.rs`) lists each field of
  the rig, each from the outline's `UseOf::Rig` uses: the document's, or,
  where it does not write one, the prelude's, which the pass explains as it
  does a theme role (`PreludeExplained::lighting`), so a prelude field is a
  tree of the prelude's literal and is edited there, as the element page
  edits the prelude's theme. `Sources::rig` says which fields the document
  writes. The chosen field's tree and its literals' sliders
  are the element page's, factored out into
  `crates/fairlightui-inspector/src/literals.rs` (`Tree`, `Chooser`), which both
  pages now use. *Override here* is an insertion
  (`source::Insertion`, a `SourceEdit` of nothing) that the language works
  out from the document's shared `lighting` block: below its last field,
  after `; ` where that field shares its line, or a block of its own above
  the scene; it writes the prelude's text, not the value in force, which
  `normalize` rescales. The viewer's own rig, the RIG page, is unchanged:
  an A/B against the document's, written nowhere until PRINT RIG. Each page
  counts the revisions the other sends, or one would wait for a scene that
  never comes. `tests/element_page.rs` drives it end to end, and
  `fairlightui-lang/tests/sources.rs` holds where an insertion lands.

  Not done: `normalize` is listed only where the document writes it, since
  the prelude does not.

  Layout numbers: the element page lists every other property the picked
  element was given below its finish, each a switch that shows it in the
  finish's place, with its tree, its chosen literal's sliders, and, where it
  is one number made of arithmetic, a slider of its own that solves for the
  chosen literal (`literals::solved`, `own_slider`, `solve_edit`, which the
  lighting page's field slider uses too). `schema::COMMON` gives a span to
  every property that is one length or ratio (`gap`, `radius`, `padding`,
  `elevation`, `grow`, `dim` and the rest); `literal::field_span` reads one
  for a page. A click picks the innermost element under it
  (`hit::element_at`): what painted there, or an element inside that one
  whose box holds the point, so a click between a `row`'s children picks
  the row, which the page shows with no finish. A length the layout
  resolves, `w`, `h`, their least and most and `basis`, is slid across the
  room it is laid out in (`literal::own_spans`, `room`): in pixels from
  none to the scene's extent on its own axis, as a share of its parent from
  0 to 100%. The scene's, not the parent's, since a row that holds no more
  than its children is no wider than they are, and would make a span as
  wide as the length moved that moved as it was dragged; the scene's own
  `size`, laid out in nothing, keeps a slider about the number. A pair,
  `size = (40px, 10px)` or `at`, is each of its two so, across and down,
  and has a slider of its own for each made of arithmetic (`SIZE X`,
  `SIZE Y`), which `literals::solved` gives only where the literal chosen
  is one that one is made of. A text's and a field's `size`, `weight` and
  `tracking`, and an icon's `size` and line `weight`, have spans in the
  schema. Not done: a pair chosen by an `if`, or read from a list, has no
  slider of its own, since the solve would be of the one arm or element
  apart from what chose it.

  Where a slider over a literal runs is declared, not guessed, where the
  literal is written for a place that says: `schema::Bounds` on a property's
  spec, `Fraction` (0 to 1, meaningless past either, which places a literal
  as a fraction) or `Span(lo, hi)` (where moving it is useful, and not a
  limit), and `number(lo..hi)` on a declared prop or slot type
  (`TypeKind::Spanned`, which the checker reads as the number it spans).
  The rig's spans, which the viewer's RIG sliders read, and the material
  fields' spans and fractions, which the element page's read, are the
  schema's; `MATERIAL_FRACTIONS` and the two pages' own tables are gone.
  `literal::spans` follows each property and use down through names, reads
  and `if`s to its literals, as the places walk does, and solves for the
  rest through arithmetic (phase 3, below): a literal written for two places
  is slid across both, from the lower low to the higher high. Elsewhere the
  slider is still guessed from the value.
  A field only another scheme's block writes is the prelude's in this one,
  and its override goes in the shared block, which that scheme's block
  still writes over there.

## Risks and open questions

- **Reuse.** An element reused from the last frame is not built and makes no
  derivation. Settled for now: a frame that says where things were written
  builds every element afresh (`Document::set_sources` clears the memo, so
  it costs what `Reuse::Off` does), and every derivation is complete. If
  explaining every element grows too dear, derivations are made on demand
  for the one element shown instead, which is harder to keep right.
- **Animation.** A derivation that reads `t` or model state differs each
  frame. The tree is kept stable in shape and its values update, or it is
  snapshotted when picked.
- **Size.** A value built by a loop over a long list could carry a large
  DAG. Depth limits, and lists shown by the element taken.
- **Control flow during a drag.** A solve that pushes an `if` the other way
  or changes a list's length invalidates the replayed preview (law 4's
  condition). The drafted reload is the truth; the preview is dropped when
  they disagree.
- **Numbers.** Proofs over ℚ, the Rust over `f32`, and sRGB's curve as an
  axiom: the tolerance the laws hold to in Rust is a number to choose and
  defend.
- **Which literal absorbs a change** is a matter of taste Sketch-n-Sketch
  found hard. The nearest editable leaf, with the user's choice remembered
  per property, is the starting point.
- **Solving for a colour.** The colour functions, `oklch`, `mix`,
  `lighten`, `darken`, `saturate` and `desaturate`, round what they make to
  eight-bit sRGB (`Color::oklch`), so each is a step function of its
  numbers, flat between steps, on which `replay::solve`'s doubling and
  halving stalls. They round on purpose, and were left so when
  `linear_rgb` gave every colour an exact spelling: `lighten(c, 0)` and
  `saturate(c, 0)` are `c` and an `oklch` written to enough places is its
  hex literal exactly, under the language's exact `==` on colours, which
  the OKLab round trip in `f32` is not; a colour at the albedo ceiling,
  `#f3dc30`, is not a hair over it, which `Albedo::coerced` would warn of
  and clamp; and what they make is a hex colour the picker and the colour
  sliders show and edit as written. Unrounded results would buy a fade
  that does not step, which no document animates (none of the 37 calls in
  the checked-in documents moves its fraction with time), and no rounding
  piled up through a chain of them. So when a colour is solved for, the
  solver wants the unrounded functions: most likely a variant of each
  that only a replay applies, leaving documents rounded, rather than
  dropping the rounding everywhere, which would also mean comparing the
  identities above within a tolerance and putting a colour at the ceiling
  through `Albedo::coerced`. Revisit as well if a document animates a
  colour function and its steps show.

## Decisions

- **Phase 8** is undecided; nothing before it depends on it.
- **The browser's read-only trees ship before the editing**: phase 5, then
  phase 6.
- **The core calculus is its own crate**, `fairlightui-derive`, depending on
  `fairlightui-core` alone, so it can be tested and modelled apart from the
  language.
