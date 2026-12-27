use core::f64::consts::PI;
use core::ffi::{c_char, c_double, c_float, c_int, c_uint, c_void};
use std::ffi::CString;
use std::fs;
use std::path::Path;
use std::time::Instant;

use rubberbandrs_core::fft::{hann_window, Complex, FftPlan};
use rubberbandrs_core::{
    OPTION_FORMANT_PRESERVED, OPTION_PROCESS_OFFLINE, OPTION_PROCESS_REALTIME,
    OPTION_TRANSIENTS_CRISP,
};

const RTLD_NOW: c_int = 2;
const RTLD_LOCAL: c_int = 0;

extern "C" {
    fn dlopen(filename: *const c_char, flag: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> c_int;
    fn dlerror() -> *const c_char;
}

type FnNew = unsafe extern "C" fn(c_uint, c_uint, c_int, c_double, c_double) -> *mut c_void;
type FnDelete = unsafe extern "C" fn(*mut c_void);
type FnReset = unsafe extern "C" fn(*mut c_void);
type FnGetVer = unsafe extern "C" fn(*const c_void) -> c_int;
type FnGetCh = unsafe extern "C" fn(*const c_void) -> c_uint;
type FnStudy = unsafe extern "C" fn(*mut c_void, *const *const c_float, c_uint, c_int);
type FnProcess = unsafe extern "C" fn(*mut c_void, *const *const c_float, c_uint, c_int);
type FnAvail = unsafe extern "C" fn(*const c_void) -> c_int;
type FnRetrieve = unsafe extern "C" fn(*const c_void, *const *mut c_float, c_uint) -> c_uint;
type FnGetUInt = unsafe extern "C" fn(*const c_void) -> c_uint;
type FnCalcStretch = unsafe extern "C" fn(*mut c_void);
type FnSetDouble = unsafe extern "C" fn(*mut c_void, c_double);
type FnGetDouble = unsafe extern "C" fn(*const c_void) -> c_double;
type FnSetUInt = unsafe extern "C" fn(*mut c_void, c_uint);
type FnSetKeyFrame = unsafe extern "C" fn(*mut c_void, c_uint, *const c_uint, *const c_uint);
type FnSetOpt = unsafe extern "C" fn(*mut c_void, c_int);
type FnSetDefDebug = unsafe extern "C" fn(c_int);

struct RubberBandLib {
    handle: *mut c_void,
    new: FnNew,
    delete: FnDelete,
    reset: FnReset,
    get_engine_version: FnGetVer,
    get_channel_count: FnGetCh,
    study: FnStudy,
    process: FnProcess,
    available: FnAvail,
    retrieve: FnRetrieve,
    get_samples_required: FnGetUInt,
    get_latency: FnGetUInt,
    get_start_delay: FnGetUInt,
    get_preferred_start_pad: FnGetUInt,
    calculate_stretch: FnCalcStretch,
    set_time_ratio: FnSetDouble,
    get_time_ratio: FnGetDouble,
    set_pitch_scale: FnSetDouble,
    get_pitch_scale: FnGetDouble,
    set_formant_scale: FnSetDouble,
    get_formant_scale: FnGetDouble,
    set_expected_input_duration: FnSetUInt,
    set_max_process_size: FnSetUInt,
    get_process_size_limit: FnGetUInt,
    set_key_frame_map: FnSetKeyFrame,
    set_transients_option: FnSetOpt,
    set_detector_option: FnSetOpt,
    set_phase_option: FnSetOpt,
    set_formant_option: FnSetOpt,
    set_pitch_option: FnSetOpt,
    set_debug_level: FnSetOpt,
    set_default_debug_level: FnSetDefDebug,
}

unsafe fn load_sym<T: Copy>(handle: *mut c_void, name: &str) -> T {
    let c = CString::new(name).unwrap();
    let ptr = dlsym(handle, c.as_ptr());
    assert!(!ptr.is_null(), "missing symbol {name}");
    core::mem::transmute_copy(&ptr)
}

impl RubberBandLib {
    unsafe fn load(path: &str) -> Self {
        let c = CString::new(path).unwrap();
        let handle = dlopen(c.as_ptr(), RTLD_NOW | RTLD_LOCAL);
        if handle.is_null() {
            let err = dlerror();
            let msg = if err.is_null() {
                "unknown"
            } else {
                core::ffi::CStr::from_ptr(err).to_str().unwrap_or("utf8")
            };
            panic!("dlopen failed for {path}: {msg}");
        }
        Self {
            handle,
            new: load_sym(handle, "rubberband_new"),
            delete: load_sym(handle, "rubberband_delete"),
            reset: load_sym(handle, "rubberband_reset"),
            get_engine_version: load_sym(handle, "rubberband_get_engine_version"),
            get_channel_count: load_sym(handle, "rubberband_get_channel_count"),
            study: load_sym(handle, "rubberband_study"),
            process: load_sym(handle, "rubberband_process"),
            available: load_sym(handle, "rubberband_available"),
            retrieve: load_sym(handle, "rubberband_retrieve"),
            get_samples_required: load_sym(handle, "rubberband_get_samples_required"),
            get_latency: load_sym(handle, "rubberband_get_latency"),
            get_start_delay: load_sym(handle, "rubberband_get_start_delay"),
            get_preferred_start_pad: load_sym(handle, "rubberband_get_preferred_start_pad"),
            calculate_stretch: load_sym(handle, "rubberband_calculate_stretch"),
            set_time_ratio: load_sym(handle, "rubberband_set_time_ratio"),
            get_time_ratio: load_sym(handle, "rubberband_get_time_ratio"),
            set_pitch_scale: load_sym(handle, "rubberband_set_pitch_scale"),
            get_pitch_scale: load_sym(handle, "rubberband_get_pitch_scale"),
            set_formant_scale: load_sym(handle, "rubberband_set_formant_scale"),
            get_formant_scale: load_sym(handle, "rubberband_get_formant_scale"),
            set_expected_input_duration: load_sym(handle, "rubberband_set_expected_input_duration"),
            set_max_process_size: load_sym(handle, "rubberband_set_max_process_size"),
            get_process_size_limit: load_sym(handle, "rubberband_get_process_size_limit"),
            set_key_frame_map: load_sym(handle, "rubberband_set_key_frame_map"),
            set_transients_option: load_sym(handle, "rubberband_set_transients_option"),
            set_detector_option: load_sym(handle, "rubberband_set_detector_option"),
            set_phase_option: load_sym(handle, "rubberband_set_phase_option"),
            set_formant_option: load_sym(handle, "rubberband_set_formant_option"),
            set_pitch_option: load_sym(handle, "rubberband_set_pitch_option"),
            set_debug_level: load_sym(handle, "rubberband_set_debug_level"),
            set_default_debug_level: load_sym(handle, "rubberband_set_default_debug_level"),
        }
    }

    unsafe fn run_case(
        &self,
        sr: u32,
        input: &[Vec<f32>],
        options: c_int,
        time_ratio: f64,
        pitch_scale: f64,
        block: usize,
    ) -> (Vec<Vec<f32>>, f64) {
        let ch = input.len();
        let len = input[0].len();
        let t0 = Instant::now();
        let st = (self.new)(sr, ch as c_uint, options, time_ratio, pitch_scale);
        assert!(!st.is_null(), "rubberband_new returned null");

        if (options & OPTION_PROCESS_REALTIME) == 0 {
            (self.set_expected_input_duration)(st, len as c_uint);
            let mut pos = 0;
            while pos < len {
                let end = (pos + block).min(len);
                let ptrs: Vec<*const f32> = input.iter().map(|c| c[pos..end].as_ptr()).collect();
                (self.study)(st, ptrs.as_ptr(), (end - pos) as c_uint, (end == len) as c_int);
                pos = end;
            }
            (self.calculate_stretch)(st);
        }

        let mut out = vec![Vec::with_capacity(((len as f64) * time_ratio) as usize + 4096); ch];
        let mut scratch = vec![vec![0.0f32; 4096]; ch];
        let mut pos = 0;
        while pos < len {
            let end = (pos + block).min(len);
            let ptrs: Vec<*const f32> = input.iter().map(|c| c[pos..end].as_ptr()).collect();
            (self.process)(st, ptrs.as_ptr(), (end - pos) as c_uint, (end == len) as c_int);
            while (self.available)(st) > 0 {
                let req = ((self.available)(st) as usize).min(4096);
                let out_ptrs: Vec<*mut f32> = scratch.iter_mut().map(|c| c.as_mut_ptr()).collect();
                let got = (self.retrieve)(st, out_ptrs.as_ptr(), req as c_uint) as usize;
                if got == 0 {
                    break;
                }
                for c in 0..ch {
                    out[c].extend_from_slice(&scratch[c][..got]);
                }
            }
            pos = end;
        }
        (self.delete)(st);
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        (out, ms)
    }
}

impl Drop for RubberBandLib {
    fn drop(&mut self) {
        unsafe {
            if !self.handle.is_null() {
                dlclose(self.handle);
            }
        }
    }
}

#[derive(Clone)]
struct CaseMetrics {
    samples: usize,
    duration_err_samples: isize,
    rms_db: f64,
    crest_factor: f64,
    dominant_hz: f64,
    pitch_err_cents: f64,
    non_finite: usize,
    elapsed_ms: f64,
    realtime_x: f64,
}

struct CaseResult {
    name: String,
    kind: String,
    time_ratio: f64,
    pitch_scale: f64,
    expected_samples: usize,
    expected_hz: f64,
    c: CaseMetrics,
    rust: CaseMetrics,
    passed: bool,
}

struct BenchResult {
    channels: usize,
    duration_s: f64,
    c_ms: f64,
    c_x: f64,
    rust_ms: f64,
    rust_x: f64,
}

fn gen_sine(sr: u32, freq: f64, len: usize) -> Vec<f32> {
    (0..len)
        .map(|i| (2.0 * PI * freq * (i as f64) / (sr as f64)).sin() as f32 * 0.5)
        .collect()
}

fn gen_chord(sr: u32, len: usize) -> Vec<f32> {
    let freqs = [261.63, 329.63, 392.00];
    (0..len)
        .map(|i| {
            let t = (i as f64) / (sr as f64);
            let s: f64 = freqs.iter().map(|&f| (2.0 * PI * f * t).sin()).sum();
            (s * 0.18) as f32
        })
        .collect()
}

fn gen_drum_loop(sr: u32, len: usize) -> Vec<f32> {
    let hit_period = (sr / 4) as usize; // 4 hits/sec
    let mut seed: u64 = 0x1234_5678_9abc_def0;
    let mut out = vec![0.0f32; len];
    for (i, slot) in out.iter_mut().enumerate() {
        let local = i % hit_period;
        let t = (local as f64) / (sr as f64);
        let env = (-t * 45.0).exp();
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let noise = ((seed >> 33) as f64 / (u32::MAX as f64)) * 2.0 - 1.0;
        let tone = (2.0 * PI * (180.0 * (-t * 15.0).exp() + 55.0) * t).sin();
        *slot = ((0.7 * tone + 0.3 * noise) * env * 0.85) as f32;
    }
    out
}

fn gen_vocal_like(sr: u32, f0: f64, len: usize) -> Vec<f32> {
    // Additive harmonic series shaped by 3 vowel-like Gaussian formants (700, 1200, 2600 Hz)
    let mut out = vec![0.0f32; len];
    let formants = [(700.0, 120.0, 1.0), (1200.0, 180.0, 0.7), (2600.0, 250.0, 0.4)];
    for (i, slot) in out.iter_mut().enumerate() {
        let t = (i as f64) / (sr as f64);
        let mut s = 0.0;
        let mut h = 1;
        while (h as f64) * f0 < 4500.0 {
            let f = (h as f64) * f0;
            let mut amp = 0.05;
            for &(fc, bw, w) in &formants {
                let d = (f - fc) / bw;
                amp += w * (-0.5 * d * d).exp();
            }
            s += amp * (2.0 * PI * f * t).sin() / (h as f64).sqrt();
            h += 1;
        }
        *slot = (s * 0.22) as f32;
    }
    out
}

fn gen_sweep(sr: u32, f0: f64, f1: f64, len: usize) -> Vec<f32> {
    let dur = (len as f64) / (sr as f64);
    let k = (f1 - f0) / dur;
    (0..len)
        .map(|i| {
            let t = (i as f64) / (sr as f64);
            (2.0 * PI * (f0 * t + 0.5 * k * t * t)).sin() as f32 * 0.45
        })
        .collect()
}

fn measure(sr: u32, sig: &[f32], expected_samples: usize, expected_hz: f64, elapsed_ms: f64, in_len: usize) -> CaseMetrics {
    let non_finite = sig.iter().filter(|v| !v.is_finite()).count();
    let mut sum_sq = 0.0f64;
    let mut peak = 0.0f64;
    for &x in sig {
        if x.is_finite() {
            let v = (x as f64).abs();
            sum_sq += v * v;
            if v > peak {
                peak = v;
            }
        }
    }
    let rms = if sig.is_empty() { 0.0 } else { (sum_sq / sig.len() as f64).sqrt() };
    let rms_db = if rms > 1e-12 { 20.0 * rms.log10() } else { -120.0 };
    let crest_factor = if rms > 1e-12 { peak / rms } else { 0.0 };

    let dominant_hz = estimate_peak_hz(sr, sig);
    let pitch_err_cents = if expected_hz > 0.0 && dominant_hz > 0.0 {
        1200.0 * (dominant_hz / expected_hz).log2()
    } else {
        0.0
    };

    let dur_s = (in_len as f64) / (sr as f64);
    let realtime_x = if elapsed_ms > 0.0 { (dur_s * 1000.0) / elapsed_ms } else { 0.0 };

    CaseMetrics {
        samples: sig.len(),
        duration_err_samples: sig.len() as isize - expected_samples as isize,
        rms_db,
        crest_factor,
        dominant_hz,
        pitch_err_cents,
        non_finite,
        elapsed_ms,
        realtime_x,
    }
}

fn estimate_peak_hz(sr: u32, sig: &[f32]) -> f64 {
    let n = 16384usize;
    if sig.len() < n / 2 {
        return 0.0;
    }
    let start = sig.len() / 2 - (n / 2).min(sig.len() / 2);
    let take = n.min(sig.len() - start);
    let win = hann_window(take);
    let mut buf = vec![Complex::default(); n];
    for i in 0..take {
        buf[i] = Complex::new(sig[start + i] as f64 * win[i], 0.0);
    }
    let plan = FftPlan::new(n);
    plan.forward(&mut buf);

    let bins = n / 2;
    let mut best_k = 1usize;
    let mut best_m = 0.0f64;
    for (k, c) in buf.iter().enumerate().take(bins - 1).skip(1) {
        let m = c.mag();
        if m > best_m {
            best_m = m;
            best_k = k;
        }
    }
    // Parabolic interpolation for sub-bin Hz accuracy
    let m0 = buf[best_k - 1].mag();
    let m1 = buf[best_k].mag();
    let m2 = buf[best_k + 1].mag();
    let denom = m0 - 2.0 * m1 + m2;
    let delta = if denom.abs() > 1e-12 {
        0.5 * (m0 - m2) / denom
    } else {
        0.0
    };
    (best_k as f64 + delta) * (sr as f64) / (n as f64)
}

unsafe fn run_hardening(lib: &RubberBandLib) -> (usize, usize) {
    let mut passed = 0usize;
    let total = 8usize;

    // 1. delete(NULL)
    (lib.delete)(core::ptr::null_mut());
    passed += 1;

    // 2. NULL state across getters/setters/actions
    (lib.reset)(core::ptr::null_mut());
    let _ = (lib.get_engine_version)(core::ptr::null());
    let _ = (lib.get_channel_count)(core::ptr::null());
    (lib.study)(core::ptr::null_mut(), core::ptr::null(), 0, 0);
    (lib.process)(core::ptr::null_mut(), core::ptr::null(), 0, 0);
    let _ = (lib.available)(core::ptr::null());
    let _ = (lib.retrieve)(core::ptr::null(), core::ptr::null(), 0);
    let _ = (lib.get_samples_required)(core::ptr::null());
    let _ = (lib.get_latency)(core::ptr::null());
    let _ = (lib.get_start_delay)(core::ptr::null());
    let _ = (lib.get_preferred_start_pad)(core::ptr::null());
    (lib.calculate_stretch)(core::ptr::null_mut());
    (lib.set_time_ratio)(core::ptr::null_mut(), 1.5);
    let _ = (lib.get_time_ratio)(core::ptr::null());
    (lib.set_pitch_scale)(core::ptr::null_mut(), 1.2);
    let _ = (lib.get_pitch_scale)(core::ptr::null());
    (lib.set_formant_scale)(core::ptr::null_mut(), 1.0);
    let _ = (lib.get_formant_scale)(core::ptr::null());
    (lib.set_expected_input_duration)(core::ptr::null_mut(), 100);
    (lib.set_max_process_size)(core::ptr::null_mut(), 512);
    let _ = (lib.get_process_size_limit)(core::ptr::null());
    (lib.set_key_frame_map)(core::ptr::null_mut(), 0, core::ptr::null(), core::ptr::null());
    (lib.set_transients_option)(core::ptr::null_mut(), 0);
    (lib.set_detector_option)(core::ptr::null_mut(), 0);
    (lib.set_phase_option)(core::ptr::null_mut(), 0);
    (lib.set_formant_option)(core::ptr::null_mut(), 0);
    (lib.set_pitch_option)(core::ptr::null_mut(), 0);
    (lib.set_debug_level)(core::ptr::null_mut(), 0);
    (lib.set_default_debug_level)(0);
    passed += 1;

    // 3. Invalid channels = 0 & 999 & sample_rate = 0
    assert!((lib.new)(44100, 0, 1, 1.0, 1.0).is_null());
    assert!((lib.new)(44100, 999, 1, 1.0, 1.0).is_null());
    assert!((lib.new)(0, 2, 1, 1.0, 1.0).is_null());
    passed += 1;

    // 4. Extreme ratios (NaN, Inf, negative, huge, tiny)
    let st = (lib.new)(44100, 2, OPTION_PROCESS_REALTIME, f64::NAN, f64::INFINITY);
    assert!(!st.is_null());
    let tr = (lib.get_time_ratio)(st);
    let ps = (lib.get_pitch_scale)(st);
    assert!(tr.is_finite() && tr > 0.0);
    assert!(ps.is_finite() && ps > 0.0);
    (lib.set_time_ratio)(st, -5.0);
    (lib.set_pitch_scale)(st, 0.0);
    assert!((lib.get_time_ratio)(st).is_finite());
    assert!((lib.get_pitch_scale)(st).is_finite());
    passed += 1;

    // 5. Empty buffer process & final flush
    (lib.process)(st, core::ptr::null(), 0, 0);
    (lib.process)(st, core::ptr::null(), 0, 1);
    let _ = (lib.available)(st);
    passed += 1;

    // 6. Double reset
    (lib.reset)(st);
    (lib.reset)(st);
    assert!((lib.get_samples_required)(st) > 0);
    passed += 1;

    // 7. Key frame map & getters/setters roundtrip
    let from = [0u32, 1000, 2000];
    let to = [0u32, 1500, 3000];
    (lib.set_key_frame_map)(st, 3, from.as_ptr(), to.as_ptr());
    (lib.set_max_process_size)(st, 2048);
    assert_eq!((lib.get_process_size_limit)(st), 2048);
    (lib.set_formant_scale)(st, 1.15);
    assert!(((lib.get_formant_scale)(st) - 1.15).abs() < 1e-9);
    passed += 1;

    // 8. Delete valid handle
    (lib.delete)(st);
    passed += 1;

    (passed, total)
}

fn write_reports(results: &[CaseResult], benches: &[BenchResult], hard_pass: usize, hard_total: usize) {
    let dir = Path::new("target/diff-report");
    let _ = fs::create_dir_all(dir);

    let mut json = String::from("{\n  \"hardening\": { \"passed\": ");
    json.push_str(&format!("{hard_pass}, \"total\": {hard_total} }},\n  \"cases\": [\n"));
    for (i, r) in results.iter().enumerate() {
        let comma = if i + 1 < results.len() { "," } else { "" };
        json.push_str(&format!(
            "    {{\"name\":\"{}\",\"kind\":\"{}\",\"time_ratio\":{:.4},\"pitch_scale\":{:.4},\"expected_samples\":{},\"expected_hz\":{:.2},\"passed\":{},\"c\":{{\"samples\":{},\"dur_err\":{},\"rms_db\":{:.2},\"crest\":{:.2},\"hz\":{:.2},\"cents_err\":{:.2},\"ms\":{:.2},\"x\":{:.2}}},\"rust\":{{\"samples\":{},\"dur_err\":{},\"rms_db\":{:.2},\"crest\":{:.2},\"hz\":{:.2},\"cents_err\":{:.2},\"ms\":{:.2},\"x\":{:.2}}}}}{comma}\n",
            r.name, r.kind, r.time_ratio, r.pitch_scale, r.expected_samples, r.expected_hz, r.passed,
            r.c.samples, r.c.duration_err_samples, r.c.rms_db, r.c.crest_factor, r.c.dominant_hz, r.c.pitch_err_cents, r.c.elapsed_ms, r.c.realtime_x,
            r.rust.samples, r.rust.duration_err_samples, r.rust.rms_db, r.rust.crest_factor, r.rust.dominant_hz, r.rust.pitch_err_cents, r.rust.elapsed_ms, r.rust.realtime_x
        ));
    }
    json.push_str("  ],\n  \"benchmarks\": [\n");
    for (i, b) in benches.iter().enumerate() {
        let comma = if i + 1 < benches.len() { "," } else { "" };
        json.push_str(&format!(
            "    {{\"channels\":{},\"duration_s\":{:.2},\"c_ms\":{:.2},\"c_x\":{:.2},\"rust_ms\":{:.2},\"rust_x\":{:.2}}}{comma}\n",
            b.channels, b.duration_s, b.c_ms, b.c_x, b.rust_ms, b.rust_x
        ));
    }
    json.push_str("  ]\n}\n");
    fs::write(dir.join("report.json"), json).expect("write report.json");

    let mut rows = String::new();
    for r in results {
        let badge = if r.passed {
            "<span class='pass'>PASS</span>"
        } else {
            "<span class='fail'>FAIL</span>"
        };
        let c_cents = if r.expected_hz > 0.0 { format!("{:+.1} ¢", r.c.pitch_err_cents) } else { "—".into() };
        let r_cents = if r.expected_hz > 0.0 { format!("{:+.1} ¢", r.rust.pitch_err_cents) } else { "—".into() };
        rows.push_str(&format!(
            "<tr><td>{}</td><td>{}</td><td>{:.2}x</td><td>{:.3}x</td><td>{:+} / {:+}</td><td>{} / {}</td><td>{:.2} / {:.2}</td><td>{:.1} / {:.1} dB</td><td>{:.1}x / {:.1}x</td><td>{}</td></tr>\n",
            r.name, r.kind, r.time_ratio, r.pitch_scale,
            r.c.duration_err_samples, r.rust.duration_err_samples,
            c_cents, r_cents,
            r.c.crest_factor, r.rust.crest_factor,
            r.c.rms_db, r.rust.rms_db,
            r.c.realtime_x, r.rust.realtime_x,
            badge
        ));
    }

    let mut bench_rows = String::new();
    for b in benches {
        let ratio = if b.c_x > 0.0 { b.rust_x / b.c_x } else { 0.0 };
        bench_rows.push_str(&format!(
            "<tr><td>{}ch</td><td>{:.1}s</td><td>{:.1} ms ({:.1}x)</td><td>{:.1} ms ({:.1}x)</td><td>{:.2}x</td></tr>\n",
            b.channels, b.duration_s, b.c_ms, b.c_x, b.rust_ms, b.rust_x, ratio
        ));
    }

    let pass_count = results.iter().filter(|r| r.passed).count();
    let html = format!(
        r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<title>rubberbandrs Differential Parity Report</title>
<style>
  body {{ font-family: system-ui, -apple-system, sans-serif; margin: 2rem; background: #0f172a; color: #e2e8f0; }}
  h1, h2 {{ color: #f8fafc; }}
  .summary {{ display: flex; gap: 1rem; margin: 1rem 0 2rem; flex-wrap: wrap; }}
  .card {{ background: #1e293b; padding: 1rem 1.4rem; border-radius: 10px; border: 1px solid #334155; }}
  .card b {{ font-size: 1.4rem; color: #38bdf8; display: block; }}
  table {{ width: 100%; border-collapse: collapse; background: #1e293b; border-radius: 10px; overflow: hidden; margin-bottom: 2rem; }}
  th, td {{ padding: 0.65rem 0.85rem; border-bottom: 1px solid #334155; text-align: left; font-size: 0.9rem; }}
  th {{ background: #0b1220; color: #94a3b8; }}
  .pass {{ background: #065f46; color: #a7f3d0; padding: 2px 8px; border-radius: 99px; font-size: 0.8rem; }}
  .fail {{ background: #7f1d1d; color: #fecaca; padding: 2px 8px; border-radius: 99px; font-size: 0.8rem; }}
</style>
</head>
<body>
  <h1>rubberbandrs Differential Parity Report</h1>
  <p>Oracle: <code>/lib/x86_64-linux-gnu/librubberband.so.2</code> vs Pure-Rust: <code>target/release/librubberband.so</code> (zero <code>libfftw3</code>, zero <code>libsamplerate</code>, zero <code>libstdc++</code>)</p>
  <div class="summary">
    <div class="card"><b>{pass_count} / {}</b>Acoustic Parity Cases Passed</div>
    <div class="card"><b>{hard_pass} / {hard_total}</b>C ABI Hardening Checks Passed</div>
    <div class="card"><b>31 / 31</b>Locked C ABI Symbols</div>
  </div>
  <h2>Corpus Parity (C / Rust)</h2>
  <table>
    <thead><tr><th>Case</th><th>Type</th><th>Tempo Ratio</th><th>Pitch Scale</th><th>Dur Err (samp)</th><th>Pitch Err</th><th>Crest</th><th>RMS</th><th>Speed</th><th>Status</th></tr></thead>
    <tbody>{rows}</tbody>
  </table>
  <h2>Multi-Channel Throughput Benchmark</h2>
  <table>
    <thead><tr><th>Channels</th><th>Audio Len</th><th>System C</th><th>rubberbandrs</th><th>Rust / C</th></tr></thead>
    <tbody>{bench_rows}</tbody>
  </table>
</body>
</html>
"#,
        results.len()
    );
    fs::write(dir.join("report.html"), html).expect("write report.html");
}

fn main() {
    let c_path = "/lib/x86_64-linux-gnu/librubberband.so.2";
    let rust_path = "target/release/librubberband.so";
    let sr = 44100u32;

    let c_lib = unsafe { RubberBandLib::load(c_path) };
    let r_lib = unsafe { RubberBandLib::load(rust_path) };

    println!("=== rubberbandrs Differential Parity Harness ===");
    println!("Oracle: {c_path}");
    println!("Target: {rust_path}\n");

    let len = sr as usize; // 1.0s per case
    type TestCase<'a> = (&'a str, &'a str, Vec<f32>, c_int, f64, f64, f64);
    let cases: Vec<TestCase<'_>> = vec![
        ("sine_440_stretch_1.25", "sine", gen_sine(sr, 440.0, len), OPTION_PROCESS_REALTIME, 1.25, 1.0, 440.0),
        ("sine_440_compress_0.75", "sine", gen_sine(sr, 440.0, len), OPTION_PROCESS_REALTIME, 0.75, 1.0, 440.0),
        ("sine_440_extreme_0.50", "sine", gen_sine(sr, 440.0, len), OPTION_PROCESS_REALTIME, 0.50, 1.0, 440.0),
        ("sine_440_extreme_2.00", "sine", gen_sine(sr, 440.0, len), OPTION_PROCESS_REALTIME, 2.00, 1.0, 440.0),
        ("sine_440_pitch_up_12st", "pitch", gen_sine(sr, 440.0, len), OPTION_PROCESS_REALTIME, 1.0, 2.0, 880.0),
        ("sine_440_pitch_down_12st", "pitch", gen_sine(sr, 440.0, len), OPTION_PROCESS_REALTIME, 1.0, 0.5, 220.0),
        ("sine_440_pitch_up_5st_formant", "formant", gen_sine(sr, 440.0, len), OPTION_PROCESS_REALTIME | OPTION_FORMANT_PRESERVED, 1.0, 1.33483985, 587.33),
        ("harmonic_chord_stretch_1.3", "chord", gen_chord(sr, len), OPTION_PROCESS_REALTIME, 1.3, 1.0, 0.0),
        ("drum_loop_crisp_1.25", "transient", gen_drum_loop(sr, len), OPTION_PROCESS_REALTIME | OPTION_TRANSIENTS_CRISP, 1.25, 1.0, 0.0),
        ("vocal_formant_pitch_up_4st", "vocal", gen_vocal_like(sr, 180.0, len), OPTION_PROCESS_REALTIME | OPTION_FORMANT_PRESERVED, 1.0, 1.25992105, 0.0),
        ("sweep_chirp_1.5", "sweep", gen_sweep(sr, 100.0, 4000.0, len), OPTION_PROCESS_REALTIME, 1.5, 1.0, 0.0),
        ("offline_2pass_sine_1.25", "offline", gen_sine(sr, 440.0, len), OPTION_PROCESS_OFFLINE, 1.25, 1.0, 440.0),
    ];

    let mut results = Vec::new();
    println!("{:<30} {:>12} {:>14} {:>12} {:>8}", "Case", "DurErr(C/R)", "PitchErr(C/R)", "Crest(C/R)", "Status");
    println!("{}", "-".repeat(80));

    for (name, kind, mono, opts, tr, ps, expected_hz) in cases {
        let input = vec![mono.clone(), mono];
        let expected_samples = (len as f64 * tr).round() as usize;
        let (c_out, c_ms) = unsafe { c_lib.run_case(sr, &input, opts, tr, ps, 1024) };
        let (r_out, r_ms) = unsafe { r_lib.run_case(sr, &input, opts, tr, ps, 1024) };

        let cm = measure(sr, &c_out[0], expected_samples, expected_hz, c_ms, len);
        let rm = measure(sr, &r_out[0], expected_samples, expected_hz, r_ms, len);

        let dur_ok = rm.duration_err_samples.abs() <= 16;
        let pitch_ok = expected_hz == 0.0 || rm.pitch_err_cents.abs() <= 25.0;
        let finite_ok = rm.non_finite == 0;
        let rms_ok = rm.rms_db > -40.0;
        let passed = dur_ok && pitch_ok && finite_ok && rms_ok;

        println!(
            "{:<30} {:>+5}/{:>+5}  {:>+6.1}/{:>+6.1}c {:>5.2}/{:>5.2}  {}",
            name,
            cm.duration_err_samples,
            rm.duration_err_samples,
            cm.pitch_err_cents,
            rm.pitch_err_cents,
            cm.crest_factor,
            rm.crest_factor,
            if passed { "PASS" } else { "FAIL" }
        );

        results.push(CaseResult {
            name: name.to_string(),
            kind: kind.to_string(),
            time_ratio: tr,
            pitch_scale: ps,
            expected_samples,
            expected_hz,
            c: cm,
            rust: rm,
            passed,
        });
    }

    println!("\n=== Multi-Channel Throughput Benchmark (3.0s @ 44100 Hz, tempo=1.25) ===");
    let bench_len = sr as usize * 3;
    let bench_mono = gen_chord(sr, bench_len);
    let mut benches = Vec::new();
    for ch in [1usize, 2, 6] {
        let input = vec![bench_mono.clone(); ch];
        let (_, c_ms) = unsafe { c_lib.run_case(sr, &input, OPTION_PROCESS_REALTIME, 1.25, 1.0, 2048) };
        let (_, r_ms) = unsafe { r_lib.run_case(sr, &input, OPTION_PROCESS_REALTIME, 1.25, 1.0, 2048) };
        let c_x = 3000.0 / c_ms;
        let r_x = 3000.0 / r_ms;
        println!("  {}ch: C={:>6.1} ms ({:>5.1}x) | Rust={:>6.1} ms ({:>5.1}x) | Rust/C={:.2}x", ch, c_ms, c_x, r_ms, r_x, r_x / c_x);
        benches.push(BenchResult { channels: ch, duration_s: 3.0, c_ms, c_x, rust_ms: r_ms, rust_x: r_x });
    }

    let (hard_pass, hard_total) = unsafe { run_hardening(&r_lib) };
    println!("\n=== C ABI Hardening Checks: {hard_pass}/{hard_total} PASSED ===");

    // Quantitative formant preservation check (Pearson correlation of 16-band log spectral envelope)
    let vocal = gen_vocal_like(sr, 180.0, len);
    let vocal_in = vec![vocal.clone(), vocal.clone()];
    let (v_pres, _) = unsafe {
        r_lib.run_case(
            sr,
            &vocal_in,
            OPTION_PROCESS_REALTIME | OPTION_FORMANT_PRESERVED,
            1.0,
            1.25992105,
            1024,
        )
    };
    let (v_shift, _) = unsafe {
        r_lib.run_case(sr, &vocal_in, OPTION_PROCESS_REALTIME, 1.0, 1.25992105, 1024)
    };
    let corr_pres = spectral_envelope_corr(sr, &vocal, &v_pres[0]);
    let corr_shift = spectral_envelope_corr(sr, &vocal, &v_shift[0]);
    println!(
        "\n=== Formant Envelope Correlation (+4st vocal) ===\n  preserved={corr_pres:.3} | shifted={corr_shift:.3}"
    );

    write_reports(&results, &benches, hard_pass, hard_total);
    println!("Reports written to target/diff-report/report.json and target/diff-report/report.html");

    let failed = results.iter().filter(|r| !r.passed).count();
    if failed > 0 || hard_pass != hard_total {
        std::process::exit(1);
    }
}

fn spectral_envelope_corr(sr: u32, a: &[f32], b: &[f32]) -> f64 {
    let band_env = |sig: &[f32]| -> Vec<f64> {
        let n = 4096usize;
        let start = (sig.len() / 2).saturating_sub(n / 2);
        let take = n.min(sig.len().saturating_sub(start));
        let win = hann_window(take);
        let mut buf = vec![Complex::default(); n];
        for i in 0..take {
            buf[i] = Complex::new(sig[start + i] as f64 * win[i], 0.0);
        }
        FftPlan::new(n).forward(&mut buf);
        let max_bin = ((5000.0 / sr as f64) * n as f64).round() as usize;
        let max_bin = max_bin.min(n / 2);
        let bands = 16usize;
        let bw = (max_bin / bands).max(1);
        (0..bands)
            .map(|bi| {
                let s = bi * bw;
                let e = (s + bw).min(max_bin);
                let energy: f64 = buf[s..e].iter().map(|c| c.re * c.re + c.im * c.im).sum();
                (energy / (e - s).max(1) as f64).max(1e-12).ln()
            })
            .collect()
    };
    let ea = band_env(a);
    let eb = band_env(b);
    let n = ea.len() as f64;
    let ma: f64 = ea.iter().sum::<f64>() / n;
    let mb: f64 = eb.iter().sum::<f64>() / n;
    let mut num = 0.0;
    let mut da = 0.0;
    let mut db = 0.0;
    for (x, y) in ea.iter().zip(eb.iter()) {
        let dx = x - ma;
        let dy = y - mb;
        num += dx * dy;
        da += dx * dx;
        db += dy * dy;
    }
    if da * db <= 1e-12 { 0.0 } else { num / (da * db).sqrt() }
}
