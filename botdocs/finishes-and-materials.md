# Finishes and materials: a design note

How a finish and a material should be typed and resolved, worked out after
the albedo/gradient fix (`83d0c58`). Some of it is settled and some open.
Step 1 of the order of work is implemented; *Where things stand* describes
the language before it.

## Where things stand

A **finish** is `albedo`, `emission` and `material`. The language writes one
as a record, `{ albedo = #3f3f3f, material = matte_plastic }`, and the
evaluator has a built form, `Value::Finish`, holding a core `Finish`: a
brush, a colour and a `MaterialId`.

Since `83d0c58` a record is made a built finish where it is bound to a name
typed `finish`: a theme role, a palette entry, or a prop the check pass types
`finish`, written so or defaulted to one (`Module::finishes`). So whatever is
typed `finish` answers alike: `.albedo` was a colour, a gradient's first;
`.emission` a colour; `.material` a name; `*` scales its light. A record a
`let` holds is a record until it lands where a finish goes.

A **material** is a name. Every file's `materials { }` block goes into one
table for the scene, prelude first, and a name already there is replaced in
place, keeping its id: that is *retuning*, a document's `matte_plastic`
reaching every finish that names it, the prelude's theme included. Names are
global: any module may name any module's material. They are words, not
bindings, so a `let` of the same name shadows one. `material = "lens"`, a
string, works too.

Three things are wrong with that:

- **A material has no type.** A prop holding one is typed *some word*, so
  `material = m` in a component is refused by a complete load: it could be
  any word. Writing `m: material` means the word `material`.
- **Building a finish needs the table**, to turn a name into an id, which is
  why `83d0c58` threads the table into the evaluator's scope, and why a model
  slot typed `finish` still holds a record: the model cannot build one.
- **A material name means whatever the whole scene says it means.** A
  component naming a material only its host defines works in that host and
  nowhere else, and a component that defines `matte_plastic` retunes it for
  everyone.

## Settled

**A finish is a named type, made from a record by coercion.** This is what
`83d0c58` implements: `{ … } ≲ finish` is a coercion applied where a value is
bound to a name of type `finish`, and only a finish has `*`. Not chosen: a
finish as any record of the right shape, with `*` and absent fields decided
by shape at run time.

**Retuning is dropped.** Nothing checked in uses it; the one test,
`a_document_material_of_a_standard_name_replaces_it`, pins down a fix for a
definition that was silently ignored, and refusing or shadowing meets that
as well. A document wanting another plastic defines its own material and
overrides the theme roles that should wear it.

**A material is a reference to a definition, resolved in scope.**

- Each `materials { }` entry is a binding, like a palette entry, to a
  reference value. The prelude's are beneath every file; a file's own shadow
  them in that file. A component sees its own and the prelude's, not its
  host's.
- `material = lens` reads a binding. An unknown material is an unbound name,
  an error, rather than a warning that it might be wrong.
- A material is a value and passes as one: `chip { m = lens }` resolves `lens`
  in the caller's scope, and the component gets the reference, so a parent
  may hand a component a material the component cannot name.
- The check pass has a type `material`. A prop is typed `material` by its
  default or by writing `m: material`, and a finish's `material` field takes
  it definitely.
- Internally there is still one table, an entry per definition, and the
  reference is its id. Two files may each define `plastic`; they are two
  entries. The 256 limit counts definitions in the document and its
  components, as now.
- A finish's `material` field holds the reference, so building a finish needs
  no table, and the table leaves the evaluator's scope again. `.material`
  returns the reference.

## What goes away

- The material table in `Env` (`set_materials`), added in `83d0c58`.
- The merged-table override rule, and the "two files cannot share a material
  name" error, in `Document::prepare`.
- `unknown_material`, the *only some words* rule for `Material` positions in
  `could_be`, and `props::no_material`.
- `material = "name"`, a string, which cannot carry a scope.

## Open

1. **A material's name.** Done: a material answers `.name`, and the two
   swatch lists are `[default, matte_plastic, …]` labelled with `m.name`.
   The name is the table's, so the evaluator's scope keeps the table for it.
2. **Model slots typed `finish`.** Settled: slots are plain data, so a slot
   may not be typed `finish` or `material` (`check::slot_type`). A record in
   one is a record, made a finish where it lands in one, as a `let`'s is.
   An editor keeps all but the material in a record slot typed
   `{ albedo: albedo, emission: colour }`; the type names `gradient` and
   `albedo` were added so a slot can take either kind of albedo.
3. **A `let` typed `finish`.** A `let` takes no annotation, so a record a
   `let` holds cannot be scaled until it is passed somewhere typed `finish`.
   `let t: finish = { … }` would be the coercion's third place.
4. **A gradient through `.albedo`.** Settled: a finish's `.albedo` is typed
   `albedo`, `colour | gradient`, and answers what was written, so a
   gradient passes whole into another finish. `*` scales an albedo, a
   gradient stop by stop, so `face.albedo * 1.4` works whichever it is. An
   albedo is not a colour, so it is no gradient's stop. It used to be flattened to its
   first colour.
5. **A slot holding a material.** Settled, for now, by evaluation order: a
   slot's initial value is evaluated with nothing bound, so `model { m = lens }`
   holds the word `lens`, which is no material. A slot cannot hold one.

## Order of work

1. The `material` type and reference values: binding definitions, resolving
   names in scope, the check pass's rules, dropping retuning and strings,
   `m.name`. Updates `prelude.rs`'s retuning test and the two swatch lists.
2. Decide 2 and 3, then the slot and `let` coercions.

The table stays in `Env`, for `.name`; building a finish no longer reads a
name, but still reads the table, for a metal's albedo check.

## Decided while implementing step 1

- **A component written inside a document sees the document's materials,**
  as it sees what the document can `use`. One in a file of its own sees its
  own and the prelude's.
- **A file's own `default` shadows the prelude's by name,** but a finish that
  names no material is the table's entry 0, the prelude's `default`.
- **An unknown material is reported once per finish,** at the finish, where
  the reader reports it, and not again at its field.
- **An unknown material is a warning, not the error *Settled* asks for**: the
  finish is shaded as though it named none, so the rest of the scene still
  shows, and a strict load refuses it as it refuses any repair. So
  `unknown_material` and `props::no_material` stayed, saying a name has no
  binding in scope rather than no entry in the table.

Each step leaves the suite passing on its own.
