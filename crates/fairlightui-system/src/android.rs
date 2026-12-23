//! Settings' "Font size", which an activity's configuration keeps as
//! `fontScale`: 1.0 by default, 0.85 to 2.0.
//!
//! Asked of Java's `Resources`, which has a change by the time the activity
//! hears of it, rather than of the NDK's `AConfiguration`, which does not
//! keep the scale at all.

use std::ffi::c_void;

use jni::objects::JObject;
use jni::{JavaVM, jni_sig, jni_str};

/// How much larger than designed the reader wants text, as the activity's
/// configuration says, if it can be read.
///
/// # Safety
///
/// `vm` and `activity` are the process's Java VM and a global reference to
/// the activity, alive for the call: what android-activity's
/// `AndroidApp::vm_as_ptr` and `activity_as_ptr` give.
pub unsafe fn text_scale(vm: *mut c_void, activity: *mut c_void) -> Option<f32> {
    // SAFETY: the caller's.
    let vm = unsafe { JavaVM::from_raw(vm.cast()) };
    let read = vm.attach_current_thread(|env| {
        // SAFETY: a global reference, which `JObject` does not delete.
        let activity = unsafe { JObject::from_raw(env, activity.cast()) };
        let resources = env
            .call_method(&activity, jni_str!("getResources"), jni_sig!("()Landroid/content/res/Resources;"), &[])?
            .l()?;
        let config = env
            .call_method(&resources, jni_str!("getConfiguration"), jni_sig!("()Landroid/content/res/Configuration;"), &[])?
            .l()?;
        env.get_field(&config, jni_str!("fontScale"), jni_sig!("F"))?.f()
    });
    read.ok().filter(|k| crate::plausible(*k))
}
