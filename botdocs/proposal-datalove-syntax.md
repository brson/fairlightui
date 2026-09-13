# Proposal: move `.fui` onto datalove's syntax and bcts's parser

**Status: proposal.** Nothing here is built. It asks for two decisions — the
surface syntax, and the parser underneath it — which are separable but cheapest
together, because both rewrite every document.

The measurements below are real: `bcts 0.5.0` from crates.io, run against
`.fui`-shaped input, output pasted verbatim.

---

## 1. Why

**One family.** `.fui` and datalove are the same author's languages and they do
not look alike. `.fui` writes `prop:value` juxtaposed with spaces; datalove
writes `field = value` separated by commas. `.fui` records are
`{ label: "ATK" unit: "ms" }`; datalit's are `{ label = "ATK", unit = "ms" }`.
Nothing about a UI document requires the difference — it is where the two
languages happened to be written.

**One parser, and someone else maintains it.** `fairlightui-lang` hand-rolls
278 lines of lexer and 852 of parser, and its `Cargo.toml` explains at length
why it took no dependency: KDL and RON make expressions second-class strings.
That argument does not apply to bcts, which is a *token and brace* toolkit with
no opinion about grammar above the brace tree — expressions stay ours.

**Error recovery we do not have.** The viewer keeps the last good frame when a
document does not parse (`a_broken_frame_keeps_the_last_good_picture`). That is
the right fallback and a poor experience: a file is unbalanced for as long as
someone is typing a block, and for all of that time the window is stale. bcts's
bracer recovers from unbalanced braces and hands the parser a tree anyway.

---

## 2. What bcts gives us, measured

The pipeline is five tracked steps:

```
Source  →  source_map::basic_source_map  →  Chunk
        →  lexer::lex_chunk              →  ChunkLex     (Word | Sigil | String | Comment | Whitespace | Error)
        →  bracer::bracer                →  Bracer       (a brace tree, plus what it had to repair)
        →  bracer.iter(db)               →  TreeToken::{ Token, Branch { sigil, open, close, inner } }
        →  our parser over parser_util::{TokenStream, TokenStreamExt}
```

`TokenStreamExt` is the part we would otherwise write again: `peek_sigil`,
`eat_sigil`, `peek_word`, `eat_word`, `eat_branch`, `eat_name`, plus numeric
helpers (`is_numeric_literal`, `is_decimal_run`, `float_exponent`,
`eat_exponent_tail`).

### Recovery, both directions

An unclosed brace. Note `closed=false` on the branch, the recorded error, and
that the children are still there:

```
input:   stack size = (30, 30), finish = control {
             path d = "M 0,0 L 1,1", stroke = (1.5px, pointer)

errors:          [(20..44, BraceOpen)]
    Word "stack"  Word "size"  Sigil(Equals)
    branch ParenOpen closed=true
      Word "30"  Sigil(Comma)  Word "30"
    ...
    branch BraceOpen closed=false
      Word "path"  Word "d"  Sigil(Equals)  String "\"M 0,0 L 1,1\""
      ...
```

A stray close. It is dropped from the tree and recorded:

```
input:   stack w = 50pct, gap = 1.5px }

removed closes:  [(104, BraceClose)]
errors:          [(104..105, BraceClose)]
```

So a document that is unbalanced mid-edit still yields a tree with a span for
the complaint. Whether we *draw* a partially-typed document is a separate call
— it may well be worse than the last good frame — but today we cannot choose.

### Incrementality, and the cost of it

bcts is salsa-based: `Source` is a `#[salsa::input]`, everything downstream is
`#[salsa::tracked]`, and text is interned. Re-lexing an unchanged chunk is a
cache hit. Our documents are 100–950 lines and parse in well under a
millisecond, so **incrementality is not the reason to do this** — it is a side
effect we would inherit along with salsa 0.28 and the `Database` handle
threaded through the whole front end.

