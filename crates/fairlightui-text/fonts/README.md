# Bundled fonts

## Roboto-Regular.ttf

Roboto 3.016, copyright 2011 the Roboto Project Authors, licensed under the
SIL Open Font License 1.1. The licence text is `Roboto-OFL.txt`, which must
travel with any binary that embeds the font.

Upstream: <https://github.com/googlefonts/roboto-3-classic>, release v3.016
(tag commit `5166f3d07889bf7d3732fb72e09623d7e52f862b`), the file
`unhinted/static/Roboto-Regular.ttf` from `Roboto_v3.016.zip`. SHA-256
`39548fd9d6250717a5fcfe00b1b0ade234c1f5be8a40818c37e995c13c844df1`.

Unhinted because outlines are rasterized analytically and never hinted, so
hinting tables would only be bytes. Static rather than variable, like Roboto
Mono, so it loads exactly as before; nothing here sets a weight yet.

### What changed from the 2013 face

This replaced Roboto 1.100141 (2013, Apache-2.0), which the Slint UIs had used.
The newer face has GDEF, mark and mark-to-mark positioning, a much fuller
kerning table (the old one had no A-V pair), `tnum`, small caps, fractions and
stylistic sets, and 2796 code points against 876. It is 397 KB against 145 KB.

Two things move. The licence is now OFL-1.1, Roboto having changed licence with
version 3, so like Roboto Mono it is not under one of this crate's own licences:
it may be bundled and redistributed with software, with the licence and notice
alongside, and a modified version may not be called "Roboto". And the line is
shorter: `hhea` ascent and descent are 1900 and -500 units against 2146 and
-555, so a line of text is about 11% less tall and its box with it.

### Why this font

It is what the existing UIs already used, so ported screens keep their look,
and its digits all have the same advance -- numeric readouts do not jitter as
values animate, without asking the shaper for `tnum`.

## RobotoMono-Regular.ttf

Copyright 2015 the Roboto Mono Project Authors, licensed under the SIL Open
Font License 1.1. The licence text is `RobotoMono-OFL.txt`, which must travel
with any binary that embeds the font.

Upstream: <https://github.com/googlefonts/RobotoMono>, `fonts/ttf/` at commit
`7bf0b33178844cc7d0c9915b746ece1be7f46bea` (version 3.001), the static Regular
instance rather than the variable font, so it loads exactly like Roboto.

Unlike Roboto, this is not under one of the crate's own licences. The OFL
permits bundling and redistribution with software; what it asks is that the
licence and copyright notice ship alongside, and that a modified version not
be called "Roboto Mono".

It is the fixed-width companion to Roboto, so the two sit together without
looking like a substitution. Every printable ASCII character has the same
advance, which a test in `bundled.rs` checks.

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
step, and 520 KB is not yet worth one. The emoji face is 1.4 MB and is the
largest thing in the crate.
