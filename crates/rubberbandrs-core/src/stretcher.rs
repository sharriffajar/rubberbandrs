//! Pure-Rust STFT phase vocoder stretcher implementing the full `librubberband`
//! processing model (real-time streaming & 2-pass offline study/process).
//!
//! Hot-path methods (`process`, `retrieve`, `study`) perform zero heap allocations
//! once the stretcher is constructed.

use core::f64::consts::PI;

use crate::fft::{blackman_harris_window, hann_window, wrap_pi, Complex, RealFftPlan};
use crate::options::{
    DetectorMode, FormantMode, PhaseMode, PitchMode, ProcessMode, StretcherOptions, TransientsMode,
    WindowMode,
};
use crate::resampler::{ChannelResampler, SincTable};

/// Simple pre-allocated power-of-two ring buffer for `f32` audio samples.
#[derive(Debug, Clone)]
struct SampleFifo {
    buf: Vec<f32>,
    mask: usize,
    head: usize,
    tail: usize,
    len: usize,
}

impl SampleFifo {
    fn new(capacity: usize) -> Self {
        let cap = capacity.max(1024).next_power_of_two();
        Self {
            buf: vec![0.0; cap],
            mask: cap - 1,
            head: 0,
            tail: 0,
            len: 0,
        }
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.head = 0;
        self.tail = 0;
        self.len = 0;
    }

    #[inline]
    fn len(&self) -> usize {
        self.len
    }

    #[inline]
    fn push(&mut self, sample: f32) {
        if self.len == self.buf.len() {
            self.head = (self.head + 1) & self.mask;
            self.len -= 1;
        }
        self.buf[self.tail] = sample;
        self.tail = (self.tail + 1) & self.mask;
        self.len += 1;
    }

    #[inline]
    fn peek(&self, offset: usize) -> f32 {
        self.buf[(self.head + offset) & self.mask]
    }

    #[inline]
    fn pop(&mut self) -> Option<f32> {
        if self.len == 0 {
            return None;
        }
        let v = self.buf[self.head];
        self.head = (self.head + 1) & self.mask;
        self.len -= 1;
        Some(v)
    }

    #[inline]
    fn discard(&mut self, count: usize) {
        let actual = count.min(self.len);
        self.head = (self.head + actual) & self.mask;
        self.len -= actual;
    }

    fn ensure_capacity(&mut self, min_additional: usize) {
        let needed = self.len.saturating_add(min_additional);
        if needed <= self.buf.len() {
            return;
        }
        let new_cap = needed.next_power_of_two();
        let mut new_buf = vec![0.0f32; new_cap];
        for (i, slot) in new_buf.iter_mut().take(self.len).enumerate() {
            *slot = self.buf[(self.head + i) & self.mask];
        }
        self.buf = new_buf;
        self.mask = new_cap - 1;
        self.head = 0;
        self.tail = self.len;
    }
}

/// Per-channel DSP state with all scratch buffers pre-allocated.
#[derive(Debug, Clone)]
struct ChannelState {
    in_fifo: SampleFifo,
    out_fifo: SampleFifo,
    ola_buf: Vec<f64>,
    ola_norm: Vec<f64>,
    ola_pos: usize,
    prev_phase: Vec<f64>,
    prev_mag: Vec<f64>,
    synth_phase: Vec<f64>,
    ana_mag: Vec<f64>,
    ana_phase: Vec<f64>,
    out_mag: Vec<f64>,
    out_phase: Vec<f64>,
    env_orig: Vec<f64>,
    fft_buf: Vec<Complex>,
    time_buf: Vec<f64>,
    rfft_scratch: Vec<Complex>,
    cep_spec: Vec<Complex>,
    cep_time: Vec<f64>,
    peaks: Vec<usize>,
    resampler: ChannelResampler,
    prev_flux: f64,
    frames_since_onset: usize,
}

impl ChannelState {
    fn new(fft_size: usize, out_cap: usize) -> Self {
        let bins = fft_size / 2 + 1;
        Self {
            in_fifo: SampleFifo::new(fft_size * 16),
            out_fifo: SampleFifo::new(out_cap.max(fft_size * 32)),
            ola_buf: vec![0.0; fft_size * 2],
            ola_norm: vec![0.0; fft_size * 2],
            ola_pos: 0,
            prev_phase: vec![0.0; bins],
            prev_mag: vec![0.0; bins],
            synth_phase: vec![0.0; bins],
            ana_mag: vec![0.0; bins],
            ana_phase: vec![0.0; bins],
            out_mag: vec![0.0; bins],
            out_phase: vec![0.0; bins],
            env_orig: vec![0.0; bins],
            fft_buf: vec![Complex::default(); bins],
            time_buf: vec![0.0; fft_size],
            rfft_scratch: vec![Complex::default(); fft_size / 2],
            cep_spec: vec![Complex::default(); bins],
            cep_time: vec![0.0; fft_size],
            peaks: Vec::with_capacity(bins / 2),
            resampler: ChannelResampler::new(fft_size * 8),
            prev_flux: 0.0,
            frames_since_onset: 100,
        }
    }

