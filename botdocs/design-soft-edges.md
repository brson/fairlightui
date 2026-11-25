# Soft edges: a profile made of per-side S-curves

A design note. It started from a missing feature, a concave curve rising out
of the surface below, and grew into a model that takes in `dome`, `bevel` and
most of `cylinder`.

**Status.** Built as `profile = edge(...)`, beside the other profiles rather
than replacing them, while it is tried out. What was decided is under
[Decisions](#decisions); the authoring guide's "An edge" is how to write one,
and `swatches/edges.fui` is the sheet. `dome`, `dome(angle)` and `bevel(w)`
written as edges draw pixel-identical pictures
(`an_edge_profile_draws_the_dome_and_the_bevel_it_generalises`).

## The problem

Every profile is a height curve across the box, ramping from the parent's
plane to the node's `elevation` (see `Profile` in
`fairlightui-core/src/relief.rs` and `rect_fs` in
`fairlightui-gpu/src/shaders.wgsl`). The domes and cylinders are all convex:
`sqrt(1 - u^2)` with no angle, `1 - u^n` with one. There is no way to leave
the parent *tangentially* -- a cove, as if the shape were moulded out of what
it sits on -- and no way to have a flat top with a rounded edge that is not
a straight bevel.

A cove alone is not much use: carried to the centre it ends in a point on a
dome and a knife ridge on a cylinder. The useful shape is the S-curve, the
ogee: a cove at the foot, a round at the top, and in the common case a flat
plateau inside them.

## One edge's cross-section

An edge is described in pixels, measured inward from the side it is on, by:

- `a`, the **foot width**: how far in the cove reaches;
- `c`, the **top width**: how far the round takes from there to the plateau;
- `b`, the **meeting height**: where the two meet, above the floor;
- `θ`, the **meeting angle**: the slope where they meet. Optional; absent
  means vertical.

`H` is the rise, `|elevation|`, and the sign of `elevation` is applied after,
as it is today: a negative one makes a recess with a soft lip.

With `s` the distance in from the side, the height is, with an angle:

```
s in [0, a]:      h = b * (s / a)^m                       m = tanθ * a / b
s in [a, a + c]:  h = H - (H - b) * (1 - (s - a) / c)^n   n = tanθ * c / (H - b)
s > a + c:        h = H
```

Each half leaves its end flat, the floor for the cove and the ceiling for the
round, as long as its exponent is above 1, and both arrive at the joint with
slope `tanθ`, so the joint is smooth. The curvature is not a free parameter:
it is whatever the three lengths and the angle make it.

**The clamp is on the angle, not the exponents.** An exponent below 1 puts a
cusp at the floor or the ceiling, and an exponent of exactly 1 is a straight
line. Clamping `m` and `n` separately would leave the halves meeting at
different slopes, a crease. Raising `tanθ` to `max(b / a, (H - b) / c)`
keeps them sharing one slope: the steeper half goes straight, the other stays
curved. This is the edge's version of today's capped dome meeting the cone.

Without an angle each half is a quarter-ellipse, still flat at its end and
vertical at the joint:

```
s in [0, a]:      h = b * (1 - sqrt(1 - (s / a)^2))
s in [a, a + c]:  h = b + (H - b) * sqrt(1 - (1 - (s - a) / c)^2)
```

A zero foot means no cove, and `b` is then 0.

### Units

Widths and heights each take `px` or `pct`. A width's percentage is of the
side's own half-extent (see the decisions); a height's is of the rise,
so a change of `elevation` keeps the proportions. Mixing is fine: a `2px` foot
under a `100pct` top is a dome with a crisp fillet.

Where `a + c` exceeds the extent, both scale down to fit it, rather than being
an error, because one profile lands on nodes of many sizes.

### What the existing profiles are

| Today | As an edge on all four sides |
|---|---|
| `dome` | `a = 0`, `c = 100%`, no angle |
| `dome(θ)` | `a = 0`, `c = 100%`, angle `θ` |
| `bevel(w)` | `a = c = w / 2`, `b = 50%`, angle `atan(H / w)` |

