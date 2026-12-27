//! Drop-in `librubberband.so.2` C ABI boundary for `rubberbandrs`.
//!
//! All `unsafe` code in the workspace is strictly isolated in this crate.
//! Exports all 31 `rubberband_*` C symbols audited from system `librubberband.so.2`.
//! Every entrypoint guards against null pointers and wraps execution in `catch_unwind`.

#![allow(clippy::missing_safety_doc)]

use core::ffi::{c_double, c_float, c_int, c_uint, c_void};
use core::panic::AssertUnwindSafe;
use std::panic::catch_unwind;
use std::sync::atomic::{AtomicI32, Ordering};

use rubberbandrs_core::{RubberBandStretcher, StretcherOptions};

const MAX_CHANNELS: usize = 64;
const MAX_BLOCK_SAMPLES: usize = 16 * 1024 * 1024;
const MAX_KEY_FRAMES: usize = 1_000_000;

static DEFAULT_DEBUG_LEVEL: AtomicI32 = AtomicI32::new(0);

/// Opaque C handle wrapping `RubberBandStretcher`.
pub struct RubberBandStateHandle {
    inner: RubberBandStretcher,
}

#[inline]
unsafe fn state_ref<'a>(state: *const c_void) -> Option<&'a RubberBandStretcher> {
    if state.is_null() {
        return None;
    }
    Some(&(*(state as *const RubberBandStateHandle)).inner)
}

#[inline]
unsafe fn state_mut<'a>(state: *mut c_void) -> Option<&'a mut RubberBandStretcher> {
    if state.is_null() {
        return None;
    }
    Some(&mut (*(state as *mut RubberBandStateHandle)).inner)
}

// =========================================================================
// 1. Lifecycle & reset (5 symbols)
// =========================================================================

