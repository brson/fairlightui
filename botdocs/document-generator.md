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
- `if model.sN { … } else { … }` on boolean model slots, and on orderings,
  `if model.s2 > 0.5`, `if i0<2`, `if space0 * 2 >= 4px`, sometimes with
  no spaces round the operator; orderings are also written where a flag is
  wanted, choose between two lengths, `w = if … { 20px } else { 40px }`,
  and are read out in a text, `"gain {model.s2 <= 0.3}"`
- controls: a box with an `id` (in a `for`, a tuple of a name and the
  `for`'s count, `(c3, i0)`), a `bind`
  and a `role`, as a knob or slider dragged over a level, a tab of a row
  writing its choice, a toggle, a counter with an `alt_value`, or a cell of
  a list slot stepped round three states, `bind = model.sN[j]`; with
  `pressed` and `hovered` in its elevation and border. A level is sometimes
  bound by its name, `model["sN"]`, and in a `for` over rows as often as
  not by its row's, `model[r0.slot]`
- `for (j0, r0) in rows0 key r0.id` over a `let` of records, `{ id, name,
  slot }`, each `slot` naming a level slot of its own
- a `field` bound to a slot of text, with an `id` as a control's, whose
  text a `text` may show, `"{model.sN}"`; the tests type into it
- edges as a record of the four, `pin = { top = 2px, left = 0px, … }`
- carves of a control a frame is sure to have, by its id
- one to four components in the file, above the scene, once a document has
  20 elements to spend. Each is grown in a scope of its own -- its `let`s,
  its model, and props of a space, a finish, a word or a flag, which its
  body uses where those are wanted -- and may end its root with `children`.
  An instance has an `id`, some of its props, some of its slots passed a
  caller's slot of the same kind (the rest are its own state), placement,
  and a body when the component takes one. A later component may use an
  earlier one. Half the components put their caller's body somewhere, and
  an instance of one of them stands in for two of five containers, given a
  body as a container is (one to four items), as a panel or a card would
  be: so much of a document is built in some caller's scope, inside some
  instance, as an application's is. An instance in place of a leaf is given
  at most two items. Besides those, a prop may be a material's name, typed
  `material` (`look0: material = lens`) and used as a finish's `material`,
  or a profile's, `form0: flat | dome = dome`, used as `profile`; a caller
  passes a name, or its own such prop. Every prop and slot says its type.
- finishes as theme roles, scaled roles, `let`s and `{ albedo, material }`
  records

`GENERATED` in `src/lib.rs` is the allow-list of properties. What is left
out needs more than a value to be valid, or is written only as part of a
control: `id`, `bind`, `value` and `travel`, and `columns`, which needs
data. A `role` and a `label` are written on anything, since they only say
what it is. `animates` is written only beside a `transition`, which comes
before it in the schema's order, as some of `layout`, `shape`,
`elevation`, `dim` and `finish`. Files and `use` are not generated yet.

A model slot, the document's or a component's, says which way it flows. The
generator keeps the slots something in the scope writes -- a control bound
to one, by name or by a row's name for it, and an instance passed one for a
slot that is not an `in` -- and of those nothing writes, some are `in`; of
those something does, some are `out`. An instance passing a caller's slot
for an `in` level sometimes passes a whole number's, which an `in` may read
as a number. Made wrong, a slot something writes is an `in`.

A third of documents define a material or two in a `materials` block,
before the components, each of some of a material's fields; a finish or a
material prop may name them as it names the prelude's. None is a metal,
`metallic` at most 0.5: a metal's colour is what it reflects and is never
dark, which is said of a finish at a frame, and a material reached through
a prop may be painted any colour. A third have a `lighting` block of some
of the rig's fields, an angle now and then following a level, `lerp(-90deg,
90deg, model.s0)`, and a number a flag, so the rig moves as the controls
are worked; and some a `lighting light` or `lighting dark` written over it.

A third of documents, and a fifth of components, have a `palette` of one
to three entries, `pal0` and on, each a finish written out, a role or an
earlier entry scaled, or `if model.sN { … } else { theme.… }`; a finish in
that scope names an entry a quarter of the time. Some of those palettes are
given again for one scheme, `palette light { pal0 = … }`, entry by entry. A
fifth of documents give some of the theme's roles again, for both schemes
or one. A palette's and the theme's finishes name their material, since
they are bound before any prop. The tests switch the scheme between rounds,
so both views are drawn. Made wrong: an entry that is no finish (`3px`, a
string, a name bound nowhere), a role the theme has not, or an entry given
for one scheme only, which the next finish in its scope then reads, since
one read by nothing is no harm and a check letting it through would not be
found out.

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
(evaluate, build, lay out with the bundled fonts, flatten), as three
frames: `cold`, a document's first, with nothing kept; `still`, drawn again
with nothing changed; and `drag`, drawn after a control was moved, as each
frame of a drag is. For each size, five seeds, each frame the fastest of its
repetitions, and the median over the seeds. `DEPTH` sets how deep
containers nest, 8 by default.

Timings on the sandbox vary by a fifth from run to run, and by twice that
when it is busy, so compare two builds alternately, or by
`perf stat -e instructions:u`. With the layout retained:

| nodes | bytes | commands | load us | cold us | still us | drag us |
| --- | --- | --- | --- | --- | --- | --- |
| 50 | 9247 | 20 | 1506 | 282 | 93 | 99 |
| 200 | 39320 | 104 | 5580 | 1710 | 701 | 706 |
| 1000 | 194438 | 428 | 28204 | 10275 | 4774 | 4559 |
| 4000 | 778694 | 1339 | 108375 | 47411 | 24271 | 23928 |
| 16000 | 3143233 | 4769 | 455831 | 192898 | 90728 | 105330 |

A node of the built tree costs about 2.5 us to build, cold or not. Laid out
from nothing it cost about as much again; laid out from what was kept, the
diff is most of it and taffy a few percent of the frame. A 16000-element
document is about 30000 nodes.

### Retaining the layout

A document keeps a `layout::Retained` and lays each frame out with it. Each
node of this frame is matched to last frame's of the same `Key`; its taffy
style is computed and set only if it differs, its children only if they
differ, and a text leaf whose `TextSpec` changed is marked dirty, since
taffy cannot see what a measure function reads. Nodes no frame reached are
removed. taffy marks a changed node and its ancestors dirty and answers the
rest from its cache. A change of measurer -- `TextMeasure::identity`, which
`FixedMetrics` takes from its ratios and each `Shaper` is given when made --
starts the tree over. `layout::solve` is a fresh `Retained`, so every
one-off layout in the workspace runs the same code.

Alternating against the commit before, on the same documents: `still` and
`drag` 38% cheaper at 4000 elements (37 ms to 22-26) and 45% at 16000 (190
to 97-111); `cold` the same within the noise, once the kept tree's map hashed
a key as itself (a key is already splitmix64's) and the children of each node
were gathered on one shared stack rather than a `Vec` each. Over a whole run
of the example, 29 to 34% fewer instructions.

The property holds it to a fresh layout: after the controls are worked, the
frame drawn from what was kept must be command for command the first frame
of the same document loaded again with the same model. For that to mean
anything, layout must follow the model, so the generator writes some
dimensions that follow a level (`10px + model.s3 * 40px`) and some texts
that read one (`"{round(model.s3 * 100)}"`). Breaking each of the three
updates -- styles, children, text -- fails it.

### Reading properties

Profiled at 4000 elements, build was three quarters of a frame and reading
properties a quarter of that: a builder asks each element some forty
properties, nearly all unwritten, and each question searched the bag's
entries and walked the schema. Now a bag holds a bitset of what it was
written, an element's schema answers are a table indexed by `Prop` worked
out once (`schema::Table`), and the not-written answer is inlined ahead of
the reader, whose frame is most of a kilobyte; `eval` answers a literal the
same way before its general case. The bag no longer allocates per element
(its used flags were read by nothing, and each entry's name copy only by a
message that can name the `Prop`), a bare name and a string with no holes
evaluate by sharing an `Arc<str>` held in the AST, and the kept layout
compares a node's own `Style` rather than converting it to taffy's first.

Over a whole run of `cost 1000 4000`, 24.6 to 19.4 billion instructions,
21% fewer, with load unchanged; `still` and `drag` at 4000 from about 22 ms
to 16, and at 1000 from 5 to 3.5. What is left is spread thin: evaluating
about a fifth of the frame, the builders' own code and reading a fifth,
the layout diff a seventh, and moves of large values throughout (a `Node`
is 672 bytes, a `Value` 64, since a `Finish` sits in it whole). The next
large lever is not rebuilding what did not change.

### What a frame could keep

Under `Document::set_reuse(Reuse::Count)` every element's reads from outside
itself are traced, and the next frame asks them again where the element
begins (see "What a frame is a function of" in `fairlightui-language.md`);
`Document::reuse()` says how much of the frame the last could have given.
Under `Reuse::On`, a document's default, an element whose reads all have last frame's answers is
not built: its nodes are spliced from last frame's tree, what it said is
said again, and its reads asked again for the elements around it.
`Reuse::Verify` is `On` with each frame then built again whole, without
reuse, which must come out node for node and list for list the same, or it
panics naming the element. Every frame `exercise` draws is verified, across
rounds that work the controls, move the pointer, switch the scheme and
resize the window. Each of these, broken, fails it or the tests in
`fairlightui-lang/tests/reuse.rs`: tracing model reads, the pointer, scoped
names or the theme; the replay of a definitions module; replaying a kept
element's bindings; asking its reads again for what holds it; carrying the
records of what is inside it forward. Ten times the usual seeds, 5100
documents, and every document in the repository verify clean.

```sh
cargo run --release -p fairlightui-gen --example reuse [NODES... | FILE...]
```

prints, for generated sizes or document files, the share of a frame's nodes
under elements that would have been kept: drawn again with nothing changed,
after a control was moved, after the pointer moved onto it, and a second
later. Generated documents and the repository's own, at the time it was
written:

| document | nodes | still | drag | hover | clock | opaque |
| --- | --- | --- | --- | --- | --- | --- |
| 1000 generated | 2224 | 100.0 | 95.7 | 97.2 | 100.0 | 0 |
| 4000 generated | 9136 | 100.0 | 98.0 | 98.1 | 100.0 | 0 |
| compressor | 118 | 99.2 | 90.7 | 90.7 | 78.8 | 0 |
| mixer | 134 | 99.3 | 91.8 | 91.8 | 99.3 | 0 |
| nonogram | 198 | 99.5 | 0.0 | 98.5 | 98.5 | 0 |
| showcase | 86 | 98.8 | 98.8 | 94.2 | 98.8 | 0 |
| typography | 87 | 98.9 | 79.3 | 79.3 | 87.4 | 0 |
| library | 179 | 99.4 | 92.7 | 92.7 | 99.4 | 0 |
| appear | 141 | 99.3 | 57.9 | 94.7 | 99.1 | 0 |

The generated rows are of documents made of components (see above); before
the generator wrote them so, a generated 4000 was 6918 nodes and kept 88.7%
of them over a drag.

`still` misses only the scene's own node, which no element builds. The
nonogram's 0 is right: the control it moves is OPTIONS, and a top-level
`if model.options` swaps the whole screen. Two things lost more than they
needed to, and no longer do:

- **A component's `children` were opaque.** They are built in the caller's
  scope, which the elements around `children` inside the component could not
  ask again, so each of them was built whenever the instance was:
  `library`'s 40 and `showcase`'s 26. Each frame now knows the scopes of the
  callers it can reach through its instance (`instance.children`), and a
  name read in one is asked again there, `hop` callers up.
- **An element of a list was read as the whole list.** `model.cols[c]`, an
  indexed `bind` and a slot passed one element now read that element
  (`Read::Element`), `place` reads only a list's length (`Read::Shape`) and
  `stored` only whether a slot is there (`Read::Stored`). `mixer`'s drag
  went from keeping 72% of its nodes to 92%.
- **Storing an instance's defaults changed what read them.** An instance's
  own slot reads as its default until it is stored, and the first intent
  stores every such slot so that it can find what it changes. Each instance
  asked whether its slots were stored, and each reader read the stored
  value, both of which that changed, though no value did: the first drag of
  a generated 4000 built again everything around any instance with state of
  its own, keeping 71.5% of its nodes. An instance now says every one of its
  own slots, stored or not, for the intent to store those not yet stored,
  and a slot, its element or its length is read as the value it has, the
  stored one or else the default (`Read::Defaulted`, and the default carried
  in `Read::Element` and `Read::Shape`). That drag keeps 98.0%. Later drags
  were never affected, since the defaults are stored by then.

Tracing off costs nothing measurable: the instructions of `cost 4000` are
the same within half a percent.

With `REUSE=on`, `cost` measures it (best of the repetitions, on a busy
sandbox, so roughly):

| nodes | still off | still on | drag off | drag on | cold off | cold on |
| --- | --- | --- | --- | --- | --- | --- |
| 1000 | 3.9 ms | 0.65 ms | 4.6 ms | 1.6 ms | 11 ms | 12 ms |
| 4000 | 16.9 ms | 7.4 ms | 18.8 ms | 9.7 ms | 49 ms | 57 ms |

and of the documents made of components, which are larger for the same
count of elements (9136 nodes at 4000 rather than 6918):

| nodes | still off | still on | drag off | drag on | cold off | cold on |
| --- | --- | --- | --- | --- | --- | --- |
| 1000 | 4.1 ms | 0.85 ms | 4.4 ms | 2.1 ms | 13 ms | 16 ms |
| 4000 | 20.3 ms | 7.0 ms | 21.3 ms | 9.9 ms | 56 ms | 67 ms |

Over the whole run, loads included, 19.6 billion instructions against 13.4.
A cold frame pays for the tracing. What is left of a kept frame at 4000:
layout (35%: the diff visits every node, and taffy), flatten (8%), copying
kept nodes, which are 672 bytes each (about 11%), and carrying the records
of what was kept forward (about 9%). A frame's records are a list in build
order, so what is inside an element follows it and is carried by copying a
slice; each element writes each question it asks down once a pass, keyed by
the question, or a container's record would hold everything inside it asked,
as often as it was asked.

A first frame pays for the tracing and keeps nothing. Five first frames of
4000 generated elements took 986 million instructions with reuse off and,
at first, 1384 million with it on: 40% more. A read went to every element
open, hashed and checked at each. Now it goes to the innermost, and an
element passes its reads on to the one around it when it closes, each once;
a read is shared rather than copied as it goes, and the hash of its question
is worked out once. That is 1237 million, 25% more.

Then leaves stopped being traced on their own. An element with nothing in
it, and not a component's instance, has no frame and no record: its reads
are the element around it's, and it is kept only with that. Most elements
are leaves, so most of the opening, closing and passing on went: a first
frame is 1155 million, 16.5% more than with reuse off, and a still frame 64
million rather than 71. A rebuilt container now rebuilds its leaves rather
than copying them, so a drag keeps less of a generated 4000 (89% of its
nodes rather than 95%; mixer 72 rather than 79, appear 58 rather than 68),
but the whole of `REUSE=on cost 1000 4000` takes fewer instructions (12.92
billion against 13.10), and a drag at 4000 takes about 6.7 ms. `kept` now
counts the elements inside the outermost kept ones, leaves included, under
`Count` as under `On`.

### What was mended before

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

`Config::wild` (`--wild`) is how often a document has one value made
wrong on purpose: another property's value under this one's name
(`content = 4px`), a prop argument of another kind, a slot of another
type passed (a flag, a number or a list for another of these; never
another range or length of the same, which no type says), a payload that
is a string, a material's or a profile's prop given the other's name for a
default, which its own type refuses, a `number` where a whole number goes,
a `for` key that is no key, a carve with a wrong `by` or none, an edges
record without an edge or with one that is no length, a `field` bound to a
level, a row naming a flag's slot where its `for` binds levels by it, an
ordering of two quantities that are not one (`model.s0 < 2px`,
`space0 >= 3`, `"gain" < 1`), an `animates` of what a spring moves not
(`[banana]`, `[elevation, 3px]`, `["finish"]`), an `animates` with no
`transition` beside it, and a material's or the rig's field of another
kind, or one it has not. The last two are refused at load twice over: the
check pass's `fields` says them, and taken out, the material table, which
is resolved once when the document is loaded, and the rig, evaluated
then, say them still.

Each of those is a kind of mistake, named where `Gen::wild` is called. The
seed's document is grown once to find the places one may go; a kind is
picked among those it has, each as likely, and then one of its places.
The document is grown again with the mistake there, and since `wild` draws
nothing from the document's dice it is the clean document up to the
mistake. One mistake a document keeps the share accepted steady however
many places a new property adds, makes a refused seed refused for one
thing, and picking the kind first tries a carve, which has a place or two
a document, as often as a property's value, which has dozens.

`tests/sound.rs` holds two properties over 1,000 seeds at 0.5:

- **soundness**: what a complete load accepts draws, and works its
  controls, with nothing said. Between a fifth and four fifths of the
  seeds must be accepted, so both sides are reached; at 0.5 about 52% are.
- **totality**: a lenient load of anything panics nowhere -- not loading
  it, not drawing it, not working its controls. Its documents are made
  with `Config::frame` (`--frame`) as well, which adds the mistakes only a
  frame finds and a complete load therefore takes: a carve by a node there
  is none of, a carve with a negative gap, and a control's id that another
  has (unindexed in a `for`, or one written before). Every frame is drawn
  under `Reuse::Verify`, so what a kept element says again -- its
  bindings, carves and ids -- must be what building it whole says. Seed
  14 found a `field` that lost its id to an earlier one panicking
  in `Document::fields`, and a replay that skips the ids is caught at
  seed 1.

A longer hunt, in release, is a matter of two variables:

```sh
FUI_GEN_SEEDS=10000 FUI_GEN_WILD=0.7 cargo test --release -p fairlightui-gen --test sound -- --nocapture
```

About 0.3 accepts 76% and 0.7 41%; much past those the band assertion
fails, which is the rate and not a finding. A finding prints the seed, the
document and what was said.

Planted in the check pass, each of these is caught (the first seed to
catch it in brackets, as of the orderings): a carve's type not checked
(349), a `for` key's not checked (12), a count's ends not checked (93), an
edges record not checked (5), a field's slot not checked (1), no bound slot
checked (1), `model[r.slot]` typed as the first slot it may name rather
than the join of them (842), an ordering of two units let through (46), an
ordering of a string let through (76), and a `number` taken as whole by a
complete load (1,065); and, as of `animates`, an `animates` of anything
let through (11), one with no `transition` let through (145), and a path's
commands of known text left to the frame (412). Each kind of mistake gets about a fourteenth of the
wild documents, so a plant that only some of a kind's places reach, as the
last, is past the default 1,000; doubling it doubles the debug run's 17
seconds, so a longer hunt is `FUI_GEN_SEEDS`'s.

What complete mode does not promise, and so the property does not ask:
an index past a list's end and a duplicate `key`. The generator writes
neither.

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
- **A setting of unknown text.** `align = "{word0}"` was taken by a
  complete load, since a string of text the checker does not know may be
  any setting, and said at draw when it was none. A complete load now
  refuses it, as it does a word prop that could be any word.
- **A passed slot read as the wrong default.** A slot an instance passed
  of its own, not stored yet, read as the default of the component it was
  passed to, not its own. A flag passed where a list was declared read as
  the list, so the element bound to it was bound, and writing it panicked a
  lenient load once the flag was stored. `Slot::default` is now the default
  of the place the slot is stored in. A complete load was not affected,
  since it refuses the mismatch.
- **Values a `let` or prop held were not held to where they landed.** A
  complete load took a word prop as a material, a profile, a travel, a
  motion, a length or a pair, and any name or call held in a `let` as a
  profile's, a travel's, a grain's or a motion's (`transition = form2`, a
  profile prop); no check at all looked at a material's name, or at the
  fields of a carve or the list of an outline held in a `let`. Found by
  probing each rule of `satisfies` that accepts what could be right, and the
  generator's material and profile props, without which 3000 seeds missed
  it; with them the sweep fails at seed 995 on the old checker.
- **Not findings:** a 4-cell list passed for a 10-cell slot was once the
  generator's wild "slot of another kind", and so a complete load drew an
  index past the end, which it does not promise against. The swap now
  changes the type. 20000 seeds hold both properties.
