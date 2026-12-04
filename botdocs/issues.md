# Issues

Warts in the toolkit and the language: what went wrong, why, and what was
done about it. An entry stays once it is fixed, as the record of why the
rule is what it is.

- [A component's root positioned its instances](#a-components-root-positioned-its-instances) -- fixed

## A component's root positioned its instances

**Status:** fixed. Where an instance sits is now its caller's alone.

### What happened

Building the viewer's browser, three components from `uilib/` were laid out
somewhere other than where their callers put them:

- **`tree_row.fui`**: every line of the tree was drawn on top of the first,
  at the top of the list.
- **`scrollbar.fui`**: each list's scrollbar was at its left edge, under
  the list, rather than beside it on the right.
- **`sash.fui`**: the vertical sash between the browser's two panels was at
  the top of the browser, over its header row, rather than between the
  panels. This one went unnoticed and was committed: there was nothing to
  drag between the panels, and the sash sat over the top 7px of the
  collapse and PICK switches, drawn after them, so it would take clicks
  aimed at them. The tests clicked the centres of controls, which it did not
  cover, and never dragged the split.

In each, the caller wrote the instance into a column or a row with only a
size, `lib_tree_row { h = 16px }`, and the component's top element said
`pin = 0px`.

### Why

An instance takes placement from its caller -- `w`, `h`, `size`, `at`,
`pin`, `margin`, and so on -- and the rule was that these replace what the
component's root says *field by field* (`build::place`). A caller who wrote
only `h` replaced only the height. The root kept its `pin`, which takes a
box out of its parent's flow and places it by insets from the parent's
edges. So the instance was pinned over its caller's column, and every
instance over each other.

`pin = 0px` at the top of a component is natural to write. It is how a
component fills its own scene when its file is opened on its own, which is
how a widget is previewed and how `uilib/`'s snapshot tests open them, and
it looks right there. Nothing about it says that it also decides where the
component sits in every caller.

### Why it was a wart rather than a misuse

- **The component was deciding something only the caller can.** A root's
  `pin` places it against a parent the component never sees. Everything
  else about placement was already the caller's -- the reference says so,
  and an instance refuses `padding` and `finish` because those *are* the
  component's -- but positioning leaked through.
- **The caller could not undo it.** There was no way to say "in the flow"
  on an instance: writing `h` did not clear the `pin`, and the only
  alternatives were other ways of positioning it out of the flow.
- **Nothing said anything.** `--check --complete` was silent, and the
  result looks like a layout bug in the caller.
- **It bit three times in one feature**, by the same hand, after the first
  was understood.

### The fix

An instance never positions itself in its caller. In `Pass::instance`, the
elements at the top of a component are put back in the flow, and their
`place_x`/`place_y` cleared, before the caller's placement is applied. A
root's `pin`, `pin_x`, `at`, `place_x` and `place_y` now only take effect
when the component's file is opened as a document. Sizes still replace field
by field, so a root's `size` stands until the caller gives one.

The caller still positions an instance however it likes: `strip { pin = (0px,
30px, 0px, 0px) }` pins it, as it would pin any element of its own.

Tested by `where_an_instance_sits_is_its_callers_and_never_the_components`
in `crates/fairlightui-lang/tests/components.rs`, and for the browser by
`the_split_is_between_the_two_panels_and_moves_them` in
`crates/fairlightui-view/tests/browser.rs`, which fails under the old rule.

Of every `.fui` file in the repository, only `uilib/sash.fui` and
`uilib/float_switch.fui` had a positioned element at the top of a component
-- the rest are documents' own scenes, which the rule leaves alone. The sash
is now laid out where its callers put it, which fixed the browser.
`float_switch.fui` filled its box with `pin = 0px` and had no size, so once
the `pin` stopped applying it had none. It sizes to its icon now, and
draws exactly as before.

### What is left

- **A component with no size of its own** is now empty when a caller gives
  it none, where before a pinned root quietly filled the caller's parent.
  That is the honest result -- the component never said how big it is --
  and the check pass now says so: an instance in a `row` or `column` whose
  component's top is a `stack` with children, sized by neither the
  component nor the caller, is complained of as an unsized `stack` written
  in the file is. It found the same latent box of no size in the counter
  `tests/components.rs` has used since components were added.

  `uilib/` was gone over for the same thing afterwards, and the rule of
  thumb is: `pin` and `at` for layering and for a position computed from a
  value -- a thumb at `model.slot * 100pct` -- and flow and padding for
  everything else, so a widget with a size of its own sizes to its contents.
  `float_switch.fui` and `tree_row.fui` are in-flow boxes padded around what
  they hold; `panel.fui` lays its body down a column, `pad` in from its
  edges, and is as big as that unless sized, which `cell.fui` builds on; the
  response slider's FAST and SLOW are a row spread to its ends. A panel body
  meant to be clipped short still pins itself, since a body in the column is
  also the least the panel will shrink to.
- **Previewing a widget and using it are still one root.** A component
  whose preview wants something other than what its callers want -- filling
  the preview, say, but sized by its callers -- has no way to say so but
  this rule. If that grows, a `preview` block, or props for the preview,
  would say it explicitly.
