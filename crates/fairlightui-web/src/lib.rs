//! fairlightui in a web page.
//!
//! The third host, after the viewer's window and the plugin's: an [`App`]
//! drawn into a `<canvas>` by WebGPU, or WebGL2 where there is none, with the page's pointer, wheel and
//! colour scheme as its input. Like the plugin host it is the window around
//! `fairlightui-host`'s [`Editor`](fairlightui_host::Editor), which routes
//! input and builds scenes the same way in all three.
//!
//! A page that shows a document loads this crate's module and calls
//! `openDocument`, giving it the document and every file it uses:
//!
//! ```js
//! import init, { openDocument } from "./fairlightui_web.js";
//! await init();
//! const view = await openDocument(canvas, {
//!   "swatches/controls.fui": "...",
//!   "swatches/parts/fader.fui": "...",
//! }, "swatches/controls.fui");
//! // Or always dark, on a page that is:
//! // await openDocument(canvas, files, path, "dark");
//! // ... and, to stop it:
//! view.stop();
//! ```
//!
//! The files are a [`Bundle`]: paths are relative to each other, and the
//! prelude and uilib, which a document names as `use uilib/button`, are
//! built into the module. An application with an `App` of
//! its own builds its own module and calls `start`, which only a build for
//! the web has.
//!
//! # When it draws
//!
//! As the plugin host does: only when there is something new to show. A frame
//! is an animation frame, asked for when input changed something, while a
//! transition is on its way, or when [`App::next_frame`] says; a frame further
//! off is a timer that then asks for an animation frame. A document read from
//! a bundle cannot change, so one standing still asks for nothing at all.
//!
//! # Everything blocking is off
//!
//! A browser hands out devices only through promises, and a device's work
//! completes only when the page yields, so nothing here waits on the GPU.
//! `fairlightui_gpu::Renderer::measure` and the
//! readback behind `render_to_image` both do, and are not for the web.

pub mod input;
pub mod schedule;

#[cfg(target_arch = "wasm32")]
mod canvas;

#[cfg(target_arch = "wasm32")]
pub use canvas::{Running, start};
pub use fairlightui_host::{App, NextFrame, Notice, Scheme};
pub use fairlightui_lang::Bundle;

#[cfg(target_arch = "wasm32")]
mod js {

    use fairlightui_host::document::DocumentApp;
    use fairlightui_lang::{Bundle, Document};
    use wasm_bindgen::prelude::*;
    use web_sys::HtmlCanvasElement;

    use crate::{Running, Scheme};

    /// A document drawing into a canvas, until it is stopped.
    ///
    /// Not until it is freed: wasm-bindgen frees a handle the page no longer
    /// holds whenever the collector gets to it, and a demo that stopped then
    /// would stop at a moment no one chose. Firefox collected the website's
    /// handles about ten seconds in, and every demo on the page froze.
    #[wasm_bindgen]
    pub struct DocumentView {
        running: Option<Running>,
    }

    #[wasm_bindgen]
    impl DocumentView {
        /// Stop drawing and listening. The canvas keeps the last frame.
        pub fn stop(&mut self) {
            self.running = None;
        }
    }

    /// Freed or collected without being stopped, the document keeps
    /// drawing, for the rest of the page's life.
    impl Drop for DocumentView {
        fn drop(&mut self) {
            if let Some(running) = self.running.take() {
                running.forget();
            }
        }
    }

    /// Open the document at `path` in `files`, an object from each file's
    /// path to its text, and draw it into `canvas`, in `scheme`, `"dark"` or
    /// `"light"`, or when it is not given in the page's
    /// `prefers-color-scheme`.
    ///
    /// Rejects with the diagnostic, rendered, when the document does not
    /// load, and with why when the browser cannot draw it.
    #[wasm_bindgen(js_name = openDocument)]
    pub async fn open_document(
        canvas: HtmlCanvasElement,
        files: js_sys::Object,
        path: String,
        scheme: Option<String>,
    ) -> Result<DocumentView, JsError> {
        let scheme = match scheme.as_deref() {
            None => None,
            Some("dark") => Some(Scheme::Dark),
            Some("light") => Some(Scheme::Light),
            Some(other) => return Err(JsError::new(&format!("`{other}` is not a scheme: \"dark\" or \"light\""))),
        };
        let mut bundle = Bundle::new();
        for entry in js_sys::Object::entries(&files).iter() {
            let entry: js_sys::Array = entry.unchecked_into();
            let path = entry.get(0).as_string().ok_or_else(|| JsError::new("a file's path is not a string"))?;
            let text = entry.get(1).as_string().ok_or_else(|| JsError::new(&format!("{path}: not a string")))?;
            bundle.insert(path, text);
        }
        let doc = Document::open_in(bundle.fs(), &path).map_err(|e| JsError::new(&e))?;
        let running = crate::start(canvas, DocumentApp::new(doc), scheme).await.map_err(|e| JsError::new(&e))?;
        Ok(DocumentView { running: Some(running) })
    }
}
