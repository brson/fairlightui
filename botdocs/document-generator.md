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
- `if model.sN { … } else { … }` on boolean model slots
- controls: a box with an `id` (indexed by the `for` it is in), a `bind`
  and a `role`, as a knob or slider dragged over a level, a tab of a row
  writing its choice, a toggle, a counter with an `alt_value`, or a cell of
  a list slot stepped round three states, `bind = model.sN[j]`; with
  `pressed` and `hovered` in its elevation and border
- up to three components in the file, above the scene, once a document has
  20 elements to spend. Each is grown in a scope of its own -- its `let`s,
  its model, and props of a space, a finish, a word or a flag, which its
  body uses where those are wanted -- and may end its root with `children`.
  An instance has an `id`, some of its props, some of its slots passed a
  caller's slot of the same kind (the rest are its own state), placement,
  and a body when the component takes one. A later component may use an
  earlier one.
- finishes as theme roles, scaled roles, `let`s and `{ albedo, material }`
  records

`GENERATED` in `src/lib.rs` is the allow-list of properties. What is left
out needs more than a value to be valid, or is written only as part of a
control: `at`, `pin` and the other placement properties a
parent that places, and `field` and `columns` a slot and data. Files and
`use`, palettes, `in` and `out` slots, and annotations other than a
finish prop's are not generated yet.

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
- a finish prop is annotated `: finish`, since a record default would type
  it as that record and a theme's finish passed for it would be refused

## The property

`tests/complete.rs` holds every generated document to loading in complete
mode and drawing a frame, with fixed metrics and with the bundled fonts,
with nothing said: 300 small seeds, 200 of 60 elements, which have
components, and 20 of 400. It then works
every control in the frame three rounds over -- an `Activate` and an
`AltActivate` on what is clicked, a `SetValue` of 0.3, 1 and 0 on what is
dragged -- drawing after each round, so what a gesture writes is held to
its slot's type and everything reading it still reads. The small seeds
must work a control over a thousand times between them, so the property
cannot pass by having nothing to press. A seed that
fails is a bug in the generator, or in the language, and the panic prints
the document.

The viewer's `--check --complete` is the wider check, drawing both schemes:

```sh
for f in /tmp/gen/*.fui; do timeout 20 target/debug/fairlightui-view --check --complete $f; done
```

## Cost

```sh
cargo run --release -p fairlightui-gen --example cost [NODES...]
```

prints what a document costs to load (parse, check, the model) and to draw
(evaluate, build, lay out with the bundled fonts, flatten): for each size,
five seeds, each frame the fastest of its repetitions, and the median over
the seeds. `DEPTH` sets how deep containers nest, 8 by default. `us/node`
is per *generated* element, and a `for` makes more nodes of one, more so
in a larger document, so it overstates how a frame grows: per node of the
built tree, both build and layout are close to linear (below).

Timings on the sandbox vary by a fifth from run to run, and
`perf stat -e instructions:u` on two builds is the steadier comparison.
After the mending below:

| nodes | bytes | commands | load us | frame us | us/node |
| --- | --- | --- | --- | --- | --- |
| 50 | 8638 | 58 | 1969 | 183 | 3.66 |
| 200 | 37319 | 122 | 4863 | 1179 | 5.90 |
| 1000 | 194614 | 556 | 18003 | 4684 | 4.68 |
| 4000 | 786141 | 1624 | 87824 | 34013 | 8.50 |
| 16000 | 3133939 | 6105 | 352241 | 158782 | 9.92 |

Per node of the built tree a frame is about 2.5 us of build and 2.5 us of
layout from four thousand nodes to thirty-six thousand, rising a little
with size, as the tree outgrows the cache; flatten is a tenth of either.

### What was mended

Measured with the frame split into build, layout and flatten, and a
profile with frame pointers (`RUSTFLAGS="-C force-frame-pointers=yes"`,
`perf record --call-graph fp`), since DWARF unwinding lost the callers:

