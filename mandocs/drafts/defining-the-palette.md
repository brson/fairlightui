<!--

_Topic_: Defining the Farlight UI colors, materials, and finishes
_Summary_:

_ABTstract_

The FairlightUI PBR UI framework has essential layout,
rendering and encapsulation capabilities but no house style:
no default color palette,
no chosen colors for common semantics like alerts.
It has no design guidelines as exist for Material Design, Fluent Design,
and Apple's Human Interface Guidelines.
Because Fairlight UI has a physically-based renderer with an HDR pipeline,
it needs not just a color palette,
but also palette of physical materials and emissive lights.
I develop an initial PBR/HDR palette for Fairlight UI
taking influence from existing design guidelines.

-->


todo intro


I am eager to start writing applications in this UI toolkit,
but my current library of UI components has been developed in an ad-hoc process
as needed for validating the work.




## A UI palette, but for materials

Fairlight UI doesn't render colors directly.
It uses physically-based rendering,
for every surface taking account color, material, emissiveness,
and the lighting rig to render surfaces with additional detail.
The concept is that we can create nuanced interfaces with shadows,
lights and skeumorphic materials without needing to specify them directly
through rendering primitives.
I expect this to be useful for audio plugins,
where extreme skeumorphism is common,
but also in more traditional UI domains,
where perhaps a more restrained application of PBR will
lend more graphical nuance even if not mimicking real-world materials.

Fairlight UI draws all its surfaces with a _finish_,
composed of three values:

- _albedo_, which can be thought of as the color of the surface
  before light interacts with it.
- _material_, a physically-based description of how light interacts
  with the surface.
  The material's properties include roughness, specularity, metallic,
  and more. 
- _emissive_, the color of light directly emitted by the surface,
  if any.
  Emissive color values can extend beyond #ffffff,
  causing HDR saturation and bloom.

The application itself contains a dynamically
configurable lighting rig that defines the position of the key light
in 3D space above the plane of the pseudo-3D application,
the ambient occlusion configuration, the bloom configuration, and more.

For this work I intend to

- pick a default palette of albedo colors, for both dark and light mode,
- pick a default palette of materials covering a range of light-interaction behaviors,
  such as plastics, metals, lenses.
- pick a default palette of lights in multiple intensity levels.
- assign some of those semantic purposes as for alerts.

This will become the beginning of the design guidelines
for Fairlight UI.




## Surveying the landscape

My main references for designing modern
user interfaces are
[Google's Material Design](https://m3.material.io/),
[Microsoft's Fluent Design](https://fluent2.microsoft.design/),
and [Apple's Human Interface Guidelines](https://developer.apple.com/design/human-interface-guidelines/).

All three have something to say about how to use color in application UIs.
Let's see.




### Material Design

https://m3.material.io/styles/color/system/overview
https://m3.material.io/styles/color/roles
https://m3.material.io/styles/color/static/baseline

They algorithmicly adjust colors for light/dark mode.
They assign certain colors to roles like primary, secondary, tertiary, and error.
Apps have a color scheme that includes a set of colors and their roles,
for light and dark modes.
There is a baseline color scheme.
They have _dynamic_ color schemes that algorithmic adjust to content like photos.

Their baseline color scheme is the equivalent to what I want to develop here.

Material does not define a broad-spectrum general color palette,
only a role-based scheme.

todo screenshots


### Fluent Design

https://fluent2.microsoft.design/color

Three color palettes: neutral, shared, and brand.
Heavy emphasis on brand colors.
Neutral just means the grays.
Shared is a basic palette covering the spectrum.
Brand colors are application specific,
similar to Material's color scheme.

Both Material and Fluent define their color schemes
in terms of a standardized design token (https://www.designtokens.org/).
Tokens are basically variables,
but with a bunch of standardization around their semantics,
how they relate to each other,
and how they fit into the wide variety of UI theming systems across platforms.
It's probably worth reading and deciding if I should take anything from it.

They have a large collection of default color tokens.

https://fluent2.microsoft.design/color-tokens




### Apple HIG

https://developer.apple.com/design/human-interface-guidelines/color

They emphasize inclusive color,
most particularly being careful about making roles distinct for the color-blind,
but also the cultural context of colors
(red has strong negative associations in the west, strong positive associations in China).

They also discuss color spaces at length.
Since Fairlight UI is an HDR toolkit I should probably review and understand this.
Fairlight UI tonemaps RGB colors onto an extended color space during rendering.

Their system color swatch is concise and easy to read.
todo screenshot.

They have a concept of primary, secondary, tertiary, like Material.
macOS defines a single app-specific _accent color_,
but otherwise apps seem to be encouraged to use the system colors.

Two sets of background colors: system and "grouped".

Dark mode/light mode, handpicked I think, not algorithmic.
Also high contrast dark/light mode.

https://developer.apple.com/design/human-interface-guidelines/dark-mode

The numbered system grays _change direction_ depending on dark and light mode.
Starting at a medium gray, they get lighter toward white in light mode,
and darker toward black in dark mode.

They do have role-based colors but they are only described in terms of their UIKit variable names.
They don't show the colors or exampmles of their usage.

Apple actually does talk about materials
because their design language includes translucent layers
that transform the layer beneath.
This includes traditional blending modes, blur, "vibrancy",
and the recent Liquid Glass refractive effect.

https://developer.apple.com/design/human-interface-guidelines/materials

They don't use design tokens.




## Some goals and requirements

FairlightUI's surfaces are drawn with _finishes_
that define the physical interaction with light.

A finish is composed of

- an _albedo_, which itself is either a _color_ or gradient,
- an _emmisive_, a color the components of which
  can be scaled greater than white, producing HDR bloom,
- a _material_, that defines the physical interaction with light,
  the definition of which has many components.

I will focus on defining variables (tokens)
for colors, emmissives, materials, and finishes.
I will define a non-themed _baseline palette_,
and a _theme palette_, defined in terms of the baseline.
Components in FairlightUI have default properties defined by the theme,
and the theme can be overridden globally.
Individual component properties can also be overridden.


## Baseline palette

Baseline colors are in four categories:

- _basic_, static colors independent of light/dark mode.
- _light_, static colors defined for use in light mode.
- _dark_, static colors defined for use in dark mode.
- _dynamic_, the light/dark mode colors, responsive to the global mode.
  Theme's are defined in terms of the dynamic colors.

Black and white will be defined once.
They are independent of dynamic light/dark mode.
These may not actually be #000000 and #ffffff because of
the HDR tone mapping curve.

For each of the color categories I will define
grays and colors, including brown.
I single out brown because I forget about it
and not all the design guidelines I've referenced bother to define it.
Apple's do.
Surely somebody wants brown in their UI.

I will also define set of baseline materials
spanning what the system is capable of.
Keep them subtle and not garish.
I don't have a firm idea of what I actually want here.
Materials are independent of dark/light mode.

Also a set of colored emissives, including white.
at three brightness levels, dim, normal, bright.
Also independent of dark/light mode.

I don't think I want to define finishes in the baseline,
leave those for the theme.


## Theme palette

I don't have a clear idea of what I want here yet,
both because I haven't reviewed the semantic colors
of the reference design guidelines in detail,
and also because the components defined by FairlightUI
currently are basic and don't represent much of what will be needed semantically.

I will define semantic values for

- colors
- finishes, including emmissive finishes

These will be responsive to light/dark mode.




## The test swatches and an editor

- swatches/colors.fui
- swatches/emissives.fui
  - 8 colors plus white at three intensity levels



## My chosen palette and some example controls
