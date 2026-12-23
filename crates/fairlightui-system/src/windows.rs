//! Settings' "Text size", Accessibility, which Windows 10 and later keep as
//! `TextScaleFactor` in `HKCU\Software\Microsoft\Accessibility`: a whole
//! percentage, 100 to 225, and absent until it is first moved.

use std::ffi::c_void;

use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};

pub fn text_scale() -> Option<f32> {
    let key = wide("Software\\Microsoft\\Accessibility");
    let value = wide("TextScaleFactor");
    let mut percent: u32 = 0;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the names are NUL-terminated, and the data is a `u32` whose
    // size is said.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            std::ptr::null_mut(),
            (&raw mut percent).cast::<c_void>(),
            &mut size,
        )
    };
    (status == ERROR_SUCCESS).then(|| percent as f32 / 100.0)
}

/// `s` as Windows takes a name: UTF-16, NUL-terminated.
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