    fn reset(&mut self) {
        self.in_fifo.reset();
        self.out_fifo.reset();
        self.ola_buf.fill(0.0);
        self.ola_norm.fill(0.0);
        self.ola_pos = 0;
        self.prev_phase.fill(0.0);
        self.prev_mag.fill(0.0);
        self.synth_phase.fill(0.0);
        self.ana_mag.fill(0.0);
        self.ana_phase.fill(0.0);
        self.out_mag.fill(0.0);
        self.out_phase.fill(0.0);
        self.env_orig.fill(0.0);
        self.fft_buf.fill(Complex::default());
        self.time_buf.fill(0.0);
        self.rfft_scratch.fill(Complex::default());
        self.cep_spec.fill(Complex::default());
        self.cep_time.fill(0.0);
        self.peaks.clear();
        self.resampler.reset();
        self.prev_flux = 0.0;
        self.frames_since_onset = 100;
    }
}

/// Pure-Rust audio time-stretcher and pitch-shifter matching `RubberBandStretcher`.
#[derive(Debug, Clone)]
pub struct RubberBandStretcher {
    sample_rate: u32,
    channels: usize,
    options: StretcherOptions,
    time_ratio: f64,
    pitch_scale: f64,
    formant_scale: f64,
    expected_input_duration: usize,
    max_process_size: usize,
    debug_level: i32,
    key_frame_map: Vec<(usize, usize)>,

    fft_size: usize,
    syn_hop: usize,
    rfft: RealFftPlan,
    window: Vec<f64>,
    window_sum_norm: f64,
    sinc_table: SincTable,
    state: Vec<ChannelState>,

    // Frame progression / accounting
    ana_hop_frac: f64,
    total_input_samples: u64,
    total_output_emitted: u64,
    finished: bool,
    first_frame: bool,

    // Offline study statistics & onset map (used in pass 2)
    studied_samples: u64,
    studied_onsets: u64,
    study_onset_positions: Vec<u64>,
    study_onset_cursor: usize,
    stretch_calculated: bool,
}

impl RubberBandStretcher {
    /// Creates a new stretcher matching `rubberband_new`.
    pub fn new(
        sample_rate: u32,
        channels: usize,
        options: StretcherOptions,
        initial_time_ratio: f64,
        initial_pitch_scale: f64,
    ) -> Self {
        let sr = sample_rate.max(1);
        let ch = channels.max(1);

        let fft_size = match (options.engine, options.window) {
            (_, WindowMode::Short) => 1024,
            (_, WindowMode::Long) => 4096,
            (crate::options::EngineMode::Finer, WindowMode::Standard) => 4096,
            (crate::options::EngineMode::Faster, WindowMode::Standard) => 2048,
        };
        let syn_hop = fft_size / 4; // 75% overlap for smooth phase vocoder OLA

        let window = match options.pitch {
            PitchMode::HighQuality => blackman_harris_window(fft_size),
            _ => hann_window(fft_size),
        };
        // Precompute exact overlap-add normalization for Hann/BH at 75% overlap
        let mut sq_sum = 0.0;
        for (i, &w) in window.iter().enumerate() {
            if i % syn_hop == 0 {
                sq_sum += w * w;
            }
        }
        // Better average over one hop period
        let mut avg = 0.0;
        for offset in 0..syn_hop {
            let mut s = 0.0;
            let mut idx = offset;
            while idx < fft_size {
                s += window[idx] * window[idx];
                idx += syn_hop;
            }
            avg += s;
        }
        avg /= syn_hop as f64;
        let window_sum_norm = if avg > 1e-9 { avg } else { sq_sum.max(1e-9) };

        let time_ratio = sanitize_ratio(initial_time_ratio);
        let pitch_scale = sanitize_ratio(initial_pitch_scale);
        let out_cap = ((fft_size as f64 * time_ratio.max(4.0)) as usize).max(65536);

        let mut state = Vec::with_capacity(ch);
        for _ in 0..ch {
            state.push(ChannelState::new(fft_size, out_cap));
        }

        Self {
            sample_rate: sr,
            channels: ch,
            options,
            time_ratio,
            pitch_scale,
            formant_scale: 0.0,
            expected_input_duration: 0,
            max_process_size: 8192,
            debug_level: 0,
            key_frame_map: Vec::new(),
            fft_size,
            syn_hop,
            rfft: RealFftPlan::new(fft_size),
            window,
            window_sum_norm,
            sinc_table: SincTable::new(0.92),
            state,
            ana_hop_frac: 0.0,
            total_input_samples: 0,
            total_output_emitted: 0,
            finished: false,
            first_frame: true,
            studied_samples: 0,
            studied_onsets: 0,
            study_onset_positions: Vec::new(),
            study_onset_cursor: 0,
            stretch_calculated: false,
        }
    }

    pub fn reset(&mut self) {
        for ch in &mut self.state {
            ch.reset();
        }
        self.ana_hop_frac = 0.0;
        self.total_input_samples = 0;
        self.total_output_emitted = 0;
        self.finished = false;
        self.first_frame = true;
        self.studied_samples = 0;
        self.studied_onsets = 0;
        self.study_onset_positions.clear();
        self.study_onset_cursor = 0;
        self.stretch_calculated = false;
    }

    #[inline]
    pub fn engine_version(&self) -> i32 {
        self.options.engine_version()
    }

    #[inline]
    pub fn channel_count(&self) -> usize {
        self.channels
    }

    #[inline]
    pub fn set_time_ratio(&mut self, ratio: f64) {
        self.time_ratio = sanitize_ratio(ratio);
    }

    #[inline]
    pub fn time_ratio(&self) -> f64 {
        self.time_ratio
    }

    #[inline]
    pub fn set_pitch_scale(&mut self, scale: f64) {
        self.pitch_scale = sanitize_ratio(scale);
    }

    #[inline]
    pub fn pitch_scale(&self) -> f64 {
        self.pitch_scale
    }