`bcts` is published (0.5.0), depends on `rmx`, `salsa`, `serde` and
`enum-iterator`, and pins the same `rustmax 0.0.10` this workspace already
declares. It is a normal crates.io dependency, not a vendoring exercise.

---

## 3. What the lexer forces

These are not preferences. bcts's lexer decides them, and each needs an answer
before the syntax is settled. All measured:

| written | lexes as | consequence |
| --- | --- | --- |
| `0.14` | `Word "0"` `Sigil(Dot)` `Word "14"` | the parser reassembles decimals, as datalove's does |
| `1.5px` | `Word "1"` `Sigil(Dot)` `Word "5px"` | the unit rides on the fractional part |
| `-25deg` | `Sigil(Minus)` `Word "25deg"` | sign is a token; unchanged from today in effect |
| `#3f3f3f` | `Sigil(Hash)` `Word "3f3f3f"` | a colour is a two-token pair, joined on adjacency |
| `matte-plastic` | `Word "matte"` `Sigil(Minus)` `Word "plastic"` | **hyphens do not survive** |
| `50%` | `Word "50"` `Error "%"` | **`%` alone is not a sigil** |
| `.<` | `Sigil(DotLess)` | datalove's comparison operators are free |
| `// comment` | `Comment` token | comments are in the stream, not skipped |

Three of those want decisions:

**Hyphens.** `matte-plastic`, `anodised-aluminium`, `bare-aluminium`,
`gloss-lacquer`, `polished-metal`, `brushed-metal`, `turned-metal`,
`cast-metal`. Datalove identifiers are `alpha { alpha | digit | "_" }`, so the
consistent answer is `matte_plastic`, and the material table renames. The
alternative is rejoining `Word - Word` on adjacency, which reintroduces exactly
the kind of special case this repo has spent the day removing.
**Recommend: snake_case, and rename the table.**

**Percent.** `w:50%` has no lexing. Options: `50pct`, or fractions (`w = 0.5`
with the meaning "of the parent", which collides with `w = 0.5` meaning half a
pixel), or `%` added to bcts's sigil set upstream.
**Recommend: `pct`, as a unit suffix beside `px`, `deg` and `db`** — it is one
more word in the same position as the units the language already has.

**Colours.** `#3f3f3f` survives as a pair, and `#` is otherwise datalove's
global-heap sigil, which a UI document has no use for. It works. The
alternative is `0x3f3f3f`, which is *more* datalove — hex integers already look
like that — and loses the thing every designer recognises.
**Recommend: keep `#rrggbb`, joined on adjacency.**

---

## 4. The surface syntax

Two options. Both replace `:` with `=` and require commas between properties;
they differ in whether an element's children live in the same braces as its
properties.

### Option A — properties become datalit fields

```
stack size = (30, 30), radius = 15px, finish = control {
    path pin = 0,
         d = "M {x},{y} L {x2},{y2}",
         stroke = (1.5px, pointer),
         cap = round
}
```

Everything inside a `{ … }` that is not an element is `field = value,` — datalit
struct syntax exactly. The element head keeps its current shape.

### Option B — the document is one value

```
stack {
    size = (30, 30),
    radius = 15px,
    finish = control,

    path {
        pin = 0,
        d = "M {x},{y} L {x2},{y2}",
        stroke = (1.5px, pointer),
        cap = round,
    },
}
```

An element is a name and one brace. Inside, named entries are properties and
bare entries are children — a datalit struct extended with positional members.
The whole document becomes a single value with one delimiter, one separator and
one assignment, which is the shape datalit already has.

**Recommend B.** It is the one that makes a `.fui` document *be* a datalove
value rather than resemble one, and it removes a wart the language doc already
confesses to. Today:

> **Flags come from a closed list** — `clip`, `square`, `wrap`, `top_down`,
> `normalize`, `inset` — and adding one means adding it to the parser. Inside
> an element's property run a bare identifier is otherwise ambiguous with the
> start of a sibling.

