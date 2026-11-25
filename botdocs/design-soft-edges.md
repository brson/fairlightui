# Soft edges: a profile made of per-side S-curves

A design note, not yet implemented. It started from a missing feature, a
concave curve rising out of the surface below, and grew into a model that
takes in `dome`, `bevel` and most of `cylinder`.

**Status.** Nothing is built. The model below hangs together; the open
questions at the end are the decisions still to make before writing code.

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

Widths and heights each take `px` or `%`. A width's percentage is of the
side's reference extent (see the open questions); a height's is of the rise,
so a change of `elevation` keeps the proportions. Mixing is fine: a `2px` foot
under a `100%` top is a dome with a crisp fillet.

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
shader one number). Profiles move to a uniform table of the frame's distinct
edges, as `layers` holds coats and sheens, and the instance carries an index
in the lane the parameter uses now.

Per fragment: up to four power curves and a corner blend, small next to the
deferred lighting. Normals come from the height buffer, so lighting needs no
change.

The scene file's format version goes up.

## Open questions

- **What a width's `%` is of.** Each side's own half-extent is natural: left
  and right against half the width, top and bottom against half the height.
  But then a `100%` dome on a non-square rect is a pillow rather than today's
  hip roof with a ridge. Keeping the hip roof means `%` against the shorter
  half-extent, as the dome measures now.
- **Naming.** With the plateau the common case, `dome` is the wrong name for
  the general form. Something like `edge(...)` or `soft(...)`, with `dome`,
  `bevel` and `cylinder` as shorthands.
- **Defaults for a partial spec.** One candidate: a single length is a
  symmetric S, foot and top half of it each, meeting at 50%, vertical -- the
  smooth counterpart of `bevel` of the same width.
- **Syntax.** A sketch, following `radius`:
  `edge = (soft(4px), none, soft(4px), none)`, one value meaning all four, and
  `soft(foot, top, meet, angle)` filling in from the defaults.
- **`cylinder` on rounded boxes.** Keep `lathe`, or let cylinders become
  two-sided edges and accept that their caps change.
- **Flares past the box.** Every edge here stays inside the node's box. A
  fillet that spreads out onto the parent would need a larger quad, and a
  decision about hit testing; left for later.