    #[inline]
    pub fn set_formant_scale(&mut self, scale: f64) {
        if scale.is_finite() && scale >= 0.0 {
            self.formant_scale = scale;
        }
    }

    #[inline]
    pub fn formant_scale(&self) -> f64 {
        self.formant_scale
    }

    #[inline]
    pub fn set_expected_input_duration(&mut self, samples: usize) {
        self.expected_input_duration = samples;
    }

    #[inline]
    pub fn set_max_process_size(&mut self, samples: usize) {
        if samples > 0 {
            self.max_process_size = samples;
        }
    }

    #[inline]
    pub fn process_size_limit(&self) -> usize {
        self.max_process_size
    }

    pub fn set_key_frame_map(&mut self, from: &[usize], to: &[usize]) {
        self.key_frame_map.clear();
        let n = from.len().min(to.len());
        self.key_frame_map.reserve(n);
        for i in 0..n {
            self.key_frame_map.push((from[i], to[i]));
        }
        self.key_frame_map.sort_by_key(|pair| pair.0);
    }

    #[inline]
    pub fn set_transients_option(&mut self, bits: i32) {
        self.options.transients = TransientsMode::from_options(bits);
    }

    #[inline]
    pub fn set_detector_option(&mut self, bits: i32) {
        self.options.detector = DetectorMode::from_options(bits);
    }

    #[inline]
    pub fn set_phase_option(&mut self, bits: i32) {
        self.options.phase = PhaseMode::from_options(bits);
    }

    #[inline]
    pub fn set_formant_option(&mut self, bits: i32) {
        self.options.formant = FormantMode::from_options(bits);
    }

    #[inline]
    pub fn set_pitch_option(&mut self, bits: i32) {
        self.options.pitch = PitchMode::from_options(bits);
    }

    #[inline]
    pub fn set_debug_level(&mut self, level: i32) {
        self.debug_level = level;
    }

    #[inline]
    pub fn samples_required(&self) -> usize {
        if self.finished {
            return 0;
        }
        let have = self.state[0].in_fifo.len();
        self.fft_size.saturating_sub(have)
    }

    #[inline]
    pub fn latency(&self) -> usize {
        self.fft_size / 2
    }

    #[inline]
    pub fn start_delay(&self) -> usize {
        self.fft_size / 2
    }

    #[inline]
    pub fn preferred_start_pad(&self) -> usize {
        self.fft_size / 2
    }

    pub fn calculate_stretch(&mut self) {
        self.stretch_calculated = true;
    }

    /// Pass 1 (offline): analyze input energy/onsets without emitting audio.
    /// Records onset sample positions so pass 2 (`process`) places phase resets crisply.
    pub fn study(&mut self, input: &[&[f32]], samples: usize, _final_block: bool) {
        if samples == 0 || input.is_empty() {
            return;
        }
        let ch_count = input.len().min(self.channels);
        let base_sample = self.studied_samples;
        self.studied_samples = self.studied_samples.saturating_add(samples as u64);

        // Energy-delta onset detector building the pass-1 onset map
        let mut prev_e = 0.0f64;
        let hop = self.syn_hop.max(1);
        let mut pos = 0usize;
        while pos < samples {
            let end = (pos + hop).min(samples);
            let mut e = 0.0f64;
            for ch in &input[..ch_count] {
                let s_end = end.min(ch.len());
                if pos < s_end {
                    for &x in &ch[pos..s_end] {
                        let v = x as f64;
                        e += v * v;
                    }
                }
            }
            if prev_e > 1e-6 && e > prev_e * 3.5 {
                self.studied_onsets = self.studied_onsets.saturating_add(1);
                if self.study_onset_positions.len() < 100_000 {
                    self.study_onset_positions.push(base_sample + pos as u64);
                }
            }
            prev_e = e;
            pos += hop;
        }
    }

    #[inline]
    pub fn studied_onset_count(&self) -> u64 {
        self.studied_onsets
    }

    /// Returns the number of output samples currently available to retrieve,
    /// or `-1` once all output has been retrieved after `final_block = true`.
    pub fn available(&self) -> i32 {
        let mut min_avail = usize::MAX;
        for ch in &self.state {
            min_avail = min_avail.min(ch.out_fifo.len());
        }
        if min_avail == 0 && self.finished {
            return -1;
        }
        min_avail.min(i32::MAX as usize) as i32
    }

    /// Processes a block of planar `f32` audio samples.
    pub fn process(&mut self, input: &[&[f32]], samples: usize, final_block: bool) {
        if self.finished {
            return;
        }

        if self.options.process == ProcessMode::Offline && !self.stretch_calculated {
            self.calculate_stretch();
        }

        let ch_count = input.len().min(self.channels);
        if samples > 0 {
            for (c, ch_state) in self.state.iter_mut().enumerate() {
                ch_state.in_fifo.ensure_capacity(samples + self.fft_size * 2);
                if c < ch_count {
                    let src = input[c];
                    let take = samples.min(src.len());
                    for &s in &src[..take] {
                        ch_state.in_fifo.push(if s.is_finite() { s } else { 0.0 });
                    }
                    for _ in take..samples {
                        ch_state.in_fifo.push(0.0);
                    }
                } else {
                    for _ in 0..samples {
                        ch_state.in_fifo.push(0.0);
                    }
                }
            }
            self.total_input_samples = self.total_input_samples.saturating_add(samples as u64);
        }

        self.drain_frames(false);

        if final_block {
            // Compute exact target output count from total input & effective time ratio
            let target_total = ((self.total_input_samples as f64) * self.time_ratio).round() as u64;

            // Zero-pad input FIFO so remaining audio passes through STFT cleanly
            for ch_state in &mut self.state {
                ch_state.in_fifo.ensure_capacity(self.fft_size * 2);
                for _ in 0..self.fft_size {
                    ch_state.in_fifo.push(0.0);
                }
            }
            self.drain_frames(true);

            // Flush resamplers on final block
            let pitch = self.pitch_scale;
            if (pitch - 1.0).abs() > 1e-6 {
                let table = &self.sinc_table;
                for ch_state in &mut self.state {
                    let out_fifo = &mut ch_state.out_fifo;
                    ch_state.resampler.process(table, pitch, true, |y| {
                        let v = y as f32;
                        out_fifo.push(if v.is_finite() { v } else { 0.0 });
                    });
                }
            }

            // Trim or pad output so total emitted matches expected duration tightly
            self.align_final_output(target_total);
            self.finished = true;
        }
    }

