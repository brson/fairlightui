# The web host

`fairlightui-web` draws an `App` into a `<canvas>` with WebGPU. It is the
third host, after the viewer's window and the plugin's, and like the plugin
host it is a thin window around `fairlightui-host`'s `Editor`. The crate docs
in `crates/fairlightui-web/src/lib.rs` say how it decides when to draw.

## Trying it

```text
just web-serve
```

builds the module into `target/web` and serves it at
`http://localhost:8000`, with a page that opens any swatch
(`?doc=swatches/library.fui` picks one). `just web` only builds. Both want
`wasm-bindgen` at the version in `Cargo.lock`, and `jq`, which writes
`files.json`, every swatch and `uilib/` file.

The module is built with the `web` profile: release, optimised for size,
fat LTO. It is about 8 MB, 2.7 MB gzipped; the bundled fonts are about
2.5 MB of that, Twemoji alone 1.5 MB.

## On a page

```js
import init, { openDocument } from "./fairlightui_web.js";
await init();
const view = await openDocument(canvas, files, "swatches/controls.fui");
```

`files` is an object from path to text holding the document and everything
it `use`s, by paths relative to each other; the prelude is built into the
module. It rejects with the rendered diagnostic when the document does not
load, and with a sentence when the browser has no WebGPU. `view.free()`
stops it.

The page sizes the canvas in CSS and the host draws it at that size times
`devicePixelRatio`. The host sets the canvas's `aspect-ratio` to the scene's,
so give it a width and leave the height alone; a canvas given both is
letterboxed. It also sets `touch-action: none` and `user-select: none`.

A canvas keeps the WebGPU context it was first configured with, so to show
another document, replace the canvas rather than reopening into it; the demo
page does.

The scheme follows `prefers-color-scheme`, live. It can be fixed instead:
`openDocument`'s fourth argument is `"dark"` or `"light"`, and `start`'s is
`Some(scheme)`. The website's demos are dark, as the site is.

The wheel over a control that takes it is the control's, and the page does
not scroll; anywhere else the page scrolls as usual.

A document from a bundle cannot change, so one that is standing still and
does not read `t` asks for no frames at all.

## Testing in a real browser

A sandbox has no browser of its own, but Playwright's Chromium is in
`~/.cache/ms-playwright`, and headless it has WebGPU on the host's GPU:

```js
import { chromium } from "playwright-core";
const browser = await chromium.launch({
  executablePath: process.env.HOME + "/.cache/ms-playwright/chromium-1255/chrome-linux64/chrome",
  headless: true,
  args: ["--enable-unsafe-webgpu", "--enable-features=Vulkan", "--use-angle=vulkan", "--ignore-gpu-blocklist"],
});
```

`npm i playwright-core` in a scratch directory, serve `target/web`, and open
pages on `http://localhost`: `navigator.gpu` is only there in a secure
context, which `about:blank` is not. Forward the page's console, since that
is where WebGPU's validation errors go.

This is worth doing for any shader change. Chromium compiles WGSL with Tint,
which is stricter than naga, the compiler every native test uses: the first
run of the web host found `a ^ b * c` without parentheses, which naga takes
and Tint refuses, and with it every pipeline. Native tests cannot catch that.

Run this way, the swatches draw pixel for pixel what `fairlightui-view --png`
draws on the same machine.

## On the website

A `fui-demo` block in the site's markdown is a live demo; see
[the website](website.md#user-content-live-demos). The page's demos are
opened by `embed.js`, from `crates/fairlightui-web/demo/`, which `just web`
copies next to the module: every `canvas[data-fui-demo]`, from the bundle its
attribute names, in the scheme `data-fui-scheme` names.

## Not done

- **The dev page's files.** `just web`'s `files.json` is every swatch and
  `uilib/` file, by glob, where the website's bundles are each one
  document's.
- **Loading lazily.** A page with a demo downloads the module as it loads,
  rather than when a demo scrolls into view.
- **HDR.** A float canvas's extended range is gamma-encoded, not the linear
  light the renderer writes, so the web is SDR.
- **Size.** No `wasm-opt`, and the fonts are compiled in rather than fetched.
