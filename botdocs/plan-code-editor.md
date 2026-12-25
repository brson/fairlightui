# A code editor widget

A plan for a text editing widget at the scale a code editor needs: files of
tens of thousands of lines, syntax colouring, many selections, and typing
that never waits on the size of the file. Written December 2026, before any
of it was built. The first step, measuring what a screen of code costs to
draw, is [below](#the-glyph-bench); the second to seventh, the sum tree,
the rope and buffer on it, a view, editing in it, colouring it, and
editing a document in the inspector beside its scene, are
[built](#what-is-built).

## Who it is for

In order:

1. **Editing `.fui` in the inspector.** The viewer already shows a scene's
   document and writes revisions to it (`Sidebar::apply`'s revisions,
   `Document::rewrite`); editing the source in place, beside the scene it
   draws, is the first use. The language's own lexer and checker in
   `fairlightui-lang` say what to colour and what is wrong.
2. **synth4's language** (`synth4-lang-syntax`, edited today with
   `s4l-mode.el`): the same widget with another language's colouring, which
   is what keeps the colouring behind an interface from the start.
3. **The agent-relay client** in brson/devscripts, whose chat screen is a
   long, read-only transcript of markdown, plus diffs and a prompt typed
   into. Read-only, styled runs, and the first that wants proportional
   text.

## Decisions taken

- **The buffer is our own rope, on our own sum tree.** At first the plan
  was a rope from a crate; [Ropey and crop](#ropey-and-crop) says why it
  changed. In short: the editor needs a B-tree with summaries for its
  display map, anchors and spans as well as for its text, and no rope
  crate offers one as public API, so taking a rope would mean keeping two
  trees. crop stays, as a dev-dependency the rope is tested against.
- **Monospace for the first version.** Code is the main use. Nothing is to
  assume it beyond the first version's layout: lines are still shaped (so
  ligatures, emoji, CJK at double width and tabs come out right), positions
  in a line come from the shaped glyphs and not from `column * advance`,
  and the line layout is behind a type that a proportional face, as the
  relay's transcript wants, can fill differently.
- **Text goes through the material and lighting passes**, as every other
  label does, and we see what it costs. A flat path for text is the
  fallback if it does not hold up, and the bench below is what says.

## What is built

The sum tree, the rope, a buffer that keeps its history, and a view of it
that edits and colours, scrolled and drawn a screenful at a time.

- **`crates/fairlightui-sumtree`**: `SumTree<T: Item>`, persistent, nodes
  of six to twelve shared by `Arc` and copied by `Arc::make_mut` when
  written, with no `unsafe`. `split` and `append` in O(log n);
  `splice`, which replaces a run of items in the one leaf that holds them
  when it can, and splits and appends when it cannot; `summary_between`,
  the sum of a range in O(log n), since summaries need not subtract; and a
  `Cursor` that seeks, steps both ways, and keeps where it is in whatever
  `Dimension` it is asked to, the whole summary, a pair, or nothing. A seek
  adds up only the dimension it is by, so a seek by bytes adds bytes,
  however much a summary holds: Zed's design, which the first cut, adding
  whole summaries, showed the need of.
- **`crates/fairlightui-buffer`**: `Rope`, chunks of at most 256 bytes and
  at least 122 (unless the only one) as immutable `Arc<str>`, never cut
  inside a char or a `\r\n`. `TextSummary` counts bytes, chars, UTF-16
  units, lines, and the first, last and longest line's chars. Edits
  (`replace`, `insert`, `delete`), `slice`, chunk iteration, every
  conversion between bytes, chars, UTF-16 units and points, `line_range`,
  `summary_to` and `summary_in`, and grapheme boundaries across chunks.
- **`Buffer`**, in the same crate: the rope plus a sum tree of fragments,
  each a run of one edit's inserted text, which deletion hides rather
  than removes (Zed's design, less collaboration). An `Anchor` is a byte
  named by the edit that inserted it and its place in that edit's text,
  and resolves in two seeks however old it is; one in deleted text is
  where the text was, and back beside its byte when an undo brings the
  text back. Undo and redo are of transactions, which nest, and flip
  fragments between shown and hidden, moving their text between the
  visible rope and a hidden one; nothing is copied to make an undo
  possible. `Snapshot` is the buffer at one version, O(1) to take.
  Fragments are found through a second tree, from an edit's text to the
  fragments holding it, by a `u64` label that grows along the fragments
  and is kept so by order maintenance; see [the buffer](#the-buffer).
  Not yet: grouping keystrokes into one transaction after the fact,
  telling consumers what changed since a version, and the display map.
- **`crates/fairlightui-editor`**: `Viewport`, where a view is scrolled
  to, as an anchor at the start of the top line and how many pixels into
  it, so an edit above the view leaves its text where it was; the lines
  any of which is in view, the first's place, and the scrollbar's
  fraction and share. `View` is a buffer, a viewport and a `Look` (a mono
  font, measured, and its finishes), drawn as three leaves in a row: the
  gutter's numbers, the text, which takes the wheel, and a scrollbar
  with a thumb. The gutter and the text are each one node of the new
  `Paint::Lines` in `fairlightui-core`: lines one under another, clipped
  to the box, flattened to a `Cmd::Text` a line, so a million lines cost
  the screenful in view; see [the view](#the-view). The `view` example
  edits a file, or a million lines of this workspace's code.
- **`Editor`**, in the same crate: a buffer with any number of
  selections, kept as anchors, in order and never overlapping, each a
  tail and a head and the column it goes back to moving up and down.
  `Command`s move them (by grapheme, word, line, a line's start and end,
  the text's), type over them, break lines keeping the indent, delete by
  grapheme or word, add a caret above or below, cut, copy and paste (as
  many lines as selections pasted one to each), and undo and redo, a run
  of typing or of deleting being one step and undo putting back the
  selections from before it. `keymap::command` is which key is which
  command. `View` holds an editor: its text takes the keys, draws the
  selections behind it and the carets in front, places a caret where it
  is clicked, selects a word at a double click and a line at a triple, and
  scrolls the last caret into view.
- **`Actions::KEYS`**, in the router: a control that takes the keyboard
  itself. A press on it gives it the keys and says where the press landed,
  `Action::Caret`, as does a drag; it is sent every key as `Action::Key`
  and what each types as `Action::Type`; a press on anything else lets
  the keys go. The hosts' `typing` counts it, so every key is its.
- **Colours**: `TextSpec::tints`, in `fairlightui-core`, colours over
  byte ranges of a text command, which the atlas gives the glyphs that
  start in them, so a line is still one run and one shaping but its
  tokens are each in their colour; `Paint::Lines` takes a line's tints.
  In the editor, a `Colouring` is what colours a language's text,
  `Colours` is what it said of one version of the text, kept as anchors
  and so moved through the edits since, and a `Colourer` is a thread that
  colours the latest text it is given and hands back what it made. The
  `view` example colours `.fui` by `fairlightui_lang::highlight`; see
  [colouring](#colouring-1).
- **The source panel**, `fairlightui-inspector`'s `source`: the viewed
  document's own file, edited in the browser's place (E), its typing
  drafted and drawn at once; see [in the inspector](#in-the-inspector).
  For it: `Sources::text`, the file as drafted, on every scene that
  says where things are written; `changes` and `changed` in the editor,
  what makes one text into another; `Editor::edit_elsewhere` and
  `steps`; `Ui::let_go_of_keyboard`; and the desktop host sending keys
  to a layer with the keyboard.

How it is checked, which is most of the work:

| What | Where | Run by |
| --- | --- | --- |
| The tree against a `Vec`: every op, every seek both ways, `summary_between` and `splice` by two dimensions, with zero-width items so `Bias` matters, and every earlier version kept and checked after later edits | `sumtree/src/tests.rs`, nodes of two to four | `just test` |
| The rope against a `String`: edits, slices, every conversion at every place, line ranges, grapheme boundaries against `unicode-segmentation`, `summary_in` of every range, and snapshots | `buffer/src/rope/tests.rs`, chunks of 24 bytes | `just test` |
| The invariants after every operation: node bounds, heights, every kept summary right, chunk bounds, no `\r\n` split | `SumTree::check`, `Rope::check` | every test |
| The rope against crop, edit for edit, with lines and UTF-16 compared at every boundary | `buffer/tests/crop.rs` | `just test` at full sizes, `just test-buffer` at small |
| `TextSummary` as a monoid: `of (a ++ b) = add (of a) (of b)` for all text, associativity and identity on the summaries text has, and what `of` counts against plain definitions | `formal/Fairlight/Proofs/Text.lean` | `just formal-build` |
| `TextSummary::of` against the Lean model's | `formal-tests/tests/text_oracle.rs` | `just test-formal` |
| `TextSummary::of`, which counts by bytes, against the char-at-a-time loop the model transcribes | `a_summary_counts_what_a_char_at_a_time_does` | `just test` |
| Snapshots of ropes, and of buffers with anchors resolved in them, read and dropped on other threads while the original is edited and undone | `buffer/tests/snapshots.rs` | `just test`; ThreadSanitizer and Miri in `just test-buffer` |
| Undefined behaviour | Miri over the unit tests and the snapshot test | `just test-buffer` |
| The buffer against a model that keeps every char ever inserted with the edit that made it and the edit that last deleted it: text, hidden text, every anchor made (what it is and where it resolves) after every edit, undo, redo and nested transaction, and snapshots afterwards; undo checked again against the texts before and after each transaction | `buffer/src/buffer/tests.rs`, labels of 16 bits so that labelling again happens all the time | `just test`, and with nodes of two to four in `just test-buffer` |
| The buffer's invariants after every operation: fragments nonempty, labels increasing and in range, each shown as its edits say, as long in all as the two ropes; a piece for every fragment, every edit's text covered once | `Buffer::check` | every buffer test |
| Edits from a fuzzer against a `String` | `buffer/fuzz/fuzz_targets/edits.rs`, small chunks and nodes under `--cfg fuzzing` | `just fuzz-buffer edits`, a minute of it in `just test-buffer` |
| The viewport against what a view is, through edits, scrolls, resizes and the scrollbar: the rows drawn are those that overlap the view, and some unless it has no height; the first row's place; the scrollbar's fraction back to the same place; an edit that does not reach the top line's start leaving that line at the top, as far into it | `editor/src/viewport/tests.rs` | `just test` |
| The view drawn: only the lines in view, a number and a line each, half a line out at the top when scrolled so; tabs and the columns that fit; a wheel notch and a thumb dragged, through the router, scrolling it | `editor/src/view/tests.rs` | `just test` |
| The editor against a model on a `String`: every command's text and selections, many carets, moves with their goal columns, word moves, the indent a new line keeps, runs of typing and of deleting undone as one with the selections from before them, the clipboard | `editor/src/editor/tests.rs` | `just test` |
| A control that takes the keys, through the router: the press and the drag at their places, every key and what it types, a double click, a field or a button taking the keys away | `core/src/ui.rs` | `just test` |
| Through the router to the view: a click placing the caret, typing, Shift+End selecting, Ctrl+C copying, the selection drawn where it is, Ctrl+Z | `editor/src/view/tests.rs` | `just test` |
| `Paint::Lines` flattened: a text a line, at its place, empty lines skipped, clipped to its box, each with its tints | `core/src/display.rs` | `just test` |
| A glyph in the tint over the byte it starts at, on a wrapped text's later lines too | `text/src/atlas.rs` | `just test` |
| Colours against a model in which every byte, deleted ones kept, carries the colour it was made in: through inserts, deletes, undo and redo, and every range of the text asked for | `editor/src/colour/tests.rs` | `just test`, and at small sizes in `just test-buffer` |
| A line's tints where its text is drawn: over a tab's spaces, cut where the line is, across a line's break; through the view, colours moved by typing before new ones come, and late ones of an older text not drawn | `editor/src/view/tests.rs` | `just test` |
| The editor's model test with edits made elsewhere among the commands: carets carried through them, each a step of undo | `editor/src/editor/tests.rs` | `just test` |
| `changes` against an LCS by dynamic programming: the lines it changes are the fewest there can be, and the changes made to one text give the other; `changed` cut to as little as differs | `editor/src/diff.rs` | `just test` |
| The scene's text as drafted, a draft that will not be read included, and shared from frame to frame | `lang/tests/sources.rs` | `just test` |
| The source panel against a hosted document: typing drafted, a run of it one step of the drafts' undo, Ctrl+S committing, a scene behind what was typed left alone, two changes made elsewhere coming in apart with the caret between them kept, a draft that will not be read kept, the text coloured; and in the overlay, taking the browser's place | `inspector/src/source/tests.rs`, `inspector/src/overlay.rs` | `just test` |
| The keyboard let go of from outside, as a press on another scene does | `core/src/ui.rs` | `just test` |
| The buffer from a fuzzer, by its public API only: text against a stack of texts, anchors back where they were after undo and redo, anchors never passing each other, snapshots unchanged | `buffer/fuzz/fuzz_targets/buffer.rs` | `just fuzz-buffer buffer`, a minute of it in `just test-buffer` |

CI runs `just test-buffer` as its `buffer` job ([CI](ci.md)).

Three things say the checks can fail. Planted bugs in the tree (a node
let overflow by one, a split's halves swapped, an in-place splice let
past the next leaf, a leaf let overflow in place) and in the rope (no
`\r\n` rule, a wrong join of line lengths, no merging of small chunks, the
wrong bias at an edit's start) were each caught, with a shrunk
counterexample. ThreadSanitizer, given the snapshot test written for
crop's `Rope` instead, reports crop 0.4.3's data race in its `tiny_arc`,
and nothing for ours. And the Lean model found one real gap, below.
Planted bugs in the buffer (new text put after the deleted text rather
than before it, undo forgetting what an edit deleted, anchors made by the
wrong bias, a hidden anchor not collapsed, every piece of a cut keeping
the label, relabelled pieces not told, a relabelling window that never
grows, a run labelled without room, runs labelled from the wrong
neighbour) were each caught too.

What the checks found:

- **`TextSummary`'s laws hold only of summaries text has.** With no `\n`
  the first and last lines are one line, so must be the same length, and
  no line is longer than the longest; a summary made by hand need not be
  so, and then `add` is not associative and the default is not its
  identity (`add_assoc_not_all`, `add_zero_not_all`). Its fields were
  public. They are private to the crate now, and `Summary` asks for the
  laws only on the summaries items have and their sums.
- **An edit that ended at a leaf's last item always took the slow way**,
  and the slow way left the edited chunk last in its leaf, so typing in
  one place took it every time after: 6.5 us a keystroke. A leaf could not
  tell whether the end of the range was the next leaf's first item; its
  parent can, and now says.
- **Splitting a leaf summed its chunks' text again**, as making one does.
  Summaries are carried now.

Against crop it is within two times on lookups, and between three and
eleven on edits, where 0.56 us a keystroke is still far inside a frame;
see [the numbers](#the-rope-against-crop).

## Why a `text_field` will not grow into it

What [text entry](text-entry.md) built is right for a field and wrong at
this scale, in three places:

- **The text is a slot.** A focused field copies the slot's string into a
  `TextEdit` and writes it back with `Action::SetText`. At 50,000 lines that
  is a copy of the file per keystroke, through an intent.
- **Every caret stop is in the semantics.** `TextField::stops` is a byte
  and an x for every grapheme boundary, measured after layout, every frame:
  one per character of the file.
- **A text command is one run, in one finish, shaped when drawn.** Code
  wants a colour per token, squiggles, selection behind the text and hints
  between it, and wants a line shaped once and kept.

The design's answer to scale applies unchanged ([design](fairlightui-design.md), §2.2):
bound the tree, do not make the traversal incremental. The editor is **one
leaf node** in its document. What it edits lives in Rust, behind a
controller, not in slots, and what it draws each frame is the lines in view.
The scene is still rebuilt every frame; the buffer and the shaped lines are
kept between frames, as `layout::Retained` and `ScrollList` keep theirs.

## The layers

From the text up.

### Sum tree

A B-tree of items, generic over the item, in which every node keeps the
summary of what is under it: summaries add, and a search descends by any
measure that can be read from a summary (bytes, lines, rows, UTF-16 units).
So "where is line n" and "what line is byte b" are a walk from the root in
O(log n), for the text and for every layer above it. Nodes are shared by
`Arc` and copied when written (`Arc::make_mut`), so cloning a tree is O(1)
and a clone is a snapshot another thread can read while this one edits.
No `unsafe` of our own: crop's one data race was in its own `Arc`.

This is the design of Zed's `SumTree`, and of the tree inside crop, which
crop keeps out of its public API.

### Buffer

A rope: the sum tree over chunks of text. Positions are bytes, as in
`TextEdit` and HarfRust's clusters; the chunk summary counts bytes, line
breaks (`\n`, with `\r\n` kept within a chunk), UTF-16 units (which language
servers count in), and the longest line, which the horizontal scrollbar
wants and no rope crate keeps. The plan was gap-buffer chunks, as crop's
are; as built, chunks are at most 256 bytes and never changed, an edit
making new ones for the few it touches, so a leaf a snapshot shares is
copied as pointers, and moving 256 bytes is cheap enough that a gap would
save little. Undo is transactions of edits rather than copies of the
text: deleted text stays in the buffer's fragments, hidden, and undo
shows it again. Places in the text that must survive edits around them
(carets, diagnostics, folds, the top of the view) are anchors, which name
a byte rather than an offset, so no edit has to move them.

Tested by properties against a `String`, by the same edits made to a crop
`Rope` and compared, by fuzzing, and under Miri. The tree's invariants
(every node within its arity, every summary the sum of its children's) are
checked after each operation in tests, and are a candidate for `formal/`.

### Selections

Many from the start, even with one shown at first: adding them to a design
built for one is the expensive way round. Each keeps a goal x for moving
between lines of different lengths. `TextEdit`'s grapheme and word steps
carry over.

### Display map

What turns buffer lines into rows on screen, as layers: tabs expanded,
folds collapsed, lines soft-wrapped, and blocks (an inline diagnostic, a
hint) put between rows, each a sum tree of spans, so a buffer position
and a row on screen are a walk apart in either direction. Soft wrap is the hard layer, since the scrollbar
needs the wrapped height of the whole file: wrapped in the background, or
estimated and corrected as it is learned. Not in the first version.

### Line layout

A line is shaped once by HarfRust and kept, by its text and its style.
Only the lines in view are shaped. A very long line (5 MB of minified
JavaScript on one line) is shaped a window at a time and never whole.
Hitting a caret and placing one read these, not the semantics plane.

### Viewport

Where the view is scrolled to is an anchor line and an offset in pixels,
not a total in pixels, so an edit above the view does not move it. A drag
that selects past the edge scrolls. Horizontal scrolling for long lines.
A gutter of line numbers.

### Drawing

The editor shapes, so the display list should take its glyphs already
placed, with a colour each: a new command beside `Cmd::Text`, which carries
an unshaped `TextSpec` and is shaped when drawn. Rectangles for the
selection, the current line and the gutter. All of it through the material
and lighting passes, by the decision above.

### Input

`KeyPress` goes to commands (`move_down`, `select_word`, `indent`) through a
keymap, rather than keys matched in the router, which also leaves room for
other bindings, Emacs's among them. Composition needs a preedit that can be
anywhere in the text and `set_ime_cursor_area` at the caret. The **system
clipboard**, which text entry left as a decision, is no longer optional.

### Colouring

Incremental, off the main thread, on a snapshot. Spans a few edits old are
moved through those edits rather than making a frame wait. Behind a trait
that `fairlightui-lang` implements for `.fui` first, and synth4's language
second. Tree-sitter is not needed for either, and it is C, which the web
build would have to carry.

### Accessibility

A screen reader cannot be handed 50,000 lines as one string; the semantics
expose a window of text around the caret, as AccessKit's text ranges allow.

## Risks

- **Slug without bands, at this many glyphs.** Every fragment of a glyph
  loops over all of that glyph's curves, and bands were never needed for
  labels. Measured first, and it holds: see [the bench](#the-glyph-bench).
- **Shaping a page of new lines in a frame** while scrolling fast.
  Measured with the cache cold, and it fits.
- **A B-tree of our own.** Rebalancing and chunk boundaries (a UTF-8
  sequence or a `\r\n` split across two chunks) are where such trees go
  wrong. The differential tests against crop and a `String`, fuzzing and
  the checked invariants are what answer it.
- **Android and the web** inherit text entry's open questions: GameActivity
  for a real IME, and a hidden `<textarea>` on the web that mirrors the text
  near the caret.

## Order

1. **The glyph bench**: a screen of code through the renderer as it is.
   Done.
2. **The sum tree**, generic, with its invariants checked. Done.
3. **The rope** on it, tested against a `String` and against crop, and
   **the buffer**: anchors and undo as transactions, on the same tree.
   Done.
4. **A read-only view**: one node, the lines in view only, monospace, a
   gutter, scrolling a file of a million lines within a frame. Done,
   in Rust; as an element of the language with the inspector.
5. **Editing**: selections, undo as transactions, the keymap, the system
   clipboard. Done, in Rust; see [editing](#editing).
6. **Colouring `.fui`**, and placed glyphs with a colour each in the display
   list. Done as tints on a text command rather than placed glyphs; see
   [colouring](#colouring-1).
7. **In the inspector**, editing the document beside its scene. Done;
   see [in the inspector](#in-the-inspector).
8. **Soft wrap, folding, search, composition.** Search done; see
   [search](#search).
9. **synth4's language**, then the relay client and proportional text.

## The glyph bench

`crates/fairlightui-gpu/examples/code_cost.rs` draws a window of real Rust
(lines of `display.rs` and `ui.rs` from `fairlightui-core`), one text
command a line as a view of the lines in sight would, in Roboto Mono at 10,
13, 16 and 24 px, lit by the studio rig as every label is. It draws each
four ways: the same lines every frame, one line further each frame, a page
further each frame (every line new, so shaped), and the rows with no text,
which is the floor. Medians of 120 frames, GPU times from timestamps.

    cargo run --release -p fairlightui-gpu --example code_cost [W H]

On an AMD Radeon 780M (integrated, RADV), December 2026:

| window | size | glyphs | GPU, empty | GPU, with text | text adds | placing, still | placing, a new page |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1800x1120 | 10 px | 3219 | 3.16 | 5.33 | 2.2 | 0.46 | 0.80 |
| 1800x1120 | 13 px | 2516 | 3.59 | 5.69 | 2.1 | 0.38 | 0.60 |
| 1800x1120 | 24 px | 1435 | 3.55 | 5.75 | 2.2 | 0.22 | 0.35 |
| 3840x2160 | 10 px | 5290 | 13.60 | 15.46 | 1.9 | 0.99 | 1.73 |
| 3840x2160 | 13 px | 4470 | 12.73 | 17.11 | 4.4 | 0.95 | 1.56 |
| 3840x2160 | 24 px | 2577 | 14.06 | 17.80 | 3.7 | 0.55 | 0.90 |

Milliseconds. The empty floor at 4K moves by a millisecond from row to
row, so differences there are rough; the G-buffer pass alone, where the
text is drawn, goes from 3.5-3.8 ms empty to 6.0-7.9 with text. What it
says:

- **Text holds up at a laptop's window size.** A full screen of code adds
  about 2 ms of GPU time to a 3.5 ms floor, well inside a 60 Hz frame on an
  integrated GPU. Drawing it through the material and lighting passes, as
  decided, stays.
- **All of the cost is in the G-buffer pass** (`rects` in the timing). The
  height, deferred, bloom and output passes cost the same with text as
  without, since they are full-screen passes whatever is in the frame.
  Plain text has no relief, so it adds nothing to the height pass.
- **The cost follows glyph area, not glyph count.** 1435 glyphs at 24 px
  cost what 3219 at 10 px do. Every fragment loops over all of its glyph's
  curves, about 28 a glyph in Roboto Mono, which is what bands would cut.
  Bands are the lever if text cost ever matters; at this size it does not.
- **At 4K it is the floor, not the text, that is too much.** The empty
  frame is already 13.6 ms on this GPU, almost all of it the full-screen
  lighting passes. That is a cost of the renderer at that resolution
  whatever is drawn, and belongs to the renderer's work, not the editor's.
- **Shaping a page fits in a frame.** Placing an unchanged screen costs
  0.2 to 1 ms, because every glyph is placed again each frame; a new page,
  shaped from nothing, adds about as much again. Scrolling fast through a
  file is fine. Placing only what changed would take the first half away,
  and is what kept line layouts in the editor would do anyway.

Not measured: building and laying out the scene, which is the document's
cost and is measured by `bench.rs`; denser text than this source; a
discrete GPU; and the 4K rows at a scale factor of 2, which is what the
size column there amounts to (13 px at 2x is about the 24 px row).

## The rope against crop

`crates/fairlightui-buffer/examples/rope_cost.rs`, on a 1 MB file made of
`fairlightui-core/src/ui.rs` repeated, the same edits to both ropes, the
median of five runs, on an AMD Ryzen 7 7840U, December 2026.
Nanoseconds per operation:

| | ours | crop | ratio |
| --- | --- | --- | --- |
| build from 1 MB | 847,000 | 123,000 | 6.9x |
| build from 10 MB | 9,790,000 | 1,600,000 | 6.1x |
| type a char | 559 | 51 | 11x |
| backspace a grapheme (crop: a char) | 608 | 64 | 9.5x |
| replace a few bytes at random | 1,170 | 269 | 4.4x |
| snapshot, edit, drop the snapshot | 1,621 | 555 | 2.9x |
| start of line n | 197 | 134 | 1.5x |
| line of byte b | 213 | 106 | 2.0x |
| UTF-16 units before byte b | 214 | 104 | 2.1x |
| a screen of 60 lines | 20,540 | 13,621 | 1.5x |

Where it started: typing a char was 19 us, 320 times crop. Three changes
took it to 0.56 us: carrying summaries through a split instead of
summing chunks' text again, splicing in the leaf (and the parent telling
a leaf when the range ends at the next leaf's first item), and seeking by
one dimension instead of adding whole summaries. Counting by bytes, with a
path for ASCII, halved building.

What is left, none of it needed for a keystroke to fit in a frame a
thousand times over:

- **Typing is still a new chunk** of up to 256 bytes, allocated and
  summed, where crop moves a gap in a 2 KB buffer. A chunk edited in
  place when the tree holds the only reference to it, as a `String`, would
  close most of it.
- **Building sums with a scalar loop**; crop counts newlines with SIMD.
- **A seek starts from the root** each time; a cursor that goes forward
  from where it is would make an edit's second seek nearly free.

## The buffer

How labels work, since they are the buffer's one piece of design not
from Zed. Anchors and undo find fragments through the pieces tree, which
maps a place in an edit's text to the fragment holding it, and that has
to name the fragment by something ordered as the fragments are, so that
the fragment tree can be sought by it. Zed names them by dense ids,
sequences of numbers with always room for another between two, made a
level longer when two are adjacent. Built that way first, backspacing
ran them out: each backspace cuts the fragment again and its new id goes
just before the last one, the direction in which such ids grow a level
every few edits, and 20,000 backspaces made ids thousands of numbers long.

So labels are `u64`, and when an edit's new fragments have no room
between their neighbours' labels, the smallest aligned range of labels
around them that is sparse enough is labelled again, evenly: an
order-maintenance list (Bender et al., 2002), a range of 2^i labels
being sparse enough at (2/1.4)^i fragments, which lets all 2^64 hold 8.6
billion. New labels go close to whichever neighbour the next edit will
want room beside: after the label before, as typing wants, or, when the
fragment after was touched by the edit just before, before that one, as
backspacing wants. Halving the room instead ran out in a few dozen edits
and relabelled forty fragments an edit; even spreading after a relabel
with a fixed gap, the first try, relabelled windows of thousands. Under
test labels have 16 bits, so relabelling is exercised all the time.

`crates/fairlightui-buffer/examples/buffer_cost.rs`, the same 1 MB file
and machine as below, median of five runs, nanoseconds per operation:

| | ns |
| --- | --- |
| type a char: the bare rope | 713 |
| type a char: the buffer | 4,586 |
| backspace: the bare rope | 725 |
| backspace: the buffer | 4,999 |
| replace a few bytes at random: the buffer | 13,888 |
| undo one of 20,000 random edits | 8,956 |
| redo one | 8,222 |
| undo 20,000 typed chars as one transaction, per char | 1,949 |
| make an anchor, after 20,000 edits | 1,056 |
| find an anchor, no edits since | 71 |
| find an anchor made before 20,000 edits | 717 |

History costs six or seven times the bare rope on an edit: a fragment
split and new pieces in the second tree, the deleted text into the
hidden rope, and now and then a relabelling. Edits at random are dearer
again, each landing in a fresh fragment. All of it is far inside a
frame, and what would cut most is merging: typing and backspacing in one
transaction could extend the fragment and piece the last keystroke made
rather than make new ones, so a run of keystrokes cost one fragment.

## The view

The view is drawn by Rust, as `typography` and `finish` are, rather than
as an element of the language: the inspector, which is the first to edit
in a document, is when the language gets one, with a controller behind
it as the browser's lists have. What it draws each frame is a few
nodes: the gutter and the text are a node each, of `Paint::Lines`, which
the display list turns into a text command a line, as `Paint::Columns`
turns into columns, so layout sees three boxes however many lines show.
Each line is still one run in one finish and shaped when drawn, its
tokens coloured by tints; see [colouring](#colouring-1).

`crates/fairlightui-editor/examples/view_cost.rs`, a million lines (39
MB) of `ui.rs` over and over, at 1800x1120 in 13 px mono, with the
bundled shaper's metrics; building, laying out and flattening, without
the renderer, whose cost for a screen of code is [the glyph
bench](#the-glyph-bench)'s:

| | us, median | worst of 400 |
| --- | --- | --- |
| a frame, still | 61 | 100 |
| a frame, a line further each | 64 | 105 |
| a frame, a page further each | 62 | 149 |
| a `scroll_by` anywhere in the text | 0.6 | |

Making the buffer of 39 MB takes 61 ms. What is not done, and what is
rough:

- **The scrollbar's value is an `f32`** share of the text, as every
  control's is, so near the end of a million lines of 16 px it places
  the view to about a pixel, and a wheel notch there is three lines
  give or take a pixel. Fine for now; a control with a value in lines
  would be exact.
- **The wheel scrolls whole notches.** It reaches the view as the text's
  value, so a trackpad's smooth scrolling is notches too.
- **Tabs count chars**, so a wide char before a tab puts the stop a
  column late.
- **`Look`'s finishes are fixed**, a dark scheme's, rather than a
  theme's.

### Sideways

The view keeps how far it is scrolled sideways itself, in columns, not
whole ones, so a touchpad scrolls it smoothly: the lines are drawn from
the first column any of which is in view and moved left by what of it is
cut off. A key that moves a caret past either edge scrolls to it with
four columns beyond, where there is room; a click or a drag scrolls only
to where it landed, so a click in view never scrolls it, and a drag past
an edge scrolls, at each move, by how far past it the pointer is.

The router sends a control that takes the keys `Action::Sideways`, in
notches, for a scroll sideways over it, a touchpad's or a wheel's with
Shift held; six columns a notch. A wheel turned up and down still reaches
the text as its value.

- **It goes no further right than the longest line's end**, by the
  rope's summary, which counts a tab as one char: a long line of tabs
  is scrolled to only by moving a caret along it.
- **What is left of where it is scrolled is still walked** to find the
  first column drawn, so a line of megabytes scrolled to its end costs
  its length each frame.
- **An edit that shortens the longest line leaves the view where it is**,
  past the end of every line, until a caret moves.
- **A drag past the edge scrolls only as the pointer moves**, not while
  it is held still there.

## Editing

The editor keeps its text and its selections itself, as the view keeps
its scroll, and the router passes it what the keyboard and the pointer
do (`Actions::KEYS`) rather than editing a copy of the text in a slot,
as it does a field's. A selection is two anchors, so an undo or an
edit not made through it leaves it beside its text; undo puts back the
selections from before a step, which the model test found it did not at
first for a delete, putting back the selection the delete had grown to.

The clipboard is the app's to lend: the router has the hosts' only for
fields, and the desktop builds the app on a thread of its own, so a
copy would have to cross back to the window's. The example lends the
system's, by `arboard`, a dependency of the example only.

Five planted bugs were each caught by the model test: the goal column
forgotten, no indent on a new line, carets that meet not merged, undo
putting back the selections from after a step, and runs never broken.

Not yet, or rough:

- **No Page Up or Page Down**: `KeyName` has neither.
- **Tab types four spaces**, wherever the caret is.
- **The caret does not blink**, and is drawn whether or not the editor
  has the keys: the router does not say when they are let go.
- **A drag does not scroll up or down** when it passes the edge.
- **No composition**: what a key types is what winit says, so dead keys
  work where the system composes them and an input method does not.
- **A caret more is Ctrl+Alt+Up or Down**, which some Linux desktops
  take for themselves.

## Search

Ctrl+F opens a find bar along the view's foot, with what is selected in
it if that is some of one line, and otherwise what was last looked for.
What is typed into it is looked for as it is typed, from where the
search began: the first match there or after it is selected, and the
selection stays where it was while there is none. Enter and Shift+Enter
go to the next match and the one before, round the ends; Alt+Enter puts
a selection on every match and closes the bar; Escape closes it with the
match selected; any other key, or a click in the text, closes it and is
the text's. With it closed, Ctrl+G and Ctrl+Shift+G go on looking for
what it last looked for. While it is open every match in view is marked,
and it says which of them is selected: `2 of 17`.

A query (`Query`) is a line of text, matched as written, in any case
unless it has a capital letter in it. The rope is searched a chunk at a
time, each with as much of what came before as a match not yet found
could start in, which is four bytes a char of the query, since a char
matched in another case can be longer (the Kelvin sign is a `k`). The
model test, the same search of the whole text as one `String`, caught
the first cut, which kept only as much as a match is long and so lost a
match that ended past the cut but began before it.

Not yet, or rough:

- **Every match is found again** after each edit while the bar is open,
  for the count and the marks: a full scan, which for a million lines
  is tens of milliseconds a keystroke. Only the matches in view and the
  count need be, and the count could be kept by the edits.
- **No replace, no regular expressions, no whole words.** The query is a
  regex already, escaped.
- **The query is edited only at its end**: no caret in it, no selecting
  in it, no undo of it.
- **No F3**: `KeyName` has no function keys.

## Colouring

A language colours a snapshot of the whole text, on a thread of its
own, and what it says is kept as anchors: a colour starts after text
typed at its start and ends before text typed at its end, so typing
beside a word does not take its colour and typing inside it does. Until
the next colours come, the last are drawn where their text has gone, so
a frame never waits on them. Colours of an older text that arrive after
a newer one's are not drawn. The `view` example sends them back through
the host's `Link`, so their arrival builds the frame that shows them.

The plan was placed glyphs: the editor shapes, and the display list
takes its glyphs with a colour each. What was built instead is
`TextSpec::tints`, colours over byte ranges, which the atlas gives each
glyph it places by the byte the glyph starts at. The renderer already
had a colour per glyph, for colour emoji's layers, so nothing in it
changed. A line is still shaped when drawn, by the cache that keeps runs
from frame to frame, and tints do not change how it is set, so they are
not in the cache's key. Placed glyphs are still the way to proportional
text and soft wrap, where the editor has to know where every glyph is to
place a caret; monospace does not need them yet.

When a colour's last byte is deleted and text is typed where it was, the
text is in the colour: the buffer puts new text before deleted text at
the same place, and the colour's end is stuck to the deleted byte. So a
word whose last letter is typed again keeps its colour while the next
colours come. The model test, which at first did not keep deleted bytes,
found this; the model now does.

Planted bugs, a colour's start by the wrong bias and the first colour in
a range found by its start rather than its end, were each caught.

With every word of a million lines a colour (5.6 million), denser than
a language's, `view_cost` gives, on a host loaded to three or four times
its CPUs, so only the difference is worth reading:

| | us, median, plain | coloured |
| --- | --- | --- |
| a frame, still | 489 | 591 |
| a frame, a line further each | 501 | 725 |
| a frame, a page further each | 499 | 765 |

Not yet, or rough:

- **The whole text is coloured after every edit.** For `.fui`, a few
  hundred lines, that is nothing; colouring every word of the million
  lines, anchors and all, took 13 s on the loaded host. A language that
  can start at a line (a lexer's state kept at each line's start, as
  editors' grammars do) would colour from the edit until the state is
  as it was, and is what synth4's language or a large file will want.
- **`.fui`'s `Colouring`** is the source panel's, `source::Fui`, with a
  copy in the editor's example.
- **The colours are fixed**, a dark scheme's, as `Look`'s finishes are.
- **A wrapped text whose last line is elided** at a newline other than
  `\n` (`\u{2028}`, three bytes, drawn as a space) has its tints off by
  the difference after it. Code is not wrapped, so nothing meets it yet.

## In the inspector

E opens the viewed document's own file in a panel in the browser's place
(opening either closes the other). Its text is the viewed app's drafts,
which the finish and lighting pages edit too: what it draws from, and
writes to its files when committed.

- **What is typed is drafted.** After each gesture the panel sends what
  changed since it last sent, as one `SourceEdit` of the text it sent it
  against, closing a step of the drafts' history first wherever the
  editor began a new step of its own (`Editor::steps`), so a run of
  typing is one step there as it is in the editor.
- **One history, the drafts'.** Ctrl+Z and Ctrl+Shift+Z (or Ctrl+Y) are
  the drafts' undo and redo, as the top bar's are, and Ctrl+S commits
  them. The editor's own undo, which puts back the selections, is not
  used in the panel: an undo there would have been a new edit of the
  drafts, and two histories of one text disagree.
- **Every scene says the text as drafted**, `Sources::text`, read out of
  the drafts as each frame is built while sources are asked for, and
  shared with the last frame's when it is the same. Not the parsed
  document's: a half-typed word does not parse, the last document that
  did goes on drawing, and its text is older than what was typed.
- **A scene from before what was sent arrived is left alone.** The
  viewed app builds scenes all the while (an animation, a hover), so
  some are built after a keystroke was sent and before it was made. Each
  text says how many revisions the drafts had been asked for when it was
  read, and the overlay, which sends every revision, counts them: a text
  from short of that count is ignored. The first cut told them
  apart by text, keeping the texts it had sent, and dropped the one it
  had last agreed on, so a scene from just before a keystroke reverted
  it and the next put it back: the text flickered as it was typed. Text
  alone cannot tell them apart anyway: an undo sent before any scene
  caught up leaves the same text as before the typing it undoes.
- **Any other text not the panel's is a change made elsewhere** (a
  slider, the top bar's undo, a save from outside, an edit of the
  panel's refused) and is made in the panel as edits:
  `changes`, Myers's diff by lines cut down to the chars that differ,
  each change apart, so a caret between two changes stays with its text.
- **One count, and every edit moves the pages.** The finish and lighting
  pages hold where the literals they rewrite are, and are moved by every
  edit sent, whoever made it. At first each part counted revisions on
  its own and was told of the others' by hand, and the panel's were
  left out: a slider dragged after typing rewrote where its literal had
  been, and the drafts refused it (`... is no longer at ...; not
  rewritten`). Now the overlay sends and counts every revision, gives
  the count with each scene to every part that holds a place in the
  text, and the sidebar moves both pages by every edit in what it is
  told was sent.

**What the pages cost beside it.** Telling the pages of the panel's
edits made them read every scene after a keystroke, where before they
had ignored them all (by the miscount above), and typing with the
lighting page open became very slow. A profile of the viewer
(`perf record --call-graph dwarf` on the user's machine) put most of the
time on the overlay's build thread, in the pages' reading of a scene:
on `stress.fui` (1454 elements written) one read of the rig took
350-400 ms. Worse, an animated document's scenes all differ, so a page
shown read every frame, typing or not. Now:

- `Sources::reading` says which reading of the document's files (and in
  which scheme) a scene was built from; frames of an animation share
  one. What a page finds by walking the whole document, where each
  literal is placed and spanned and which elements use it
  (`literals::Known`), is kept for a reading, and only the trees of
  what is shown are made each frame: about 0.3 ms a frame.
- That walk is linear where it was not: `Derived::literals`,
  `literal::placed`'s walk and `spans_of` each visit a part shared by
  many (a palette's colour) once, a value's unit is parsed once a text,
  and the users of each literal are indexed once rather than found
  again for every field: 55 ms for the first scene of a reading.
  `crates/fairlightui-inspector/examples/read_cost.rs` times both.

That 55 ms was then paid once a keystroke and once a slider step while
a page is shown, on the overlay's thread. Since:

- The walks look properties up in the schema's cached tables, find each
  literal's users from what each part is made of (once a part), do not
  span into parts that hold none of the literals asked after, and make
  room for their sets at once: 42 ms became about 15.
- `Known` follows the revisions sent, as the pages' trees do. An edit
  that rewrites a placed literal as another literal moves everything it
  holds; a close or a commit changes nothing; anything else has it found
  again. A new reading is taken as the old one moved when the producer
  says it was made from it by edits alone (`Sources::origin`, which a
  reload, a comparison, a scheme, an undo or a refused edit starts
  again), it has followed as many revisions as the scene counts, and the
  outline has the same elements. A slider's step then costs a page
  about 0.3 ms (`read_cost` times them). Moved, slider ranges are not
  solved again (they stay still while dragged), and the "in N more"
  counts are as the branches taken when it was found said.

Typing then still had it found again, about 15 ms a keystroke while a
page is shown, and the viewed app explained the whole document again for
every keystroke, which is most of the first frame of a reading (about
30 ms on `stress.fui`). So a scene says only its text while the text is
typed into: `Sources::explained` is false, the outline and the rest are
empty, and the text and the counts are as ever, which is all the source
panel and the drafts counter read. Typing is any revision but one that
rewrites a literal as another (`literal::is_literal` of both sides, as a
slider's) or changes no text. Once `Hosted::set_typing_pause` has passed
since the last keystroke the next scene says everything, and a
`DocumentApp` (whose pause is `TYPING_PAUSE`, 250 ms) asks for a frame
then even for a still document. The pages, the browser and a click to
pick skip a scene that says only its text, so they catch up once a pause.
A keystroke's scene now costs about 6 ms where it cost 30 (4 where it
cost 14 for one that does not draw), and the pages' analysis is paid
once a pause instead of once a key (`keystroke_cost` times both).

**What saying sources costs the viewed app.** With any panel open the
viewed app says on every scene where everything was written and how
each value was made. On `stress.fui` that took a frame from about 4.5 ms
to 28 ms (`crates/fairlightui-inspector/examples/frame_cost.rs`; give it
`on` or `off` to count one alone with `perf stat -e instructions:u`).
Saying sources had turned reuse off, every element was explained again
however little changed, explaining an expression evaluated each part
once for every expression around it, and most of what was made was
dropped again as the same as the last frame's. Now:

- A frame that says sources reuses what it can of the last. A kept
  element says again what it said: its finishes, its part of the outline
  and its uses are copied with its other lists. A name it read carries
  how the binding was made, so it is kept only where that is as it was,
  and `Reuse::Verify` holds what was said to the frame built whole (the
  generated documents are exercised saying sources). Most swatches cost
  2-6x fewer instructions with sources on.
- A constant (literals, and lists, records, negations and tagged values
  of them) is explained once a reading; each expression's text is taken
  once; an explanation evaluates each part once (`Env::remembering`);
  and a list's or record's text is made once a pass.

`stress.fui` is built to defeat reuse (a wave changes every cell every
frame), so it gains only from the second: about 10.3 G instructions for
40 frames saying sources to 5.9 G, roughly 28 ms a frame to under 20. What is left is making
and dropping each frame's `Derived` and field text. Explaining less often
than every frame would take most of it, at the cost of panels' values
lagging the picture; not done.

**What a keystroke costs, and where.** `crates/fairlightui-inspector/
examples/keystroke_cost.rs` times one on `swatches/stress.fui` (114
lines, a grid of 288 animated cells), on a loaded host, so roughly:

| | before | after |
| --- | --- | --- |
| a frame of the document, sources off | 1.2 ms | 0.5 ms |
| a frame of the document, sources on | 183 ms | 44 ms |
| the edit made in the drafts and the document read again | 2-4 ms | 2-4 ms |
| the panel: the edit found, a scene's text taken, its scene built | under 1 ms | under 1 ms |

All of it on threads other than the window's: the drafts, the reading
and the scene on the viewed app's build thread, the panel on the
overlay's, the colours on the colourer's. Reading the document again
for every keystroke, which came with the drafts' path as the finish
page's sliders use it, is not what costs; a frame that says where
everything is written is, and the panel asks for those as the browser
and the element page do, every frame of an animated document. A quarter
and more of that was the line of each literal found by counting the
`\n`s before it, for every literal of every frame; modules now keep
where their lines start. What is left is spread over explaining every
value (`explain`, comparing each frame's with the last, formatting).

And each keystroke held the window's next frame, the panel's included,
until the viewed app had drawn it or 16 ms had passed (`hold::PATIENCE`),
as a slider's edit does so that its knob and the scene move together.
Typing now goes by `Rewriter::send`, which holds nothing: the panel
draws what is typed at once, and the scene follows when it is built.

The desktop host sends a layer's keys to it when it has the keyboard, as
it does the viewed scene's, before the inspector's letters; a press on
any scene lets the keyboard go on every other (`Ui::let_go_of_keyboard`),
so a click on the scene, or the sidebar, gives the letters back. It is
the only host that draws the panels.

Not yet, or rough:

- **An edit typed while the drafts change under it is lost.** Its `was`
  no longer matches, the viewed app refuses it with a notice, and the
  next scene's text, which does not have it, is made in the panel. And
  while another writer's revisions arrive with the panel's, the count
  says a scene has caught up before it has, and a keystroke may be taken
  back for a frame. Nothing types and drags a slider at once.
- **A click in the panel crashed the viewer** at first: the router
  counts the keys taken as a change of focus, the host told the overlay,
  and it did not answer `view_focus`, whose default is for an app of one
  view. The overlay's tests had driven it directly; one now goes through
  the host.
- **The root file only.** A document's `use`d files cannot be opened.
- **The clipboard is the panel's own**: the inspector has no window
  library, and the host lends its clipboard only to fields.
- **Its width is fixed**, 560 units at the UI scale, with no sash, and it
  is drawn in the editor's dark scheme whatever the scheme.
- **The undo that puts back the selections is gone** in the panel: after
  the drafts' undo the carets are where their text went.
- **The panel needs only the text** of what a scene says of where it was
  written, but asks for all of it, at 44 ms a frame of `stress.fui`. A
  request for the text alone would make the panel cost the viewed app
  nothing but the reading.
- **Diagnostics are not shown in it**: what will not draw is said in the
  terminal, as it was.
- **Not looked at running**: the viewer's `--png` draws no inspector,
  and a window under xvfb drew nothing to grab, so it is checked by its
  tests and the overlay's.
- **`.fui`'s colouring is in two places**, the panel's and the editor's
  example, which cannot depend on the inspector.

## Ropey and crop

Looked at in December 2026, when the plan was to take a rope from a crate.

- **Ropey** is the established one (Helix uses it; about 400 crates depend
  on it). 1.6.1, from 2023, is the stable release, and indexes by char,
  which would mean converting at every boundary with our byte offsets.
  2.0 indexes by byte, tracks several line conventions at once, and has
  optional UTF-16 and char metrics, but has been `2.0.0-beta.1` since
  August 2025.
- **crop** (0.4.3, April 2025) indexes by byte, breaks lines at `\n` and
  `\r\n`, has optional UTF-16 and grapheme support, clones in O(1) with
  copy-on-write, and keeps its text in gap-buffer leaves, which its own
  benchmark of real editing traces puts at three or four times Ropey 1's
  speed. About a dozen crates depend on it. Its main branch fixes a data
  race not in 0.4.3: editing a rope while a clone of it is dropped on
  another thread, which is how a colouring thread would use it, raced for
  want of an acquire fence in its own `Arc`.

crop was the better fit, at about 13,200 lines (8,700 without comments
and blanks): about 6,900 of them a generic B-tree with summaries, and 6,200
the rope on it. That split is what decided against it. The generic tree is
the part the editor needs most, for the display map, anchors and spans as
well as the text, and crop keeps it `#[doc(hidden)]`, out of its API. So we
write the tree, take the rope's ideas (gap-buffer chunks, summaries per
chunk), and keep crop as the oracle the rope is tested against.