    /// Retrieves up to `samples` planar `f32` output frames.
    pub fn retrieve(&mut self, output: &mut [&mut [f32]], samples: usize) -> usize {
        if samples == 0 || output.is_empty() {
            return 0;
        }
        let avail = self.available();
        if avail <= 0 {
            return 0;
        }
        let to_copy = samples.min(avail as usize);
        let ch_count = output.len().min(self.channels);

        let mut actual_copy = to_copy;
        for ch in output.iter().take(ch_count) {
            actual_copy = actual_copy.min(ch.len());
        }

        for (c, ch_out) in output.iter_mut().take(ch_count).enumerate() {
            let fifo = &mut self.state[c].out_fifo;
            for dst in ch_out.iter_mut().take(actual_copy) {
                *dst = fifo.pop().unwrap_or(0.0);
            }
        }
        // Keep unrequested channels synchronized if caller passed fewer pointers
        for ch_state in self.state.iter_mut().skip(ch_count) {
            ch_state.out_fifo.discard(actual_copy);
        }

        self.total_output_emitted = self.total_output_emitted.saturating_add(actual_copy as u64);
        actual_copy
    }

    fn effective_stretch_ratio(&self) -> f64 {
        // Phase vocoder stretches by time_ratio * pitch_scale;
        // resampler then steps at pitch_scale (dividing length by pitch_scale).
        // Net duration ratio = (time_ratio * pitch_scale) / pitch_scale = time_ratio.
        let mut tr = self.time_ratio;
        if !self.key_frame_map.is_empty() && self.expected_input_duration > 0 {
            let cur = self.total_input_samples as usize;
            if let Some(local) = self.interpolate_key_frame_ratio(cur) {
                tr = local;
            }
        }
        sanitize_ratio(tr * self.pitch_scale)
    }

    fn interpolate_key_frame_ratio(&self, input_pos: usize) -> Option<f64> {
        if self.key_frame_map.len() < 2 {
            return None;
        }
        for w in self.key_frame_map.windows(2) {
            let (in0, out0) = w[0];
            let (in1, out1) = w[1];
            if input_pos >= in0 && input_pos <= in1 && in1 > in0 && out1 > out0 {
                return Some((out1 - out0) as f64 / (in1 - in0) as f64);
            }
        }
        None
    }