All three are exact. The plain dome is the quarter-ellipse round over the
whole extent, which is kind 1's `sqrt(t * (2 - t))`. The capped dome is the
round with `n = tanθ * R / H`, kind 4's formula. The bevel is the case where
the angle sits at the clamp for both halves, so both exponents are 1 and both
halves are one straight line.

`groove` does not fit -- it undercuts below its own floor -- and stays as it
is.

## Each side independently

An edge per side, top, right, bottom and left, mirroring `radius`'s 4-tuple. A
side with no edge is a cliff: the plateau runs to the box's edge and drops.

**The height is the lowest any side allows.** At a square corner that is a
mitre, a crease that runs along the diagonal when the two sides match and
bends toward the narrower when they do not. That is what a bevel already does
there, since a square rect's inward distance is the smaller of the two side
distances.

**At a rounded corner the minimum is not good enough**: it would put the
crease through the arc. Within a corner's arc, measure distance from the arc's
centre instead and blend the two sides' edge numbers by the angle around it,
so a 2px fillet on the top turns smoothly into a 6px one on the right. That is
corner-local arithmetic of the same weight as `lathe`'s.

What this gives:

- `dome` and `bevel`: one edge on all four sides.
- A cylinder on a square box: edges on two opposite sides, cliffs on the other
  two. Exact.
- A pill with an edge on all four sides already gets hemispherical ends, since
  the edge follows the stadium.
- New shapes: a wedge (one long edge, nothing else), a lip along one side, a
  key cap with a softer front than back.

**It is not today's cylinder on a rounded box.** `lathe` turns each
cross-section separately, so a cylinder narrows *and lowers* into its caps;
per-side edges slope the caps instead. Keeping `cylinder` exactly means
keeping `lathe` as a mode of its own.

The border band rides the same surface, as it does today.

## Cost

Four sides of four numbers each will not fit the rect instance, which is at
the varying limit (`profile_kind` in `fairlightui-gpu/src/lib.rs` hands the
shader one number). The note proposed a uniform table, as `layers` holds
coats and sheens. What was built instead puts each edge profile's four sides
in the curve texture, after a series' columns, one texel a side, and the
instance carries the index of the first in the lane the parameter uses:
`profile_lanes` in `fairlightui-gpu/src/lib.rs`. The texture already grows
with the frame and the rect shader already reads it, so there is no capacity
to run out of. The sides are resolved to pixels there, against the rect and
the rise, by `Edge::shape` in `fairlightui-core/src/relief.rs`; the shader is
`edge_profile` and `edge_height`.

Per fragment: up to four power curves and a corner blend, small next to the
deferred lighting. Normals come from the height buffer, so lighting needs no
change.

The scene file's format version goes up.

## Decisions

- **The name is `edge`**, and a side is a record:
  `{ cove = 4px, round = 6px, meet = 40pct, angle = 50deg }`. `cove`, `round`
  and `meet` are required, `angle` optional. A record rather than positional
  arguments because two of the four are lengths, and a swap would go unseen.
- **One side or four**, top, right, bottom, left; `none` is a cliff. Two or
  three is an error.
- **A width's `pct` is of the side's own half-extent**: half the height for
  top and bottom, half the width for left and right. So a `100pct` dome on a
  rect that is not square is a pillow, not a hip roof.
- **Widths too wide for the half-extent are scaled to fit**, and a `meet` in
  pixels past the rise is the rise.
- **A cove of zero must meet at zero**: anything else is an error, since
  there is nothing to rise to it.
- **No flares**: every edge is inside the node's box.
- **`cylinder` and the rest stay as they are** while this is tried. A
  cylinder on a rounded box keeps `lathe`.

## Corners deeper than their radius

As first built, an edge deeper than its corner's radius mitred there, as a
dome and a bevel do. The contours of distance into a corner of radius `r` are
arcs of radius `r - d`, and past `d = r` they come to a point, so the upper
part of the edge and the plateau had square corners and a crease along the
diagonal. CSS's inner border radius has the same flaw.

No surface can keep the same slope all the way round the corner without that
crease; something has to give. What was built gives up the exact distance in
the corners. The edge is laid over nested rounded rects instead, from the
outline to the plateau, the one `d` deep with a radius of

