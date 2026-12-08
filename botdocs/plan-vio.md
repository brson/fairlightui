# A Virtual I/O Layer

A plan for sending every file fairlightui reads or writes through one
trait-based interface, in a new `fairlightui-vio` crate, with `uilib/` and
the other `.fui` resources embedded in the crates that use them, and a way to
read them off disk instead while working on them. Modelled on datalove's
`datalove-vio` (`crates/datalove-vio` and `botdocs/plan-vio.md` in
brson/datalove), with a view to the two becoming one crate. Written December
2026. An interim form is implemented, described next; the rest of this is the
plan it is a step towards.

## What is implemented

The crate and the packaging, without the module syntax.

- **`crates/fairlightui-vio`**: datalove-vio's `Fs`, `HostFs`, `MemFs` and
  `StaticFs`, with `modified`, `canonicalize`, `StaticFs::from_tables`,
  `MountFs`, and `embed`, which a build script calls to write a table and a
  test calls to hold it to the directory.
- **`uilib/` is the crate `fairlightui-uilib`**, which embeds its `.fui`
  files as `uilib/<name>` and says whether it was built from a checkout:
  `.git` in its parent, and a build for the host's own target.
- **`fairlightui-view` embeds `src/*.fui`** as
  `crates/fairlightui-view/src/<name>`, and opens its sidebar and browser at
  `@res/crates/fairlightui-view/src/`.
- **The language reads everything through a `DynFs`.** `Files` and `Disk`
  are gone. `files::standard()` is the host's files with one mount, `@res`,
  and the prelude is `@res/uilib/prelude.fui` unless `FAIRLIGHTUI_PRELUDE`
  says otherwise. `Bundle` is a `MemFs` with the embedded `@res` beside it.
  `Document::rewrite` writes through the document's filesystem.

The difference from the plan below is that there is one mount, `@res`, laid
out as the repository is, rather than a mount per library. The panels'
`use "../../../uilib/panel.fui"` then resolves among the embedded files as
it does in the checkout, so no `use` changed. `@res` is the checkout when
the crates were built from one, so editing uilib or a panel reloads as
before, and the embedded copies otherwise. `FAIRLIGHTUI_RESOURCES` overrides
both, with a directory or `embedded`. `just test` and CI run the suite as
built, then the language, host, viewer and generator crates again with
`FAIRLIGHTUI_RESOURCES=embedded`; `tests/resources.rs` in the language fails
if a run is not in the mode it was asked for.

What is left of the plan: a document outside the checkout cannot `use` the
controls, having only `../uilib/` to name them by, which is
`plan-modules.md`'s `use uilib/knob`; the swatches and Android's build
script; the viewer's other I/O, scene files, PNGs, fonts. A `..` under `@res`
is passed to the mount, so with a checkout mounted it can climb out of it.

## Why

A fairlightui program needs `uilib/` at run time: every document is written
over `uilib/prelude.fui`, and the controls are `use`d from it. Today it is
found by a path from `CARGO_MANIFEST_DIR`, which holds only in a checkout.
Everything built any other way breaks or works around it:

- An installed `fairlightui-view` cannot open its own sidebar and browser,
  whose documents are found beside the viewer's source and `use`
  `../../../uilib/`.
- The web host is handed every file by the page, as `files.json`, uilib
  included.
- The Android crate's `build.rs` embeds `swatches/` and `uilib/` from above
  its own root, which is why it cannot be published.
- `fairlightui-mobile` does the same with `include_str!`.
- The Windows viewer reads a Linux checkout through `\\wsl.localhost`, or not
  (`windows-cross.md`).
- `fairlightui-lang` reaches its prelude through a symlink added just so cargo
  would package it (`release.md`).

The language already has the beginning of a layer: `files::Files`, with
`Disk` and `Bundle` beside it. It covers documents only, it knows where the
prelude is, and nothing else in the workspace uses it.

## What a document can say today

`use "path.fui" as name` names a file relative to the document. That is the
only way to reach uilib, so the swatches write `use "../uilib/knob.fui"`, the
viewer's panels `use "../../../uilib/panel.fui"`, and a document outside the
checkout cannot reach uilib at all without copying it. 117 such `use`s in 43
files: 16 under `crates/`, 6 swatches, 3 botdocs, and the usage comment at
the top of each of 18 uilib controls.

