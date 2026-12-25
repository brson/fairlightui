# Writing a material field a definition does not write: a design note

The element page edits a material by rewriting what its `materials` entry
writes. Until this change a field the entry left to its default had no
control, since the page rewrote text and added none, and
`swatches/materials.fui` wrote all seventeen fields of every material to
get a control for each. The lighting page already wrote a field its block
did not, through `Rig::insert`, an [`Insertion`] and an OVERRIDE HERE that
writes the prelude's value and then waits for the scene. This note says how
the element page does the same for a material, and why it differs.

## What the page shows

Every field has a control: the fifteen numeric sliders, the pattern
switch, the grain switch and a linear grain's angle. One the entry does not
write is at the schema's default (`schema::MATERIAL`), its slider labelled
`default`; the switches show the default chosen. A field the entry writes
as something else than a literal or a word, `roughness = k * 2`, has no
control, as before, and is never written a second time:
`MaterialSource::written` is every field the entry writes, however.

No OVERRIDE HERE: moving the control writes the field. A lighting field's
default is the prelude's, a value with a derivation of its own that the
page shows and can edit where it is; a material field's default is the
schema's, a constant with nothing to show but the number, so there is
nothing to choose between before writing it.

## Where it goes

`explain::insertion` says, from the entry's last field and the record's
span, which `MaterialSource::insert` carries from `How::Material::insert`:

- a line of its own below the last field, at that line's indent, where the
  last field ends its line or only a comment follows it;
- `, name = value` after the last field where something follows it on its
  line, as in a record written on one line;
- `{ name = value }` in place of a record with no field.

The parser now keeps a record's span (`ast.materials`' fourth element),
which only the last case needs. Written at its default, a field is not
written at all: a slider let go where it was taken adds nothing.

## Positions until the scene arrives

The app draws a draft at once but the scene built of it arrives later, and
a drag sends many edits. So the page knows where the field it wrote is:
when an edit comes back to it exactly at the insertion, it reads the
`name = value` it wrote there for the literal's site (`picker::inserted`),
as `regrained` reads a grain it rewrote, and moves the insertion after it
for the next. An edit across the insertion, or another written there,
leaves the page none until a scene says where, as the lighting page's
does. `Site::after` already moved an empty site correctly past an edit
that ends where it is.

## Undo

Nothing new: the edits of a gesture are one history step, so the
insertion and the drag after it are undone together, and the field is gone
again. `SourceEdit` already expressed an insertion, an empty span with
nothing `was`.

## Not done

- A finish naming no material, the prelude's `default`, has no material
  controls; giving it one is a different edit, of the finish.
- A component prop's declared word union is still not read for a word's
  switch list.
- The switches do not say which of them is a default, as the sliders do.