```
max(r - d, r * (1 - d / w))
```

for an edge `w` deep. Where the edge fits in the
corner that is `r - d`, the distance, and nothing changed: the dome and the
bevel are still exact there. Where it does not, the radius shrinks in
proportion and reaches zero only at the plateau's outline, where the round has
flattened and a point has no slope to crease. The cost is a corner whose edge
is wider along the diagonal than along the sides, by up to `sqrt(2)`, and so
gentler. `an_edge_deeper_than_its_corner_does_not_mitre` pins it.

## Different edges at one corner

Taking the lower of two sides' heights creased wherever two different edges
met, rounded corner or not: the crease ran from the outline to the plateau's
corner, bending toward the shallower. Now a rounded corner's two sides are
read together. Each has its own depth `w`, and a point is measured by `t`, the
fraction of the way through *both* edges: the contour `t` is inset `t * w`
from each side, with a quarter-ellipse at the corner whose radius on each side
is that side's `max(r - t*w, r*(1 - t))`, the rule above with `d = t*w`. Each
side's height is read at `t` times its own depth, and the two are blended by
the angle around the contour's corner, smoothstepped so the blend leaves the
straight runs without a crease. With equal depths this is the rule above
exactly.

A side with no edge is laid out as deep as the other, which is what the rule
above did with it, so the other's edge turns into the cliff over the whole
corner.

There is no closed form with two depths, but with the offset from a contour's
centre clamped to the corner's quadrant, which side of contour `t` a point is
on holds for the straight runs too and moves one way as `t` grows, so twenty
bisections find it, to a millionth of the edge. Only a point inside the
corner's square, `max(r, w)` on a side, searches; `corner_depth` in the shader.
Square corners still take the lower height and mitre, since a corner with no
radius has nowhere to turn. `different_edges_turn_into_each_other_round_a_corner`
pins it.

## A plateau radius

An edge's `plateau_radius` gives the plateau's corners a radius of their own,
rather than the point an edge deeper than its corner comes to. The corner's
contour radius on each side becomes `max(r - d, mix(r, P, t))`, `P` being
the corner's plateau radius, the larger of its two sides'. Without one, `P`
is zero and this is the rule above. The first term is still the floor: a
radius shrinking faster than the distance would put a contour outside the one
before it, so a `P` below `r - w` is `r - w`. A contour's centre is then no
further in than `max(r, w + P)`, which is where the bisection's square ends.
`P` is cut to half the plateau's shorter side, worked out on the CPU, which
writes the four corners' radii as one more texel after the sides.

A square corner with a plateau radius uses the same contours, from a point at
the floor to `P` at the plateau, so it no longer mitres. Its crease fades as
it rises instead of vanishing, and two very different edges still turn
sharply near the foot. The contours stay nested and the depth continuous for
radii above and below the outline's, which a prototype checked over a grid
before the shader was written. `a_plateau_radius_rounds_the_plateau` pins it.

## Carving one node out of another

A box's `carve` cuts another node's outline out of its own, with a gap
round it: room made in a slab for a knob that overlaps its corner. The
carve names the other node by id, and flatten resolves it to a `Cut`, that
node's rounded rect grown by the gap with its radii grown by the gap too,
which is exactly the set of points within the gap of it, so a renderer knows
nothing of gaps. The cuts ride on `Cmd::Rect`; fit scales them and motion
springs them with the rect they are cut from.

**The outline.** Coverage, the border band and `inward` all come from one
signed distance, and the carved one is `max(d, -d_cut)` for each cut
(`carved` in the shader). The greater of two distances is exact inside both
shapes, which is all a profile reads, so `dome`, `bevel` and `groove` follow
the cut with no change, mitring where it meets the outline as at a square
corner.

**Where the cuts go.** The instance and the varyings are full, so a cut is
four entries in the curve texture after the frame's other lanes, its
outline, its radii, its `EdgeShape`, and its fillet with its edge's plateau
radius (`cut_lanes` in lib.rs), and the instance points at them through the
series' two lanes, `seed.zw`, with the count negated. A series is never
carved, since only a `Paint::Fill` is. At most `MAX_CARVES`, 8, which the
language enforces and the shader's search holds in an array.

