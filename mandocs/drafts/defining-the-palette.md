<!--

_Topic_: Defining the Farlight UI colors, materials, and finishes
_Summary_:

_ABTstract_

The FairlightUI PBR UI framework has essential layout, rendering and encapsulation capabilities
but no house style.
As a first step toward designing the initial controls
I develop a palette of colors, PBR materials, and HDR lights,
taking influence from Material Design, Fluent Design, and the Apple Human Interface Guidelines.
To reduce the feedback cycle I give the Fairlight UI viewer finish editing mode.

-->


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




## Surveying the landscape



## Some goals and requirements

lightmode/darkmode



## The test swatch and an editor



## My chosen palette and some example controls