    fn drain_frames(&mut self, flush: bool) {
        let stretch_ratio = self.effective_stretch_ratio();
        let ana_hop_f = (self.syn_hop as f64) / stretch_ratio;
        let pitch_scale = self.pitch_scale;
        let need_resample = (pitch_scale - 1.0).abs() > 1e-6;
    let preserve_formants = (self.options.formant == FormantMode::Preserved && need_resample)
        || (self.formant_scale > 0.0 && (self.formant_scale - 1.0).abs() > 1e-6);
    let formant_scale = if self.formant_scale > 0.0 {
        self.formant_scale
    } else {
        pitch_scale
    };

        let fft_size = self.fft_size;
        let syn_hop = self.syn_hop;
        let bins = fft_size / 2 + 1;
        let bin_omega = 2.0 * PI / (fft_size as f64);
        let lifter_cutoff = ((self.sample_rate as f64) / 900.0).round() as usize;
        let lifter_cutoff = lifter_cutoff.clamp(12, fft_size / 8);

        let min_required = if flush { fft_size } else { fft_size + 1 };

        while self.state[0].in_fifo.len() >= min_required {
            // Check pass-1 offline onset map if available
            let cur_in_pos = self.total_input_samples.saturating_sub(self.state[0].in_fifo.len() as u64);
            let mut study_onset = false;
            if self.options.process == ProcessMode::Offline {
                let window_end = cur_in_pos + self.syn_hop as u64;
                while self.study_onset_cursor < self.study_onset_positions.len()
                    && self.study_onset_positions[self.study_onset_cursor] < cur_in_pos
                {
                    self.study_onset_cursor += 1;
                }
                if self.study_onset_cursor < self.study_onset_positions.len()
                    && self.study_onset_positions[self.study_onset_cursor] <= window_end
                {
                    study_onset = true;
                    self.study_onset_cursor += 1;
                }
            }

            // Determine analysis hop for this frame
            let ana_hop = if self.first_frame {
                0usize
            } else {
                self.ana_hop_frac += ana_hop_f;
                let h = self.ana_hop_frac.floor() as usize;
                self.ana_hop_frac -= h as f64;
                h
            };

            let expected_advance = (ana_hop as f64) * bin_omega;
            let mut shared_onset = study_onset;

            // Step 1: Forward RFFT & onset detection for every channel
            for ch_state in &mut self.state {
                // Window input into time_buf
                for i in 0..fft_size {
                    ch_state.time_buf[i] = (ch_state.in_fifo.peek(i) as f64) * self.window[i];
                }
                self.rfft.forward_real(
                    &ch_state.time_buf,
                    &mut ch_state.fft_buf,
                    &mut ch_state.rfft_scratch,
                );

                let mut flux = 0.0;
                let mut mag_sum = 0.0;
                let hf_start = bins / 4;
                for k in 0..bins {
                    let c = ch_state.fft_buf[k];
                    let mag = c.mag();
                    let ph = c.phase();
                    ch_state.ana_mag[k] = mag;
                    ch_state.ana_phase[k] = ph;
                    mag_sum += mag;

                    let diff = mag - ch_state.prev_mag[k];
                    if diff > 0.0 {
                        let weight = match self.options.detector {
                            DetectorMode::Percussive => {
                                if k >= hf_start { 2.0 } else { 0.5 }
                            }
                            DetectorMode::Soft => {
                                if k < hf_start { 1.2 } else { 0.6 }
                            }
                            DetectorMode::Compound => 1.0,
                        };
                        flux += diff * weight;
                    }
                }

                let onset_mult = match self.options.transients {
                    TransientsMode::Crisp => 2.6,
                    TransientsMode::Mixed => 3.5,
                    TransientsMode::Smooth => 100.0, // effectively disabled
                };
                // Scale-invariant adaptive floor: true onsets jump by >15% of total frame magnitude
                let adaptive_floor = (mag_sum * 0.15).max(1e-3);
                let is_onset = !self.first_frame
                    && self.options.transients != TransientsMode::Smooth
                    && ch_state.frames_since_onset >= 4
                    && ch_state.prev_flux > 1e-4
                    && flux > ch_state.prev_flux * onset_mult
                    && flux > adaptive_floor;

                if is_onset {
                    shared_onset = true;
                    ch_state.frames_since_onset = 0;
                } else {
                    ch_state.frames_since_onset = ch_state.frames_since_onset.saturating_add(1);
                }
                ch_state.prev_flux = ch_state.prev_flux * 0.7 + flux * 0.3;
            }

            // Step 2: Phase propagation, identity locking, smoothing, formant preservation, IFFT, OLA
            let smoothing_on = self.options.smoothing;
            for ch_state in &mut self.state {
                let is_reset = self.first_frame
                    || study_onset
                    || (self.options.channels_together && shared_onset)
                    || (!self.options.channels_together && ch_state.frames_since_onset == 0);

                // Phase vocoder propagation
                if is_reset {
                    ch_state.synth_phase.copy_from_slice(&ch_state.ana_phase);
                    ch_state.out_phase.copy_from_slice(&ch_state.ana_phase);
                } else if self.options.phase == PhaseMode::Independent {
                    for k in 0..bins {
                        let expected = (k as f64) * expected_advance;
                        let delta = wrap_pi(ch_state.ana_phase[k] - ch_state.prev_phase[k] - expected);
                        let true_freq = (k as f64) * bin_omega + if ana_hop > 0 {
                            delta / (ana_hop as f64)
                        } else {
                            0.0
                        };
                        let new_ph = wrap_pi(ch_state.synth_phase[k] + true_freq * (syn_hop as f64));
                        ch_state.synth_phase[k] = new_ph;
                        ch_state.out_phase[k] = new_ph;
                    }
                } else {
                    // Laminar (Laroche-Dolson peak-based identity phase locking)
                    ch_state.peaks.clear();
                    for k in 2..(bins.saturating_sub(2)) {
                        let m = ch_state.ana_mag[k];
                        if m > ch_state.ana_mag[k - 1]
                            && m > ch_state.ana_mag[k + 1]
                            && m >= ch_state.ana_mag[k - 2]
                            && m >= ch_state.ana_mag[k + 2]
                            && m > 1e-8
                        {
                            ch_state.peaks.push(k);
                        }
                    }

                    if ch_state.peaks.is_empty() {
                        for k in 0..bins {
                            let expected = (k as f64) * expected_advance;
                            let delta = wrap_pi(ch_state.ana_phase[k] - ch_state.prev_phase[k] - expected);
                            let true_freq = (k as f64) * bin_omega + if ana_hop > 0 {
                                delta / (ana_hop as f64)
                            } else {
                                0.0
                            };
                            let new_ph = wrap_pi(ch_state.synth_phase[k] + true_freq * (syn_hop as f64));
                            ch_state.synth_phase[k] = new_ph;
                            ch_state.out_phase[k] = new_ph;
                        }
                    } else {
                        let inv_ana_hop = if ana_hop > 0 { 1.0 / (ana_hop as f64) } else { 0.0 };
                        let syn_hop_f = syn_hop as f64;
                        let mut p_idx = 0usize;
                        let mut cached_pk = usize::MAX;
                        let mut cached_pk_synth = 0.0;
                        let mut cached_rot = 0.0;
                        let mut cached_rot_cos = 1.0;
                        let mut cached_rot_sin = 0.0;
                        for k in 0..bins {
                            while p_idx + 1 < ch_state.peaks.len() {
                                let d_cur = k.abs_diff(ch_state.peaks[p_idx]);
                                let d_nxt = k.abs_diff(ch_state.peaks[p_idx + 1]);
                                if d_nxt < d_cur {
                                    p_idx += 1;
                                } else {
                                    break;
                                }
                            }
                            let pk = ch_state.peaks[p_idx];
                            if pk != cached_pk {
                                cached_pk = pk;
                                let pk_expected = (pk as f64) * expected_advance;
                                let pk_delta = wrap_pi(
                                    ch_state.ana_phase[pk] - ch_state.prev_phase[pk] - pk_expected,
                                );
                                let pk_freq = (pk as f64) * bin_omega + pk_delta * inv_ana_hop;
                                cached_pk_synth =
                                    wrap_pi(ch_state.synth_phase[pk] + pk_freq * syn_hop_f);
                                cached_rot = wrap_pi(cached_pk_synth - ch_state.ana_phase[pk]);
                                let (rs, rc) = cached_rot.sin_cos();
                                cached_rot_sin = rs;
                                cached_rot_cos = rc;
                            }
                            if k == pk {
                                ch_state.synth_phase[k] = cached_pk_synth;
                                ch_state.out_phase[k] = cached_pk_synth;
                            } else {
                                let locked = wrap_pi(cached_rot + ch_state.ana_phase[k]);
                                ch_state.synth_phase[k] = locked;
                                ch_state.out_phase[k] = locked;
                            }
                            // Pre-store rotated Cartesian spectrum for direct use when magnitudes are unchanged
                            let src = ch_state.fft_buf[k];
                            ch_state.fft_buf[k] = Complex::new(
                                src.re * cached_rot_cos - src.im * cached_rot_sin,
                                src.re * cached_rot_sin + src.im * cached_rot_cos,
                            );
                        }
                    }
                }

                // Copy magnitudes (with optional spectral smoothing) & cepstral formant preservation
                if smoothing_on && !is_reset {
                    for k in 0..bins {
                        ch_state.out_mag[k] = 0.72 * ch_state.ana_mag[k] + 0.28 * ch_state.prev_mag[k];
                    }
                } else {
                    ch_state.out_mag.copy_from_slice(&ch_state.ana_mag);
                }
                if preserve_formants {
                    apply_formant_preservation(
                        &self.rfft,
                        &mut ch_state.cep_spec,
                        &mut ch_state.cep_time,
                        &mut ch_state.rfft_scratch,
                        &mut ch_state.out_mag,
                        &mut ch_state.env_orig,
                        lifter_cutoff,
                        formant_scale,
                    );
                }

                // Save previous analysis state
                ch_state.prev_phase.copy_from_slice(&ch_state.ana_phase);
                ch_state.prev_mag.copy_from_slice(&ch_state.ana_mag);

                // Reconstruct positive-half Hermitian spectrum (fast Cartesian path when laminar rotated in-place)
                let used_cartesian_laminar = !is_reset
                    && self.options.phase == PhaseMode::Laminar
                    && !ch_state.peaks.is_empty();
                if used_cartesian_laminar {
                    if preserve_formants || smoothing_on {
                        for k in 0..bins {
                            let scale = if ch_state.ana_mag[k] > 1e-12 {
                                ch_state.out_mag[k] / ch_state.ana_mag[k]
                            } else {
                                1.0
                            };
                            ch_state.fft_buf[k].re *= scale;
                            ch_state.fft_buf[k].im *= scale;
                        }
                    }
                    ch_state.fft_buf[0].im = 0.0;
                    ch_state.fft_buf[bins - 1].im = 0.0;
                } else {
                    ch_state.fft_buf[0] =
                        Complex::new(ch_state.out_mag[0] * ch_state.out_phase[0].cos(), 0.0);
                    for k in 1..(bins - 1) {
                        ch_state.fft_buf[k] =
                            Complex::from_polar(ch_state.out_mag[k], ch_state.out_phase[k]);
                    }
                    let last = bins - 1;
                    ch_state.fft_buf[last] =
                        Complex::new(ch_state.out_mag[last] * ch_state.out_phase[last].cos(), 0.0);
                }

                // Inverse RFFT directly into real time_buf
                self.rfft.inverse_real(
                    &ch_state.fft_buf,
                    &mut ch_state.time_buf,
                    &mut ch_state.rfft_scratch,
                );

                // Overlap-add into power-of-two circular buffer
                let ola_mask = ch_state.ola_buf.len() - 1;
                let pos = ch_state.ola_pos;
                for i in 0..fft_size {
                    let idx = (pos + i) & ola_mask;
                    let w = self.window[i];
                    ch_state.ola_buf[idx] += ch_state.time_buf[i] * w;
                    ch_state.ola_norm[idx] += w * w;
                }

                // Emit `syn_hop` finished samples
                let inv_default_norm = 1.0 / self.window_sum_norm;
                for i in 0..syn_hop {
                    let idx = (pos + i) & ola_mask;
                    let norm = ch_state.ola_norm[idx];
                    let sample = if norm > 1e-6 {
                        ch_state.ola_buf[idx] / norm
                    } else {
                        ch_state.ola_buf[idx] * inv_default_norm
                    };
                    ch_state.ola_buf[idx] = 0.0;
                    ch_state.ola_norm[idx] = 0.0;

                    if need_resample {
                        ch_state.resampler.push(sample);
                    } else {
                        let out = sample as f32;
                        ch_state.out_fifo.push(if out.is_finite() { out } else { 0.0 });
                    }
                }
                ch_state.ola_pos = (pos + syn_hop) & ola_mask;

                if need_resample {
                    let table = &self.sinc_table;
                    let out_fifo = &mut ch_state.out_fifo;
                    ch_state.resampler.process(table, pitch_scale, false, |y| {
                        let out = y as f32;
                        out_fifo.push(if out.is_finite() { out } else { 0.0 });
                    });
                }

                // Advance input FIFO by `ana_hop`
                if ana_hop > 0 {
                    ch_state.in_fifo.discard(ana_hop);
                }
            }

            self.first_frame = false;
            if flush && ana_hop == 0 {
                // Guarantee progress during final flush
                for ch_state in &mut self.state {
                    ch_state.in_fifo.discard(1);
                }
            }
        }
    }

