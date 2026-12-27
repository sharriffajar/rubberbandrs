#![forbid(unsafe_code)]

//! WebAssembly (`wasm-bindgen`) bindings for `rubberbandrs`.

use rubberbandrs_core::{
    RubberBandStretcher, StretcherOptions, OPTION_FORMANT_PRESERVED, OPTION_FORMANT_SHIFTED,
    OPTION_PHASE_INDEPENDENT, OPTION_PHASE_LAMINAR, OPTION_PROCESS_REALTIME,
    OPTION_TRANSIENTS_CRISP, OPTION_TRANSIENTS_MIXED, OPTION_TRANSIENTS_SMOOTH,
};
use wasm_bindgen::prelude::*;

/// Returns the `rubberbandrs` crate version.
#[wasm_bindgen]
pub fn version() -> String {
    rubberbandrs_core::VERSION.to_string()
}

/// One-shot interleaved `f32` audio time-stretch and pitch-shift processor.
///
/// - `tempo`: playback speed factor (`> 1.0` faster/shorter, `< 1.0` slower/longer).
/// - `semitones`: pitch shift in semitones (`-12.0` to `+12.0`).
/// - `transients_mode`: `0` = Crisp, `1` = Mixed, `2` = Smooth.
/// - `phase_mode`: `0` = Laminar, `1` = Independent.
#[wasm_bindgen]
#[allow(clippy::too_many_arguments)]
pub fn process_interleaved_f32(
    input: &[f32],
    channels: usize,
    sample_rate: u32,
    tempo: f64,
    semitones: f64,
    preserve_formant: bool,
    transients_mode: u32,
    phase_mode: u32,
) -> Vec<f32> {
    if channels == 0 || sample_rate == 0 || input.is_empty() {
        return Vec::new();
    }
    let frames = input.len() / channels;
    if frames == 0 {
        return Vec::new();
    }

    let safe_tempo = if tempo.is_finite() && tempo > 0.0 {
        tempo.clamp(0.1, 10.0)
    } else {
        1.0
    };
    let time_ratio = 1.0 / safe_tempo;
    let pitch_scale = if semitones.is_finite() {
        2.0_f64.powf(semitones.clamp(-24.0, 24.0) / 12.0)
    } else {
        1.0
    };

    let mut bits = OPTION_PROCESS_REALTIME;
    if preserve_formant {
        bits |= OPTION_FORMANT_PRESERVED;
    }
    bits |= match transients_mode {
        1 => OPTION_TRANSIENTS_MIXED,
        2 => OPTION_TRANSIENTS_SMOOTH,
        _ => OPTION_TRANSIENTS_CRISP,
    };
    bits |= match phase_mode {
        1 => OPTION_PHASE_INDEPENDENT,
        _ => OPTION_PHASE_LAMINAR,
    };

    // De-interleave into planar buffers
    let mut planar_in = vec![vec![0.0f32; frames]; channels];
    for (c, ch_buf) in planar_in.iter_mut().enumerate() {
        for (f, dst) in ch_buf.iter_mut().enumerate() {
            *dst = input[f * channels + c];
        }
    }

    let mut stretcher = RubberBandStretcher::new(
        sample_rate,
        channels,
        StretcherOptions::from_bits(bits),
        time_ratio,
        pitch_scale,
    );

    let est_out = ((frames as f64) * time_ratio).round() as usize + 4096;
    let mut planar_out: Vec<Vec<f32>> = (0..channels)
        .map(|_| Vec::with_capacity(est_out))
        .collect();
    let mut scratch = vec![vec![0.0f32; 4096]; channels];
    let block = 2048usize;
    let mut pos = 0usize;

    while pos < frames {
        let end = (pos + block).min(frames);
        let in_refs: Vec<&[f32]> = planar_in.iter().map(|ch| &ch[pos..end]).collect();
        stretcher.process(&in_refs, end - pos, end == frames);
        while stretcher.available() > 0 {
            let mut out_refs: Vec<&mut [f32]> =
                scratch.iter_mut().map(|ch| ch.as_mut_slice()).collect();
            let got = stretcher.retrieve(&mut out_refs, 4096);
            if got == 0 {
                break;
            }
            for c in 0..channels {
                planar_out[c].extend_from_slice(&scratch[c][..got]);
            }
        }
        pos = end;
    }

    let out_frames = planar_out[0].len();
    let mut interleaved = vec![0.0f32; out_frames * channels];
    for (c, ch_buf) in planar_out.iter().enumerate() {
        for (f, &s) in ch_buf.iter().enumerate() {
            interleaved[f * channels + c] = s;
        }
    }
    interleaved
}

/// Streaming WebAssembly stretcher handle for chunk-by-chunk audio processing.
#[wasm_bindgen]
pub struct WasmStretcher {
    inner: RubberBandStretcher,
    channels: usize,
}

#[wasm_bindgen]
impl WasmStretcher {
    #[wasm_bindgen(constructor)]
    pub fn new(
        sample_rate: u32,
        channels: usize,
        time_ratio: f64,
        pitch_scale: f64,
        preserve_formant: bool,
    ) -> Self {
        let ch = channels.max(1);
        let mut bits = OPTION_PROCESS_REALTIME | OPTION_PHASE_LAMINAR | OPTION_TRANSIENTS_CRISP;
        if preserve_formant {
            bits |= OPTION_FORMANT_PRESERVED;
        }
        Self {
            inner: RubberBandStretcher::new(
                sample_rate.max(1),
                ch,
                StretcherOptions::from_bits(bits),
                time_ratio,
                pitch_scale,
            ),
            channels: ch,
        }
    }

    pub fn set_time_ratio(&mut self, ratio: f64) {
        self.inner.set_time_ratio(ratio);
    }

    pub fn set_pitch_scale(&mut self, scale: f64) {
        self.inner.set_pitch_scale(scale);
    }

    pub fn set_formant_preserved(&mut self, preserved: bool) {
        self.inner.set_formant_option(if preserved {
            OPTION_FORMANT_PRESERVED
        } else {
            OPTION_FORMANT_SHIFTED
        });
    }

    pub fn reset(&mut self) {
        self.inner.reset();
    }

    pub fn available(&self) -> i32 {
        self.inner.available()
    }

    pub fn process_interleaved(&mut self, input: &[f32], final_block: bool) {
        let frames = input.len() / self.channels;
        if frames == 0 {
            if final_block {
                self.inner.process(&[], 0, true);
            }
            return;
        }
        let mut planar = vec![vec![0.0f32; frames]; self.channels];
        for (c, ch_buf) in planar.iter_mut().enumerate() {
            for (f, dst) in ch_buf.iter_mut().enumerate() {
                *dst = input[f * self.channels + c];
            }
        }
        let refs: Vec<&[f32]> = planar.iter().map(|ch| ch.as_slice()).collect();
        self.inner.process(&refs, frames, final_block);
    }

    pub fn retrieve_interleaved(&mut self, max_frames: usize) -> Vec<f32> {
        let avail = self.inner.available();
        if avail <= 0 || max_frames == 0 {
            return Vec::new();
        }
        let take = max_frames.min(avail as usize);
        let mut planar = vec![vec![0.0f32; take]; self.channels];
        let got = {
            let mut refs: Vec<&mut [f32]> = planar.iter_mut().map(|ch| ch.as_mut_slice()).collect();
            self.inner.retrieve(&mut refs, take)
        };
        let mut out = vec![0.0f32; got * self.channels];
        for (c, ch_buf) in planar.iter().enumerate() {
            for (f, &s) in ch_buf.iter().take(got).enumerate() {
                out[f * self.channels + c] = s;
            }
        }
        out
    }
}
