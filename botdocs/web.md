# The web host

`fairlightui-web` draws an `App` into a `<canvas>` with WebGPU, or WebGL2
where the browser has no WebGPU. It is the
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
fat LTO. It is about 12 MB, 3.6 MB gzipped; the bundled fonts are about
2.5 MB of that, Twemoji alone 1.5 MB, and WebGL2 about 0.9 MB gzipped.

## On a page

```js
import init, { openDocument } from "./fairlightui_web.js";
await init();
const view = await openDocument(canvas, files, "swatches/controls.fui");
```

`files` is an object from path to text holding the document and everything
it `use`s, by paths relative to each other; the prelude is built into the
module. It rejects with the rendered diagnostic when the document does not
load, and with a sentence when the browser has neither WebGPU nor WebGL2.
`view.stop()` stops it.

Only `stop` does. A view that is freed or collected keeps drawing: when it
did not, Firefox collected the website's handles about ten seconds after the
page loaded and every demo on it froze, where Chromium happened to keep
them.

The page sizes the canvas in CSS and the host draws it at that size times
`devicePixelRatio`. The host sets the canvas's `aspect-ratio` to the scene's,
so give it a width and leave the height alone; a canvas given both is
letterboxed. It also sets `touch-action: none` and `user-select: none`.

A canvas keeps the context it was first configured with, so to show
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
  executablePath: process.env.HOME + "/.cache/ms-playwright/chromium-1260/chrome-linux64/chrome",
  headless: true,
  args: ["--enable-unsafe-webgpu", "--enable-features=Vulkan", "--use-angle=vulkan", "--ignore-gpu-blocklist"],
});
```

`npm i playwright-core` in a scratch directory, serve `target/web`, and open
pages on `http://localhost`: `navigator.gpu` is only there in a secure
context, which `about:blank` is not. Forward the page's console, since that
is where WebGPU's validation errors go.

Firefox is a different engine in every part that matters here -- its own
JavaScript collector, its own WebGL, and WebGPU off on Linux -- and has found
a bug Chromium did not. `npx playwright-core install firefox` fetches one
into the same cache; on Ubuntu 26.04, which Playwright does not list, prefix
it with `PLAYWRIGHT_HOST_PLATFORM_OVERRIDE=ubuntu24.04-x64`. Headless Firefox
gets no WebGL in a sandbox, so launch it with `headless: false` under
`LIBGL_ALWAYS_SOFTWARE=1 xvfb-run -a`, which draws on WebGL2 over Mesa's
llvmpipe -- the same Mesa that Firefox works around below. Run a demo there
for longer than a glance: what it found happened ten seconds in.

A page that hangs is the wasm spinning. Chromium can say where: a CDP
session's `Debugger.pause` reports the stack, by Rust function names.

This is worth doing for any shader change. Chromium compiles WGSL with Tint,
which is stricter than naga, the compiler every native test uses: the first
run of the web host found `a ^ b * c` without parentheses, which naga takes
and Tint refuses, and with it every pipeline. Native tests cannot catch that.

Run this way, the swatches draw what `fairlightui-view --png` draws on the
same machine, but for the dither: a canvas is dithered and `--png` is not, so
pixels differ by a level either way. Compare a region's mean, or look.

## WebGL2

Where the browser cannot give a WebGPU adapter, the host draws with wgpu's
GL backend on WebGL2 instead: `navigator.gpu` being there is not enough,
since Chromium on Linux has it with no adapter behind it. The console says
which, once per canvas: `fairlightui: BrowserWebGpu on ...` or
`fairlightui: Gl on ...`.

The renderer fits WebGL2 because every device, native ones included, is
asked for WebGL2's limits (`Limits::downlevel_webgl2_defaults`, with the
adapter's real texture sizes): no storage buffers, no compute, four colour
targets, 16 vertex attributes, 15 values between stages, 16 KiB of
uniforms. A change that needs more fails the native tests, and then it is a
decision to stop supporting WebGL2 rather than an accident.

Limits are not all of it. A device's downlevel flags are its adapter's, and
asking for WebGL2's limits takes none of them away, so a native test cannot
see a pipeline that needs one WebGL2 lacks. One got through: the rect
pipeline that writes no emission masks one target and not the others, which
needs `INDEPENDENT_BLEND`, and every page panicked at startup on WebGL2.
`Renderer::with_adapter` now asks the adapter and builds that pipeline only
where it can. A pipeline whose targets differ in blend or write mask wants
the same; run the swatches on WebGL2 after adding one.

Nor is the attribute limit quite 16. Mesa's GL counts `vertex_index` and
`instance_index` as vertex attributes, and Firefox, on Mesa, refuses to link
a program whose count goes over the limit ("Number of attributes exceeds
Mesa's reported max attribute count"). wgpu does not count them, so the rect
instance, which reads both, had 15 attributes, passed every native test, and
panicked every page in Firefox on Linux. It is held to 14 by a compile-time
assertion (`RECT_ATTRIBUTES`), the face's two colours riding as packed
unorms in one.

Nothing on the web can wait for the GPU: a WebGL fence is signalled only once
the page yields, so a wait in a loop spins forever. `wait_for_gpu` panics on
wasm rather than hang, and the swapchain does not wait before configuring
there. One that did hung every page at its first resize.

## Checking a kept frame in the browser

Every host keeps its last frame and draws only what changed (see
`fairlightui-design.md` §3.3c). To check that on a page: drive a swatch
with clicks and hovers, let it settle, screenshot the canvas; then force a
whole redraw and screenshot again, and require the same bytes. A change of
size forces one (`page.setViewportSize` away and back), since it rebuilds
the kept targets. A change of colour scheme does not: it changes instances'
colours, not the globals, so it is drawn in part like any other edit, and a
check that uses it compares a frame with itself. Swatches with an `auto`
demo (`appear`, `carve`) never settle; serve them with it off by rewriting
`files.json` through `page.route`.

This is a smoke test, not the proof. Clicks press and release, which puts
most of what they changed back, and errors in a partial frame's reach show
as a level or two over a specific edit. The native test
`a_retained_frame_redrawn_in_part_is_the_frame_drawn_whole` catches those;
the browser catches the host path, Tint and WebGL2.

To test it, launch Chromium as above but with
`--disable-features=WebGPU --use-angle=vulkan --ignore-gpu-blocklist`. Run
so, every swatch draws as it does on WebGPU and natively, but for the
canvas's outermost row or column of pixels on a few, which differ by under
3% -- where the fitted scene meets the canvas's edge, which GL samples from
the other way up.

## On the website

A `fui-demo` block in the site's markdown is a live demo; see
[the website](website.md#live-demos). The page's demos are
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
