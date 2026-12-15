# Types, and how strictly a document is checked

A plain account of the `.fui` type system, for someone writing documents: what
types there are, what the checker does with them, and what the three loading
modes -- lenient, strict and complete -- each promise. The formal account,
rule by rule, is [The `.fui` core calculus](fairlightui-calculus.md); the
design of declarations is [Declared types](declared-types.md); and what is
proved of all this is [The Formal Model](formal.md).

## Contents

- [Two layers look at a document](#two-layers-look-at-a-document)
- [The types you can write](#the-types-you-can-write)
- [Types the checker works out but you cannot write](#types-the-checker-works-out-but-you-cannot-write)
- [Whole numbers and bare numbers](#whole-numbers-and-bare-numbers)
- [The three modes](#the-three-modes)
- [Which mode each tool uses](#which-mode-each-tool-uses)
- [Making a document load completely](#making-a-document-load-completely)
- [Further reading](#further-reading)

## Two layers look at a document

**The checker** runs once, when the document is opened, before anything is
drawn. It works out a type for every expression in the whole tree -- the
branches of an `if` that are false and the bodies of loops that run zero
times included -- and compares each against what the place it is written in
wants. So `radius = 15` is caught when the file opens, because `radius` wants
a length and `15` is a bare number.

**The readers** run every frame, when each property's value is read. They
see actual values, so they catch what no type can say: a colour brighter
than any surface, an index past the end of a list, a count that turned out
not to be a whole number.

The checker can only be as precise as the types are. Where it cannot work
out a type -- an empty list, say, which says nothing of what it will hold --
it either stays quiet and leaves the readers to find out, or refuses, and
which of those it does is the difference between the strict and the
complete modes below.

## The types you can write

A model slot and a component's prop say their type, after a colon:

```text
model {
  level: number = 0.6
  label: str = "OK"
  items: [{ name: str, on: bool }] = []
}

props {
  width: px = 24px
  align: stretch | start | center | end = center
  value: T = 1
}
```

Every type a declaration can say:

| written | what it holds | a value |
| --- | --- | --- |
| `number` | a number with no unit, whole or not | `0.6`, `2` |
| `px` | a length | `24px` |
| `pct` | a percentage | `50pct` |
| `deg` | an angle | `90deg` |
| `ms` | a duration | `150ms` |
| `db` | a level in decibels | `-6db` |
| `int` | a whole number | `3`, `-1` |
| `number(0..2)`, `px(0..48)` | a number of that type, usefully from the first to the second: where an editor's slider over a literal of it runs. Not a limit, and nothing checks it | `1.5`, `12px` |
| `bool` | true or false | `true` |
| `str` | any text | `"OK"` |
| `"center"` | exactly that text | `"center"` |
| `colour` | a colour | `#336699` |
| `finish` | what a surface is painted with: a colour or gradient, a glow, and a material | `theme.accent`, `{ albedo = #808080, material = lens }` |
| `material` | a material from a `materials` block, by its name | `lens` |
| `albedo` | what a finish paints: a colour or a gradient | `#808080`, `linear(90deg, #000000, #404040)` |
| `gradient` | `linear(angle, from, to)` | `linear(90deg, #000000, #404040)` |
| `range` | a record of two bare numbers, `{ lo: number, hi: number }` | `{ lo = 0, hi = 1 }` |
| `word` | any bare word, which one not fixed | `vertical`, `dome` |
| `stretch` | exactly that word | `stretch` |
| `a \| b \| …` | one of these | `start` |
| `[T]` | a list of any length, each a `T` | `[1, 2, 3]` |
| `(T, U, …)` | a tuple: exactly as many as written, each its own type | `(10px, 20px)` |
| `{ k: T, … }` | a record with exactly these fields | `{ name = "a", on = true }` |
| `bevel(px)` | a tagged value: a form with arguments of these types | `bevel(2px)` |
| `T`, any capitalised name | a type variable: whatever the caller gives | (below) |

A few things worth knowing:

- **A list and a tuple are different.** `[a, b]` is a list, any length, all
  one type; `(a, b)` is a tuple, as many as written, each its own type. A
  pair, the four edges and an outline are tuples.
- **A record type is exact.** `{ name: str }` holds records with a `name` and
  no other field.
- **A word and a string are different.** `vertical` is a word, `"vertical"`
  a string. A setting that takes one of a few words, `align`, takes the words.
- **A type variable is the caller's.** `value: T` in a button says nothing of
  what `value` is: each instance gives it something, and every prop and
  slot of type `T` in that instance must be given the same type. Since a
  `T` could be anything, the component itself may only write it from a
  control, compare it, put it in a string, or pass it on to another
  generic component; using it as one particular type, `v * 1px`, is a
  mistake in every mode ("`v` is `T`, which is whatever its caller gives,
  and this uses it as one type"). Give the prop a type of its own if the
  component needs one.
- **A `let` says no type.** Its type is whatever its value's is. To give a
  name a type the value cannot say -- an empty list, a slot a host fills --
  make it a model slot or a prop.

## Types the checker works out but you cannot write

The checker has a few more types than a declaration can say. You meet them in
its messages:

| the checker's message says | what it means | where it comes from |
| --- | --- | --- |
| a specific string | text whose exact content is known | `"sans"`, or a list of such |
| `` `dome` `` | a bare name that names nothing, which may be a word a setting takes | `dome` written where no binding has that name |
| one of several types | a value that will be one of these when it runs | `if c { "no" } else { true }` |
| a number | a number whose unit the checker cannot tell | arithmetic on something it cannot tell: `model[name] * 2` |
| something this pass cannot work out | anything at all | an empty list `[]`; `model[name]`, a slot named by a computed string |

The last two are the ones that matter for the modes: they are where the
checker *cannot tell* whether a value will fit where it is going.

## Whole numbers and bare numbers

`3` is a whole number (`int`); `3.0`, `0.5` and `1e3` are bare numbers
(`number`); `3px` is a length. A whole number goes anywhere a bare number
goes, unchanged: `number` means *any* number with no unit, whole or not.
Arithmetic on two whole numbers is whole, except `/`, which always makes a
bare number: `7 / 2` is `3.5`.

Some places take only a whole number: an index, `fill`'s count, an `id`'s
index, `seed`, `steps`, `lines`, and the places and width of `fixed` and
`signed`. A bare number there *could* be whole -- `2.0` is -- so the checker
cannot always tell. That is the most common case where the modes differ:

```text
model { n: number = 2 }

scene {
  size = (100px, 100px)
  stack { size = (10px, 10px); seed = model.n }
}
```

The ordinary check takes `seed = model.n`, since `n` could be whole, and the
reader checks the value each frame: with `n = 2` the frame draws; with
`n = 2.5` it says "`seed` is a whole number, and this is a bare number" and
draws the `stack` at its default seed. A complete check refuses it at load,
because `number` does not promise a whole one. The fix is to say what is
meant: `n: int = 2`, or `seed = floor(model.n)`.

## The three modes

What a document costs when something is wrong depends on the mode it is
loaded in:

| | lenient | strict | complete |
| --- | --- | --- | --- |
| a mistake the checker sees: `radius = 15` | said once; the property is left at its default and the rest is drawn | refused | refused |
| a value a reader cannot use when a frame is drawn: `seed = 2.5` | said; repaired, or left at its default | refused, at that frame | refused at that frame, but much rarer (below) |
| something the checker cannot tell: an empty list, a bare number where a whole one goes, one of several types | nothing at load; a reader finds out, if a frame ever reaches it | nothing at load; a reader finds out, if a frame ever reaches it | refused at load |

- **Lenient** is for looking at a document while it is written. Nothing
  stops the picture: each mistake costs only what it damaged -- a property
  at its default, a placeholder in an element's box, or at worst the last
  good picture -- and is said once. The table in the primer's
  [Checking, and what a mistake costs](fairlightui-language-primer.md#10-checking-and-what-a-mistake-costs)
  lists each mistake and what it costs.
- **Strict** refuses everything lenient would have repaired, at load and in
  every frame. It is what tests want: a document that loads strictly and
  draws has nothing wrong with it *that anything saw*. But the checker only
  sees a type where it can work one out, so a mistake in a part of the
  document whose types it could not tell is found only if a frame happens to
  run it.
- **Complete** is strict, and the checker refuses everything it cannot tell,
  as well as everything it sees is wrong. That closes the gap: a document
  that loads completely and draws a frame can still go wrong only in ways no
  type can say -- an index past the end of a list, a duplicate `key` in a
  `for`, arithmetic past the largest whole number, a colour brighter than
  white. Every value it hands a property is one the property can read.

Put another way: strict says *nothing I saw is wrong*; complete says
*nothing I could not see might be wrong*.

What complete refuses that strict does not is always one of these:

- an expression whose type the checker cannot work out: "this pass cannot
  work out what this is before it runs", with a note saying why;
- one of several types where only one will do -- an operand, a condition, an
  index: "this is one of several types, and only one will do here";
- a value that *could* be right but need not be: a bare number where a whole
  one goes, some word where a setting takes only a few, some string where a
  setting takes only a few, a list held in a name where a box takes at most
  a few carves.

None of these is a mistake for certain, which is why the other modes let
them through; each is a place where the document has not said enough for the
checker to vouch for it.

## Which mode each tool uses

| | mode |
| --- | --- |
| the viewer, `just view-doc` | lenient |
| `fairlightui-view --check file.fui` | lenient, but every warning and error is printed and any of them fails the check: it says everything a strict load would refuse, all at once, rather than stopping at the first |
| `fairlightui-view --check --complete file.fui` | complete |
| `Document::open`, `parse` | lenient |
| `Document::open_strict`, `parse_strict`: what the document tests use | strict |
| `Document::open_complete`, `parse_complete` | complete |

`--check` needs no window and no GPU: it loads the document, draws one frame
at `t = 0`, and prints `fine` or what is wrong. The documents checked in
under `examples/` and `swatches/` all load completely, which a test holds
them to.

## Making a document load completely

Most of what a complete check refuses is fixed by saying more:

| refused | why | say instead |
| --- | --- | --- |
| `let xs = []` | an empty list says nothing of what it will hold | a model slot or prop with its type: `xs: [str] = []` |
| `seed = model.n` with `n: number` | a bare number need not be whole | `n: int`, or `floor(model.n)`, `round(model.n)` |
| `let x = if c { "no" } else { true }`, then `if x { … }` | `x` is a string one way and true or false the other, and a condition must be true or false | make both arms one type |
| `model[name]`, with `name` computed | it could be any slot, and the slots are of different types | a slot named where it is written, `model.level`, or slots that are all one type |
| `profile = p` with `p: word` | some words are profiles, most are not | `p: flat \| dome` |

## Further reading

- [The `.fui` core calculus](fairlightui-calculus.md): the same ground in
  type theory's terms -- the rules of subtyping and acceptance, the
  could-be rules, join and widening, and the three modes as handlers of a
  repair effect, after Hazel's marked lambda calculus.
- [Declared types](declared-types.md): why every prop and slot says its type,
  whole numbers, `word`, tagged types and type variables.
- [The Formal Model](formal.md): the checker modelled in Lean, and what is
  proved of it -- that a complete load's promises hold, and that what the
  checker says is wrong is wrong for some run.
- The primer's [section 10](fairlightui-language-primer.md#10-checking-and-what-a-mistake-costs):
  what each kind of mistake costs in a lenient load.