So embedding cannot be done in the file layer alone. The library needs a name
that is not a place on disk.

## The design in one paragraph

A `fairlightui-vio` crate holds datalove's `Fs` trait, its three
filesystems, and a fourth, `MountFs`. A document names a library file as
`@uilib/knob.fui`; a `MountFs` sends `@uilib/...` to the uilib library and
every other path to the host. Each library is a crate whose root is the
library directory, embedding its files through a generated table into a
`StaticFs`, as `datalove-sys-packages` does. Setting `FAIRLIGHTUI_RESOURCES`
to a checkout, or passing `--resources`, mounts the checkout's directories
with `HostFs` instead, so that edits are seen and reloaded.

## The crate

`crates/fairlightui-vio`, depending on `std` alone. Its trait is datalove's,
method for method, so that consolidating is a change of import:

```rust
pub type DynFs = Arc<dyn Fs>;

pub enum EntryKind { File, Dir, Other }

pub trait Fs: Send + Sync + fmt::Debug + 'static {
    fn current_dir(&self) -> &Path;
    fn kind(&self, path: &Path) -> io::Result<Option<EntryKind>>;
    fn read(&self, path: &Path) -> io::Result<Vec<u8>>;
    fn read_to_string(&self, path: &Path) -> io::Result<String>;
    fn list_dir(&self, path: &Path) -> io::Result<Vec<PathBuf>>;
    fn write(&self, path: &Path, data: &[u8]) -> io::Result<()>;
    fn create_dir_all(&self, path: &Path) -> io::Result<()>;

    // Not in datalove-vio. See "What fairlightui needs beyond datalove's".
    fn modified(&self, path: &Path) -> io::Result<Option<SystemTime>>;
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf>;

    fn is_file(&self, path: &Path) -> bool { ... }
    fn is_dir(&self, path: &Path) -> bool { ... }
}
```

The implementations:

- `HostFs`, over `std::fs`, with its working directory fixed when it is made.
- `StaticFs`, read-only, over a `&'static [(&str, &[u8])]` a build script
  generates. Its `modified` is `None`, so nothing read from it is reloaded.
- `MemFs`, a tree in memory. Replaces `Bundle` for the web host and for tests.
- `MountFs`, new here: a fallback filesystem and a table of `@name` mounts.
  A path whose first component is `@name` goes to that mount, with the rest
  of the path. Anything else goes to the fallback, usually a `HostFs`. Paths
  coming back from a mount, from `list_dir` or `canonicalize`, have the
  `@name` put back on.

Copying datalove-vio's `lib.rs` is the start: it already has `HostFs`,
`MemFs` and `StaticFs` and their tests. The work is `modified`,
`canonicalize` and `MountFs`.

### What fairlightui needs beyond datalove's

`Files` has four methods beyond reading. Three map onto the trait.

- **`modified`**, for reloading a document when any file it was read from is
  saved (`Document::stamp`). Neither datalove-vio nor megaspace-fs has a
  timestamp. Proposed as an addition to both: datalove's REPL would use it
  the same way.
- **`key`**, a file's identity, for spotting cycles and loading a module once
  however it is named. On a host it is `std::fs::canonicalize`. On the others
  it is the lexical normalisation `Bundle` does now, `files::normal`, after
  a check that the file is there. That is a `canonicalize` on the trait.
- **`can_change`** becomes `modified` returning `None` everywhere, and goes.
- **`prelude`** goes: the prelude is `@uilib/prelude.fui`, wherever `@uilib`
  is mounted.

`MountFs` is the "one namespace" in datalove's open questions. Datalove's
`local/` and `sys/` libraries can each be loaded through a filesystem of
their own, since nothing in `sys/` names `local/`. fairlightui's documents
name uilib, so here the two have to share a namespace.

## The namespace

`@` because it cannot start a relative path anyone writes by accident, and
reads as "not here". The mounts:

