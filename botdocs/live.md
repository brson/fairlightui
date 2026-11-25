# Live demos

The toolkit, drawing in this page: the same renderer and the same documents
as the native viewer, compiled to WebAssembly and drawn with WebGPU. Each demo
is a `.fui` document from the repository, and every control in it works.

Where the browser has no WebGPU they draw with WebGL2 instead, which nearly
every browser has; where there is neither, each demo says so.

## The component library

Every component in `uilib/`, and every material and theme role in the
prelude. Drag the sliders, turn the knobs with the wheel or by dragging, and
press the buttons.

```fui-demo
swatches/library.fui
```

## Buttons and switches

```fui-demo
swatches/controls.fui
```

## Motion

One switch flips everything on the sheet, and each section shows a
different thing moving and a different way of moving it. With AUTO on, the
sheet flips itself about every two seconds; turn it off and FLIP does it by
hand.

```fui-demo
swatches/motion.fui
```

## Carving

One shape's outline, and a gap round it, cut out of another's, and
following it as it moves: a knob circling a slab, a thumb cutting its way
along a rail, keys set in moats, a gap that breathes. AUTO stops the clock.

```fui-demo
swatches/carve.fui
```
