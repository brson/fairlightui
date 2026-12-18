# Issues

Warts in the toolkit and the language: what went wrong, why, and what was
done about it. An entry stays once it is fixed, as the record of why the
rule is what it is.

- [A component's root positioned its instances](#a-components-root-positioned-its-instances) -- fixed
- [The check pass and the evaluator disagreed about types](#the-check-pass-and-the-evaluator-disagreed-about-types) -- fixed
- [Numbers became counts and indexes by casting](#numbers-became-counts-and-indexes-by-casting) -- fixed
- [A finish fitted any record of its field names](#a-finish-fitted-any-record-of-its-field-names) -- fixed
- [A comparison held only its outermost numbers to one quantity](#a-comparison-held-only-its-outermost-numbers-to-one-quantity) -- fixed
- [A record type named only some of its values' fields](#a-record-type-named-only-some-of-its-values-fields) -- fixed
- [A tagged type said nothing of its arguments](#a-tagged-type-said-nothing-of-its-arguments) -- fixed
- [The check pass let through an id indexed, a range of anything and a field named twice](#the-check-pass-let-through-an-id-indexed-a-range-of-anything-and-a-field-named-twice) -- fixed
- [An edges record's edges were not held to be lengths](#an-edges-records-edges-were-not-held-to-be-lengths) -- fixed
- [A slot typed a number held a whole number](#a-slot-typed-a-number-held-a-whole-number) -- fixed
- [A join of different units was a number of some unit](#a-join-of-different-units-was-a-number-of-some-unit) -- fixed
- [A form's arguments were counted two ways](#a-forms-arguments-were-counted-two-ways) -- fixed
- [`own` was let through as any form's argument](#own-was-let-through-as-any-forms-argument) -- fixed
- [A `let` and a loop variable held a whole number of a bare number's type](#a-let-and-a-loop-variable-held-a-whole-number-of-a-bare-numbers-type) -- fixed
- [A form or a record held in a binding was not checked](#a-form-or-a-record-held-in-a-binding-was-not-checked) -- fixed
- [A list held in a binding was not held to how many it had](#a-list-held-in-a-binding-was-not-held-to-how-many-it-had) -- fixed
- [An `if` made a whole number where its type said a bare one](#an-if-made-a-whole-number-where-its-type-said-a-bare-one) -- fixed
- [A pair and a list were one kind of value](#a-pair-and-a-list-were-one-kind-of-value) -- fixed
- [A name indexed was an id](#a-name-indexed-was-an-id) -- fixed
- [A range was a kind of value of its own](#a-range-was-a-kind-of-value-of-its-own) -- fixed
- [A quantity had two units that converted](#a-quantity-had-two-units-that-converted) -- fixed
- [`format` was interpolation as a function](#format-was-interpolation-as-a-function) -- fixed
- [Every property's whole numbers were widened, but five](#every-propertys-whole-numbers-were-widened-but-five) -- fixed
- [A whole number was made bare to fit its binding](#a-whole-number-was-made-bare-to-fit-its-binding) -- fixed
- [A `for`'s ends and an instance's `id` were not held to whole numbers](#a-fors-ends-and-an-instances-id-were-not-held-to-whole-numbers) -- fixed
- [A `for`'s key was not checked, and its ends were checked by a copy](#a-fors-key-was-not-checked-and-its-ends-were-checked-by-a-copy) -- fixed
- [A generic parameter could not be passed on to another component's](#a-generic-parameter-could-not-be-passed-on-to-another-components) -- fixed
- [A bound element with no id loaded completely](#a-bound-element-with-no-id-loaded-completely) -- fixed
- [Two nodes of one id drew, and the second could not be worked](#two-nodes-of-one-id-drew-and-the-second-could-not-be-worked) -- fixed
- [A complete load took a form's word, a form held in a type and a list of carves held](#a-complete-load-took-a-forms-word-a-form-held-in-a-type-and-a-list-of-carves-held) -- fixed
- [`animates` and a path's commands were said only at a frame](#animates-and-a-paths-commands-were-said-only-at-a-frame) -- fixed
- [An `out` slot was read inside as a type its caller's need not hold](#an-out-slot-was-read-inside-as-a-type-its-callers-need-not-hold) -- fixed
- [An `in` slot bound by its name loaded, and was written](#an-in-slot-bound-by-its-name-loaded-and-was-written) -- fixed
- [The window fell behind a slow resize](#the-window-fell-behind-a-slow-resize) -- fixed

## A component's root positioned its instances

**Status:** fixed. Where an instance sits is now its caller's alone.

### What happened

Building the viewer's browser, three components from `uilib/` were laid out
somewhere other than where their callers put them:

- **`tree_row.fui`**: every line of the tree was drawn on top of the first,
  at the top of the list.
- **`scrollbar.fui`**: each list's scrollbar was at its left edge, under
  the list, rather than beside it on the right.
- **`sash.fui`**: the vertical sash between the browser's two panels was at
  the top of the browser, over its header row, rather than between the
  panels. This one went unnoticed and was committed: there was nothing to
  drag between the panels, and the sash sat over the top 7px of the
  collapse and PICK switches, drawn after them, so it would take clicks
  aimed at them. The tests clicked the centres of controls, which it did not
  cover, and never dragged the split.

In each, the caller wrote the instance into a column or a row with only a
size, `lib_tree_row { h = 16px }`, and the component's top element said
`pin = 0px`.

### Why

An instance takes placement from its caller -- `w`, `h`, `size`, `at`,
`pin`, `margin`, and so on -- and the rule was that these replace what the
component's root says *field by field* (`build::place`). A caller who wrote
only `h` replaced only the height. The root kept its `pin`, which takes a
box out of its parent's flow and places it by insets from the parent's
edges. So the instance was pinned over its caller's column, and every
instance over each other.

`pin = 0px` at the top of a component is natural to write. It is how a
component fills its own scene when its file is opened on its own, which is
how a widget is previewed and how `uilib/`'s snapshot tests open them, and
it looks right there. Nothing about it says that it also decides where the
component sits in every caller.

### Why it was a wart rather than a misuse

- **The component was deciding something only the caller can.** A root's
  `pin` places it against a parent the component never sees. Everything
  else about placement was already the caller's -- the reference says so,
  and an instance refuses `padding` and `finish` because those *are* the
  component's -- but positioning leaked through.
- **The caller could not undo it.** There was no way to say "in the flow"
  on an instance: writing `h` did not clear the `pin`, and the only
  alternatives were other ways of positioning it out of the flow.
- **Nothing said anything.** `--check --complete` was silent, and the
  result looks like a layout bug in the caller.
- **It bit three times in one feature**, by the same hand, after the first
  was understood.

### The fix

An instance never positions itself in its caller. In `Pass::instance`, the
elements at the top of a component are put back in the flow, and their
`place_x`/`place_y` cleared, before the caller's placement is applied. A
root's `pin`, `pin_x`, `at`, `place_x` and `place_y` now only take effect
when the component's file is opened as a document. Sizes still replace field
by field, so a root's `size` stands until the caller gives one.

The caller still positions an instance however it likes: `strip { pin = (0px,
30px, 0px, 0px) }` pins it, as it would pin any element of its own.

Tested by `where_an_instance_sits_is_its_callers_and_never_the_components`
in `crates/fairlightui-lang/tests/components.rs`, and for the browser by
`the_split_is_between_the_two_panels_and_moves_them` in
`crates/fairlightui-view/tests/browser.rs`, which fails under the old rule.

Of every `.fui` file in the repository, only `uilib/sash.fui` and
`uilib/float_switch.fui` had a positioned element at the top of a component
-- the rest are documents' own scenes, which the rule leaves alone. The sash
is now laid out where its callers put it, which fixed the browser.
`float_switch.fui` filled its box with `pin = 0px` and had no size, so once
the `pin` stopped applying it had none. It sizes to its icon now, and
draws exactly as before.

### What is left

- **A component with no size of its own** is now empty when a caller gives
  it none, where before a pinned root quietly filled the caller's parent.
  That is the honest result -- the component never said how big it is --
  and the check pass now says so: an instance in a `row` or `column` whose
  component's top is a `stack` with children, sized by neither the
  component nor the caller, is complained of as an unsized `stack` written
  in the file is. It found the same latent box of no size in the counter
  `tests/components.rs` has used since components were added.

  `uilib/` was gone over for the same thing afterwards, and the rule of
  thumb is: `pin` and `at` for layering and for a position computed from a
  value -- a thumb at `model.slot * 100pct` -- and flow and padding for
  everything else, so a widget with a size of its own sizes to its contents.
  `float_switch.fui` and `tree_row.fui` are in-flow boxes padded around what
  they hold; `panel.fui` lays its body down a column, `pad` in from its
  edges, and is as big as that unless sized, which `cell.fui` builds on; the
  response slider's FAST and SLOW are a row spread to its ends. A panel body
  meant to be clipped short still pins itself, since a body in the column is
  also the least the panel will shrink to.
- **Previewing a widget and using it are still one root.** A component
  whose preview wants something other than what its callers want -- filling
  the preview, say, but sized by its callers -- has no way to say so but
  this rule. If that grows, a `preview` block, or props for the preview,
  would say it explicitly.

## The check pass and the evaluator disagreed about types

**Status:** fixed. Each is now a law the [formal model](formal.md) proves,
or a case its differential tests hold the Rust to.

### What happened

Writing the Lean model of the check pass's types turned up three ways a
value the language itself made could crash the evaluator.

- **An indexed name was of no type.** `check::conforms`, which the
  evaluator holds a slot write to, had no case for an indexed name against
  `Ty::Indexed`. A slot that started as `cell[0]` is typed `Ty::Indexed`, so
  every write to it was refused, its own value included:

  ```text
  `sel` holds `some id[i]`, and this is `some id[i]`
  ```

  In a strict load that is a panic.
- **A mixed list was taken for an empty one.** `Ty::join` gave the join of
  `[?]` and `[τ]` as `[τ]`, on the reasoning that `[?]` is what an empty list
  synthesizes to and an empty list is a list of anything. A list whose
  elements are of different types is `[?]` too, and it is not a list of
  anything. So `[[1px, "a"], [2px]]` was typed `[[px]]`, and a host writing
  back the slot's own value panicked, with the message
  `` `xs` holds `[[px]]`, and this is `[[px]]` ``.
- **A record naming an edge twice reached an `expect`.** The reader of
  `padding` and the other edges checked that a record had four fields, each
  named for an edge, and then took each edge's field with
  `.expect("checked above")`. `{ left = 1px, left = 2px, top = 1px, right =
  1px }` passes the check and names no `bottom`. A strict load refuses it at
  the check pass, but the default, lenient load reads it, and the frame
  panicked.
- **A bare `auto` was refused where two lengths go.** The language
  reference says `size`, `at` and `pin_x` take `auto`, what leaving them
  out means, and the check pass has a rule for it. The reader took a list
  of two or one length and nothing else, so `size = auto` was a warning in
  a lenient load and an error in a strict one, on a document the check pass
  passed. Unlike the others this one is the reader's mistake, not the
  check pass's, and it is the direction `no_false_alarm` does not cover:
  passed by the check pass and refused at run time.

### Why

Each is a place where two halves of one judgment were written separately.
`Ty::of` and `conforms` are the type of a value and the values of a type,
and nothing said that a value is of its own type. `join`'s rule for lists
was written for one way of getting `[?]` and not the other. The edge reader
checked one thing and relied on another, the two agreeing only while a
record's names are distinct, which nothing promised.

None was caught by the tests because each needs a value that is unusual in
a document: an indexed name in a slot, a list of lists one of which is
mixed, a record with a name twice.

### What was done

- `conforms` takes an indexed name as `Ty::Indexed`.
- `Ty::join` joins two lists' element types, `?` included: the join of `[?]`
  and `[τ]` is `[?]`. That costs `if c { [] } else { [1px] }` its element
  type, which no checked-in document or test relied on.
- The edge reader checks that each of the four is named, which is what
  `check::is_edges` asks.
- The pair reader takes a bare `auto` as `(auto, auto)`.

Each has a regression test in `tests/documents.rs`. The model proves
`conforms_of`, that every value whose records name their fields once is of
its own type, and `conforms_join_left` and `conforms_join_right`; neither
proof goes through with the old Rust transcribed. The law tests in
`crates/fairlightui-formal-tests` check the same laws against the Rust in
`just test`, and the differential tests hold the readers to the model's
`accepts`.

## Numbers became counts and indexes by casting

December 2026, while asking how the evaluator handles overflow, ahead of
modelling its operators.

### What happened

Numbers are `f32`, and three places turned one into a count or an index with
an `as` cast and no more than a sign check:

- **`fill` had no upper bound.** `fill(0, 1e30)` is a whole, positive count,
  so it reached `repeat_n(value, n as usize)`, which asked the allocator for
  `usize::MAX` elements and panicked on the layout. A document could stop
  the process, against T3.
- **An index was cast.** `xs[-1]` and `xs[0 / 0]` read element 0 and
  `xs[1.7]` element 1, and `cfg[-1]` named `cfg[0]`, all without a word.
  The one place that already refused them was binding a slot's element.
- **A `for` over a range cast its bounds**, so `0 .. 2.5` ran twice where the
  reference says ranges are whole steps, and `0 .. 1e30` ran toward
  `i64::MAX`, building every element first.

Arithmetic itself overflows to `inf` and divides by zero to `inf` or `NaN`
without a word; that is IEEE, and harmless until a number is used as a
count, which is where these were.

### What was done

- `env::element_number` is the one way a number becomes an element: a whole
  number from 0. Every index goes through it, and one message says it:
  `an element is numbered from 0, found -1`.
- `env::MOST`, 65536, bounds `fill`'s count and a `for`'s steps, and a
  `for`'s range must have whole, finite bounds.

Regression tests are `an_index_is_a_whole_number_from_0` and
`a_count_and_a_loop_are_bounded` in `tests/documents.rs`.

## A finish fitted any record of its field names

December 2026, stating that `check::fits` is sound in the Lean model.

### What happened

`fits` decides whether an argument's type fits its parameter's. It took a
finish for any record type whose fields were named `albedo`, `emission` or
`material`, without asking what types those fields were. A component
declaring `f: { albedo: str }` loaded with `f = theme.accent`, and `f.albedo`
was then a colour where the component had been checked to have a string.

### Why

The rule came in with argument checking, when a prop was typed by its
default: a prop defaulting to a record of a finish's fields, such as
`{ albedo = #303030 }`, could then be given a theme finish. It answered
"could this be right" by the names alone. Types are declared now, and such
a prop says `finish`.

### What was done

The rule is gone; nothing in the tree relied on it. A finish fits `finish`,
and a record of a finish's fields fits `finish` as before. The regression
test is `a_finish_is_not_a_record_of_its_fields`, and the model's
`fits_sound` fails with the rule put back.

## A comparison held only its outermost numbers to one quantity

December 2026, transcribing the operators into the Lean model.

### What happened

`10px == 5deg` is refused at load and when it runs, since whether a length
equals an angle has no answer worth giving. `[1px] == [1deg]` was refused
only when it ran: the evaluator's `Value::mismatch` compares the numbers
inside lists, records and calls place by place, and the check pass looked
at a comparison's units only where both sides were numbers. In a branch no
frame took, the mistake was never said.

### What was done

`Ty::mismatch` is `Value::mismatch` over types: the first two numbers in
the same place, inside lists, records of the same field and calls of the
same name, of different quantities, and a union mismatched where a member
is. A comparison of two types it finds such a pair in is refused, in the
evaluator's words. The regression test is
`a_comparison_of_lists_holds_their_numbers_to_one_quantity`.

## A record type named only some of its values' fields

December 2026, extending the formal model's operators to records.

### What happened

A record type named the fields its values had *at least*: a caller could
pass `{ w = 20px, label = "y", more = 1 }` where `{ w: px, label: str }`
was declared, an `in` slot could name fewer fields than its caller's and an
`out` slot more. But `==` holds every number two records share, field by
field, to one quantity, the fields no type names included. Two values typed
`{ a: px }` holding `{ a = 1px, z = 1px }` and `{ a = 1px, z = 1deg }` were
refused when compared, with nothing at load to say so, and no proof about
`==` on records could hold.

### Why

The lower bound served the inference that typed a prop by its default.
Nothing used it: with exact record types the whole suite failed only the
two tests written to exercise it, and every record a host writes into a
slot -- the viewer's `params`, `f_params`, `rows`, `lines` and `mark`, the
examples' `params`, `presets`, `look`, `series` and `items` -- and every
record passed to a component has exactly its type's fields.

### What was done

A record type names every field its values have: `conforms` and `fits`
want the same fields, a record written against a declared type may not
have another (`` `r`'s type has no field `b` ``), and a host writing one
with another is a host's mistake. Where two record types differ only in
their fields, a diagnostic writes both out rather than calling each "a
record". The tests are `a_record_has_exactly_its_types_fields`,
`a_record_argument_has_exactly_its_parameters_fields` and
`a_slot_argument_is_held_to_its_callers_type_by_its_flow`.

## A tagged type said nothing of its arguments

December 2026, extending the formal model's operators to tagged values.

### What happened

A tagged value -- `bevel(2px)`, `linear(90deg, #fff, #000)`,
`spring(150ms)` -- had a type that kept its arguments' types, and nothing
read them: whether a value was of the type, and whether one type fitted
another, compared the name alone, a value's own type forgot its arguments,
and `gradient` was any `linear(…)`. So `linear(1, 2) * 0.5` was a gradient
scaled to the check pass and a refusal to the evaluator, which scales only
`linear(angle, colour, colour)`; and a prop declared `bevel(px)` took
`bevel(2deg)`, to be refused by the profile's reader when it drew. A
literal call written on a property was checked argument by argument by a
rule of its own; one passed through a `let`, a prop or an operator was not.

### What was done

A tagged type is its name and its arguments' types: `conforms` and `fits`
want the name, as many arguments, and each of its type; a call value's type
keeps its arguments'. `gradient` is `linear(deg, colour, colour)` -- `deg`
being `rad` too -- and only a gradient of that shape scales as one, at load
as when it runs. The evaluator's scaling wanted a colour for each stop but
took anything for the angle, which the type now forbids, so it wants an
angle too, as the albedo's reader always did. The regression test is
`a_tagged_type_says_what_its_arguments_are`. A profile's, a travel's and a
motion's want still check a passed value by name, leaving its arguments to
the reader when it draws.

## The check pass let through an id indexed, a range of anything and a field named twice

December 2026, extending the formal model's expressions to records, fields,
indexes, ranges and tagged values.

### What happened

Three expressions the check pass said nothing of, and the evaluator refused
or made a value not of the type the check pass gave it:

- **`cfg[0][1]`.** A bare name indexed is an id, and the check pass took an
  id indexed again for one too. The evaluator indexes a name and nothing
  else, so it refused it.
- **`"a" .. 2`.** The check pass typed a range without looking at its ends,
  and the evaluator wants a number at each.
- **`{ a = 1, a = "x" }`.** A record, or a record type, could name a field
  twice. A record type is exact, and a field is read as its first of a
  name, so the record above was typed `{ a: int, a: "x" }`, which its own
  value is not of: its second `a` is read as the first. Written into a slot
  of its type, it was a panic in a strict load.

### What was done

An id is not indexed again, at load as when it runs; a range's ends are
held to be numbers, in the evaluator's sentence for one that is not; and
the parser refuses a record or a record type that names a field twice. The
regression tests are `an_id_is_not_indexed_again`,
`a_ranges_ends_are_numbers` and `a_record_names_each_field_once`, which
replaces a test of the edges reader given a record that named an edge
twice: a document can no longer write one, and the differential tests
still hand the reader such records from a host.

## An edges record's edges were not held to be lengths

December 2026, stating the formal model's soundness at a property.

### What happened

`padding = { left = "a", top = 1px, right = 1px, bottom = 1px }` loaded,
strictly, with nothing said, and was refused at every frame: the reader
takes a record for edges only if each edge is a length in pixels. So did
the same record held in a `let`, or in a model slot declared
`{ left: str, top: px, right: px, bottom: px }`.

### Why

`satisfies` asked of a record where edges are wanted only that its fields
be the four edges, by name. That was all a record type could say when it
named only some of its values' fields; record types are exact now (see
[above](#a-record-type-named-only-some-of-its-values-fields)), so each
edge's type is known, and the rule had not caught up. The model transcribed
the rule as it was, so the differential tests agreed with it; the proof
that `satisfies` is sound where it is sure (`satisfies_sound`) could not be
finished at that case.

### What was done

Each edge is held to a length, as each of a list of edges is, and is said
of by name: "`padding`'s `left` is a length, and this is a string". The
model has the same rule (`satisfiesFields`), and `no_false_alarm` covers
the refusal it adds. The regression test is
`an_edges_records_fields_are_lengths`. With the old rule put back in the
Rust, the differential tests disagree with the model 16 times in 184000
questions.

## A slot typed a number held a whole number

December 2026, after the formal model's T2 left out a count and an index
of a bare number's type.

### What happened

A whole number was a bare number to `conforms`, so a slot typed `number`
held one as it was written: `model { i: number = 0 }`, or a host's
`set("i", Value::Int(3))`. The check pass says a bare number is no index
and no count, and refuses `xs[model.i]` at load; but every run indexed,
since the value was whole. That is a false alarm, against T2, which the
proofs could only leave out: an index, a count or a number of places of a
bare number's type, and a whole number at a property where one of a bare
number's type was read.

### Why

A whole number goes wherever a bare number goes, and is converted there;
`Props::new` widens one bound for any property but a count. Bindings had
no such step, so a name typed `number` could hold either.

### What was done

Every place a value is bound to a type holds it as `check::held_as`
makes it: each whole number where the type says a bare number, in a list,
a record's field or a call's argument as well, widened to one. That is a
model slot as it starts, as a host or a controller writes it, and as a
reload carries it over, and a component's prop. `conforms` takes a whole
number for `int` alone. A name typed `number` then holds no whole number,
and the check pass's refusal of one as an index or a count is so of every
value it holds; the only whole numbers of a bare number's type are those a
join lets in, `if c { 1 } else { 1.5 }`, whose other run is refused.

The model has `holds` and `heldAs` beside its `conforms`, which stays the
judgment of what a run makes, and the proofs drop the three exclusions:
`expr_bare` shows a run of an expression of a bare number's type makes a
bare number. The regression test is `a_number_slot_holds_no_whole_number`.
The law tests now ask whether a binding takes a value as it holds it.

## A join of different units was a number of some unit

December 2026, from what the formal model's soundness at a property leaves
out.

### What happened

`let x = if model.wide { 1px } else { 1deg }` and then `w = x` loaded,
strictly, with nothing said, and was refused when the `else` arm ran: "`w`
is a length, and this is a number in deg". An `if` written in the property
itself was caught, since the check pass holds each arm to the property; one
through a `let`, a slot, a list or a function's argument was not. The same
went for a number joined with anything else, `if c { 1px } else { "a" }`,
which was unknown, and `[1px, 1deg]` at an edge property.

### Why

`Ty::join` gave two numbers of different units the type "a number of some
unit", which `satisfies` takes wherever a number goes, and a number and
anything else unknown, which it takes everywhere. Unions left numbers out,
"since a quantity is one quantity or none"; that rule predated unions being
checked member by member.

### What was done

A join of two types neither of which is anything -- an unknown, or a number
of some unit -- is their union, numbers of different units included, and a
position holds each member to its rule: the length or the string above is
refused at load. Operators and functions take a union as undecided, as they
did, so nothing new is said of `x * 2`. The complete check's "its two arms
are of different types" and "its elements are of different types" are
gone, since such an `if` or list is now typed.

One consequence: `model[k]`, a slot named by a computed string, is every
slot's type joined, which with a number slot among them was unknown and is
now their union, so `visible = model[model.k]` beside a `number` slot is
refused for the number. It already was beside a `str` slot alone. The
regression test is `a_join_of_different_types_is_a_union`. Later, a slot
named by a string of unknown text was refused outright (`a_slot_is_named_by_text_the_file_writes`):
every use in the checked-in documents names its slots in a table the file
writes, which types it as just those slots.

## A form's arguments were counted two ways

December 2026, modelling the check pass's rules for a form written where a
profile or a motion is wanted.

### What happened

A profile and a motion are written as forms, `bevel(2px)` or
`spring(150ms, 0.3)`, which the check pass checks where they are written and
the reader reads at a frame. The two disagreed about the arguments in three
ways:

- More arguments than a form takes, `bevel(2px, 3px)`, the check pass
  refused, and the reader drew without the extra one: a complaint about a
  document that draws, which is what the check pass promises never to make.
- A form of no arguments, `bevel()` or `spring()`, and an `edge` of two or
  three sides, the check pass let through, and the reader refused.
- A cylinder's axis written as a string, `cylinder("horizontal")`, the check
  pass took, as it takes a string of a setting's text, and the reader
  refused, wanting the name.

### Why

Each half counted from its own table. The check pass's said what each
argument is and that every argument past the first is optional, and so said
nothing of the first; the reader's looked at the arguments a form reads and
no further.

### What was done

The reader refuses more arguments than a form takes, in the check pass's
sentence, and takes an axis written as a string, as every setting's reader
does. The check pass refuses a form of no arguments and an `edge` of two or
three sides, in the reader's sentences. The regression test is
`a_form_has_the_arguments_both_halves_say`.

## `own` was let through as any form's argument

December 2026, after modelling the check pass's rules for a form.

### What happened

`own` is a travel's distance, the control's own size, and `own - 48px` is
that less a thumb's. The check pass let either through as the argument of
any form, by how it was written, so `profile = bevel(own)` loaded clean
and was refused at every frame. The reading that found it also found two
more of the kind fixed above: `travel = vertical(20px, 3px)` was refused at
load and drawn without its second argument, and a carve held in a binding
without the `by` it needs, `let c = { gap = 2px }`, loaded clean and was
refused at every frame.

### Why

`own` was special-cased in `check::tagged` by its syntax, since `own - 48px`
had no type: the check pass typed it unknown. A travel's reader took its
first argument and looked at no other. `satisfies` held a carve's fields to
their wants and asked nothing of the one it needs.

### What was done

`own - 48px` is typed as what it evaluates to, `own(48px)`, and a travel's
argument is held to a want of its own, `Want::Extent`, which a length,
`own` and `own` less a length satisfy; the syntactic case is gone, so `own`
anywhere else is checked as any other argument is. A travel's reader
refuses a second argument in the check pass's sentence, and `satisfies`
refuses a carve record without a `by` in the reader's. The regression test
is `own_is_a_travels_distance_and_a_carve_needs_its_by`.

## A `let` and a loop variable held a whole number of a bare number's type

December 2026, holding whole documents to what the formal model assumes.

### What happened

Every theorem the model proves starts from each name holding a value as a
binding of its type holds it: a name typed `number` holds no whole number.
[A slot typed a number held a whole number](#a-slot-typed-a-number-held-a-whole-number)
made that so of a slot and a prop, and said it of every binding. A `let`
and a loop variable were never given the step: `let n = if c { 1 } else
{ 2.5 }` and `for x in [1, 2.5]` bound a whole number to a name typed
`number`. Mostly that went unseen, since a whole number goes wherever a
bare one does, but not always: `let n = if c { 9223372036854775807 } else
{ 0.5 }` refused `n + 1` as past the largest whole number, where the type
said a number, which is not.

### Why

A prop and a slot have their types at hand where they are bound, kept
from the check pass; a `let` and a loop variable had none, since the check
pass handed back only what it said.

### What was done

`check::document` hands back the type it gave each `let` and loop
variable, by the span of what binds it, and the evaluator holds the value
as that type holds it, as it does a prop's, where the value has a whole
number in it. The regression test is
`a_let_and_a_loop_variable_hold_a_bare_number_where_their_type_says_one`,
and `binding_tests` in `fairlightui-formal-tests` holds every binding of
generated documents to its type.

## A form or a record held in a binding was not checked

December 2026, removing what the formal model's theorems left out.

### What happened

The check pass checked a form's arguments, `bevel(2px)`, and a finish's or
an edge's fields where the form or the record was written, and `satisfies`
let any of them through by type, "checked where it was written". Held in a
binding they were not: `let b = bevel("x"); profile = b`, `let f =
{ albedo = 2px }; finish = f` and `let side = { cove = "a", ... };
profile = edge(side)` loaded clean and were refused at every frame. And a
material was decided by two rules, `satisfies` letting a name or a string
through and `could_be` then refusing it.

### Why

A tagged type said nothing of its arguments until types carried them, and
the shortcut outlived that. The model counted the cost: `Ty.sure` had to
leave out every form, gradient and finish or edge record, and a name or a
string at a material.

### What was done

`satisfies` holds a form's arguments to the table `check::tagged` and the
readers read by (`PROFILE_FORMS`, `MOTION_FORMS`, `TRAVEL_FORMS`), a
gradient's to an angle and two colours, a finish's fields to their terms
and an edge's to what `edge_side` reads, and takes a material alone.
`could_be` keeps only what a complete check says; its material sentences,
which know what is in scope, are the words of `satisfies`'s refusal. The
regression test is `a_form_or_a_record_held_in_a_binding_is_checked_where_it_is_read`.

## A list held in a binding was not held to how many it had

December 2026, removing what the formal model's theorems left out.

### What happened

A list written where a pair, edges, corners or an outline is wanted was
checked element by element and by how many, `size = (1px, 2px, 3px)`
refused at load. Held in a binding it was not: `let s = (10px, 10px,
10px); size = s`, `let p = (1px, 2px, 3px); padding = p` and `let r =
(1px, 2px); radius = r` loaded clean and were refused at every frame. Nor
was which element is which: `let b = (theme.bg_panel, 1px); border = b`,
a finish where the width goes, loaded clean too, since the outline rule
asked only that some element be a width and some a finish.

### Why

A list's type said neither how long it was nor which element was which:
`(1px, theme.bg)` was a list of `px | finish`. The pair, edges and corners
rules could only hold each element to a length, and the outline rule
looked through the union's members, through unions in unions, for a width
and a finish. The model counted the cost: `Ty.sure` left out every list
at those four wants, and the outline's membership rule took four lemmas of
its own.

### What was done

A list literal is typed `Ty::Tuple`: as many as it has, each of its type.
Two of as many join place by place, and of different lengths are one of
the two. A pair, edges, corners and an outline take a tuple of as many as
the reader reads, each element held to its place, and refuse a list of any
length, `[px]` or `fill(…)`'s, since some of its values are of a length
the reader refuses. A box's carves are held to how many it takes, where a
tuple says. Indexing a tuple, or one of several lists, gives the join of
the elements, so `for c in if swapped { [5 rows] } else { [4 rows] }`
still knows what a row is. A tuple widens to a list, as a binding that may
change may change how many it holds. The regression test is
`a_list_held_in_a_binding_says_how_many_it_holds_and_which_is_which`.

## An `if` made a whole number where its type said a bare one

December 2026, making the formal model's two judgments of a value of a type
one.

### What happened

A join of a whole and a bare number is a bare number, so
`if c { 1 } else { 2.5 }` is typed `number`; but the run that took the
first arm made the whole number 1. [A `let` and a loop variable held a
whole number of a bare number's type](#a-let-and-a-loop-variable-held-a-whole-number-of-a-bare-numbers-type)
held a name's value as its type, but not an expression's, so the same
expression meant one thing bound to a name and another written in place:
`let n = if c { 9223372036854775807 } else { 0.5 }` made `n + 1` a number,
and `(if c { 9223372036854775807 } else { 0.5 }) + 1` was refused as a
whole number past the largest. An element of a list of both, `[1, 2.5][0]`,
and a field of one of two records were the same. So the formal model had
two judgments of a value of a type: `conforms`, what a run makes, and
`holds`, what a binding holds, and a run's whole number was a bare one only
in the run T2 picked of each part (`expr_bare`).

### Why

The evaluator has no types. A binding has one at hand, kept from the check
pass by where it is written; an expression had none.

### What was done

The check pass hands back the type it gave each `if`, index, field and
call of a function, by its span, as it hands back each binding's, working
out an `if`'s where a property's want held each arm to itself and never
typed the whole. The evaluator holds what each makes as that type holds it
(`Env::made`), where the value has a whole number in it, as it holds a
binding's. A value evaluated while the document loads, before the check
pass has run, a slot's first value, a material or the prelude's theme, is
held by its own binding's type once there is one; a frame meeting an
expression the check pass did not type panics. The regression test is
`what_an_if_an_index_and_a_field_make_is_of_their_type`, and the law test
`what_an_expression_makes_is_of_its_type` holds every generated expression
the check pass says nothing of to its type.

In the model, `evalAll` takes the names' types and holds the same four as
theirs, every run of a plain expression makes what its type holds
(`expr_sound`, of `holds` now), and `expr_bare` and its lemmas are gone.

## A pair and a list were one kind of value

December 2026, from what the formal model's theorems left out.

### What happened

`(40px, 40px)` and `[40px, 40px]` were the same value, a list, which the
parser said in a comment: nothing distinguished them. [A list held in a
binding was not held to how many it had](#a-list-held-in-a-binding-was-not-held-to-how-many-it-had)
gave a list written out a type of as many as it held, but a list of any
length, a prop typed `[px]`, was still read as a pair wherever it held two,
so the check pass's refusal of one at a `size` held only of some of its
values, and the formal model needed a step from a list of any length to a
list of three, and theorems that left such a list out.

### Why

The language had one bracket for two things: a fixed set of places, each
its own, and a sequence to loop over.

### What was done

A parenthesis of two or more is a tuple, `(a, b)`, a value of its own
(`Value::Tuple`) and a type of its own written `(T, U)`; a bracket is a
list. A pair, edges, corners and an outline read a tuple and refuse a
list; a loop and an index read a list and refuse a tuple, in the same
sentence at load and at a frame. A list's elements are of the join of
their types, and the evaluator holds a list literal's value as its type,
as it does an `if`'s, so `[1, 2.5]` is a list of bare numbers.
`showcase.fui` wrote seventeen tables and loops' lists in parentheses,
now brackets. The regression test is
`a_tuple_is_written_in_parentheses_and_a_list_in_brackets`.

## A name indexed was an id

### What was wrong

`cell[i]` meant two things by what `cell` was. Of a list it was an
element; of a name no binding claims it was an id, a kind of value of its
own (`Value::Indexed`, `Ty::Indexed`, and a type name, `id`, for a slot
holding one). So indexing a name was no mistake: `cfg[0]` loaded wherever
it was written, `format(cfg[0])` wrote `cfg[0]`, and `cfg[0][1]` was
refused only because an id is not indexed again. The check pass, the
evaluator, the model and the readers each carried the case.

### What was done

An indexed id is a tuple of a name, or a string, and a whole number:
`id = (cell, i)`, of type `(word, int)`. Indexing a name is refused, at load
and at a frame, with a note saying how an id is written; an `id` and a
carve's `by` read the tuple, its index from 0. The id is the one it was,
`Id::new("cell").indexed(i)`, and a path writes it `cell[i]`.
`Props::new` widens a whole number to a bare one for every property but a
count's and a payload's; now an id's and a carve's too, which hold an
index.

Seventy-seven ids in the documents, tests and docs were rewritten.

The model lost `Ty.indexed` and `Value.indexed` and gained an id reader
(`idOk`). Its proofs needed more than the cases: the lemma that the reader
refuses every value of a type the check pass refuses took values of the
type, and a value of `(word, number)` may be `(cell, 1)`, which an id
takes. It takes held values now (`holds`), whose numbers are bare where the
type says so at any depth, which is what every run makes; the special case
it had for a count went with it. An `if` at an id needed what one at a
count had: a join of arms whose indexes are whole is whole at its index
(`held_id`). The differential tests caught the harness reading every
value through `w`, which widened an id's index; it reads an id through
`id` and a carve through `carve` now. The regression test is
`a_name_is_not_indexed_and_an_id_is_a_name_and_an_index`.

## A range was a kind of value of its own

### What was wrong

`a .. b` made a range, a kind of value beside the record, with its own
type, its own type name, `range`, and two fields of its own, `.lo` and
`.hi`, that the check pass, the evaluator, the model and its proofs each
answered for. A record does all of that. The range had two uses: a `for`
counted over one, `for i in 0 .. 8`, and a slider or knob labelled its
readout with one, `range = 0 .. 100`. Every `for` wrote its `..` where it
counted, never a range held in a binding.

### What was done

`..` is a `for`'s alone: `for i in a .. b` counts, as it did, and `..`
anywhere else is refused at parse, with a note that a range as a value is
a record. A range is the record `{ lo = 0, hi = 100 }`, and the type name
`range` names `{lo: number, hi: number}`, as `gradient` names a tagged
type. The loop's sequence is `ast::Over`, a list or a count. A range's
ends were any number with its unit dropped; a record's are bare numbers,
so `-36db` as an end is refused where it was read as `-36`. The documents
wrote bare numbers already, and the doc examples that wrote decibels were
rewritten.

The model lost `Ty.range`, `Value.range` and `Expr.range`, and the proofs
lost their cases without gaining any: the loop is outside the model, and
the record cases cover what a range did.

## A quantity had two units that converted

### What was wrong

An angle was `deg` or `rad` and a time `ms` or `s`, and two units of one
quantity converted: the right side of a sum or a comparison went to the
left's unit, `min`, `max`, `clamp` and `lerp` converted their arguments to
the first's, and `==` converted before comparing. So "one quantity" was a
relation on units rather than equality, which the check pass, the
evaluator, `Value::equals`, `Value::mismatch` and the model each carried,
and a sum's unit depended on which side was written first. No document
wrote `s`; `rad` was written fifteen times, every one a clock turned into
a phase for `sin`, `sin(t * 1.1rad)`.

### What was done

Each quantity has one unit: an angle is in degrees and a time in
milliseconds. `rad` and `s` are no units, and the parser's complaint for
either says what to write instead, `1rad` is `57.2958deg` and `1s` is
`1000ms`. Nothing converts, so one quantity is one unit, and
`Unit::same_quantity`, `Unit::convert`, `to_degrees`, `is_angle` and
`is_time` are gone; a reader matches `Unit::Deg` or `Unit::Ms`, and
converts to radians or seconds where the renderer or `sin` wants them.
The fifteen radians were rewritten in degrees to four places, so the
animations run as they did to within that.

The model lost `Unit.quantity`, `Unit.sameQuantity`, `Unit.mixedWith`, the
three lemmas relating quantities, and the conversion in the arithmetic's
rule; a statement that two units were one quantity is that they are
equal.

## `format` was interpolation as a function

### What was wrong

`format(a, b, …)` joined its arguments as interpolation writes them, so
`format(k, "x", k)` was `"{k}x{k}"` written another way. It was the one
function of any number of arguments of any type, so the check pass, the
evaluator, the model and its proofs each had a case for it: no arity, no
argument held to be a number, and the theorems' condition on a call's
arguments (`callOk`) excused it.

### What was done

`format` is gone; a string is built by interpolation and joined by `+`.
Its fourteen uses were rewritten as interpolated strings, `format(fixed(db,
1), " dB")` as `"{fixed(db, 1)} dB"`. A call of `format` is now a tagged
value, as a call of any name not a function is, which a property wanting
a string refuses. The model and its proofs lost its cases, and `callOk`,
which only `format` made more than "the arguments are settled", went with
it.

## Every property's whole numbers were widened, but five

### What was wrong

`Props::new` made every whole number in a property's value a bare number
before any reader saw it, except where the property's want was a count, a
slot, a payload, an id or a carve. The list grew with each want that
needed a whole number to stay whole: an id's index widened to a bare
number was a bug until `Ident` joined it, and a carve until `Carve` did,
for its `by`. The model carried the same list in `accepts`, and the
differential harness had to read each want through a property of its
kind, or the widening that property's want did would show.

### What was done

Nothing is widened on the way in. A reader of a number takes a whole
number as a bare one by `Value::quantity`, which already says so: the
bare-number reader, a spring's bounce, an icon's weight, an outline's
width, the length and angle readers whose complaints name the unit, and a
column's height. The others refuse a whole number as they refuse a bare
one, in the same words. The model's `accepts` is `reads` of the value as
written, `reads` takes `.int` where it takes a bare number, and
`reads_widened` proves what the list used to say: every reader but a
count's, an id's and a carve's reads a value as it reads it widened. The
harness reads every want through `w`. Removing the whole-number case from
the bare-number reader gives 137 disagreements in 185,000 questions.

## A whole number was made bare to fit its binding

### What was wrong

The type `number` meant a bare number and no whole one, so that the check
pass could refuse a `number` as an index or a count at load and be right of
every run (T2, which is of every value the names' types allow). For that
to be so, a whole number had to be changed wherever it was stored as a
`number`: `check::held_as` widened it in a slot, a prop, a `let` and a loop
variable, and the evaluator held what an `if`, an index, a field, a call
and a list made as the check pass's type for it (`Env::made`), which meant
a table of types by span for each, kept from the check pass to the frame.
The model carried it twice over: `holds` beside `conforms`, `heldAs`,
`heldAll`, `Faith` and the bare clause it had, `Value.Widens` and a file of
lemmas about it, `Made` as a value that widened to the run's, and a
machinery of `intOk` and `idQuiet` to show that an `if` held as its type
still read where a count or an id was wanted.

### What was done

A `number` is any number with no unit, whole or not, and no value is
changed to fit a type. A whole number stored as a `number` stays whole. A
`number` where a whole number is wanted could be one, so it is a could-be:
a normal load takes it and the frame holds it to being one, and a complete
load refuses it, in the words a normal one used to (`check::could_be`'s
`maybe_fraction`, `check::whole` given the scope, `check::fits` given the
mode). T2 still holds, since nothing said of a `number` there is a false
alarm, and so does T1, since complete mode refuses the could-be. A control
adjusted from 0 to 1 is refused on a slot typed `int` by the slot's type,
not by the value it holds. A sum of whole numbers held as a `number` stays
whole, and one past an `i64` is said where it runs, as one of the
magnitudes no type says.

Lost: a literal `lines = 0.6` is refused when the frame is built rather
than at load, since its type is `number`; a complete load still refuses it
at load. Rust lost `held_as`, `Value::widened`, `Value::holds_int`, the
evaluator's `made` table and each module's `bound` table. The model lost
`Held.lean` and `Proofs/Widens.lean`, and `Proofs/Check.lean` the holding
lemmas; `Made` is `Via`, `Faith` is `conforms`, `Loose` is `Good`.
`Expr.plain`, the fragment T1 is proved of, leaves out a `number` index or
count, the could-be only complete mode refuses. The model went from 2,669
declarations to 2,393. The regression tests are
`a_whole_number_stays_whole_where_its_type_says_number` and
`a_number_slot_holds_a_whole_number_as_written`.


## A `for`'s ends and an instance's `id` were not held to whole numbers

December 2026, from the document generator, once it wrote a `number` where
a whole one is wanted.

### What was wrong

The reference says a `for`'s bounds are whole, and the check pass asked
only that they be numbers. `for i in 0 .. 3px` loaded in every mode and ran
three times, the evaluator reading the number and dropping its unit, and a
complete load took `for i in 0 .. model.n` with `n: number` and refused it
at the frame. An instance's `id` was synthesised and never checked, so
`id = (u7, 2.5)`, or `id = 3px`, loaded in every mode and was refused at
every frame; a control's `id` was held to what an id is.

The generator wrote neither, and neither the expression oracle nor the
document generator had a `number` index often enough to notice a check
that went wrong of one: the oracle saw 1 in 1,300 expressions, and the
generator none.

### What was done

A count's ends go through `check::whole`, as an index does: one in a unit
is refused, and a `number` is a could-be, which a complete load refuses.
An instance's `id` is checked against `Want::Ident`, as a control's is.
`a_counts_ends_are_numbers` held `0 .. 2px` to loading with nothing said,
which the reference does not, and now holds it to being refused.

The document generator writes, now and then made wrong, a `number` for a
count's end, an index, a `lines` and an id's index (`Gen::whole`), and the
expression oracle asks of a bare-number index in every seed. Made to take a
`number` index in a complete load, the generator's T1 property fails on 7
of 1,000 seeds, 1 of them in the 400 it runs; made to refuse one in a
normal load, the oracle disagrees on 906 of 4,800 expressions. The
regression tests are `a_count_and_a_loop_are_bounded`,
`a_counts_ends_are_numbers` and `an_instances_id_is_checked_where_it_is_written`.

## A `for`'s key was not checked, and its ends were checked by a copy

December 2026, from looking for what the check pass typed and never held
to anything, after an instance's `id`.

### What was wrong

A `for`'s `key` was synthesised and nothing more, so `key [x.id]`, a
colour or a finish loaded in every mode and was refused at every frame, or,
in a branch not drawn, never. The generator wrote no keys.

A `for`'s ends were checked by a rule written for them, a number and then
a whole one, beside the one `check` has for a property's whole number,
which the model has as `checkAt .int`. Asked together, the two disagreed
on an `if` of an unknown and something else: `check` puts each arm in the
position, and the copy took the arms' join, which was unknown. And where it
ran, an end was any number with no fraction, `0 .. 2.0`, as an index and a
property's whole number are not.

### What was done

A key is checked where it is written (`check::repetition_key`): a number,
a string, a flag or a name, each of several being one. The generator
writes one on some counts, and now and then one that is none.

An end is checked by `check` itself, at `.int`, in words of its own
(`check::count_end`, by way of `check_as`, which `check` is, given the
subject a mistake calls the position), and read where it runs as a
property's whole number is (`doc::end`), so `0 .. 2.0` and `0 .. n / 5`
are refused, as `xs[2.0]` is. The expression oracle asks `count_end` of
every expression it checks at `.int`. The nonogram board counted
`0 .. model.n / 5`, which is `0 .. floor(model.n / 5)` now.

Made to say nothing of a key, the generator's T1 property fails on seed
243 of its 400; made to say nothing of an end, the oracle disagrees on
2,041 of 90,000 checks. The regression tests are
`a_fors_key_is_checked_where_it_is_written`, `a_count_and_a_loop_are_bounded`
and `a_counts_ends_are_numbers`.

## A generic parameter could not be passed on to another component's

December 2026, from the nonogram's `choice.fui`, which warned twice.

### What was wrong

`choice` has `value: T` and `slot: T`, and passes both to `lib_button`,
whose `value` and `slot` are `T` too. The check pass held a generic
parameter to three uses, written by a control, compared and interpolated,
and named an argument to another component a mistake, so it said `choice`
used each "as one type". Passing a parameter whole to a generic one keeps it
as opaque as any of the three: the callee does no more with it than they
do.

### What was done

Passing on is a fourth use (`Uses::instance`). A parameter of a variable's
type given whole to a generic parameter of a component the document uses
is not a use at a type, and those given to one of the callee's groups join
in one here, since the callee holds the group to one type: a `choice` with
`value: T` and `slot: U` passed to `lib_button`'s pair holds them to one
type at its callers too. Given to a group with anything else, a value or a
parameter of a type of its own, a variable's parameter is used at that
type, and said to be. For this a component's generic groups are worked out
after those of the components it uses, which `Document` now computes in
that order.

The regression test is
`a_variable_passed_on_to_a_generic_parameter_stays_generic`.

## A bound element with no id loaded completely

December 2026, from the document generator, extended to write `field`s.

### What was wrong

A `stack` or a `field` with a `bind` and no `id`, and a `field` with no
`bind`, were refused by the builder at every frame and let through by the
check pass, so a complete load took a document that could not draw. Whether
the two are written is known at load. The generator never wrote a bound
element without an id, which is why its soundness property did not find it.

### What was done

The check pass says both where the builder does, in its words
(`check::unheld`).

The regression test is `a_bound_element_needs_its_id_at_load`.

## Two nodes of one id drew, and the second could not be worked

December 2026, noticed generating `field`s.

### What was wrong

Nothing held an id to one node. `for i in 0 .. 4 { stack { id = cell; …
} }` built four nodes of the id `cell`, said nothing, and drew them all.
What a host does is addressed by id, and `Document::apply` acts on the
first binding of it, so pressing the second wrote the first's slot; the
pressed and hovered state and a field's focus are the id's, so the two
showed them together; and a carve by the id cut the last. An id is a hash,
and an indexed one was the name's mixed with the index by an exclusive or,
which mixes nothing in for 0: `k` and `(k, 0)` were one id.

### What was done

Once the scene is built, a node whose id an earlier node has is said
(`Pass::unname_duplicates`), and loses its id and its actions for the
frame, so what is done to the id and a carve by it find the first. A
strict load refuses the frame. It is decided over the built tree because
two repetitions of a `for`, or an element in a branch and one after it,
are the two, which the check pass cannot count. No document in the
repository had two. `Id::indexed` now carries the name's hash on over the
index, so `(k, 0)` is not `k`, and two names' indexed ids meet no more often
than any two hashes do.

The generator cannot make this mistake for its soundness property, which
holds what a complete load takes to draw with nothing said, and so is
silent on what only a frame can know; its clean documents, with keyed
`for`s, branches and many instances, raise it nowhere.

The regression test is `two_nodes_of_one_id_are_said`.

## A complete load took a form's word, a form held in a type and a list of carves held

December 2026, from holding a complete check to the formal model.

### What was wrong

A complete load is to take only what it can vouch for: a document it takes
draws with nothing said. Three things it took could draw a frame that
refused them. A word given where a form's argument is, `profile =
cylinder(axis)` of a prop `axis: word`, which a caller may give `banana`:
`check::tagged` held each argument to its want with `satisfies`, which lets
a word through where some words are read, and never asked `could_be`,
which a complete check asks of a value where the value is wanted. A form
held in a type, `p: cylinder(word)`, for the same reason one level down.
And a list of carves held in a binding, which may hold more than the eight
a box takes: how many a list holds is known only where it is written.

Besides these, `own` of any arguments was taken as a travel's distance,
`vertical(own())` in every load, where the reader takes `own` less one
length; the formal model had the same rule, so the oracle agreed with it.

### What was done

A complete check asks `could_be` of a written form's arguments and of a
form's in its type, and says that a list of carves held in a binding is of
a length it cannot know. `own` is a distance of one length, in the Rust and
the model alike, with `satisfies_sound`, `satisfies_strict` and
`no_false_alarm` proved of it.

The oracle test `complete_checks_agree` holds a complete check to the
model's `checkAt` and `sureAt` on the expressions the theorems are of; see
[The Formal Model](formal.md#what-it-found). The regression test is
`a_complete_load_refuses_what_only_some_values_read`.

## `animates` and a path's commands were said only at a frame

December 2026, from the document generator, extended to write `animates`.

### What was wrong

`animates` was held at load only to being a list, `Want::List`, and the
reader takes a list of `layout`, `shape`, `elevation`, `dim` and
`finish`: `animates = [banana]` and `animates = [3px]` loaded completely
and were said at every frame. An `animates` with no `transition` beside
it, which qualifies nothing, was said only at a frame too, though whether
one is written is known at load. And a path's `d` was held only to being a
string: `d = "release"`, its text known where it is written, loaded
completely and was refused at every frame. The generator met the last when
a mistake put a label's text where a path's commands go.

### What was done

`animates` has a want of its own, `Want::Animates`, whose list's every
element is one of the five names, some word being a could-be a complete
load refuses. One with no `transition` beside it is said at load in the
reader's words. A path's `d` of known text, written whole or held in a
`let`, is read at load by the reader's parser (`build::parse_path`), and
said in its words; one built by interpolation is read when it runs, as a
magnitude is, and is not a complete load's to vouch for.

A word declared for a prop is written as itself, `elevation | shape`, but
`finish` is the finish type's name, so a prop cannot be declared as some
of `[elevation | finish]` words; it is typed `word`, which a complete load
refuses in `animates`, or the list is written in place.

The regression tests are `animates_is_held_to_what_a_spring_moves_at_load`
and `a_paths_commands_are_read_at_load_where_their_text_is_known`.


## An `out` slot was read inside as a type its caller's need not hold

December 2026, from the document generator, extended to write `in` and
`out` slots.

### What was wrong

An `out` slot's argument was held only to `declared ≲ caller`, the rule for
a place only written. But a component's own expressions read its `out`
slots: the nonogram board's `ink = if model.solved …`, a counter's `value =
model.c + 1`. A caller's `number` passed to an `out c: int` loaded
completely, and `for i in 0 .. model.c` inside was refused at a frame once
the caller's knob had written 0.5.

### What was done

The user chose to make `out` invariant, as a slot both read and written is:
it still says its controller is not told of a change, and that the caller
reads it. Forbidding a component to read its `out` slots would have kept
the old rule, and changed the board. The regression test is
`an_out_slot_is_held_to_just_its_callers_type`.

## An `in` slot bound by its name loaded, and was written

December 2026, from the document generator, extended to write `in` slots.

### What was wrong

The check pass held a control's `bind` and an instance's slot argument to
not writing an input only where they were written `model.x`.
`bind = model["x"]` and `bind = model[r.slot]` over a table naming `x`
loaded completely, and dragging the control wrote the input. Nothing at a
frame said so either, so a broken check would not have been found.

### What was done

`check::writes_input` takes the slots a `model[key]` may be from the key's
type, the names of known text `synth` already finds for it. And a frame
refuses a control bound to an input, drawing a placeholder that writes
nothing, so the generator's properties hold the check to it: with the
check switched off, they fail at seed 178. An instance passing an input for
a slot it writes is still said only at load. The regression tests are
`a_control_may_not_write_an_input_by_its_name` and
`a_control_bound_to_an_input_by_name_writes_nothing`.

## The window fell behind a slow resize

**Status:** fixed. FIFO presents queued in the compositor; the viewer now
tells winit before each present, which holds the next redraw until the
compositor has taken the frame.

December 2026, resizing the viewer over `swatches/colors.fui`, on GNOME's
Mutter under Wayland, RADV on a Radeon 780M.

### What happened

Dragging the bottom edge of the viewer's window up and down, what it
showed fell behind the pointer: seconds behind by the end of a long drag,
catching up only once the drag stopped. A slow drag fell further behind
than a quick one, a slow drag being more resize steps. The sidebar made
no difference, though it made it harder to see, since it holds the window
to a minimum height. It lagged in a release build and not in a debug one,
and not with `--timing`.

### Why

On Wayland a FIFO present does not block. Mesa commits each frame behind
a `wp_fifo_v1` barrier and the compositor applies one a refresh, so
frames presented faster than the display refreshes queue in the
compositor. Ordinarily the swapchain bounds that queue: `acquire` waits
once every image is taken. A resize configures the swapchain anew, with
every image free, so during a drag nothing bounds it, and a resize gives
more than one frame -- the overlay asks for frames as it rebuilds.
Mutter sends the next `configure` of an interactive resize only once the
last is committed, and that commit waited behind the queue, which grew
with every step.

A release build presents a frame in a few milliseconds, faster than the
display refreshes; a debug build takes about 13, and `--timing` waits for
the GPU after each frame, and neither got ahead. `MESA_VK_WSI_PRESENT_MODE`
confirmed it: `mailbox`, which replaces a waiting frame rather than
queueing it, kept up; `fifo` lagged.

### What was done

`State::compose` calls `Window::pre_present_notify` before presenting.
On Wayland winit then asks for a frame callback with the commit and holds
the next `RedrawRequested` until the compositor answers it, so at most
one frame waits in the compositor. FIFO and its vsync are kept; Mailbox
would have fixed the lag too, but nothing then waits, and an animation
draws as fast as the GPU can.

### What was tried first

Before the cause was found, the swapchain was made to configure once a
frame for the last resize rather than once a resize event, and the viewer
waited for the GPU to draw each frame before presenting it, which seemed
to fix it, at the cost of the CPU and GPU no longer overlapping. It
slowed a release build's frames to where they no longer got ahead.
Waiting only for the frame before, or only for the first frame of a new
swapchain, lagged, since neither bounds the compositor's queue. The wait
was taken out with the fix; configuring once a frame was kept.

### Measuring it

A temporary probe logged, on `CLOCK_MONOTONIC`, each `Resized`, redraw,
swapchain configure and present, while the edge was dragged by hand. In
a debug build every frame was at the newest size, about 24 ms from a
`Resized` to its present, the resizes about one a frame. What was learned
about looking:

- **`WAYLAND_DEBUG=client`** writes thousands of lines a second, which
  slows the client as `--timing` does, and may hide what is being looked
  for. Log the protocol to see what is sent, not to judge the feel.
- **Mesa's presentation feedback cannot be read across a resize.** Mesa
  asks `wp_presentation` for every present, but reads the answers on a
  queue of the swapchain's own, which a resize destroys: in a drag, 3 of
  88 frames had a time on screen.
- **A client that resizes itself is not a drag.** winit applies a
  window's own `request_inner_size` on Wayland without a `Resized`, and
  the compositor does not pace it; it did not reproduce anything.
- **Judge it in a release build.** A debug build is too slow to show it.

### What is open

- **The other hosts**, the plugin and Android, do not tell their window
  system before presenting. Whether they fall behind a resize has not
  been looked at.