- **A file's bindings were a list on the scope's stack.** Every name read
  walked all of them, comparing strings, and every instance copied them all
  to build its caller's body. A file's palette, props and `let`s are now
  frozen into a shared table once bound (`Env::freeze`), indexed by hash
  past 32 names. That took a generated frame of 4000 nodes from 74 ms to
  about 41: the generator then bound some five hundred `let`s, which it no
  longer does (eight of each kind at most), but a file with many bindings
  pays the same.
- **The model was a list.** Every slot read walked every slot, and every
  instance's own state is a slot, so a document of many stateful instances
  paid per read for all of them. It has an index now.
- **The tree was regrown every frame.** The document keeps its `Builder`,
  whose tree keeps its allocation; regrowing a tree of tens of thousands of
  nodes copied it a dozen times a frame.
- **Every element copied the material table** into its property bag. The
  table is shared.
- **An unwritten property was read in full** to find it absent; it is
  answered before the reader now. An element is asked some forty.
- **Unbound controls were found by a walk over the bindings** for each
  control, quadratic in controls; a set now. It cost little at these sizes.

Against the commit before, on the same documents: 9% fewer instructions
over a whole run at 1000 nodes, 11% at 4000 and 20% at 16000, generation
and loading included. The authored grid of `uilib` sliders in
`fairlightui-view`'s `scale` example draws 10 to 20% faster at 128 to 2048
sliders.

What is left is spread thin: taffy's flexbox, about a third of a frame and
linear; reading properties, about a tenth; text measurement inside layout,
under a tenth. Tried and dropped: an index of an element's properties by
name, which measured no faster than the walk over its few entries.

## Wild documents, and soundness

`Config::wild` (`--wild`) is how often a value is made wrong on purpose:
another property's value under this one's name (`content = 4px`), a prop
argument of another kind, a slot of another kind passed, a payload that
is a string. `tests/sound.rs` holds two properties over 400 seeds at 0.01:

- **soundness**: what a complete load accepts draws, and works its
  controls, with nothing said. Between a fifth and four fifths of the
  seeds must be accepted, so both sides are reached.
- **totality**: a lenient load of anything panics nowhere -- not loading
  it, not drawing it, not working its controls.

A longer hunt, in release, is a matter of two variables:

```sh
FUI_GEN_SEEDS=8000 FUI_GEN_WILD=0.02 cargo test --release -p fairlightui-gen --test sound -- --nocapture
```

Above about 0.025 fewer than a fifth are accepted and the band assertion
fails; that is the rate being too high, not a finding. A finding prints the
seed, the document and what was said.

What complete mode does not promise, and so the property does not ask:
an index past a list's end, a duplicate `key`, and the length of a list
that reaches a pair, edges or corners through a `let`, which its type does
not carry. The generator writes none of these.

## What it has found

- **A wrapping hang.** A box whose padding is wider than it offered its text
  a negative width. Under that limit nothing fits, not even the zero-width
  space hanging after a word, so `Ruler::fit` cut at the same place forever.
  The limit is now clamped at zero (`fairlightui-text/src/wrap.rs`). The
  property test draws with the bundled fonts because the fixed metrics never
  reach the wrapper.
- **Settings with no named default panicked a lenient load.** `direction`,
  `align_self` and `overflow` default to what the layout or the element
  says, and a value that would not read asked `Props::setting` for a
  default it did not have. Found by totality on the first run.
- **Percentages where only pixels go.** The checker took `padding = 20pct`
  and `radius = 20pct`, and any list through a `let` for a pair, edges or
  corners without looking at its elements.
- **List literals of the wrong length** for a pair, edges or corners:
  `size = (1px, 0px, 1px, 5px)`.
- **Counts that are not counts**: `lines = 0.6`, `steps = 1`, `seed = 2.5`
  as literals are now refused at load, by the readers' own functions.
