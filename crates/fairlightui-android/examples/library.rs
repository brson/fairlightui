//! The swatch library, as an Android app.
//!
//! Every swatch and `uilib/` file is compiled in, so showing another swatch
//! is a change to [`DOCUMENT`]. Built for the host this is an empty library,
//! so the suite builds it without an activity to run in.

#[cfg(target_os = "android")]
mod app {
    use std::rc::Rc;

    use fairlightui_android::{AndroidApp, Bundle};
    use fairlightui_host::document::DocumentApp;
    use fairlightui_lang::Document;

    include!(concat!(env!("OUT_DIR"), "/files.rs"));

    /// The swatch shown.
    const DOCUMENT: &str = "swatches/library.fui";

    #[unsafe(no_mangle)]
    fn android_main(android: AndroidApp) {
        fairlightui_android::logcat();
        let mut bundle = Bundle::new();
        for (path, text) in FILES {
            bundle.insert(path, *text);
        }
        fairlightui_android::run(android, move || {
            let doc = Document::open_in(Rc::new(bundle), DOCUMENT).unwrap_or_else(|e| panic!("{e}"));
            DocumentApp::new(doc)
        });
    }
}