With commas, `clip` followed by `,` is a flag and `text` not preceded by one is
a sibling; the closed list is unnecessary under A and meaningless under B,
where every member is comma-separated regardless. B costs a brace and a comma
per element, and the showcase nests ten deep, so it is a real cost in a real
file — read `crates/fairlightui-lang/examples/showcase.fui` before choosing.

### The rest, under either option

| today | proposed | note |
| --- | --- | --- |
| `text "RESPONSE" size:7px` | `text { "RESPONSE", size = 7px }` | the positional string becomes the first bare member — under A, `text "RESPONSE" size = 7px` |
| `{ label: "ATK" unit: "ms" }` | `{ label = "ATK", unit = "ms" }` | datalit struct |
| `[0.1, -0.2]` | unchanged | datalit list |
| `for p in params { }` | unchanged | datalove has no `for`; braces stay |
| `if a < b { } else { }` | `if a .< b { } else { }` | `.<` `.>`; `<=` `>=` `==` `!=` unchanged |
| `and or not` | unchanged | already matches |
| `bevel(2px)` | unchanged | reads as a call in both languages |
| `0 .. 8`, `-36db .. 36db` | unchanged | |
| `let x = expr` | unchanged, and may gain `let x: type = expr` | types are optional and unused today |

**Not proposed:** `end stack` blocks. Datalove closes *statement* blocks with
`end fun`; its *data* is braced, and a UI tree is data. Ten levels of
`end stack` would be unreadable and unlike datalit both.

---

## 5. What it costs

- **Every document rewritten again.** Four files, 1198 lines, the second such
  rewrite in a day. The material rename touches them a third time.
- **The docs rewritten again.** `fairlightui-language.md` (~1200 lines),
  the primer, and every example in both — the extraction harness from the last
  doc sweep makes this checkable rather than hopeful.
- **~500 lines of `lex.rs` and `parse.rs` deleted**, and a comparable amount
  written against `TokenStreamExt`. Not obviously a net win in line count; the
  win is the brace recovery and not having two lexers in the family.
- **salsa 0.28 enters the graph**, along with a `Database` that the document
  front end has to hold and hand to every parse. `fairlightui-core`'s
  one-dependency property is untouched — this is all in `fairlightui-lang`.
- **Spans and diagnostics get rebuilt.** `diag.rs` (256 lines) renders carets
  from byte offsets today; bcts has its own `diagnostic::DiagnosticBuilder` and
  `source_map`. Either we adapt ours to bcts's spans or adopt theirs. Ours
  produce the `did_you_mean` and `available:` notes the tests assert on, so
  adopting theirs is not free.

## 6. Staging

1. **Rename the materials** to snake_case, on its own. One commit, no syntax
   change, unblocks everything else.
2. **`:` → `=` plus commas**, keeping the hand-written lexer and parser. This
   is Option A, and it is where most of the family resemblance lives. Documents
   and docs move once.
3. **Swap the lexer and parser for bcts**, no syntax change. The tests written
   in step 2 hold it honest.
4. **Option B**, if it is wanted, once the parser is a brace tree and the
   change is mostly in how the tree is walked.

Steps 1–2 are worth doing whether or not 3 happens. Step 3 is worth doing
whether or not 4 does.

## 7. Open questions

- Is the brace-recovery tree worth *drawing*? A partially-typed element renders
  as a hole in the frame; the last good picture may be the kinder answer, and
  then recovery buys only better diagnostics.
- `%` upstream: is adding a bare `%` sigil to bcts acceptable, given datalove
  has `%{` for maps and `+%` for wrapping arithmetic?
- Does datalove want a `.fui`-shaped thing eventually — a UI written in
  datalove rather than a sibling language? If so, this proposal is the halfway
  house and the tree extension in Option B is the part worth getting right.
