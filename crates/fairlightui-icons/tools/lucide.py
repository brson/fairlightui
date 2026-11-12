# /// script
# requires-python = ">=3.11"
# dependencies = ["svgelements==1.9.6"]
# ///
"""Convert lucide-static's SVGs into the path table `data/lucide.txt`.

Usage:

    uv run tools/lucide.py <lucide-static package dir> > data/lucide.txt

The package dir is the unpacked npm tarball, the one holding `icons/`.

Every element becomes absolute M, L, C and Z in the icon's 24-unit grid:
arcs, circles, ellipses and rounded rects are turned into cubics here, so the
runtime parser needs only the four commands `PathCmd` already has.

One line per icon, sorted by name:

    name<TAB>stroked path<TAB>filled and stroked path

Every element is stroked. The few that also say `fill="currentColor"` -- dots,
mostly -- go in the third column instead of the second, which is usually
empty.
"""

import pathlib
import sys

from svgelements import (
    SVG, Shape, Path, Move, Line, Close, CubicBezier, QuadraticBezier, Arc,
)
import math


def num(v):
    # Hundredths of a grid unit: a 24-unit icon drawn at 96 px puts the
    # rounding at a twenty-fifth of a pixel.
    s = f"{v:.2f}".rstrip("0").rstrip(".")
    return "0" if s in ("-0", "") else s


def pt(p):
    return f"{num(p.x)} {num(p.y)}"


def segments(path):
    """The path's segments, with each arc split into quarter-turn cubics.

    svgelements' own approximation cuts a full circle into twelve. Four is
    already within a thousandth of the radius, and the table is mostly circles.
    """
    for seg in path.segments():
        if isinstance(seg, Arc):
            quarters = max(1, math.ceil(abs(seg.sweep) / (math.tau / 4) - 1e-6))
            yield from seg.as_cubic_curves(quarters)
        else:
            yield seg


def emit(path):
    out = []
    for seg in segments(path):
        if isinstance(seg, Move):
            out.append(f"M {pt(seg.end)}")
        elif isinstance(seg, Line):
            out.append(f"L {pt(seg.end)}")
        elif isinstance(seg, CubicBezier):
            out.append(f"C {pt(seg.control1)} {pt(seg.control2)} {pt(seg.end)}")
        elif isinstance(seg, QuadraticBezier):
            # Lifted to a cubic so the table needs one curve command.
            s, c, e = seg.start, seg.control, seg.end
            c1 = s + (c - s) * (2 / 3)
            c2 = e + (c - e) * (2 / 3)
            out.append(f"C {pt(c1)} {pt(c2)} {pt(e)}")
        elif isinstance(seg, Close):
            out.append("Z")
        elif isinstance(seg, Arc):
            raise SystemExit("an arc survived the split into cubics")
        else:
            raise SystemExit(f"unexpected segment {type(seg).__name__}")
    return " ".join(out)


def convert(svg_path):
    svg = SVG.parse(str(svg_path), reify=True)
    vb = svg.viewbox
    if (vb.x, vb.y, vb.width, vb.height) != (0, 0, 24, 24):
        raise SystemExit(f"{svg_path}: viewBox is not 0 0 24 24")
    strokes, fills = [], []
    for el in svg.elements():
        if not isinstance(el, Shape):
            continue
        # The SVG's width and height are 24 too, so reification applies an
        # identity transform and the coordinates stay in the grid.
        d = emit(Path(el))
        if not d:
            continue
        # Reification resolves `currentColor` against the root's black, and
        # everything unfilled says `none`.
        if el.values.get("fill") not in (None, "none"):
            fills.append(d)
        else:
            strokes.append(d)
    return " ".join(strokes), " ".join(fills)


def main():
    root = pathlib.Path(sys.argv[1])
    # By stem: sorting the file names would put `activity-square.svg` before
    # `activity.svg`, and the runtime lookup bisects.
    for svg_path in sorted((root / "icons").glob("*.svg"), key=lambda p: p.stem):
        stroke, fill = convert(svg_path)
        print(f"{svg_path.stem}\t{stroke}\t{fill}")


main()