**Edges.** A cylinder is shaped per side and meets a cut as a cliff, or
takes the lower of its height and the cut's edge, measured from the cut, its
percentages of half the box's shorter side. Taken only below the full rise,
so a groove's undercut is left alone away from a cut.

**Unknown ids.** Whether a node has the id named is only known once the
scene is built, so the document checks then (`drop_unnamed_carves`),
reports each that names nothing and drops it. Flatten panics on one, since
a document never hands it one.

### Where a cut crosses a side

As first built, the outline came to a point where a cut crossed a side, and
the cut's edge and the side's took the lower of the two and creased. Now a
carve's `fillet` rounds the outline there, and an edge profile's contours
take the cut in, so the two edges turn into each other round it.

**The outline** is `meet_round(d, -d_cut, fillet)`: the greater of the two
distances, except within the fillet of both, where it is the distance from
the circle of that radius tangent to both. Exact for straight outlines, near
enough for a round cut. A fillet of zero is the plain greater, exactly.

**The contours.** The contour `t` of the way in is the box's own, as
`corner_depth` lays it out, less each cut grown by `t` of its edge's depth,
met by `meet_round` with a fillet of

```
max(fillet - t * min(w_box, w_cut), mix(fillet, P, t))
```

`P` being the cut edge's plateau radius and `w_box` the smaller of the
quadrant's two sides' depths. It is the rounded corner's rule again: the
fillet runs from the outline's to the plateau's, and the first term is the
floor, since a fillet shrinking faster than the slower of the two outlines
moves in would put a contour outside the one before it. A cut with no edge
does not move in at all, and keeps its fillet all the way up. With the
contours nested, whether a point is inside contour `t` changes once as `t`
grows, and twenty bisections find it (`carved_edge_profile`). The test is
on a signed distance to the box's contour that is exact on its straight runs
and round a circular corner and has the right sign round an elliptical one
(`box_contour`), which is all a bisection needs; the fillet's rounding uses
its magnitude, which is exact where the cut crosses a straight run. A
prototype checked over a grid that the contours stay nested and `t`
continuous, fillet or none, a plateau radius smaller or larger than the
fillet, and a cut with no edge, before the shader was written.

**The height** is the box's at `t` and each cut's edge at `t` of its depth,
blended round the fillet by the angle round it, smoothstepped as a rounded
corner's blend is (`meet_weight`). The box's at `t` is what `edge_profile`
gives on its own contour `t`: each side's edge at `t` of its depth blended
round a rounded corner, and at a square corner the lower of the two sides',
each read at the point's own distance less how far it is inside the box's
contour, which is `t` of the side's depth where the cut has taken over.

**Only near a cut.** A point further from every cut than its edge's depth
and its larger radius is never within a fillet of the box's contours, and
takes `edge_profile`'s height exactly, so a cut changes nothing out of its
reach (`an_edge_profile_is_unchanged_out_of_a_cuts_reach`). Two sides with
no edge near a cut are laid out as deep as the deepest cut, as a side with
no edge is laid out as deep as its neighbour. `a_fillet_turns_a_cuts_edge_into_a_sides`
pins the rest: the slope's direction turns through 54 degrees between two
pixels at the crease without a fillet, and 9 with a 6px fillet and plateau
radius.

**Not done.** Cuts are met in order, each with the box and the cuts before
it, so where two cuts' fillets overlap the blend depends on which came first.
A dome or bevel takes the rounded outline but is still shaped on its
distance, whose contours inside a fillet come to a point past its radius, as
they do in a rounded corner.

**Also open.** A cut springs on the cut box's `transition`, not the
cutter's, so the two part company while both move on different springs.
Hit testing is still by box, so a click in the gap lands on the cut box,
as one in a rounded corner always has.

## Open questions

- **Replacing the old profiles.** The dome and the bevel are exact; the
  cylinder on square corners is two opposite sides. What would be lost is
  `lathe`'s narrowing caps.
- **Flares past the box**, if they are ever wanted: a larger quad, a height
  write that does not carve neighbours, and whose finish the flare is.