    fn align_final_output(&mut self, target_total: u64) {
        if self.total_input_samples == 0 {
            return;
        }
        let target_remaining = target_total.saturating_sub(self.total_output_emitted) as usize;
        for ch_state in &mut self.state {
            let cur = ch_state.out_fifo.len();
            if cur > target_remaining {
                // Trim excess tail generated by zero-padding flush
                let excess = cur - target_remaining;
                ch_state.out_fifo.len = ch_state.out_fifo.len.saturating_sub(excess);
                let cap = ch_state.out_fifo.buf.len();
                ch_state.out_fifo.tail = (ch_state.out_fifo.head + ch_state.out_fifo.len) % cap;
            } else if cur < target_remaining {
                let pad = target_remaining - cur;
                ch_state.out_fifo.ensure_capacity(pad);
                for _ in 0..pad {
                    ch_state.out_fifo.push(0.0);
                }
            }
        }
    }
}

/// Cepstral liftering spectral envelope preservation using RFFT (zero-allocation, in-place).
#[allow(clippy::too_many_arguments)]
fn apply_formant_preservation(
    rfft: &RealFftPlan,
    cep_spec: &mut [Complex],
    cep_time: &mut [f64],
    scratch: &mut [Complex],
    out_mag: &mut [f64],
    env_orig: &mut [f64],
    cutoff: usize,
    formant_scale: f64,
) {
    let n = rfft.size();
    let bins = rfft.bins();

    // Real log-magnitude spectrum (positive half)
    for k in 0..bins {
        let lm = out_mag[k].max(1e-6).ln();
        cep_spec[k] = Complex::new(lm, 0.0);
    }

    // Real cepstrum via inverse RFFT
    rfft.inverse_real(cep_spec, cep_time, scratch);

    // Smooth low-pass lifter
    for (k, slot) in cep_time.iter_mut().enumerate() {
        let dist = k.min(n - k);
        if dist > cutoff {
            *slot = 0.0;
        } else if dist > cutoff / 2 {
            let t = (dist - cutoff / 2) as f64 / ((cutoff - cutoff / 2).max(1) as f64);
            let w = 0.5 * (1.0 + (PI * t).cos());
            *slot *= w;
        }
    }

    // Back to smoothed log spectral envelope via forward RFFT
    rfft.forward_real(cep_time, cep_spec, scratch);
    for k in 0..bins {
        env_orig[k] = cep_spec[k].re;
    }

    // Warping envelope to compensate for subsequent resampling by `1/formant_scale`
    let max_bin = (bins - 1) as f64;
    for k in 0..bins {
        let src_bin = (k as f64 * formant_scale).clamp(0.0, max_bin);
        let b0 = src_bin.floor() as usize;
        let b1 = (b0 + 1).min(bins - 1);
        let frac = src_bin - (b0 as f64);
        let target_env = env_orig[b0] + (env_orig[b1] - env_orig[b0]) * frac;
        let gain = (target_env - env_orig[k]).clamp(-2.0, 2.0).exp(); // +/- ~17 dB cap
        out_mag[k] *= gain;
    }
}

