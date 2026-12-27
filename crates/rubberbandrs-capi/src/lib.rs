//! Drop-in `librubberband.so.2` C ABI boundary for `rubberbandrs`.
//!
//! All `unsafe` code in the workspace is strictly isolated in this crate.

use std::ffi::c_int;

#[no_mangle]
pub extern "C" fn rubberband_get_engine_version(_state: *const core::ffi::c_void) -> c_int {
    3
}
