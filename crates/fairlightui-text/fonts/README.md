# Bundled fonts

## Roboto-Regular.ttf

Copyright the Roboto Project Authors, licensed under the Apache License 2.0.

Upstream: <https://github.com/googlefonts/roboto>

Apache-2.0 is one of this crate's own licences, so redistribution adds no new
obligation beyond attribution, which this file provides. Section 4(d) of the
licence requires that this notice travel with any binary that embeds the font.

### Why a copy rather than a reference

`crates/synth4-wt-app/ui/fonts/` holds the same file for the Slint UI. The
duplication is deliberate: fairlightui must not depend on synth4 in any
direction, because it is leaving this repository. When it does, it takes its
font with it.

### Why this font

It is what the existing UIs already use, so ported screens keep their look, and
its digits are the same width to within one unit at 2048 per em -- numeric
readouts do not jitter as values animate, without needing a shaper to apply
OpenType `tnum`.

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
step, and 270 KB is not yet worth one. The emoji face is 1.4 MB and is the
largest thing in the crate.
