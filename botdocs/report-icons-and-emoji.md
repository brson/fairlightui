# Icons and emoji: what to bundle, and how

A UI being prototyped wants a library of icons and a way to drop an emoji into
a label. This is the survey of what is available under licences compatible
with the toolkit's, and what fits the pipeline.

**Built:** icons are Lucide 1.72.0, as stroked paths, in `fairlightui-icons`;
emoji are Twemoji Mozilla, a COLRv0 face drawn as coloured glyph layers, in
`fairlightui-text`. In a document, `icon { name = "play"; weight = 2 }` is an
element and emoji arrive through text. The demo is
`cargo run --release -p fairlightui-view --example glyphs`.

Numbers were measured from the packages in November 2026; *unverified* marks
upstream's own description.

## 1. What the pipeline draws for free

- **Glyphs** are quadratic outlines rasterized analytically by Slug. Any
  outline font draws exactly at any size, and its coverage feeds the material
  pass. One finish per text command, whose brush may be a linear gradient over
  the command's box.
- **Paths** (`Paint::Path`) take `M L Q C Z` in a 0-to-1 viewbox, filled by
  winding and/or stroked, each with its own finish. The stroke is the distance
  to the nearest flattened segment, so **every join is round**; caps are
  butt, round or square, and icons ask for round.
- **No images**: no raster path and no atlas for pictures.

So outlines and round-jointed strokes cost nothing new; bitmaps cost an atlas,
and paint inside a glyph beyond one flat colour per layer costs a new paint
model.

## 2. Icons

| set | licence | icons | style |
| --- | --- | --- | --- |
| **Lucide** 1.72.0 | ISC (+ MIT for the Feather subset) | 2356 SVGs; font has 2088 | 24 grid, 2px round strokes |
| Tabler 3.51.0 | MIT | 5233 outline + filled | 24 grid, 2px round strokes |
| Phosphor core 2.1.1 | MIT | six weights | 256 grid, mixed |
| Bootstrap Icons 1.13.2 | MIT | ~2000 *unverified* | 16 grid, filled |
| Material Symbols | Apache-2.0 | ~3000+ *unverified* | variable font |
| Remix Icon | changed licence in v4 *unverified* | | avoided |

Lucide and Tabler are the same style, both from Feather. Lucide was taken for
being smaller (fewer near-duplicates), familiar, and the shortest licence.
Tabler would be a second set through the same generator.

**Paths, not Lucide's font.** `lucide.ttf` would draw through the glyph
pipeline with no new code, but bakes the line weight in (Lucide's own
`absoluteStrokeWidth` exists because 2/24 is too heavy at 96 px and too thin
at 12 px), lags the SVGs, and would make the line and the face one surface.
As paths, the weight is a parameter, the round caps and joins are exactly what
the stroke shader draws, and the line has its own finish.

**What was built.** `tools/lucide.py` (`uv run`, svgelements) turns each SVG
into absolute `M L C Z` in the 24 grid, arcs and circles as quarter-turn
cubics (svgelements' default of twelve per circle tripled the table). Elements
with `fill="currentColor"`, the dots of 13 icons, go in a separate column.
`data/lucide.txt` is 677 KB, parsed on first use; `data/README.md` has the
format and how to regenerate it. The API is `get`, `icon`, `all` and
`Icon::draw(b, size, &Look)`, where `Look` is a `Finish`, a weight in grid
units or pixels, and a `Relief`. An icon is one path node, or two with dots.

Cost is a stroke's: each fragment loops the segments near it, and paths of 64
segments or more are banded ([report-gpu-stroking.md](report-gpu-stroking.md)).
Unmeasured beyond the demo's page of 70 icons, which is unremarkable.

## 3. Emoji

| font | format | licence | size | coverage |
| --- | --- | --- | --- | --- |
| **Twemoji Mozilla** 0.7.0 | COLRv0 | artwork CC-BY-4.0, build Apache-2.0 | 1.47 MB | Emoji 14: 1418 code points, 3689 colour glyphs |
| Noto Emoji | monochrome, variable weight | OFL-1.1 | 1.98 MB | 1489 code points |
| Noto Color Emoji | COLRv1 (and CBDT) | OFL-1.1 | several MB *unverified* | current |
| OpenMoji | COLRv0/v1 | CC-BY-SA-4.0 | | current *unverified* |

**Why COLRv0.** A COLRv0 emoji is a stack of ordinary glyphs, each one flat
palette colour: a list of glyph placements with a colour each, which is all
the pipeline needed. A placement grew an `Option<Color>`, and the shader did
not change. Twemoji has up to 44 layers per emoji, 33179 in all. The others:

- **COLRv1** adds gradients, transforms and blend modes, each a new paint in
  the glyph shader.
- **Bitmaps** (CBDT, sbix) need an atlas and blur when scaled — what Slug was
  chosen to avoid.
- **Noto Emoji** would also be zero new code, and engraves like text, but
  loses colour. It is the alternative if 1.4 MB is unwelcome, and is current
  where Twemoji stops at Emoji 14.
- **OpenMoji** is share-alike, a question for whoever ships a binary.

**Sequences** (flags, skin tones, keycaps, ZWJ families) are one GSUB ligature
lookup under `ccmp` in Twemoji. HarfRust forms them along with everything else
the fonts ask for.

**Fallback.** Text in `sans` or `mono` falls back to the emoji face for any
character the face lacks, so `"REC \u{1F534}"` needs no markup. The emoji
form is also taken when U+FE0F follows (so `❤️` is the picture though Roboto
has a heart), for whatever continues an emoji sequence, and for everything
with `face = emoji`. An unligated selector is dropped. Line metrics stay the
text face's, so a fallback never moves a baseline.

**Layers and the material model.** A layer replaces only the albedo;
material, relief and emission are the text command's. An emoji in an engraved
label is engraved, a gold one is its colours on polished metal, and a lit one
is swamped by its emission into a glowing silhouette — honest rather than
useful.

## 4. What is not done

- **No names for emoji**; the demo labels them by code point. Names need
  `emoji-test.txt` or CLDR annotations.
- **No search**, since there is no text input. Lucide's `tags.json` (555 KB)
  is what it would index.
- **Emoji 14.** `crates/fairlightui-text/fonts/README.md` has the route to
  newer artwork.
- **Binary size.** 1.4 MB of emoji in every user of `fairlightui-text`, 677 KB
  of icons in every user of `fairlightui-icons`. The icons crate can be
  dropped; the emoji face would need a feature flag.
- **Attribution.** CC-BY wants Twemoji credited where a user can see it, and
  ISC wants Lucide's notice shipped. `fairlightui_icons::LICENSE` holds
  Lucide's; `fairlightui_text::bundled` exports the Roboto licences but not
  Twemoji's, which is only `fonts/Twemoji-LICENSE.md`. The glyphs demo names
  both licences; nothing makes a shipping UI show them.
