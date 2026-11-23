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

if (canvases.length > 0) {
  if (!navigator.gpu) {
    for (const canvas of canvases) fail(canvas, "This demo needs a browser with WebGPU.");
  } else {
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
}
