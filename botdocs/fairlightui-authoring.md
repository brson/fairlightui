# fairlightui — authoring guide

How to make a document look the way you mean: colour, the theme, materials,
relief and the light. The audience is someone writing a plugin front end, not
someone working on the toolkit. The syntax, layout, binding and components
are the [primer](fairlightui-language-primer.md); why the toolkit is built
this way is the [design doc](fairlightui-design.md); putting Rust behind a
document is the [demos doc](fairlightui-demos.md).

Every surface carries what it is physically: what it reflects, what it is
made of, what light it makes, and how far it stands proud. There are no
controls and no theme in Rust: the controls are components in `uilib/`, and
the defaults -- materials, theme and rig -- are a file too,
`uilib/prelude.fui`, which every document is evaluated over. The examples are
written as though saved beside `uilib/`, and each passes `--check`.

**Contents**

- [1. The short version](#1-the-short-version)
- [2. Colour: albedo and emission](#2-colour-albedo-and-emission)
  - [Albedo](#albedo)
  - [Emission](#emission)
  - [An element that draws two surfaces](#an-element-that-draws-two-surfaces)
- [3. The theme and the palette](#3-the-theme-and-the-palette)
  - [The theme's roles](#the-themes-roles)
  - [`palette`: your own finishes](#palette-your-own-finishes)
  - [`theme`: restyling every component](#theme-restyling-every-component)
  - [Light and dark](#light-and-dark)
- [4. Materials](#4-materials)
  - [Adding your own](#adding-your-own)
  - [The fields](#the-fields)
  - [Grain: brushed and turned](#grain-brushed-and-turned)
  - [Metals](#metals)
  - [Coat and sheen](#coat-and-sheen)
  - [Texture](#texture)
- [5. Relief](#5-relief)
  - [A dome's rim](#a-domes-rim)
  - [A cylinder](#a-cylinder)
  - [An edge](#an-edge)
- [6. The lighting rig](#6-the-lighting-rig)
- [7. The prelude, and changing it](#7-the-prelude-and-changing-it)
- [8. Motion](#8-motion)
- [9. Seeing what you get](#9-seeing-what-you-get)
- [10. Rules of thumb](#10-rules-of-thumb)

---

## 1. The short version

```fui
use uilib/panel as lib_panel
use uilib/knob as lib_knob
use uilib/button as lib_button
use uilib/meter as lib_meter

model {
  gain: number = 0.5
  bypass: bool = false
}

scene {
  size = (220px, 220px)
  finish = theme.bg_backdrop

  lib_panel {
    pin = 10px
    row {
      pin = 0px; padding = 10px; gap = 10px; align = center
      column {
        gap = 8px; align = center
        lib_knob { id = gain; slot = model.gain; label = "GAIN"; diameter = 64px; range = { lo = -60, hi = 12 } }
        lib_button { id = bypass; slot = model.bypass; value = not model.bypass; active = model.bypass; label = "BYPASS" }
      }
      lib_meter { h = 160px; level = model.gain }
    }
  }
}
```

Turning the knob writes `model.gain` and the meter reads it on the next frame;
a control's `slot` is the binding, so there are no callbacks. Every element
that draws says three things:

| | what it is | example |
| --- | --- | --- |
| **finish** | one surface: what it reflects, is made of, and emits | `finish = theme.knob_surface` |
| **relief** | how far it stands proud, and the shape of that | `elevation = 4px; profile = dome` |
| **dim** | how far it and everything inside it is turned down | `dim = 0.4`, default 1 |

```fui
scene {
  size = (100px, 100px)
  finish = theme.bg_panel
  stack {
    size = 64px; radius = 32px; place_x = 0.5; place_y = 0.5
    finish = { albedo = #424648, material = anodised_aluminium }
    elevation = 4px; profile = dome
  }
}
```

A finish travels as one value because colour, material and light describe one
*surface*; relief and dim are the element's, because they describe its box
and compose down the tree. Globally there is one rig, starting from the
prelude's; materials are named like palette entries, the prelude's beneath
every file's own.

**There is almost no scaling to reason about.** The prelude's rig is
normalized so a flat, front-facing surface's diffuse response is its albedo,
and the SDR transform is the identity below its knee. On top of that a
dielectric reflects a few percent of the light specularly whatever it is made
of, so a swatch arrives slightly lighter than authored. The prelude's dark
theme, from the swatch sheet (§9):

| role | authored | rendered |
| --- | --- | --- |
| `text_label` | `#9898a8` | `#9898a8` |
| `knob_surface` | `#424648` | `#494c4e` |
| `bg_panel` | `#3f3f3f` | `#444444` |
| `text_on_lit` | `#343434` | `#3d3d3d` |
| `bg_backdrop` | `#27272d` | `#303034` |

The lift is additive, so its share is larger the darker the colour. That is
correct -- a black plastic panel does have a sheen -- but it means picking
colours by eye and checking the swatch sheet, not assuming a round trip.
Everything else that departs from the authored value needs relief: a flat
surface has no horizon, so it catches no key and no occlusion.

---

## 2. Colour: albedo and emission

A colour, `#3f3f3f`, is a quantity of light; it does not say whether it is
paint or a lamp, so nothing that draws takes one bare. What draws takes a
**finish**, a record of three fields, any subset, in any order:

| field | is | written |
| --- | --- | --- |
| `albedo` | reflectance: the fraction of the light falling on it that the surface returns | a colour, or `linear(angle, from, to)` |
| `emission` | the light it makes, in multiples of diffuse white | a colour, often `#hue * strength` |
| `material` | what it is made of (§4) | a material in scope, named bare; `default` if unsaid |

They add: `radiance = albedo * irradiance + emission`.

```text
{ albedo = #3f3f3f }                                    paint, and nothing else
{ albedo = #424648, material = anodised_aluminium }     a colour and what it is made of
{ albedo = #0a0a0a, emission = #4fc3f7 * 6 }            a dark window, a lamp behind it
{ albedo = #4fc3f7 * 0.15, emission = #4fc3f7 * 6, material = lens }
                                                        an indicator: window, lens and lamp
{ albedo = linear(90deg, #9898a8, #2b2b31) }            paint running from one colour to another
```

### Albedo

Albedo is a ratio, not a brightness: it does not change when the lights are
dimmed. It is written as an ordinary sRGB hex, and held to what a surface can
be. **The ceiling is 0.9 linear**, about fresh snow, because nothing returns
more light than fell on it. Above it, the colour is drawn at the ceiling and
reported:

```text
Warning: #ffffff returns 1.0000 of the light that hits it, which is more than fell on it: no surface reflects above 0.9, about fresh snow
  Note: the lightest hex that passes at this hue is #f3f3f3; write that or darker
drawing it as #f3f3f3 so the rest of the scene still shows
`albedo` is reflectance; a light this bright goes in `emission`, where there is no ceiling
```

If the albedo you want is over the ceiling, the element almost certainly
wants to glow. That is not a workaround: a saturated cyan indicator is not
paint.

**Paint from `#e2` to `#f3` is softened on the way out.** The ceiling is what
a surface may reflect; the SDR tone curve is the identity only below its knee,
0.76 linear, which is `#e2`. A colour whose brightest channel is above that
passes the ceiling but goes through the curve's shoulder: that channel is
compressed toward diffuse white, which itself lands at 0.88, and the others
are pulled toward it. So a flat, specular-free patch renders:

| authored | `#e0e0e0` | `#e8e8e8` | `#f0f0f0` | `#f3f3f3` | `#f33535` | `#35daf3` |
| --- | --- | --- | --- | --- | --- | --- |
| rendered | `#e0e0e0` | `#e7e7e7` | `#ececec` | `#ededed` | `#ed3838` | `#38d5ed` |

This is the room the curve keeps above white paint for a glow, not an error,
and nothing reports it. Where a colour has to arrive exactly, as on a swatch
being matched, keep every channel at `#e2` or below. The knee is
`START_COMPRESSION` in `fairlightui-core`'s `output.rs`.

**There is no floor.** `{ albedo = #000000 }` is piano black, and renders as
black. For reference, in sRGB:

| surface | albedo | hex | | surface | albedo | hex |
| --- | --- | --- | --- | --- | --- | --- |
| coal | 0.04 | `#383838` | | desert sand | 0.36 | `#a2a2a2` |
| fresh asphalt | 0.05 | `#3f3f3f` | | new concrete | 0.55 | `#c4c4c4` |
| worn asphalt | 0.12 | `#616161` | | fresh snow | 0.81 | `#e8e8e8` |
| green grass | 0.21 | `#7e7e7e` | | | | |

**A very dark surface reads in its specular alone, and that is correct.**
Diffuse shading, relief and occlusion all scale with albedo and fade as it
approaches zero; a dielectric's highlight does not. So a black glossy surface
shows its shape in its highlight, as piano black does, and a black matte one
has no shape at all. For a dark panel whose relief reads, give it a glossier
material rather than a lighter colour.

**A gradient** is `linear(angle, from, to)`: the angle is the direction the
paint runs from `from` to `to`, and each end is held to the ceiling as one
colour is. Read back, `.albedo` of a gradient is the gradient. Only paint
runs between colours; a light does not.

```fui
scene {
  size = (160px, 60px)
  finish = { albedo = linear(90deg, #9898a8, #2b2b31) }
}
```

### Emission

```fui
palette {
  lamp = { albedo = #0a0a0a, emission = #4fc3f7 * 6 }
}
scene {
  size = (60px, 40px)
  finish = theme.bg_panel
  stack { size = 12px; radius = 6px; place_x = 0.5; place_y = 0.5; finish = lamp }
}
```

A hue times a strength, in multiples of diffuse white, with no ceiling. The
reference drives:

| | strength | reads as |
| --- | --- | --- |
| dim | 0.5 | tinted, idle: **an indicator's "off"**, not zero |
| indicator | 6 | lit |
| alarm | 12 | hard driven: clipping, peak hold |

**Scaling a finish scales its light** and leaves its paint where it is:
`theme.accent * 0.35` is the same lamp turned down behind the same window, so
a driven indicator and an idle one differ in one term, and driving one from a
signal is a multiplication.

```fui
model { level: number = 0.5 }
scene {
  size = (120px, 40px)
  finish = theme.bg_panel
  row {
    pin = 12px; gap = 12px
    stack { w = 16px; finish = theme.accent }
    stack { w = 16px; finish = theme.accent * 0.35 }
    stack { w = 16px; finish = theme.accent * model.level }
  }
}
```

**Strength is intent, not a promise.** An SDR display cannot show 6x white,
and forcing it through the tone curve washes the hue to white, so the display
grants what it can: about 1.3x on SDR, which keeps the colour -- the prelude's
accent arrives as `#6ac8f8` -- and up to the authored value where there is
HDR headroom. You write what the thing is; the pipeline decides what that
becomes.

The renderer does not invent an indicator's dark window: the
`albedo = #hue * 0.15` is the author's to write, and there is no shorthand.

### An element that draws two surfaces

A `stack` with a `border` draws a face and a band; a `path` with `fill` and
`stroke` an interior and an outline. Each is a surface, and each carries its
own finish; nothing is inherited between them.

```fui
scene {
  size = (160px, 60px)
  finish = theme.bg_backdrop
  row {
    pin = 10px; gap = 10px
    stack { w = 60px; radius = 6px; finish = theme.bg_panel; border = (1.5px, theme.accent) }
    path {
      grow = 1; d = "M 0,0.5 C 0.25,0 0.75,1 1,0.5"
      stroke = (2px, { albedo = #808080, emission = #4fc3f7 * 6, material = anodised_aluminium })
    }
  }
}
```

---

## 3. The theme and the palette

### The theme's roles

The theme is the set of roles the uilib components ask for, each a whole
finish: the panel colour and the plastic it is made of are one decision. The
prelude declares them for each scheme, and the host says which is in force.
These eight, and no others:

| role | dark | light | material |
| --- | --- | --- | --- |
| `theme.bg_backdrop` | `#27272d` | `#c9c9ce` | `matte_plastic` |
| `theme.bg_inset` | `#2b2b31` | `#b6b6bd` | `matte_plastic` |
| `theme.bg_panel` | `#3f3f3f` | `#dcdcdf` | `matte_plastic` |
| `theme.knob_surface` | `#424648` | `#b4b7ba` | `anodised_aluminium` |
| `theme.knob_pointer` | `#f3f3f3` | `#36363c` | `default` |
| `theme.text_label` | `#9898a8` | `#4c4c58` | `default` |
| `theme.text_on_lit` | `#343434` | `#343434` | `default` |
| `theme.accent` | window `#4fc3f7 * 0.15`, lamp `#4fc3f7 * 6` | the same | `lens` |

Light is paint, not exposure: a dimmed light panel is still dark-on-light, so
the polarity is in the albedos, not the rig. A `text`, `columns` or `icon`
with no `finish` is `theme.text_label`.

A role's fields are readable: `theme.knob_surface.albedo` is the albedo
without the anodising, a colour or a gradient as the role wrote it, which is
how one colour is worn by several materials; `.emission` is the lamp, and
`.material` what it is made of.

### `palette`: your own finishes

A colour only your document uses -- a second indicator hue, a metal, a
chassis -- belongs in its `palette`. An entry is a finish, evaluated each
frame, so it may read the model; a later entry may read an earlier one and
the theme.

```fui
palette {
  chassis = { albedo = #343434, material = matte_plastic }
  warning = { albedo = #ff8a65 * 0.15, emission = #ff8a65 * 6, material = lens }
  rim = { albedo = theme.knob_surface.albedo, material = anodised_aluminium }
}
scene {
  size = (100px, 50px)
  finish = chassis
  stack { size = 14px; radius = 7px; place_x = 0.5; place_y = 0.5; finish = warning; border = (2px, rim) }
}
```

A palette is the file's own: nothing outside it sees it. A control lit in
something other than the accent is handed it, `accent = warning`.

### `theme`: restyling every component

A `theme` block replaces roles, for the document and every component it uses:

```fui
use uilib/knob as lib_knob

theme {
  bg_inset = { albedo = #303a48, material = matte_plastic }
  accent = { albedo = #ffb74d * 0.15, emission = #ffb74d * 6, material = lens }
}

model { gain: number = 0.5 }

scene {
  size = (160px, 190px)
  finish = theme.bg_panel
  lib_knob { pin = 10px; id = gain; slot = model.gain; label = "DRIVE" }
}
```

It replaces and does not add: a role the prelude does not declare is a
mistake, since a component asking for `theme.danger` would depend on its
caller to say what that is. A component's own `theme` block is for opening it
alone and is ignored when it is used: one picture has one theme.

| | `theme` | `palette` |
| --- | --- | --- |
| names | the prelude's eight roles only | any |
| seen by | the document and every component in it | the file that declares it |
| a new name | a mistake | a new finish |
| in a component | ignored when it is used | travels with it |

### Light and dark

`theme`, `palette` and `lighting` may each be written for one scheme. What a
scheme sees is the block written for both with its own written over it,
entry by entry:

```fui
theme light {
  bg_panel = { albedo = #e4e4e8, material = matte_plastic }
}
palette {
  chassis = { albedo = #343434, material = matte_plastic }
}
palette light {
  chassis = { albedo = #c8c8cc, material = matte_plastic }
}
lighting light {
  key_elevation = 50deg
}
scene {
  size = (120px, 60px)
  finish = theme.bg_panel
  stack { pin = 10px; radius = 6px; finish = chassis; elevation = 1px; profile = bevel(2px) }
}
```

The viewer follows the window system's preference unless `--scheme` says
otherwise, and its sidebar and `T` switch it; a `--png` is dark unless told.
The swatch sheet has a page for each.

---

## 4. Materials

A finish's `material` names a material in scope: the prelude's, beneath any
the file defines. **The prelude's, in full:**

| name | roughness | metallic | specular | |
| --- | --- | --- | --- | --- |
| `default` | 0.60 | 0 | 0.50 | what a finish naming none gets, text and emitters included |
| `matte_plastic` | 0.75 | 0 | 0.50 | backgrounds and panels |
| `anodised_aluminium` | 0.40 | 0 | 0.50 | the knob; a dielectric on purpose: the oxide is what you see |
| `lens` | 0.15 | 0 | 0.60 | an indicator's window |

What the theme is made of, and nothing more. A misspelt name is reported with
every name the table has, and the surface shaded as though it had named none.

### Adding your own

```fui
materials {
  machined = { roughness = 0.35, metallic = 1, anisotropy = 0.6, grain = radial }
  soft_touch = { roughness = 0.88, specular = 0.4, sheen = 0.5 }
  ruled = { roughness = 0.40, anisotropy = 0.5, grain = linear(35deg) }
}
scene {
  size = (180px, 70px)
  finish = theme.bg_panel
  row {
    pin = 10px; gap = 10px
    stack { square; radius = 25px; elevation = 3px; profile = dome; finish = { albedo = #c8c8c8, material = machined } }
    stack { square; radius = 25px; elevation = 3px; profile = dome; finish = { albedo = #303030, material = soft_touch } }
    stack { grow = 1; radius = 4px; elevation = 1px; profile = bevel(2px); finish = { albedo = #424648, material = ruled } }
  }
}
```

An entry is a record. A name already in the table is **replaced where it
stands**, so `matte_plastic = { … }` restyles every surface made of matte
plastic, the theme's included. One table serves the whole scene, so two files
of one document defining one name is reported and the first loaded -- the
document before its components -- is used. The table is resolved once at
load and **cannot read the model**: a material is baked into the display list
as identity, not value.

### The fields

The list is closed; an entry declares any of them, and the rest default.

| field | default | range | does |
| --- | --- | --- | --- |
| `roughness` | 0.5 | 0 to 1 | 0 is a mirror, 1 fully diffuse; the dial that does most of the work |
| `metallic` | 0 | 0 or 1 | not a style knob: it changes what the colour means (below) |
| `specular` | 0.5 | 0 to 1 | a dielectric's reflectance; 0.5 is the 4% nearly every non-metal has. Ignored for a metal |
| `anisotropy` | 0 | 0 to 1 | how much of the highlight's width is spent along the grain |
| `grain` | `linear`, as `linear(0deg)` | `radial`, `linear`, `linear(angle)` | which way the grain runs; read only where `anisotropy` is not 0 |
| `clearcoat` | 0 | 0 to 1 | a clear gloss lacquer over everything else |
| `clearcoat_roughness` | 0.08 | 0 to 1 | the coat's own roughness; about 0.3 is satin |
| `sheen` | 0 | 0 to 1 | fibres over the surface, brightest at grazing: velvet, soft-touch rubber |
| `sheen_roughness` | 0.5 | 0 to 1 | from a thin rim (0.3) to a haze over the face (0.8) |
| `texture` | `none` | `none` `noise` `streaks` `dimples` `pebbles` | a pattern across the face |
| `texture_scale` | 4px | a length | the largest features |
| `texture_relief` | 0px | a length | the pattern's height, which is lit |
| `texture_tone` | 0 | a fraction | how far the albedo varies either way |
| `texture_gloss` | 0 | a fraction | how far the roughness varies |
| `texture_stretch` | 24 | a ratio | how far `streaks` are drawn out along the grain |
| `texture_detail` | 0.5 | 0 to 1 | how much each finer octave adds |
| `texture_seed` | 0 | a number | another variant of the same pattern |

Emission is not here. A material is how a surface answers light that arrives;
emission is light it makes. The two sit side by side in a finish, which is
what lets one lens serve every brightness.

### Grain: brushed and turned

`roughness` says how big the highlight is; `anisotropy` how much of that size
is spent *along* the grain. It moves light without adding any: a brushed
surface has a streak where a bead-blasted one has a blob, neither brighter.
The studio the surface reflects is smeared the same way, so a grain shows
with the key off too.

| | |
| --- | --- |
| `anisotropy = 0.85` | strongly brushed, and the practical ceiling; past it the streak thins to a line |
| `anisotropy = 0.6` | a machined faceplate |
| `grain = linear(angle)` | a brush that went one way; the angle anticlockwise from x, periodic in a half turn |
| `grain = radial` | turned on a lathe, about the element's centre: a knob cap's rings |

A grain is only visible where the normal sweeps: on a flat plate every point
shares one normal, so put it on domes, caps and bevels. With the key
overhead a dome's highlight is already a band across the top, so a grain the
same way lengthens something the eye cannot compare; one at right angles
pulls the highlight down the face. The showcase's SURFACE page has the axis
side by side, and its `materials` block has brushed and turned metals, and
cast, bare and polished ones, to copy from.

### Metals

A dielectric -- plastic, paint, anodising -- returns light two ways: a few
percent off the surface as a colourless highlight, and the rest from inside,
carrying its colour. A metal has only the first: **no diffuse term**, and its
colour *is* its specular reflectance.

So a metal's colour is bright: aluminium is 0.913/0.922/0.925 linear, gold
1.0 in red falling to 0.336 in blue (`fairlightui_core::lighting::metal_f0`).
A `metallic = 1` material whose colour's brightest channel is below 0.5
linear, about `#bcbcbc`, is reported, since no metal reflects that little:

```text
Warning: #424648 is darker than any metal: a metal's colour is what it reflects, and none reflects less than 0.5
```

**A dark metal is a coating**, anodised, painted or powder-coated, which is a
dielectric: `anodised_aluminium`, or a material of your own with
`metallic = 0`. That is what the knob is.

**A colour chosen for something else is made a metal's with `metal(c)`**,
which moves its OKLCH lightness as little as will bring its brightest channel
to between the floor and the albedo ceiling, keeping its hue: a navy becomes a
blue steel, black a plain grey. A colour already in range is unchanged.
`swatches/materials.fui` paints its metals so with whatever colour is clicked.

### Coat and sheen

```fui
materials {
  lacquered = { roughness = 0.7, clearcoat = 1 }
  satin = { roughness = 0.7, clearcoat = 1, clearcoat_roughness = 0.3 }
  rubber = { roughness = 0.8, sheen = 0.6 }
}
scene {
  size = (190px, 70px)
  finish = theme.bg_panel
  row {
    pin = 10px; gap = 10px
    for m in [lacquered, satin, rubber] {
      stack { square; radius = 25px; elevation = 4px; profile = dome; finish = { albedo = #303030, material = m } }
    }
  }
}
```

A clear coat reflects the key and the studio sharply over a body that stays
what it is: `{ roughness = 0.7, clearcoat = 1 }` is matte paint under gloss,
which reads differently from glossy paint wherever the key is not reflected.
What the coat reflects the body does not receive, so it darkens pale paint
slightly. A sheen's colour is the albedo's hue halfway to white, so it shows
on dark and saturated colours and barely on pale ones; on the shallow domes a
UI draws, its rim is the last few pixels, so it reads best on a knob.

### Texture

```fui
materials {
  powder = { roughness = 0.6, texture = noise, texture_scale = 3px, texture_relief = 0.3px }
  hammered = { roughness = 0.35, metallic = 1, texture = dimples, texture_scale = 12px, texture_relief = 1px, texture_detail = 0.2 }
  brushed = { roughness = 0.3, metallic = 1, anisotropy = 0.85, grain = linear(0deg), texture = streaks, texture_tone = 0.1 }
}
scene {
  size = (250px, 80px)
  finish = theme.bg_panel
  row {
    pin = 10px; gap = 10px
    stack { grow = 1; finish = { albedo = #3a3a3a, material = powder } }
    stack { grow = 1; finish = { albedo = #c8c8c8, material = hammered } }
    stack { grow = 1; finish = { albedo = #c8c8c8, material = brushed } }
  }
}
```

| pattern | is |
| --- | --- |
| `noise` | an even grain: 0.3px of relief on 3px is a powder coat's orange peel, 0.6px on 8px a sand casting |
| `streaks` | noise drawn out `texture_stretch` times along the `grain`: brushing lines, or a lathe's rings |
| `dimples` | a planishing hammer's bowls; give them a low detail, 0.2, and a larger scale, 12px of 1px relief |
| `pebbles` | leather's plateaus and grooves: about 7px of 0.6px |

Give a brushed or turned metal both a grain and `streaks`: the anisotropy
shapes the highlight and only the texture shows the marks. Nothing finer than
about a pixel is drawn, and relief finer than about 2px is not either, so a
zoomed UI shows more of the texture rather than a magnified copy -- and the
relief that is not drawn makes the surface rougher instead, so a small
texture with relief is a satin version of its material.

Every element wears its own variant of a texture, picked by where it is
written, so two plates in a row do not match. `seed = n` on an element picks
one, for it and everything inside it, so two elements given one seed match;
a `for` with a `key` keeps a row's variant as it moves.

---

## 5. Relief

```fui
scene {
  size = (180px, 80px)
  finish = theme.bg_panel
  row {
    pin = 10px; gap = 10px
    stack { w = 60px; radius = 30px; finish = theme.knob_surface; elevation = 4px; profile = dome }
    stack { grow = 1; finish = theme.bg_inset; elevation = -1px; profile = groove(2px) }
  }
}
```

**`elevation`** is how far the element stands proud of its parent, in
logical pixels; negative is a recess. It accumulates down the tree, so a panel
raises its whole group and a knob inside it rises further. Read it as height
above the thing under it, never above the backdrop.

**`profile`** is how the height varies across the shape. It ramps between the
parent's plane and the element's elevation above it, so a `dome` at `-6px`
dishes six pixels into whatever it sits on. Sign lives on `elevation`, never
on the profile: a bevel at a negative elevation is a recess. The list is
closed:

| profile | shape |
| --- | --- |
| `flat` | the default: a step at the edge |
| `dome` | a half-ellipsoid, whose rim is vertical |
| `dome(angle)` | a dome whose rim meets the plane at `angle` |
| `bevel(width)` | flat on top, sloping over `width` at the edge |
| `groove(width)` | a bevel inverted: the slope goes the other way |
| `cylinder(horizontal)`, `cylinder(vertical)` | a half-cylinder along that axis |
| `cylinder(axis, angle)` | the same with the rim at `angle` |
| `edge(side)`, `edge(top, right, bottom, left)` | a plateau with a shaped edge per side |

The house elevations, as `uilib/` uses them:

| | elevation |
| --- | --- |
| a panel, a bar, a button at rest | 1px |
| a knob | 4px |
| a button held down | -0.5px |
| an inset panel | -1px |
| a meter, a slider's track | -0.5px |

A held control sits *below* its panel rather than flush: a face at no height
has nothing for its bevel to catch and all but disappears. `button.fui` does
it with `elevation = if pressed { style.down } else { style.up }`, which
`uilib/style.fui` sets to -0.5px and 1px.

A recess is a negative elevation, not a darker colour. Relief applies to
text, paths and column series as well, so text can be engraved and a waveform
sit proud of its inset.

### A dome's rim

Plain `dome`'s rim is vertical whatever its height. At a shallow aspect that
wall is a pixel or two and reads as a crisp edge catching a bright line on the
key side; on a *tall* dome it is a dark band past the key's terminator that no
elevation softens. `dome(angle)` gives the rim the angle you ask for, exactly:

```fui
scene {
  size = (180px, 60px)
  finish = theme.bg_panel
  row {
    pin = 10px; gap = 10px; align = center
    for p in [dome, dome(20deg), dome(45deg), dome(70deg)] {
      stack { size = 30px; radius = 15px; elevation = 6px; profile = p; finish = theme.knob_surface }
    }
  }
}
```

| written | what you get |
| --- | --- |
| `dome` | a half-ellipsoid: a wall at the rim, and an edge highlight with it |
| `dome(a)`, `a` near `atan(elevation / radius)` | a cone: one slope over the whole face |
| about twice that | a paraboloid |
| steeper | a flat top with a rolled edge |

The angle is between 0 and 90 degrees exclusive, and cannot go below the
cone: an angle under `atan(elevation / radius)` gets the cone.

**This is the likeliest answer when relief looks wrong at an edge.** A dome
beside a bevel is two slopes, the dome's rim and `elevation / width`, and if
one is past the terminator and the other not you get a dark ring against a
light one. Matching them is arithmetic, and `dome(angle)` is the half plain
`dome` cannot say.

### A cylinder

`cylinder(horizontal)` runs its axis along x and rises across y; `vertical`
the other way. With square corners it is a half-cylinder cut off flat at the
ends. Rounded corners turn it on a lathe: each cross-section is the half
circle spanning the box there, so the solid narrows and lowers into a corner,
and a pill is a capsule with round caps. Its rim is vertical, as plain
`dome`'s is, and `cylinder(axis, angle)` sets it, with the same range and the
same floor at the cone.

```fui
scene {
  size = (160px, 70px)
  finish = theme.bg_panel
  column {
    pin = 10px; gap = 10px
    stack { h = 20px; radius = 10px; elevation = 4px; profile = cylinder(horizontal); finish = theme.knob_surface }
    stack { h = 20px; elevation = 4px; profile = cylinder(horizontal, 30deg); finish = theme.knob_surface }
  }
}
```

`swatches/cylinders.fui` has every kind of corner and a range of rim angles;
`swatches/elevation.fui` one plate raised and sunk by 2 to 8 pixels.

### An edge

`edge` is a flat plateau with a shaped edge round it, and each edge is two
curves: a concave **cove** that leaves the plane flat, as if the shape were
moulded out of what it sits on, then a convex **round** that arrives at the
plateau flat. An edge is a record of how wide each is and how high they meet:

```fui
scene {
  size = (230px, 60px)
  finish = theme.bg_panel
  row {
    pin = 10px; gap = 10px; align = center
    stack { size = (60px, 40px); radius = 6px; elevation = 6px; finish = theme.knob_surface
            profile = edge({ cove = 4px, round = 6px, meet = 40pct }) }
    stack { size = (60px, 40px); radius = 6px; elevation = 6px; finish = theme.knob_surface
            profile = edge({ cove = 4px, round = 6px, meet = 40pct, angle = 50deg }) }
    stack { size = (60px, 40px); elevation = 6px; finish = theme.knob_surface
            profile = edge({ cove = 3px, round = 5px, meet = 50pct }, none, { cove = 3px, round = 5px, meet = 50pct }, none) }
  }
}
```

| field | is | `pct` is of |
| --- | --- | --- |
| `cove` | the concave foot's width | half the node's extent across that side |
| `round` | the convex top's width, from where the cove ends | the same |
| `meet` | the height the two meet at, above the plane | the rise |
| `angle` | the slope they meet at; leave it out for vertical | |
| `plateau_radius` | the plateau's corner radius at this side's ends, `px` only; leave it out for the corner the edge makes by itself | |

The curvature is not a field: each half is solved so it leaves its end flat
and meets the other at `angle`. Without an angle both are quarter-ellipses
meeting in a short wall. An angle shallower than either half's straight line
cannot be met without a cusp and gets that line, so a cove and a round of the
same width meeting halfway at a shallow angle is a bevel. With no cove and a
round of `100pct`, an edge reaches the centre from every side and is a dome --
on a box that is not square, a pillow rather than a ridge.

One record is every side. Four are top, right, bottom and left, and a side of
`none` drops straight from the plateau: an edge on two opposite sides is a
rod, on one side a wedge. A point is as high as the lowest side allows, so
two edges meet at a square corner in a mitre, and around a rounded corner one
side's edge turns into the other's. An edge deeper than the corner's radius
sweeps round it rather than mitring, as a bevel or a dome would: its contours
keep a radius that shrinks in proportion to the depth, reaching a point only
at the plateau. Such a corner's edge is a little wider along the diagonal than
along the sides, and so a little gentler. Two *different* edges meeting at a
rounded corner turn into each other round it; at a square corner they mitre,
the crease bending toward the shallower.

**`plateau_radius` rounds the plateau**, which an edge deeper than its corner
otherwise brings to a point. A corner between two sides takes the larger of
their two. The corner's contours then run from the outline's radius to the
plateau's, so the whole corner sweeps round, and on a square-cornered box
the mitre becomes a sweep too -- one that starts square at the floor and
rounds as it rises, so two very different edges at a square corner still
turn sharply near the foot. It cannot be smaller than the outline's radius
less the edge's depth, which is what the corner shrinks to by itself, and is
cut to half the plateau's shorter side, so a big one makes a capsule of the
top.

Widths that add up to more than half the node are scaled down to fit, so one
edge can be shared by nodes of every size. A negative `elevation` sinks the
same shape into a well with a rolled lip and a coved floor.

`edge` is new beside the other profiles and may in time replace them;
`swatches/edges.fui` has its shapes, meeting angles, edges per side and
corners, raised and sunk. See [soft edges](design-soft-edges.md) for the
design.

### Carving one shape out of another

`carve` cuts another node's outline out of a box, with a `gap` round it: a
slab with room made in its corner for a knob that overlaps it, or a moat
round a key set into a panel. The node is named by its `id`, may be anywhere
in the scene, before or after, and need not draw anything; it is cut by its
box and its `radius`.

```fui
scene {
  size = (150px, 70px)
  finish = theme.bg_panel
  stack {
    pin = 10px
    stack { pin = 0px; radius = 6px; elevation = 6px; finish = theme.knob_surface
            profile = edge({ cove = 3px, round = 5px, meet = 40pct })
            carve = { by = knob, gap = 3px, fillet = 5px
                      edge = { cove = 2px, round = 4px, meet = 40pct, plateau_radius = 4px } } }
    stack { id = knob; at = (90px, 20px); size = 36px; radius = 18px; elevation = 8px
            profile = dome; finish = theme.knob_surface }
  }
}
```

| field | is | absent |
| --- | --- | --- |
| `by` | the `id` of the node whose outline is cut out | required |
| `gap` | how far clear of that outline the cut runs, `px` | `0px` |
| `edge` | one side of an `edge` profile, laid along the cut; its `pct` widths are of half the box's shorter side | a cliff |
| `fillet` | the radius the outline is rounded to where the cut crosses a side, `px` | `0px`, a point |

A list of records cuts several. The box's coverage, its border band and
every profile shaped on the distance from its outline -- `dome`, `bevel`,
`groove` -- follow the cut by themselves, so a bevelled slab bevels round
the knob too. An `edge` profile and a `cylinder` are shaped per side and do
not: they stop at the cut as a cliff, unless the carve has an `edge`, which
is laid along the cut.

**Where a cut crosses a side** the outline comes to a point, and a cut's
edge creases where it meets the side's, as two edges do at a square corner.
A `fillet` rounds the outline there, and on an `edge` profile the cut's edge
and the side's turn into each other round it, as two sides' edges do round a
rounded corner. Further in, the fillet runs to the cut edge's
`plateau_radius`, so with one the plateau's corner is rounded too and the
two edges turn smoothly all the way up; without one the fillet closes to a
point at the plateau, and a crease comes back near the top. It shrinks no
faster than the slower of the two edges moves in, so a cut with no edge keeps
its fillet all the way up. A `cylinder` with a cut's edge takes the lower of
the two, and mitres.

Only a box that paints is carved, and by no more than 8 carves. A `by`
naming no node in the scene is reported and that carve dropped. A cut moves with the box it is cut from,
on that box's `transition`, so a knob springing on a different one is out of
step with its cut while both move. `swatches/carve.fui` has them moving: a
knob circling a slab, a thumb cutting its way along a rail, keys in moats,
and a gap that breathes, and fillets side by side.

---

## 6. The lighting rig

One rig lights the whole picture: a key light, a uniform ambient, and a
studio that every surface reflects -- a sweep on the key's side, a floor
opposite and a card behind the camera. A `lighting` block overrides the
prelude's fields by name and keeps the rest:

```fui
lighting {
  key_azimuth = -25deg
  key_elevation = 40deg
  key_color = #ffe8c8
  shadow_strength = 0.6
  normalize
}
scene {
  size = (120px, 80px)
  finish = theme.bg_panel
  stack { size = 40px; radius = 20px; place_x = 0.5; place_y = 0.5; elevation = 8px; profile = dome; finish = theme.knob_surface }
}
```

The fields, and this is the whole list; anything else is reported, and the
frame lit as though the line were not there:

| field | prelude | |
| --- | --- | --- |
| `key_azimuth` | `-15deg` | clockwise from the top: 0 lights from above, 90 from the right |
| `key_elevation` | `55deg` | 90 is head-on and flattens every bevel; low angles rake |
| `key_intensity` | `1.0498662` | irradiance from the key on a surface facing it squarely |
| `key_color` | `#ffffff` | the key's hue only, at unit luminance (below) |
| `key_softness` | `30deg` | the angle the key subtends: how fast a shadow's edge blurs, and the size of its reflection; 0 is a hard edge |
| `shadow_strength` | `0.4` | how dark the key's shadows are: 0 none, 1 down to the ambient |
| `ambient` | `0.14` | uniform from every direction, so a face turned away is not black; also the studio's brightness |
| `exposure` | `1.0` | overall gain after shading: a camera stop |
| `specular` | `1.0` | multiplies every material's sheen and studio reflection; 0 leaves diffuse alone |
| `relief` | `1.0` | multiplies the elevation field; 0 faces every normal front |
| `ao_strength` | `1.4` | how hard relief darkens the ambient around it; 0 is off |
| `ao_radius` | `5px` | the smallest radius occlusion measures at, and four doublings of it |
| `bloom_strength` | `0.05` | how much light above the threshold spreads; 0 is off |
| `bloom_threshold` | `1.0` | multiples of diffuse white above which a surface glows |
| `bloom_radius` | `4px` | how far a glow spreads |
| `studio_sweep` | `3.0` | the studio on the key's side, in multiples of `ambient` |
| `studio_floor` | `0.2` | the studio away from the key |
| `studio_card` | `1.0` | the card behind the camera, which a face seen head on reflects; 0 is a black flag |
| `studio_horizon` | `12deg` | how far the sweep/floor line tilts toward the key |
| `normalize` | off | a flag: scale key and ambient together so a flat face returns its albedo |

**The prelude's rig is normalized as written**:
`key_intensity * sin(key_elevation) + ambient` is 1, so a flat surface facing
the viewer returns its albedo, which is what makes the palette pickable by eye.
Change the key or the ambient and either write `normalize`, which rescales
the two keeping their ratio, or accept that every colour shifts. `normalize`
is an instruction rather than a value: it happens only if written.

**A step casts a shadow `h / tan(key_elevation)` long**, so an 8px plate under
the 55-degree key throws one about 6px long, and under a 30-degree key about
14px. Its edge is crisp where the step meets the floor and blurs with
distance, by `key_softness`. The shadow darkens the key and nothing else.

**Occlusion darkens the ambient and nothing else**, by how far a point sits
below the average height around it, from `ao_radius` out to sixteen times
that. Under the studio's small ambient it is subtle. If relief looks flat,
set `shadow_strength` and `ao_strength` to 0 before suspecting the key: that
separates "the light is wrong" from "the occlusion is eating it".

**`key_color` tints the key alone.** Only its hue is read, so
`key_intensity` stays the brightness and a normalized rig still returns a grey
surface's albedo; the ambient and studio stay neutral, so a warm key gives
warm lit faces over neutral shadows. Black has no hue and is reported.

**A rig field may read the model**, and is evaluated each frame, so a layer
is switched off by zeroing a magnitude:

```fui
model { key: bool = true; az: number = 0.5 }
lighting {
  key_intensity = if model.key { 1.05 } else { 0 }
  key_azimuth = lerp(-180deg, 180deg, model.az)
}
scene {
  size = (80px, 80px)
  finish = theme.bg_panel
  stack { size = 40px; radius = 20px; place_x = 0.5; place_y = 0.5; elevation = 4px; profile = dome; finish = theme.knob_surface }
}
```

Such a rig must leave `normalize` out: switch the key off under a normalized
rig and the ambient rises to cover for it, and the demonstration shows
nothing.

To darken the whole UI, **dim the rig, not the paint** -- `exposure`, or the
key and ambient -- since albedo is what the surfaces are and the light is how
much of it there is. `lighting light { … }` gives one scheme a rig of its own.

`Lighting::STUDIO` in `fairlightui-core` is the same rig written in Rust, for
code with no document; `crates/fairlightui-lang/tests/prelude.rs` holds the
two equal.

---

## 7. The prelude, and changing it

`uilib/prelude.fui` is what every document starts from, and holds four
blocks and nothing else:

| block | holds |
| --- | --- |
| `materials` | the standard table: `default`, `matte_plastic`, `anodised_aluminium`, `lens` |
| `theme dark`, `theme light` | the eight roles, in each scheme |
| `palette` | finishes in every file's scope, beneath each file's own; the standard prelude has none |
| `lighting` | the studio rig, every field given |

A document changes any of them with a block of the same name:

| block in a document | does |
| --- | --- |
| `materials` | defines the file's own; one of a prelude name shadows it in this file only |
| `theme` | replaces roles, for every component too; adds none |
| `palette` | adds finishes of the file's own |
| `lighting` | overrides the fields it names and keeps the prelude's for the rest |

To change the defaults for *every* document, point `FAIRLIGHTUI_PRELUDE` at a
prelude of your own; without it a document reads the one in the checkout the
language was built from, or, built from anywhere else, the one embedded in
the `fairlightui-uilib` crate. It is evaluated once, at load, so nothing in it
may read the model or the clock; each scheme must give the same roles, and
its `lighting` every field. Editing it reloads whatever is open.

---

## 8. Motion

`transition` and `appear` are covered as language in the
[primer](fairlightui-language-primer.md). For how they look:

- **Everything physical moves**: position, size, elevation, dim, corner
  radii, and every surface's colours, emission included. A button lighting
  springs its lamp up as it sinks.
- **Rise on matte.** `appear = rise` brings a surface up out of the one under
  it, by its elevation, and what shows that is its highlight, shadow and
  occlusion growing. A lamp glows the same at every height, so a lit surface
  rising reads as a fade.
- **`dim` fades.** A greyed-out group transitioning `dim` goes down as one,
  relief and all.
- **Durations**, as `uilib/button.fui` and `swatches/appear.fui` use them:

  | | `transition` | `appear` |
  | --- | --- | --- |
  | a press, a light coming on | `spring(120ms)` | |
  | a tooltip | `spring(180ms)` | `grow` |
  | a warning badge | `spring(250ms, 0.3)` | `grow` |
  | a tab's page | `spring(350ms)` | `fade` |
  | a dialog | `spring(400ms, 0.15)` | `grow` |
  | a disclosure | `spring(450ms)` | `rise` |
  | a list row | `spring(450ms, 0.2)` | `grow` |
  | a notification | `spring(500ms, 0.15)` | `rise` |
  | a grid filling in | `spring(250ms + n * 45ms, 0.2)`, staggered | `grow` |

`swatches/motion.fui` is every property moving, and `swatches/appear.fui`
things coming and going where a UI needs them; `--timing` and the
`motion_cost` example say what the animation costs.

---

## 9. Seeing what you get

The viewer is the first tool: `just view mine.fui` opens the document beside
the rig sidebar and reloads it when it, or a component it uses, is saved.
From an agent session, read [running the viewer](running-the-viewer.md)
first: never open a window there.

| flag | |
| --- | --- |
| `--check` | load, build one frame, print every complaint, exit non-zero if any; no window, no GPU |
| `--png FILE` | render one frame off-screen and exit; no sidebar |
| `--dump FILE` | write the scene as a `.flui` and exit |
| `--zoom N` | N times the scene's natural size; with `--png`, drawn again at that size |
| `--size WxH` | exactly this size, overriding `--zoom` |
| `--pixels` | draw at 1:1 and enlarge nearest-neighbour, for counting what a pixel holds; the zoom is physical pixels |
| `--scheme light`, `--scheme dark` | rather than what the window system asks; a PNG or dump is dark without it |
| `--text-scale N` | what `text_scale` reads: draw what follows the reader's text size N times as large |
| `--rig K=V,...` | rig fields by their `lighting` names: `key_elevation=12deg,key_color=#ffe0c0` |
| `--layers MASK` | the six shading switches, one character each, `0` for off, in the order KEY AMB SPEC RELIEF AO BLOOM: `100000` is the key alone |
| `--view height` | the elevation field instead of the picture; see below |
| `--sdr` | present in SDR even where the display offers headroom |
| `--gamma N` | scene-to-display exponent; 1.0 changes nothing, above deepens, below lifts |
| `--inspector`, `--no-inspector` | with the sidebar (the default), or without it, the scene rescaled to the window |
| `--ui-scale N` | how much room the sidebar takes, on top of the display's scaling (`FAIRLIGHTUI_UI_SCALE`) |
| `--display SPEC`, `--display list` | open on a monitor by index or part of its name (`FAIRLIGHTUI_DISPLAY`), or list them |
| `--frames N` | exit cleanly after N frames |
| `--timing` | every two seconds, where the frames' time went, stage by stage |
| `--caps` | report the graphics adapters and exit |
| `-h`, `--help` | the full usage |

A flag the viewer does not know, or one missing its value, is an error
rather than something skipped.

**The sidebar's RIG page** switches the six shading layers on and off on
their own, so any scene can be asked what each contributes. The zoom, the
SCHEME and the drafts are in the top bar. `P` prints the rig in force -- the
document's own, or the one `--rig` wrote -- as a `lighting` block, ready to
paste. The sidebar is lit by a rig of its own, so it stays legible with the
scene's switched off. Its left edge drags to make
it wider, up to two and a half times as wide as it opens; its controls take
the room, and the window will not shrink past a canvas beside it.

**The element page** (ELEMENT at the top of the sidebar, or `F`) edits a
picked element where it is written. Click an element on the canvas, which
picks it rather than pressing it, and the page shows its finish: the albedo
as a light, a hex, L*, C* and hue, eight-bit sRGB and linear; its emission;
its material; and what the finish was made of, as a tree down to every
literal that fed it, through every `let`, `defs` entry, list, loop, prop and
theme role, each literal a switch. So a patch of `swatches/colors.fui` drawn
with `colors.gray3_dark` leads to `gray3_baseline = #4b4b4b`, not the alias,
and `albedo = base * 1.4` to `base` and to `1.4`. The first sliders rewrite
the chosen literal, which reloads and redraws: a colour by CIE L*, C* and
hue, held to what reflectance allows; a number across where its place says
it is usefully moved, or across a range about it; a boolean by TRUE and
FALSE; a material's name by the names in scope; a word, `align = center`,
by the others its place takes, less any bound to something where it is
written, which written there would read the binding. Below them are the
material's own controls, one for every field: a switch of patterns for its
`texture`, a switch of `radial` and `linear` for its `grain`, which made
linear is written `linear(0deg)`, and a slider for each number and for a
linear grain's angle. A field the entry does not write shows its default,
its slider labelled `default`, and is written the first time it is moved:
on a line of its own below the entry's last field where that ends its line,
after it on its line where something follows, as `{ sheen = 0.3 }` in place
of an entry with none. A gesture is one step, so an undo takes the field
back out. A field the entry writes as something other than a literal or a
word, `roughness = k * 2`, has no control. Editing a literal an
alias reads edits everything else that reads it, which is the point of the
alias, and the tree says how many other elements it reaches. A theme role is
written in the prelude, so picking an unthemed control and moving its
sliders edits `uilib/prelude.fui`.

Below the finish, every other property the picked element was given is
listed, each a switch that shows it in the finish's place: its tree, its
chosen literal's slider, and, where it is one number made of arithmetic, a
slider of its own, named for the property, which moves the chosen literal to
whatever makes the property what the slider asks: `radius = unit * 1.5`
dragged to 10.9px writes `let unit = 7.243px`. `finish`, the first in the
list, goes back. A click picks the innermost element under it, even one
that painted nothing there, so a click between a `row`'s children picks the
row, whose `gap` and `padding` are then listed; such an element has no
finish, and its first property is shown. A width or a height, which may be a
pixel count or a share of the parent, gets a slider about its value rather
than one across a span.

**The lighting page** (LIGHTING at the top of the sidebar) edits the
document's own rig where it is written, as the element page edits a finish.
Each field of the rig is a line: what the document's `lighting` block
makes it, or, marked `prelude`, what the prelude does where the block does
not write it. The chosen field, at the top, shows what it was made of, down
to each literal, and its sliders rewrite the chosen literal where it is
written, each across where its place says it is usefully moved. A field
made of arithmetic has a slider of its own too, named for the field, which
moves the chosen literal to whatever makes the field what the slider asks:
`key_intensity = 0.5 * 2` dragged to 1.76 writes `0.88 * 2`. A field the
document does not write is edited where the prelude writes it, in
`uilib/prelude.fui`, as a theme role is on the element page, which changes
every document that leaves it to the prelude. Such a field has OVERRIDE
HERE too, which writes the prelude's value for it into the document's
`lighting` block instead, so moving it changes this document alone: on a
line of its own below the block's last field, or in a block of its own
above the scene where there is none.

Edits are drafts. They are drawn at once and kept in memory, and no file
is written until COMMIT, below the page. Each slider drag is one step:
UNDO and REDO step through them, REVERT goes back to what was last
committed (and can itself be redone), and the line above the buttons says
how many steps the drafts are from it. A drafted file saved in another
editor drops the drafts and says so; COMMIT refuses to write over such a
save. DISK, or `D`, shows the files as last saved, without the drafts,
for comparing the two; DRAFT, or `D` again, shows the drafts. The pages
keep what they hold of the drafts meanwhile, and anything that revises
them, a slider touched or UNDO, shows the drafts again first. Closing the
viewer with drafts left loses them, with a line on stderr. The drafts are a `DraftFs` over the document's filesystem, held by
`Hosted`, with the steps in `fairlightui_lang::history`, so any host of a
`Hosted` gets them by sending `Revision`s.

How it works: a colour value carries the literal it was read from
(`Value::Colour`'s `Lit`), a finish carries its albedo's and emission's,
and arithmetic drops them. While the page is open the document builds
every element every frame and puts `Sources` on the scene: each finish's
literals by the key of the node wearing it, and each material's
definition. The sidebar is an app of its own, granted the viewed app's
scenes and the right to edit its source: a slider's edit is a `SourceEdit`
it sends the viewed app, whose build thread makes it in the file before
reloading, refused if the file no longer holds the text it replaces. See
`fairlightui_core::source` and the viewer's `picker.rs`.

| key | |
| --- | --- |
| `-` `=` | zoom out, in |
| `0`, `1` | fit, one to one |
| `N` | pixels on and off |
| `S` | hide the sidebar, switch and all; its top-right switch folds it to that switch alone |
| `B` | open or fold the browser |
| `E` | open or close the document's own file, to edit, in the browser's place |
| `D` | the drafts or the files as saved, as DRAFT and DISK do |
| `P` | print the rig |
| `T` | scheme: system, light, dark |
| `H` | the height view on and off |
| `F` | the element page, the lighting page, or back to the rig |
| `Tab` | next sidebar page |
| ctrl-wheel, middle-drag | zoom, pan |

**The source** (`E`) is the viewed document's own file, in the browser's
place, to edit: what is typed is drafted and drawn at once, as the finish
page's sliders are, and an edit they make comes into the text where it is
written. Ctrl+Z and Ctrl+Shift+Z undo and redo the drafts, as the top
bar's buttons do, and Ctrl+S commits them. While it has the keyboard the
letters above are typed into it; a click on the scene gives them back.

**The browser** (the switch at the window's top left, or `B`) shows the
viewed document's elements as a tree and, below it, what the selected one
was written as: where, its id and box, its properties as written and what
they came to, and for an instance of a component its model slots and its
`let`s; then the finish its box wears and the material that is made of.
Components are folded unless the document gave one elements of its own to
hold. While it is open, and PICK is on, a click on the canvas selects the
innermost element that drew there, opens the tree to it, and outlines it
over the scene. It folds to a white switch over the scene, as the sidebar
does, and opens folded.

How it works: while it is open the document builds every element every
frame, as for the element page, and puts an `Outline` on the scene's
`Sources`: each element as written, inside what it is written in, with the
nodes it built and its box. The lists are virtual: a controller behind
`browser.fui` itself writes only the lines in view, and one behind each of
its lists, `scroll_list.fui`, reads how many fit from where the document
laid it out, after the frame, and keeps where it is scrolled to. The outline over the scene is an app
of its own, `mark.fui`, drawn in the scene's units over the canvas, so it
pans and zooms with it; the browser tells it the selection.

**The height view** (`H`, or `--view height`) draws the elevation field the
scene is lit from instead of the picture: a ramp from deep blue at the
frame's lowest through green to cream at its highest, with a faint contour
every half pixel of height and a strong one every two. It is the view to
reach for when a profile is not the shape you meant. Contours bunch where a
surface is steep and spread where it is gentle, a mitre is contours meeting
in a corner, and a plateau on a whole pixel of height is outlined. It is
what the elevation channel holds, so a textured material's relief is in it,
text sits at its own height (usually that of what it is on, so it vanishes),
and an outline is a pixel's ramp to what is behind it. The sidebar stays
lit. With `--png` it writes the view; `Renderer::heights` reads the same
field back as numbers, which is what a test should assert on.

**For a finish**, `cargo run -p fairlightui-view --example finish` puts one
finish on every kind of surface -- a dome, plates raised, sunk and grooved, a
cylinder, a ring, a border, text, a column series -- with every field on a
slider. PRINT FINISH writes it as a `materials` entry and a `palette` entry.

**For colour**, the swatch sheet:

```sh
cargo test -p fairlightui-lang --test swatches
cat crates/fairlightui-lang/tests/snapshots/swatches.txt
```

Every theme role beside what an SDR display and a 4x HDR display receive,
generated from the prelude itself with no GPU, for each scheme
(`swatches_light.txt` is the other). Regenerate with `UPDATE_SNAPSHOTS=1`
after a palette or rig change.

```text
name             authored  sdr       hdr(4x)   drive       material
------------------------------------------------------------------------
reflective
  bg_panel         #3f3f3f   #444444   #444444   -           matte_plastic
  knob_surface     #424648   #494c4e   #494c4e   -           anodised_aluminium

emissive, at their default drive
  accent           #1c5168   #6ac8f8   #a6ffff   5.6 -> 4.3  lens
```

`authored` is the albedo, so for the accent it is the window,
`#4fc3f7 * 0.15`. `drive` is the emission's brightest channel, asked for and
granted on a 4x display. The `sdr` column comes from the same code the
renderer runs, and `the_cpu_preview_predicts_the_gpu` in
`crates/fairlightui-gpu/tests/render.rs` holds the two within a level on a
real GPU.

**For the library**, `swatches/library.fui` is every uilib component and
every material and role of the prelude as it stands, so an edit to either
shows there on save; `cargo test -p fairlightui-lang --test uilib` holds each
component to a snapshot of its display list.

---

## 10. Rules of thumb

- Build from `uilib/`, and restyle with a `theme` block rather than by
  editing a component.
- Author albedo by eye, then check the swatch sheet before arguing with a
  colour.
- If an albedo is over the ceiling, the thing glows: use `emission`.
- An indicator's off state is a dim drive, not zero.
- Leave `specular` at 0.5.
- `metallic` is 0 unless the surface is bare metal, which in an audio UI it
  almost never is. A dark metal is a coating.
- A dark panel whose relief should read wants a glossier material, not a
  lighter colour.
- Darken the room, not the paint.
- To grey something out, `dim` the subtree; do not fade the paint. `dim`
  turns down diffuse, specular and emission together, so relief survives;
  scaling the colour leaves the sheen at full strength, which at the dark end
  of the palette is a 49% error and reads as barely dimmed.
- If relief looks wrong at an edge, match the slopes: `dome(angle)` against
  a bevel's `elevation / width`.
- Grain goes on curved surfaces; on a flat plate it only changes brightness.
- A waveform is a column series, not a path.
- Ask the engine for geometry rather than recomputing it: a hardcoded font
  metric or resolved size agrees with the tests, which use fixed metrics, and
  is wrong on screen.
