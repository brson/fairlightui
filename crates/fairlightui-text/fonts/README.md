# Bundled fonts

Both text faces are variable fonts with a single axis, `wght`, so a text
run's weight is a point on that axis rather than a choice between files:
Roboto from 100 to 900, Roboto Mono from 100 to 700. A weight past the end of
an axis is drawn at the end. At 400, where both axes default, each draws
exactly what its static Regular did; a test checks the location is the default.

## Roboto[wght].ttf

Roboto 3.016, copyright 2011 the Roboto Project Authors, licensed under the
SIL Open Font License 1.1. The licence text is `Roboto-OFL.txt`, which must
travel with any binary that embeds the font.

Upstream: <https://github.com/googlefonts/roboto-3-classic>, release v3.016
(tag commit `5166f3d07889bf7d3732fb72e09623d7e52f862b`), the file
`unhinted/Roboto[ital,wdth,wght].ttf` from `Roboto_v3.016.zip`.

**This file is derived, not shipped as downloaded.** Upstream's unhinted
variable font has three axes -- weight, width and italic -- and is 2.4 MB. The
two-axis variable fonts it also ships (`web/split/`, and Google Fonts' copy)
are 489 KB but are a web subset: 927 code points against 2796, without the
combining marks, most of Greek and Latin Extended. So the full face is cut
down to the weight axis with fontTools 4.68.0, upright and at normal width:

```sh
uv run --with fonttools==4.68.0 python -m fontTools.varLib.instancer \
  "unhinted/Roboto[ital,wdth,wght].ttf" ital=0 wdth=100 -o "Roboto[wght].ttf"
```

824 KB, SHA-256
`d31262cf65f735e53bf2058dff1ed0f89bba56db3a065636d6ad6eb8f37a9f41`. Its
advances at weight 400 are identical to upstream's static Regular, glyph for
glyph. The OFL allows modified versions under the same licence, and neither
Roboto's nor Roboto Mono's licence reserves a font name, so it keeps its name.

Unhinted because outlines are rasterized analytically and never hinted, so
hinting tables would only be bytes.

### What changed from the 2013 face

This replaced Roboto 1.100141 (2013, Apache-2.0, static Regular only), which
the Slint UIs had used. The newer face has GDEF, mark and mark-to-mark
positioning, a much fuller kerning table (the old one had no A-V pair),
`tnum`, small caps, fractions and stylistic sets, and 2796 code points against
876.

Two things moved. The licence is now OFL-1.1, Roboto having changed licence
with version 3, so like Roboto Mono it is not under one of this crate's own
licences: it may be bundled and redistributed with software, with the licence
and notice alongside. And the line is shorter: `hhea` ascent and descent are
1900 and -500 units against 2146 and -555, so a line of text is about 11% less
tall and its box with it.

### Why this font

It is what the existing UIs already used, so ported screens keep their look,
and its digits all have the same advance -- numeric readouts do not jitter as
values animate, without asking the shaper for `tnum`.

## RobotoMono[wght].ttf

Copyright 2015 the Roboto Mono Project Authors, licensed under the SIL Open
Font License 1.1. The licence text is `RobotoMono-OFL.txt`, which must travel
with any binary that embeds the font.

Upstream: <https://github.com/googlefonts/RobotoMono>,
`fonts/variable/RobotoMono[wght].ttf` at commit
`7bf0b33178844cc7d0c9915b746ece1be7f46bea` (version 3.001), unmodified.
184 KB, SHA-256
`66a80e79d17e4c7cabd162e2916578a4cc08fd19eef6e2a643305eae9c567b2b`. Already
unhinted, with the same 876 code points as the static Regular it replaced and
identical advances at 400.

Unlike the 2013 Roboto it was paired with, this was never under one of the
crate's own licences. The OFL permits bundling and redistribution with
software; what it asks is that the licence and copyright notice ship
alongside.

It is the fixed-width companion to Roboto, so the two sit together without
looking like a substitution. Every printable ASCII character has the same
advance at every weight, which tests in `bundled.rs` check.

## Twemoji.Mozilla.ttf

Twemoji 14.0.1, as built into a COLRv0 font by Mozilla's `twemoji-colr`,
release v0.7.0 (tag commit `c0460fdb2654dee584e75c4913bfa9fd2f873338`), from
<https://github.com/mozilla/twemoji-colr/releases/download/v0.7.0/Twemoji.Mozilla.ttf>.
SHA-256 `6d90152ee0d29e82fe2a87793af5aa4b7ad13e6538360889e141e81ed299ee8e`.

Two licences, both in `Twemoji-LICENSE.md`, which must travel with any binary
that embeds the font: the build code is Apache-2.0 (Mozilla), and the artwork
is Twitter's Twemoji under CC-BY-4.0. CC-BY asks for credit, a link to the
licence, and a note of any changes; the font is shipped unmodified, and an
application that shows emoji should credit Twemoji somewhere a user can find
it, an about box being the usual place.

Why this one and not another emoji font is `botdocs/report-icons-and-emoji.md`.
In short: COLRv0 is a stack of flat-coloured glyphs, which is a shape the
glyph pipeline already draws; COLRv1 (Noto Color Emoji) needs gradients and
compositing it does not have, and bitmap emoji would need an atlas.

Emoji 14 is a few years behind Unicode. The newest build of the artwork with a
licence this permissive is not packaged as a COLRv0 font anywhere; making one
from jdecked/twemoji's SVGs with `nanoemoji` is the upgrade route.

## Not subset

The full faces ship, including coverage no UI here uses. Subsetting the text
faces to Latin-1 would cut them by roughly three quarters, but that is a build
step, and 1 MB is not yet worth one. The emoji face is 1.4 MB and is the
largest thing in the crate.