| Mount | Directory | Embedded by | Used by |
| --- | --- | --- | --- |
| `@uilib` | `uilib/` | `fairlightui-uilib`, a new crate rooted at `uilib/` | every document, for the prelude and the controls |
| `@swatches` | `swatches/` | `fairlightui-swatches`, a new crate rooted at `swatches/` | the Android demo, the mobile app, the web page |
| `@view` | `crates/fairlightui-view/src/` | `fairlightui-view` | the viewer's sidebar and browser |

A relative `use` inside a mounted file stays inside the mount:
`@uilib/knob.fui` using `bar.fui` reads `@uilib/bar.fui`. A `..` that would
climb out of a mount is an error rather than a step onto the host.

The 117 `use`s become `use "@uilib/knob.fui"`, which is a `sd` over the tree
and holds wherever the document is. `compressor.fui`, `tiles.fui` and
`swatches.fui` in `crates/fairlightui-lang/examples/` either move to
`swatches/` or stay where they are, read off disk from the checkout as the
examples are.

### Library crates rooted at the library

`uilib/Cargo.toml` makes `uilib/` a crate, `fairlightui-uilib`, whose
`build.rs` lists its `.fui` files and writes the table, and whose `lib.rs`
is the `StaticFs` and the directory name. Its files are under its own root,
so cargo packages them, and the symlink in `fairlightui-lang` goes. This is
`datalove-sys-packages`'s arrangement, and its `Cargo.toml` says why: a crate
under `crates/` that embeds files above itself cannot be published.

A test in each library crate holds the embedded table equal to the directory,
as datalove's `embedded_matches_tree.rs` does. With `rerun-if-changed` on the
directory they are only unequal through a bug in the build script.

`@view`'s files are the viewer's own and already under its root, so
`fairlightui-view` gets the same `build.rs` and no new crate.

## Embedded by default, the disk in development

`fairlightui_vio`-level code does not know about resources. The default
filesystem is assembled in `fairlightui-lang`, which already owns the
prelude, by one function every host calls:

```rust
/// The host's files, with the libraries at `@name`, from `mounts`.
pub fn standard_fs(mounts: &[Library]) -> io::Result<DynFs>;

/// A library a document can name: `@name`, its embedded files, and where it
/// is in a checkout.
pub struct Library {
    pub name: &'static str,
    pub files: StaticFs,
    pub checkout_dir: &'static str,
}
```

`standard_fs` reads `FAIRLIGHTUI_RESOURCES`. Unset, every mount is its
`StaticFs`. Set to a checkout's root, every mount is a `HostFs` at
`<root>/<checkout_dir>`, so editing a uilib control in the viewer reloads it,
as now. The viewer takes `--resources DIR` for the same thing, and the
justfile's `view` recipes pass the checkout, so the development loop does not
change.

`FAIRLIGHTUI_RESOURCES` replaces `FAIRLIGHTUI_PRELUDE`, which is the special
case of it that exists today. A prelude other than uilib's is a
`--resources` pointing at a tree with a different `uilib/prelude.fui`.

Embedded is the default even in a checkout, and in the tests. The suite then
tests what ships, and the tree-equality tests above make the embedded copy
as good as the disk. The alternative, datalove's `BuildInfo::Local`,
defaulting to the disk whenever the binary was built from a checkout, makes
development need no flag. But then the suite tests a path nobody installing
the crates runs, so I would not.

Writing through a `StaticFs` fails, and says it is embedded. The viewer's
source rewrites (`Document::rewrite`, from the sidebar and the browser) then
fail on a uilib file without `--resources`, with an error saying to pass it.

## Where the handle goes

`Rc<dyn Files>` becomes `DynFs`. `Document::open(path)` and its strict and
complete variants take an `&DynFs` first, or keep their names and call
`standard_fs(&[uilib()])`; which depends on how many callers a host has.
Most are tests (`documents.rs` alone has 129 opens), so the convenience
constructors stay and `open_in` is the one taking a filesystem.

