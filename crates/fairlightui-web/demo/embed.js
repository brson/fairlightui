// Live demos on a page: every `canvas[data-fui-demo]`, opened from the
// bundle its attribute names, a JSON object `{ path, files }`, in the scheme
// `data-fui-scheme` names, or without it the reader's.
//
// The website's generator writes the canvases and the bundles; see
// botdocs/website.md.

import init, { openDocument } from "./fairlightui_web.js";

const canvases = [...document.querySelectorAll("canvas[data-fui-demo]")];

// Kept for the page's life: a view that is collected is freed, and stops.
const views = [];

function fail(canvas, text) {
  const note = document.createElement("pre");
  note.className = "fui-demo-error";
  note.textContent = text;
  canvas.replaceWith(note);
}

// Not gated on `navigator.gpu`: without WebGPU the module draws with WebGL2,
// and says so itself where it has neither.
if (canvases.length > 0) {
  await init();
  for (const canvas of canvases) {
    try {
      const bundle = await (await fetch(canvas.dataset.fuiDemo)).json();
      views.push(await openDocument(canvas, bundle.files, bundle.path, canvas.dataset.fuiScheme));
    } catch (e) {
      fail(canvas, e.message ?? String(e));
    }
  }
}
