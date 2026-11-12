# Icons and emoji: what to bundle, and how

For prototyping, a UI wants a library of icons and a way to drop an emoji into
a label without hunting for assets. This is the survey of what is available
under licences compatible with the toolkit's, what fits the rendering pipeline,
and what was built: `fairlightui-icons` (Lucide as stroked paths) and an emoji
face in `fairlightui-text` (Twemoji as COLRv0 glyph layers). The demo is
`cargo run --release -p fairlightui-view --example glyphs`.

Measured numbers below were taken from the packages themselves in November
2026; anything marked *unverified* is from upstream's own description.

---

## 1. What the pipeline can already draw

Choosing a format is mostly a question of what reaches the GPU for free.

- **Glyphs** are filled quadratic outlines, rasterized analytically by Slug
  (`fairlightui-text`, `shaders.wgsl`). Any outline font draws exactly at any
  size, with its coverage feeding the material pass, so text can be engraved,
  lit or metallic. One colour per text command.
- **Paths** (`Paint::Path`) take `M L Q C Z` in a 0-to-1 viewbox, filled by
  nonzero winding and/or stroked. The stroke shader takes the distance to the
  nearest flattened segment, which makes **every join and cap round** with
  nothing to configure. One finish for the fill and one for the stroke.
- There is **no image path** and no texture atlas for pictures, and no
  gradients inside a glyph.

So: anything that is outlines (fonts, filled SVG) or round-jointed strokes
(SVG with `stroke-linejoin="round"`) costs nothing new. Bitmaps cost an atlas,
and gradients cost a new paint model.

---

## 2. Icons

### Candidates

| set | licence | icons | style | measured |
| --- | --- | --- | --- | --- |
| **Lucide** 1.72.0 | ISC (+ MIT for the Feather subset) | 2356 SVGs; font has 2088 | 24 grid, 2px round strokes | yes |
| Tabler 3.51.0 | MIT | 5233 outline + filled | 24 grid, 2px round strokes | count yes |
| Phosphor core 2.1.1 | MIT | six weights | 256 grid, mixed | npm metadata only |
| Bootstrap Icons 1.13.2 | MIT | ~2000 *unverified* | 16 grid, filled | npm metadata only |
| Material Symbols | Apache-2.0 | ~3000+ *unverified* | variable font | no |
| Remix Icon | changed licence in v4 *unverified* | | | avoided |

Lucide and Tabler are the same style, both descended from Feather's. Lucide
was taken because it is the smaller of the two (fewer near-duplicates to page
through), it is widely used so its names are familiar, and its licence is the
shortest. Tabler would be a second set in the same format: the generator
reads a directory of 24-grid SVGs and would need little else.

### Font or paths

`lucide-static` ships `lucide.ttf` (997 KB, 2088 glyphs, strokes pre-expanded
to outlines). Through the glyph pipeline that is a third face and zero new
code. It was **not** used:

1. The line weight is baked in. Lucide's own components offer
   `absoluteStrokeWidth` because a 2/24 line is too heavy at 96px and too thin
   at 12px; as paths, the weight is a parameter, in grid units or in pixels.
2. Lucide is round-capped, round-joined strokes, which is exactly and only
   what the stroke shader draws. Nothing is approximated.
3. The font lags the SVGs (2088 against 2356).
4. Strokes are a separate surface with their own finish, which is the
   toolkit's model: an icon can be a lit line on a matte face.

### What was built

- `crates/fairlightui-icons/tools/lucide.py` (`uv run`, svgelements) turns
  every SVG into absolute `M L C Z` in the 24 grid. Arcs, circles, ellipses
  and rounded rects become quarter-turn cubics; svgelements' default of twelve
  per circle tripled the table. Elements with `fill="currentColor"` (dots, 13
  icons) go in a separate column, since they are filled *and* stroked.
- `data/lucide.txt`: one line per icon, 677 KB, parsed once on first use.
- `fairlightui_icons::{get, icon, all}` and `Icon::draw(b, size, &Look)`,
  where `Look` holds a `Finish`, a weight (`Weight::Grid` or
  `Weight::Pixels`) and a `Relief`. An icon is one path node, or two for the
  icons with dots.

Cost: a stroke instance loops over every segment of its flattened path per
fragment, and how many segments that is grows with the size it is drawn at.
Not measured beyond the demo, where a page of 70 icons plus six large ones is
unremarkable. A screen of thousands of icons would want
the stroke bands of `report-gpu-stroking.md`.