| Site | Today | After |
| --- | --- | --- |
| `fairlightui-lang` `files.rs` | `Files`, `Disk`, `Bundle`, `PRELUDE`, `prelude_path` | `Library`, `standard_fs`; the rest goes |
| `fairlightui-lang` `doc.rs` | `Rc<dyn Files>` throughout; `rewrite` uses `std::fs` | `DynFs` throughout, `rewrite` included |
| `fairlightui-host` `document.rs` | `Disk` by way of `Document::open` | unchanged but for types |
| `fairlightui-view` `panel.rs`, `compressor.rs` | paths from `CARGO_MANIFEST_DIR` | `@view/inspector.fui`, `@view/browser.fui`, and wherever the compressor goes |
| `fairlightui-view` `scenefile.rs` | `.flui` read, written and stamped with `std::fs` | through the filesystem |
| `fairlightui-view` `headless.rs`, `fairlightui-gen` `main.rs` | PNG and generated documents written with `std::fs` | through the filesystem |
| `fairlightui-text` `Font::load` | `std::fs::read` of a path | through the filesystem, given one |
| `fairlightui-web` | a `Bundle` of every file the page sends | a `MountFs` over a `MemFs` of the page's own files, with `@uilib` embedded; `files.json` drops uilib |
| `fairlightui-android` | `build.rs` embeds swatches and uilib from above its root | `build.rs` goes; `@uilib` and `@swatches` from their crates; the crate becomes publishable |
| `fairlightui-mobile` | `include_str!` of `swatches/mobile.fui` | `@swatches/mobile.fui` |
| `fairlightui-gen` `lib.rs` | reads the prelude by `prelude_path` | `@uilib/prelude.fui` |

Left outside, as datalove leaves its native toolchain outside:

- Build scripts.
- Test harnesses: `fairlightui-test`'s snapshots, and the tests that write
  files to watch them reload. The reload tests should move to `MemFs` once
  it has a settable `modified`, as datalove's tempfile tests moved.
- The website builder in `fairlightui-cli`, whose I/O is
  megaspace-pipeliner's.
- The formal tests' oracle binary, which is run, not read.
- The test that regenerates `lighting.rs`'s checked-in tables, and the GPU
  crate's `write_ppm`, a debugging dump.

## Phases

1. **The crate.** `fairlightui-vio`, from datalove-vio's source, plus
   `modified`, `canonicalize` and `MountFs`, with datalove's tests run
   against all four.
2. **The library crates.** `fairlightui-uilib` and `fairlightui-swatches`,
   each with its table, its `StaticFs` and its tree-equality test. The
   symlink in `fairlightui-lang` goes.
3. **The language.** `Files` gives way to `DynFs`; `@name` paths in `use`;
   `standard_fs` and `FAIRLIGHTUI_RESOURCES`. The 117 `use`s are rewritten.
   Every test reads uilib embedded from here on.
4. **The hosts.** The viewer's panels at `@view`, `--resources`, the
   justfile passing it; the web host's `MountFs`; Android and mobile off
   their build-time embedding. `fairlightui-android` loses `publish = false`.
5. **The rest of the I/O.** Scene files, PNGs, generated documents, fonts.

Phases 1 to 3 are one change in practice, since nothing uses the crate until
the language does. Each phase leaves the suite passing.

## Consolidating with datalove

The two crates start identical except for `modified`, `canonicalize` and
`MountFs`, each of which datalove has a use for: `modified` for its REPL's
reloads, `canonicalize` for package identity, `MountFs` for the one
namespace its plan leaves open. The path to one crate is to add those three
to datalove-vio, then publish it, or a successor in the megaspace family,
under a neutral name, and have both depend on it. Until then, a change to
either crate's trait should be made to both.

## Open questions

- **`@` or something else.** Settled in `plan-modules.md`: a library
  module is written as datalove writes one, `use uilib/knob as lib_knob`,
  and the parser hands the filesystem `@uilib/knob.fui`. The `@` form below
  the parser stays as described here.
- **Applications' own libraries.** A host can mount more than uilib, so an
  application could embed its own `.fui` files the same way, through its own
  `build.rs`. A small helper crate, or a function in `fairlightui-uilib`'s
  build script others can call, would save every application writing the
  table generator again.
- **The web module's size.** Embedding uilib adds its text, 36 kB before
  compression, to the wasm. `@swatches` should not go in the web module at
  all: the page sends the documents it shows.
- **Windows.** `@` is a legal file-name character on Windows, so
  `@uilib\knob.fui` must not be taken for a relative path by `HostFs` there.
  `MountFs` sees it first, so this holds as long as no `HostFs` is asked
  directly.