#[inline]
fn sanitize_ratio(r: f64) -> f64 {
    if r.is_finite() && r > 0.0 {
        r.clamp(0.01, 100.0)
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine_wave(sr: u32, freq: f64, len: usize) -> Vec<f32> {
        (0..len)
            .map(|i| (2.0 * PI * freq * (i as f64) / (sr as f64)).sin() as f32 * 0.5)
            .collect()
    }

    fn run_all(st: &mut RubberBandStretcher, input: &[Vec<f32>], block: usize) -> Vec<Vec<f32>> {
        let ch = input.len();
        let len = input[0].len();
        let mut out = vec![Vec::new(); ch];
        let mut scratch = vec![vec![0.0f32; 4096]; ch];
        let mut pos = 0;

        while pos < len {
            let end = (pos + block).min(len);
            let is_final = end == len;
            let in_refs: Vec<&[f32]> = input.iter().map(|c| &c[pos..end]).collect();
            st.process(&in_refs, end - pos, is_final);
            while st.available() > 0 {
                let mut out_refs: Vec<&mut [f32]> =
                    scratch.iter_mut().map(|c| c.as_mut_slice()).collect();
                let got = st.retrieve(&mut out_refs, 4096);
                if got == 0 {
                    break;
                }
                for c in 0..ch {
                    out[c].extend_from_slice(&scratch[c][..got]);
                }
            }
            pos = end;
        }
        out
    }

    #[test]
    fn fft_roundtrip_accuracy() {
        use crate::fft::FftPlan;
        let plan = FftPlan::new(2048);
        let orig: Vec<Complex> = (0..2048)
            .map(|i| Complex::new((i as f64 * 0.037).sin(), 0.0))
            .collect();
        let mut buf = orig.clone();
        plan.forward(&mut buf);
        plan.inverse(&mut buf);
        let max_err = orig
            .iter()
            .zip(buf.iter())
            .map(|(a, b)| (a.re - b.re).abs() + (a.im - b.im).abs())
            .fold(0.0f64, f64::max);
        assert!(max_err < 1e-11, "FFT roundtrip error too large: {max_err}");

        let rplan = RealFftPlan::new(2048);
        let rorig: Vec<f64> = (0..2048).map(|i| (i as f64 * 0.037).sin()).collect();
        let mut spec = vec![Complex::default(); rplan.bins()];
        let mut scratch = vec![Complex::default(); 1024];
        let mut rout = vec![0.0f64; 2048];
        rplan.forward_real(&rorig, &mut spec, &mut scratch);
        rplan.inverse_real(&spec, &mut rout, &mut scratch);
        let rmax_err = rorig
            .iter()
            .zip(rout.iter())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f64, f64::max);
        assert!(rmax_err < 1e-11, "RFFT roundtrip error too large: {rmax_err}");
    }

    #[test]
    fn duration_accuracy_stretch_and_compress() {
        let sr = 44100;
        let len = 44100;
        let sig = [sine_wave(sr, 440.0, len)];
        for ratio in [0.5, 0.75, 1.0, 1.25, 2.0] {
            let mut st = RubberBandStretcher::new(sr, 1, StretcherOptions::default(), ratio, 1.0);
            let out = run_all(&mut st, &sig, 1024);
            let expected = (len as f64 * ratio).round() as isize;
            let actual = out[0].len() as isize;
            assert!(
                (actual - expected).abs() <= 4,
                "ratio={ratio}: expected={expected}, actual={actual}"
            );
            assert!(out[0].iter().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn pitch_shift_preserves_duration() {
        let sr = 44100;
        let len = 44100;
        let sig = vec![sine_wave(sr, 440.0, len), sine_wave(sr, 880.0, len)];
        for pitch in [0.5, 0.75, 1.25, 1.5, 2.0] {
            let opts = StretcherOptions::from_bits(
                crate::options::OPTION_PROCESS_REALTIME | crate::options::OPTION_FORMANT_PRESERVED,
            );
            let mut st = RubberBandStretcher::new(sr, 2, opts, 1.0, pitch);
            let out = run_all(&mut st, &sig, 1024);
            assert_eq!(out[0].len(), out[1].len());
            let err = (out[0].len() as isize - len as isize).abs();
            assert!(err <= 4, "pitch={pitch}: duration err={err}");
            assert!(out[0].iter().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn zero_energy_silence_stays_silent() {
        let mut st = RubberBandStretcher::new(44100, 2, StretcherOptions::default(), 1.25, 1.0);
        let sig = vec![vec![0.0f32; 8192], vec![0.0f32; 8192]];
        let out = run_all(&mut st, &sig, 512);
        let peak = out[0].iter().map(|x| x.abs()).fold(0.0f32, f32::max);
        assert!(peak < 1e-6, "silence produced noise peak={peak}");
    }

    #[test]
    fn block_size_consistency() {
        let sr = 44100;
        let len = 22050;
        let sig = [sine_wave(sr, 440.0, len)];
        let expected = (len as f64 * 1.25).round() as isize;
        for block in [64usize, 256, 1024, 4096] {
            let mut st = RubberBandStretcher::new(sr, 1, StretcherOptions::default(), 1.25, 1.0);
            let out = run_all(&mut st, &sig, block);
            assert!(
                (out[0].len() as isize - expected).abs() <= 4,
                "block={block}: got={} expected={expected}",
                out[0].len()
            );
            assert!(out[0].iter().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn dynamic_ratio_and_independent_formant_scale() {
        let sr = 44100;
        let len = 44100;
        let sig = [sine_wave(sr, 440.0, len)];
        let mut st = RubberBandStretcher::new(sr, 1, StretcherOptions::default(), 1.0, 1.0);
        st.set_formant_scale(1.2); // independent formant scale while pitch_scale == 1.0
        let mut out = Vec::new();
        let mut scratch = vec![0.0f32; 4096];
        let mut pos = 0;
        while pos < len {
            let end = (pos + 1024).min(len);
            if pos >= len / 2 {
                st.set_time_ratio(1.5);
                st.set_pitch_scale(1.25);
            }
            st.process(&[&sig[0][pos..end]], end - pos, end == len);
            while st.available() > 0 {
                let got = st.retrieve(&mut [&mut scratch[..]], 4096);
                if got == 0 {
                    break;
                }
                out.extend_from_slice(&scratch[..got]);
            }
            pos = end;
        }
        assert!(!out.is_empty());
        assert!(out.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn engine_finer_r3_and_smoothing_mode() {
        let sr = 44100;
        let len = 22050;
        let sig = [sine_wave(sr, 440.0, len)];
        let opts = StretcherOptions::from_bits(
            crate::options::OPTION_PROCESS_OFFLINE
                | crate::options::OPTION_ENGINE_FINER
                | crate::options::OPTION_SMOOTHING_ON,
        );
        let mut st = RubberBandStretcher::new(sr, 1, opts, 1.25, 1.0);
        assert_eq!(st.engine_version(), 3);
        st.study(&[&sig[0]], len, true);
        st.calculate_stretch();
        let out = run_all(&mut st, &sig, 1024);
        let expected = (len as f64 * 1.25).round() as isize;
        assert!((out[0].len() as isize - expected).abs() <= 4);
        assert!(out[0].iter().all(|v| v.is_finite()));
    }
}
