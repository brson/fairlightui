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

### Not subset

The full face ships, including coverage no UI here uses. Subsetting to Latin-1
would cut it by roughly three quarters, but that is a build step, and 145 KB is
not yet worth one.