---

## 3. Emoji

### Candidates

| font | format | licence | size | coverage | measured |
| --- | --- | --- | --- | --- | --- |
| **Twemoji Mozilla** 0.7.0 | COLRv0 | artwork CC-BY-4.0, build Apache-2.0 | 1.47 MB | Emoji 14, 1418 code points, 3689 colour glyphs | yes |
| Noto Emoji | monochrome outlines, variable weight | OFL-1.1 | 1.98 MB | 1489 code points | yes |
| Noto Color Emoji | COLRv1 (and CBDT bitmaps) | OFL-1.1 | several MB *unverified* | current | no |
| OpenMoji | COLRv0/v1 builds | CC-BY-SA-4.0 | | current *unverified* | no |

### Why COLRv0 Twemoji

A COLRv0 emoji is a **stack of ordinary glyphs, each filled with one flat
palette colour**. That is precisely a list of glyph placements with a colour
each, which is all the pipeline needed: `GlyphPlacement` grew an
`Option<Color>`, and nothing changed in the shader. Measured on Twemoji: up to
44 layers per emoji, 33179 layers in all, 1063 palette entries.

- **COLRv1** (Noto Color Emoji) adds linear, radial and sweep gradients,
  affine transforms and blend modes. Each would be a new paint in the glyph
  shader. Not worth it for prototyping.
- **Bitmap emoji** (CBDT, sbix) need an atlas and blur when scaled, which is
  what the toolkit chose Slug to avoid.
- **Noto Emoji** (monochrome) would also have been zero new code and fits the
  physical model nicely, since an emoji in a single finish engraves like text.
  It loses colour, which is most of what people want from an emoji. It remains
  the alternative if 1.4 MB of colour is ever unwelcome, and it is current
  where Twemoji is at Emoji 14.
- **OpenMoji** is share-alike, which is a question for whoever ships a binary
  that embeds it; CC-BY is not.

### Sequences without a shaper

Flags, skin tones, keycaps and zero-width-joined families are several code
points making one picture, and need shaping. Twemoji does all of them with a
**single GSUB ligature lookup** under `ccmp` (measured: one lookup, type 4,
182 first glyphs). `fairlightui_text::emoji::EmojiTables` reads it once and
applies it greedily, longest match first, to runs in the emoji face. Text
faces are still set one character per glyph, as before.

### Fallback

Text in `sans` or `mono` falls back to the emoji face for any character the
face lacks, so `"REC \u{1F534}"` needs no markup. The emoji form is also chosen
when U+FE0F follows a character (so `❤️` is the picture even though Roboto has a
heart), for whatever continues an emoji sequence (joiner, skin tone, keycap,
tags), and for everything when `face = emoji`. An unligated selector is
dropped. Line metrics stay the text face's, so a fallback never moves a
baseline.

### How layers meet the material model

A layer replaces only the **albedo**. Material, relief and emission are the
text command's. So an emoji in an engraved label is engraved, a gold one is
its own colours on polished metal, and a lit one is swamped by its emission
into a glowing silhouette. That last is honest rather than useful; the demo
shows all four.

---

## 4. What is not done

- **No `icon` element in `.fui`.** Emoji reach documents already, through
  text. An `icon { name = "play"; weight = 2 }` element is the obvious next
  step; it wants `fairlightui-lang` to depend on `fairlightui-icons`, and the
  per-element test generator in `fairlightui-lang/src/schema.rs` to learn it.
- **No names for emoji.** The demo labels them by code point. Names need
  Unicode's `emoji-test.txt` or CLDR annotations bundled alongside.
- **No search.** There is no text input yet, so the demo pages and does not
  filter; Lucide's `tags.json` (555 KB) is what a search would index.
- **Emoji 14.** See `crates/fairlightui-text/fonts/README.md` for the route to
  newer artwork.
- **Binary size.** Both are always compiled in: 1.4 MB of font in every user
  of `fairlightui-text`, 677 KB of icons in every user of
  `fairlightui-icons`. A plugin that minds can drop the icons crate; the emoji
  face would need a feature flag, which `bundled.rs` makes straightforward.
- **Attribution.** CC-BY wants Twemoji credited where a user can see it, and
  ISC wants Lucide's notice shipped. `fairlightui_icons::LICENSE` holds the
  text; nothing yet shows either.
