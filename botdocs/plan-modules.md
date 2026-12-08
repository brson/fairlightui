# Modules, bcts and datalove

Whether fairlightui should adopt bcts's module system, and what of datalove's
module logic it could share. A companion to `plan-vio.md`, which needs a
name for uilib that is not a path and left open what it looks like. Written
December 2026, from bcts 0.8.0 and datalove's master. The syntax is
implemented: `use uilib/knob as lib_knob` beside quoted paths, with
`files::LIBRARIES` naming the one library and where it is, and a
did-you-mean over libraries and modules. Nothing of bcts is adopted.

## In short

Not the module system itself, yet: it is the wrong shape for most of what a
fairlightui document does, and taking it means first taking the persistent
salsa database that the progress notes leave for "once something asks".
Do take datalove's vocabulary and syntax for libraries, its loader's
arrangement, and the build script that embeds a library. Then make one
change to bcts, keying an import by space and path rather than by space,
package and module, after which adopting its resolution is a small step
that waits on the database and nothing else.

## What is shared already

`fairlightui-lang` uses bcts for its lexer, its brace matcher, line and
comma splitting, number parsing, diagnostic rendering
(`bct::diagnostic`, `bct::render`) and did-you-mean (`bct::suggest`). It
makes a `bct::Database` per parse and drops it. `diag.rs` says why the rest
is shared: a defect is fixed where both languages get the fix.

## bcts's module system

Three files of `crates/bcts` in brson/datalove, about 760 lines:

- `package2.rs`: a `PackageWorld` of libraries, each an *import space*
  holding packages, each package holding modules by name. All interned.
- `package_resolve2.rs`: an `ImportDemand` is `(space, package, module)`.
  `resolve_package_world` takes the world and every module's demands, looks
  each up, records it resolved or unresolved, and fails on a cycle. A salsa
  tracked function.
- `module_graph.rs`: the modules in dependency order, with interned ids.

In datalove, `require module sys/std/u32 as u32` is the demand
`("sys", "std", "u32")`. The loader in `datalove-datafun-pkg` builds the
world first, every package of every library, through `datalove-vio`, and
then resolution runs over all of it. The two import spaces are `sys`, the
embedded system library, and `local`, the `local/` directory beside a
script.

## fairlightui's modules

`use "board.fui" as board` names a file relative to the document using it.
`doc.rs` loads depth first from the document opened: read the file, parse
it, load what it uses, each file once by its canonical key, a cycle refused
by the stack of files being loaded. The prelude is loaded first and is
special. Then come the things that are the language's own: components and
`defs` written inside a file, definitions told from documents by having no
`scene`, the names a file shares with the components written in it, and a
stamp per file so a host reloads when any of them is saved.

## Why not adopt it now

- **The shape.** A bcts import is exactly three levels, and a library
  is a directory of package directories. uilib is one flat directory of
  controls. A document's own components are files beside it at any depth,
  `examples/nonogram/board.fui` beside `nonogram.fui`, which is not a
  library at all. Datalove's answer, a `local/` library of packages beside a
  script, would make every application lay its components out as packages.
- **Eager against lazy.** bcts resolves over a world already loaded.
  fairlightui discovers what to load by following `use`s from one document,
  which a library can be loaded ahead of but the host's disk cannot.
- **The database.** bcts's world, modules and resolution are interned
  and tracked in a salsa database that lives across compiles. fairlightui's
  lives for one parse. Keeping one across reloads is on the progress list,
  as a matter of scale: the nonogram parses in 0.6 ms of a 1.5 ms frame.
  Adopting the module system first would be that change, made for the
  module system's sake.
- **What it would replace.** fairlightui's lookup is its key map and its
  cycle check, a few dozen lines around `load_module`. The rest of module
  handling is the language's own and stays whatever is adopted.

## What to take

### The vocabulary

Call `@uilib` and its kind *import spaces*, as bcts and datalove do, not
mounts. A *library* is what an import space holds. `plan-vio.md`'s
`MountFs` keeps its name, since it is the filesystem's view of them.

