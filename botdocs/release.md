# Releasing

The crates of this workspace share `[workspace.package]`'s version and go to
crates.io together. The publishing recipes are copied from datalove, which
went through a first publish of thirty-odd crates; its `botdocs/release.md`
has the longer story.

## What publishes

Everything but four crates, which are `publish = false`:

- `fairlightui-formal-tests`, the differential tests against the Lean model,
  which need the checkout's `formal/`.
- `fairlightui-cli`, the website builder, which reads `mandocs/` and
  `botdocs/` from the checkout.
- `fairlightui-android`, whose build script bundles `swatches/` and `uilib/`
  for its demo from the checkout, and so cannot build from a packaged crate.
  Moving that bundling out of the build script would let it publish.
- `fairlightui-mobile`, a test app.

`fairlightui` itself is an empty crate that holds the name.

## Files outside a crate

A packaged crate has only what is under its own directory, so a crate that
reads the repository's files at build time cannot publish. `uilib/` is a
crate of its own, `fairlightui-uilib`, rooted at the library, so its files
are inside it; `fairlightui-inspector` embeds its own panels from its `src/`. Both
are read through `@res`; see `plan-vio.md`.

Reading a file at run time by a path from `CARGO_MANIFEST_DIR` builds fine
from a packaged crate and then fails when it runs. What is left of that is
the compressor demo, `crates/fairlightui-lang/examples/compressor.fui`, which
`fairlightui-desktop`'s tests and bench read through a fixture of their own
(`tests/common/compressor.rs`), as `fairlightui-inspector`'s tests do.

## The patched wgpu

The workspace's `[patch.crates-io]` takes wgpu from a fork, for a PowerVR
driver; see `android.md`. Patches are not published: a crate from crates.io
builds against crates.io's wgpu 30.

## Bumping the version

The version appears in three places and all three move together:

- `Cargo.toml`, the `version` field of `[workspace.package]`.
- `Cargo.toml`, every entry of the workspace dependency list, which names each
  crate by version as well as by path. Cargo will not publish a dependency
  that has only a path.
- `Cargo.lock`, which a `cargo check --workspace` rewrites.

Commit as `Release fairlightui X.Y.Z` and tag it `vX.Y.Z`, lightweight.
Pre-1.0, so the minor is the breaking position.

## Publishing

- `just publish-check` is `cargo publish --dry-run --workspace --no-verify`.
  Manifests only, and only on a clean tree.
- `just publish` is `cargo publish --workspace` in one shot. Right only when
  every crate is already on crates.io and this is a new version of each.
- `just publish-drip` runs `scripts/publish-drip.py`, which publishes a crate
  at a time and waits out the rate limit. Right for the first publish and for
  resuming a run that stopped part way.

Two things make the drip necessary. Cargo fails the whole run if any crate in
the set is already up at its version, so a resumed publish has to `--exclude`
what is done. And crates.io allows a burst of five new crate names and then
one every ten minutes: the first publish of this workspace's twelve is about
an hour and ten minutes. The script reads the index, excludes what is up,
publishes the rest, and sleeps on a 429. It verifies the whole workspace once
first, building every crate from its packaged tarball, and publishes with
`--no-verify` after. State lives in the registry, so it is safe to interrupt
and re-run.
