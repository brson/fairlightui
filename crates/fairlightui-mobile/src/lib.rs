//! A phone-sized test app, for the features the Android host is missing.
//!
//! It shows `swatches/mobile.fui`, a portrait document sized in dp with a
//! section for each of insets, multi-touch, drag scrolling and HDR; the
//! document's header says what each shows. `botdocs/android.md` says how to
//! build and run it. Built for the host this is an empty library, so the
//! suite builds it without an activity to run in.

#[cfg(target_os = "android")]
mod app {
    use std::rc::Rc;

    use fairlightui_android::{AndroidApp, Bundle};
    use fairlightui_host::document::DocumentApp;
    use fairlightui_lang::Document;

    const DOCUMENT: &str = "swatches/mobile.fui";

    #[unsafe(no_mangle)]
    fn android_main(android: AndroidApp) {
        fairlightui_android::logcat();
        let mut bundle = Bundle::new();
        bundle.insert(DOCUMENT, include_str!("../../../swatches/mobile.fui"));
        fairlightui_android::run(android, move || {
            let doc = Document::open_in(Rc::new(bundle), DOCUMENT).unwrap_or_else(|e| panic!("{e}"));
            DocumentApp::new(doc)
        });
    }
}