#[no_mangle]
pub extern "C" fn rubberband_new(
    sample_rate: c_uint,
    channels: c_uint,
    options: c_int,
    initial_time_ratio: c_double,
    initial_pitch_scale: c_double,
) -> *mut c_void {
    let result = catch_unwind(|| {
        if sample_rate == 0 || channels == 0 || (channels as usize) > MAX_CHANNELS {
            return core::ptr::null_mut();
        }
        let opts = StretcherOptions::from_bits(options);
        let mut inner = RubberBandStretcher::new(
            sample_rate,
            channels as usize,
            opts,
            initial_time_ratio,
            initial_pitch_scale,
        );
        inner.set_debug_level(DEFAULT_DEBUG_LEVEL.load(Ordering::Relaxed));
        Box::into_raw(Box::new(RubberBandStateHandle { inner })) as *mut c_void
    });
    result.unwrap_or(core::ptr::null_mut())
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_delete(state: *mut c_void) {
    if state.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        drop(Box::from_raw(state as *mut RubberBandStateHandle));
    }));
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_reset(state: *mut c_void) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(st) = state_mut(state) {
            st.reset();
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_get_engine_version(state: *const c_void) -> c_int {
    catch_unwind(AssertUnwindSafe(|| {
        state_ref(state).map_or(2, |st| st.engine_version())
    }))
    .unwrap_or(2)
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_get_channel_count(state: *const c_void) -> c_uint {
    catch_unwind(AssertUnwindSafe(|| {
        state_ref(state).map_or(0, |st| st.channel_count() as c_uint)
    }))
    .unwrap_or(0)
}

// =========================================================================
// 2. Study & real-time processing (9 symbols)
// =========================================================================

#[no_mangle]
pub unsafe extern "C" fn rubberband_study(
    state: *mut c_void,
    input: *const *const c_float,
    samples: c_uint,
    final_block: c_int,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let Some(st) = state_mut(state) else { return };
        let n = samples as usize;
        if n == 0 || n > MAX_BLOCK_SAMPLES || input.is_null() {
            return;
        }
        let ch = st.channel_count().min(MAX_CHANNELS);
        let mut slices: [&[f32]; MAX_CHANNELS] = [&[]; MAX_CHANNELS];
        for (c, slot) in slices.iter_mut().enumerate().take(ch) {
            let ptr = *input.add(c);
            if ptr.is_null() {
                return;
            }
            *slot = core::slice::from_raw_parts(ptr, n);
        }
        st.study(&slices[..ch], n, final_block != 0);
    }));
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_process(
    state: *mut c_void,
    input: *const *const c_float,
    samples: c_uint,
    final_block: c_int,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let Some(st) = state_mut(state) else { return };
        let n = samples as usize;
        if n > MAX_BLOCK_SAMPLES {
            return;
        }
        if n == 0 {
            st.process(&[], 0, final_block != 0);
            return;
        }
        if input.is_null() {
            if final_block != 0 {
                st.process(&[], 0, true);
            }
            return;
        }
        let ch = st.channel_count().min(MAX_CHANNELS);
        let mut slices: [&[f32]; MAX_CHANNELS] = [&[]; MAX_CHANNELS];
        for (c, slot) in slices.iter_mut().enumerate().take(ch) {
            let ptr = *input.add(c);
            if ptr.is_null() {
                return;
            }
            *slot = core::slice::from_raw_parts(ptr, n);
        }
        st.process(&slices[..ch], n, final_block != 0);
    }));
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_available(state: *const c_void) -> c_int {
    catch_unwind(AssertUnwindSafe(|| {
        state_ref(state).map_or(0, |st| st.available())
    }))
    .unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_retrieve(
    state: *const c_void,
    output: *const *mut c_float,
    samples: c_uint,
) -> c_uint {
    // Note: official C API takes `const RubberBandState` for retrieve even though it advances the FIFO.
    catch_unwind(AssertUnwindSafe(|| {
        let Some(st) = state_mut(state as *mut c_void) else {
            return 0;
        };
        let n = samples as usize;
        if n == 0 || n > MAX_BLOCK_SAMPLES || output.is_null() {
            return 0;
        }
        let ch = st.channel_count().min(MAX_CHANNELS);
        let mut slices: [&mut [f32]; MAX_CHANNELS] = core::array::from_fn(|_| &mut [][..]);
        for (c, slot) in slices.iter_mut().enumerate().take(ch) {
            let ptr = *output.add(c);
            if ptr.is_null() {
                return 0;
            }
            *slot = core::slice::from_raw_parts_mut(ptr, n);
        }
        st.retrieve(&mut slices[..ch], n) as c_uint
    }))
    .unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_get_samples_required(state: *const c_void) -> c_uint {
    catch_unwind(AssertUnwindSafe(|| {
        state_ref(state).map_or(0, |st| st.samples_required() as c_uint)
    }))
    .unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_get_latency(state: *const c_void) -> c_uint {
    catch_unwind(AssertUnwindSafe(|| {
        state_ref(state).map_or(0, |st| st.latency() as c_uint)
    }))
    .unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_get_start_delay(state: *const c_void) -> c_uint {
    catch_unwind(AssertUnwindSafe(|| {
        state_ref(state).map_or(0, |st| st.start_delay() as c_uint)
    }))
    .unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_get_preferred_start_pad(state: *const c_void) -> c_uint {
    catch_unwind(AssertUnwindSafe(|| {
        state_ref(state).map_or(0, |st| st.preferred_start_pad() as c_uint)
    }))
    .unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_calculate_stretch(state: *mut c_void) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(st) = state_mut(state) {
            st.calculate_stretch();
        }
    }));
}

// =========================================================================
// 3. Ratio, pitch & map control (10 symbols)
// =========================================================================

#[no_mangle]
pub unsafe extern "C" fn rubberband_set_time_ratio(state: *mut c_void, ratio: c_double) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(st) = state_mut(state) {
            st.set_time_ratio(ratio);
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_get_time_ratio(state: *const c_void) -> c_double {
    catch_unwind(AssertUnwindSafe(|| {
        state_ref(state).map_or(1.0, |st| st.time_ratio())
    }))
    .unwrap_or(1.0)
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_set_pitch_scale(state: *mut c_void, scale: c_double) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(st) = state_mut(state) {
            st.set_pitch_scale(scale);
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_get_pitch_scale(state: *const c_void) -> c_double {
    catch_unwind(AssertUnwindSafe(|| {
        state_ref(state).map_or(1.0, |st| st.pitch_scale())
    }))
    .unwrap_or(1.0)
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_set_formant_scale(state: *mut c_void, scale: c_double) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(st) = state_mut(state) {
            st.set_formant_scale(scale);
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_get_formant_scale(state: *const c_void) -> c_double {
    catch_unwind(AssertUnwindSafe(|| {
        state_ref(state).map_or(0.0, |st| st.formant_scale())
    }))
    .unwrap_or(0.0)
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_set_expected_input_duration(
    state: *mut c_void,
    samples: c_uint,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(st) = state_mut(state) {
            st.set_expected_input_duration(samples as usize);
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_set_max_process_size(state: *mut c_void, samples: c_uint) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(st) = state_mut(state) {
            st.set_max_process_size(samples as usize);
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_get_process_size_limit(state: *const c_void) -> c_uint {
    catch_unwind(AssertUnwindSafe(|| {
        state_ref(state).map_or(0, |st| st.process_size_limit() as c_uint)
    }))
    .unwrap_or(0)
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_set_key_frame_map(
    state: *mut c_void,
    keyframecount: c_uint,
    from: *const c_uint,
    to: *const c_uint,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        let Some(st) = state_mut(state) else { return };
        let count = keyframecount as usize;
        if count == 0 || count > MAX_KEY_FRAMES || from.is_null() || to.is_null() {
            return;
        }
        let from_slice = core::slice::from_raw_parts(from, count);
        let to_slice = core::slice::from_raw_parts(to, count);
        let from_usize: Vec<usize> = from_slice.iter().map(|&v| v as usize).collect();
        let to_usize: Vec<usize> = to_slice.iter().map(|&v| v as usize).collect();
        st.set_key_frame_map(&from_usize, &to_usize);
    }));
}

// =========================================================================
// 4. Quality & DSP options (5 symbols)
// =========================================================================

#[no_mangle]
pub unsafe extern "C" fn rubberband_set_transients_option(state: *mut c_void, options: c_int) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(st) = state_mut(state) {
            st.set_transients_option(options);
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_set_detector_option(state: *mut c_void, options: c_int) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(st) = state_mut(state) {
            st.set_detector_option(options);
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_set_phase_option(state: *mut c_void, options: c_int) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(st) = state_mut(state) {
            st.set_phase_option(options);
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_set_formant_option(state: *mut c_void, options: c_int) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(st) = state_mut(state) {
            st.set_formant_option(options);
        }
    }));
}

#[no_mangle]
pub unsafe extern "C" fn rubberband_set_pitch_option(state: *mut c_void, options: c_int) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(st) = state_mut(state) {
            st.set_pitch_option(options);
        }
    }));
}

// =========================================================================
// 5. Logging / debug (2 symbols)
// =========================================================================

#[no_mangle]
pub unsafe extern "C" fn rubberband_set_debug_level(state: *mut c_void, level: c_int) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(st) = state_mut(state) {
            st.set_debug_level(level);
        }
    }));
}

#[no_mangle]
pub extern "C" fn rubberband_set_default_debug_level(level: c_int) {
    DEFAULT_DEBUG_LEVEL.store(level, Ordering::Relaxed);
}
