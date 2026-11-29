# The document generator

`crates/fairlightui-gen` grows `.fui` documents from a seed, for benchmarking
and for testing the language. It is a start: what it writes is a subset of
the language, and widening that subset is the work left.

```sh
cargo run -p fairlightui-gen -- --seed 3 --nodes 200 > gen.fui
cargo run -p fairlightui-gen -- --count 100 --nodes 2000 --depth 10 --out /tmp/gen
```

`--nodes` is about how many elements are written out (a `for` repeats its
body and counts it once), and `--depth` how deep containers nest. A seed
is one document, always.

## What it generates

The generator walks the schema rather than a copy of it. An element is a
`row`, `column` or `stack` with items, or a `text`, `icon` or `path`; its
properties are some of those `schema::ElementSpec::props` says it reads, and
every one it requires; each value is made for the property's `Want`. The
theme's roles and the materials come from the prelude, and icon names from
the icon table.

Besides elements and literal values it writes:

- document `let`s of a space, a finish or a word, used where those are wanted,
  sometimes scaled: `padding = space0 * 2`
- `for i in 0 .. n` around an element, whose dimensions may grow with it,
  `10px + i * 4px`, and whose text may interpolate it
- `if model.flagN { … } else { … }` on boolean model slots
- finishes as theme roles, scaled roles, `let`s and `{ albedo, material }`
  records

`GENERATED` in `src/lib.rs` is the allow-list of properties. What is left
out needs more than a value to be valid: a control's `id`, `bind` and
`role` need one another, `at`, `pin` and the other placement properties a
parent that places, and `field` and `columns` a slot and data. Components,
`use`, palettes and type annotations are not generated yet.

## The rules it knows that the schema does not

A value of the right `Want` is not always valid. These are written into
the generator, each where it applies:

- an albedo reflects at most 0.9 of what falls on it, so record albedos
  keep every channel at or under `0xd0`
- a `stack` with children inside a `row` or `column` is given a `size`,
  since one with no length is reported
- a `path` has a `fill` or a `stroke`
- path data uses only `M`, `L`, `Q`, `C` and `Z`
- a percentage is written `50pct`

## The property

`tests/complete.rs` holds every generated document to loading in complete
mode and drawing a frame, with fixed metrics and with the bundled fonts,
with nothing said: 300 small seeds and 20 of 400 elements. A seed that
fails is a bug in the generator, or in the language, and the panic prints
the document.

The viewer's `--check --complete` is the wider check, drawing both schemes:

```sh
for f in /tmp/gen/*.fui; do timeout 20 target/debug/fairlightui-view --check --complete $f; done
```

## What it has found

- **A wrapping hang.** A box whose padding is wider than it offered its text
  a negative width. Under that limit nothing fits, not even the zero-width
  space hanging after a word, so `Ruler::fit` cut at the same place forever.
  The limit is now clamped at zero (`fairlightui-text/src/wrap.rs`). The
  property test draws with the bundled fonts because the fixed metrics never
  reach the wrapper.
