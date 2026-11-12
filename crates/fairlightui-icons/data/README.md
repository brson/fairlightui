# Bundled icons

## lucide.txt

Every icon in Lucide 1.72.0, converted from the SVGs in the `lucide-static`
npm package by `../tools/lucide.py`. ISC-licensed, with a block of icons
inherited from Feather under MIT; both notices are in `LUCIDE-LICENSE.txt`,
which must travel with any binary that embeds the table.

Upstream: <https://lucide.dev>, <https://github.com/lucide-icons/lucide>.

To regenerate, from this crate's directory:

```sh
mkdir -p /tmp/lucide && curl -sL \
  https://registry.npmjs.org/lucide-static/-/lucide-static-1.72.0.tgz \
  | tar xz -C /tmp/lucide
uv run tools/lucide.py /tmp/lucide/package > data/lucide.txt
```

### Why converted paths rather than Lucide's icon font

`lucide-static` also ships `lucide.ttf`, which would have drawn through the
glyph pipeline with no new code at all. It is not used, for three reasons:

- The font has the strokes expanded into outlines, so the line weight is
  baked in at 2 units of 24. Lucide's own components can instead hold the
  line at a fixed pixel width as the icon scales (`absoluteStrokeWidth`); as
  paths, the weight is a parameter and either is available.
- Lucide is drawn as round-capped, round-joined strokes, which is exactly what
  the stroke shader computes: distance to the nearest segment, so every join
  and cap is round with nothing to configure.
- The font lags the SVG set (2088 glyphs against 2356 icons in 1.72.0).

### Format

One line per icon, sorted by name: name, the elements that are only stroked,
and the elements that are stroked and filled, separated by tabs. Paths use
only absolute `M`, `L`, `C` and `Z` in the 24-unit grid -- every arc, circle
and rounded rect has been turned into cubics -- so the runtime parser is the
four commands `PathCmd` already has. Coordinates are rounded to hundredths
of a unit.

677 KB of text, parsed once on first use.
