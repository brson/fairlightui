# FairlightUI Botdocs

Documentation maintained by Claude sessions,
published under `botdocs/` on the website.
The hand-written docs are in [mandocs](../mandocs/README.md).

## Learning the toolkit

[Live demos](live.md): the toolkit drawing in your browser.

Read in this order:

1. [A `.fui` primer](fairlightui-language-primer.md) -- the language, from a first document to components
2. [Authoring guide](fairlightui-authoring.md) -- colour, materials, relief, the lighting rig and motion
3. [Writing an app](fairlightui-demos.md) -- the Rust side: hosting a document, controllers, tests, plugin windows

## Reference

- [The `.fui` language](fairlightui-language.md) -- the reference, and why the language is shaped as it is
- [Types, and how strictly a document is checked](types.md) -- every type, what the checker does with them, and the lenient, strict and complete modes, in plain terms
- [Design](fairlightui-design.md) -- the toolkit's architecture and the reasoning behind it
- [Progress](fairlightui-progress.md) -- what works, what does not, and what is next
- [Issues](issues.md) -- warts found in the toolkit and the language, why they happened, and what was done
- [Bibliography](fairlightui-bibliography.md)
- [The document generator](document-generator.md) -- `.fui` documents grown from a seed, for benchmarks and testing the language
- [The core calculus](fairlightui-calculus.md) -- the check pass and the loading modes as a small type theory, and what is tested and what is open
- [The formal model](formal.md) -- the check pass's types in Lean, what is proved of them, and how the Rust is held to it
- [Derivations](plan-derivations.md) -- a proposal and plan: every literal behind a value shown and editable, with a concrete model and its laws
- [Declared types at the boundary](declared-types.md) -- a design note: every prop and slot typed, `int`, and generic selectors by declaration
- [Finishes and materials](finishes-and-materials.md) -- a design note: finishes as a named type, materials as scoped references
- [What a control is, and what a gesture does](control-model.md) -- a design note: `bind`'s inferred kinds, `says`, how SwiftUI, Slint, QML and the web do it, and a shape for interactions not yet supported
- [Real-time channels](rt.md) -- the audio thread and the app: wait-free snapshots, rings and a bell, how a host polls them, and how loom, Miri and ThreadSanitizer check them

## Running and building

- [Running the viewer from an agent session](running-the-viewer.md)
- [Cross-compiling to Windows](windows-cross.md)
- [Running on WSL](wsl-gpu.md)
- [The website](website.md) -- how it is built, and this directory's `nav.md`, the sidebar, and `template.html`
- [The web host](web.md) -- fairlightui in a page, and testing it in a headless browser
- [Android](android.md) -- the Android host, its APK, and the emulator
- [macOS and iOS](apple.md) -- what is checked without a Mac, `just check-apple`, and what CI's Mac runs
- [Continuous integration](ci.md) -- what GitHub Actions runs, and on which platforms
- [A virtual I/O layer](plan-vio.md) -- a plan: every file through one interface, uilib embedded
- [Modules, bcts and datalove](plan-modules.md) -- what of bcts's module system and datalove's to share
- [Unprivileged panels](plan-panels.md) -- a plan: the viewer's panels as an app with nothing an app could not have
- [Text zoom](plan-text-zoom.md) -- a plan: type that grows at the reader's text size, and the boxes that hold it with it, through `text_scale`
- [Releasing](release.md) -- versioning, what publishes, and publishing to crates.io

## Reports and primers

- [HDR, tone mapping, and the three operating systems](hdr-primer.md)
- [An owned UI toolkit](report-custom-ui-toolkit.md)
- [GPU stroking](report-gpu-stroking.md)
- [Icons and emoji](report-icons-and-emoji.md)
- [Physically-based metadata on Slint drawing primitives](report-slint-material-metadata.md)
- [Soft edges](design-soft-edges.md) -- the `edge` profile, concave and S-curve per side, and carving one node out of another: built, and still tried out
- [Text entry](text-entry.md) -- a plan for typing into fields, on the desktop, the web, plugins and Android, and the first slice, built on the desktop
- [A code editor widget](plan-code-editor.md) -- a plan: editing code at scale, for `.fui` in the inspector first, and what a screen of code costs to draw