### The syntax

Datalove writes a library module unquoted, space first, no extension:
`require module sys/std/u32 as u32`. For fairlightui, the same for a
library, and a quoted path for a file beside the document:

```
use uilib/knob as lib_knob
use "board.fui" as board
```

This settles `plan-vio.md`'s open question against `@`. The parser tells
the two apart by the quote. The checker knows which spaces exist, so
`use uilbi/knob` is a did-you-mean against the spaces and `use uilib/knbo`
against the space's modules, which a quoted path cannot offer. The 117
rewritten `use`s become `use uilib/knob` rather than `"@uilib/knob.fui"`.
Inside the language a space-qualified `use` is still read through the
filesystem, as `MountFs`'s `@uilib/knob.fui`, so `plan-vio.md` holds as
written below the parser.

`as` stays required, as in datalove. Datalove's `import`, bringing names in
unqualified, has no counterpart and does not need one: a component is used
by its alias.

### The loader's arrangement

`datalove-datafun-pkg`'s `load_library_dir` lists a library through an `Fs`
and decides what in it is a module by a rule applied in one place, so the
embedded library and one on disk are read the same way. fairlightui's
library loader is that with a simpler rule: every `.fui` file in the
directory is a module named by its stem. Written to the same shape, with
`plan-vio.md`'s `Fs`, it is ready to become shared code if the two rules
ever meet.

### The embedding build script

`sys/build.rs` in datalove writes a table of `(path, include_bytes!(...))`
from a directory, and `sys/tests/embedded_matches_tree.rs` holds the table
equal to the directory. `plan-vio.md` needs exactly that for
`fairlightui-uilib` and `fairlightui-swatches`. Rather than a third copy,
the table-writing half belongs beside `StaticFs`, as a function a build
script calls with a directory and a filter. It is the first piece of
`fairlightui-vio` to offer back to datalove, whose own build script would
then shrink to its rider handling.

## The change to bcts that makes adoption cheap

`lookup_import` already joins package and module into one string,
`"{package}/{module}"`, and looks that up in a map from module names to
modules. The three levels exist in the demand and the `Package` type, not
in the lookup. Making an `ImportDemand` `(space, path)`, and a library a map
from path to module, admits datalove's `sys/std/u32` as space `sys` and path
`std/u32` unchanged, and fairlightui's `uilib/knob` as space `uilib` and
path `knob`. Packages remain datalove's, a grouping its loader makes and its
manifests describe.

That is a public shape changing, so a minor release of bcts, 0.9.0, made in
datalove's tree with datalove's callers moved in the same change.

After it, fairlightui adopting bcts's resolution is: keep a salsa database
across reloads, intern loaded modules as `PackageModule`s, hand the demands
of what was loaded to `resolve_package_world`, and drop its own cycle
check. Relative `use`s stay outside it, resolved to files by the
filesystem as now, or go in as a per-document import space if lazy loading
of them is ever added to bcts.

## Something found on the way

`fairlightui-lang`'s manifest takes `rustc-hash` directly so that "an
application embedding the language does not take rustmax's whole tree".
It takes that tree anyway: bcts depends on rustmax, and at 0.0.14 where
the workspace is at 0.0.13, so `Cargo.lock` holds two rustmax versions. A
`rustmax-profile`-free bcts, or a bcts that names the few crates it uses
directly, would make the comment true. Moving the workspace to 0.0.14 at
least makes it one copy.

## Phases

1. **bcts 0.9.0**, in datalove: `(space, path)` demands, datalove moved
   to them. Independent of everything here.
2. **The syntax**, with `plan-vio.md`'s phase 3: `use space/name as alias`
   beside quoted paths, the checker's did-you-mean over spaces and
   modules.
3. **The embedding helper**, with `plan-vio.md`'s phase 2, written into
   `fairlightui-vio` so it can move to the shared crate.
4. **The database across reloads**, when scale asks for it, and with it
   bcts's resolution for import spaces.
