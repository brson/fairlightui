# macOS and iOS

What of the Apple platforms can be built, checked and tested without a Mac,
and where each check runs. The development machines are Linux; the only Macs
are GitHub's runners.

| What | Where | How |
|------|-------|-----|
| The Rust, for macOS and iOS | anywhere | `just check-apple` |
| The suite, Metal render tests among them | CI's macOS runner | the `test (macos-latest)` job |
| The viewer opening a window and exiting cleanly | CI's macOS runner | `fairlightui-view`'s shutdown tests, in the same job |
| Everything built and linked for an iPhone | CI's macOS runner | the `ios` job |
| Plugin windows | nowhere yet | see below |
| An iOS host | does not exist | |

## `just check-apple`

`cargo check --workspace --all-targets` for `aarch64-apple-darwin`,
`x86_64-apple-darwin`, `aarch64-apple-ios` and `aarch64-apple-ios-sim`, from
any host, with no Apple SDK. It needs the four targets:

```
rustup target add aarch64-apple-darwin x86_64-apple-darwin aarch64-apple-ios aarch64-apple-ios-sim
```

The Rust needs nothing of Apple's to type-check. What does is the C that build
scripts compile -- blake3's, through `rmx`, and aws-lc's -- which includes the
SDK's libc headers. But a check never links, so nothing reads the objects they
make, and `scripts/apple-check/cc` makes empty ones without compiling
anything. It is given to cc-rs as `TARGET_CC`, which only the cross target
uses; build scripts' own C, compiled for the host, still gets the real
compiler. Three details it has to get right:

- cc-rs tells a compiler's family by preprocessing a file of `#pragma
  message`s and reading which survive. The stub says clang, or cc-rs takes it
  for MSVC and passes it `-Fo` for its output.
- For iOS, cc-rs asks `xcrun` for the SDK unless `SDKROOT` names a directory
  that exists. The recipe makes an empty one under `target/`.
- cc-rs runs the compiler through sccache when rustc is, and sccache refuses a
  compiler it cannot identify. The recipe runs without `RUSTC_WRAPPER`.

So this checks the Rust as a Mac would, `cfg`s and all, and nothing else: not
the C, and not that the frameworks link. Every probe of what the compiler
supports succeeds, which is harmless to a check and would be wrong in a
build. The `ios` CI job is what compiles and links for real.

The plugin-window host is left out of the iOS checks. baseview has no iOS
backend, and a plugin window is a desktop thing.

## Linking from Linux

Not done, and not needed yet. It is possible: everything Apple's a Rust binary
links is a dylib, so the linker needs only `.tbd` stubs -- the install name
and exported symbols of each library -- plus an open-source `ld64` or
`ld64.lld` and an ad-hoc signature. The SDK has the stubs, but its licence
allows it only on Apple hardware; osxcross is built around getting one
anyway. Writing the few hundred stubs this tree's symbols need would avoid it.
A binary linked that way would still need a Mac to run on.

## Plugin windows on macOS

`fairlightui-baseview`'s window tests skip on macOS. They open their windows
on the thread the test runs on, and libtest runs every test on a spawned
thread -- even with `--test-threads=1` -- while AppKit opens windows only on
the main thread. Running them there means making the two test files
`harness = false`, with a `main` that runs each test on the main thread.

The viewer's shutdown tests do not have the problem, because they start the
viewer as a process of its own.

## Keyboard

Command is Control, in every host: winit's super and baseview's meta are
folded into `Modifiers::ctrl`, as the web host folds the browser's meta. So
Command with C copies, and Command with the arrows moves by word, as Control
does elsewhere -- where a Mac would move to the line's ends. Option moves by
word too, which is the Mac's own way.
