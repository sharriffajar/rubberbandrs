//! Pure-Rust pre-allocated windowed-sinc streaming resampler.
//! Eliminates `libsamplerate.so.0` with zero heap allocation on the hot path.

use core::f64::consts::PI;

const SINC_HALF_TAPS: usize = 8; // 16-tap symmetric kernel
const LUT_PHASES: usize = 256;
const KERNEL_LEN: usize = SINC_HALF_TAPS * 2;

/// Shared precomputed polyphase windowed-sinc table.
#[derive(Debug, Clone)]
pub struct SincTable {
    // Flattened [phase * KERNEL_LEN + tap]
    coeffs: Vec<f64>,
}

impl SincTable {
    pub fn new(cutoff: f64) -> Self {
        let cutoff = cutoff.clamp(0.5, 0.98);
        let mut coeffs = vec![0.0f64; (LUT_PHASES + 1) * KERNEL_LEN];
        let half = SINC_HALF_TAPS as f64;

        for p in 0..=LUT_PHASES {
            let frac = (p as f64) / (LUT_PHASES as f64);
            let mut sum = 0.0;
            let row = &mut coeffs[p * KERNEL_LEN..(p + 1) * KERNEL_LEN];
            for (k, slot) in row.iter_mut().enumerate() {
                let x = (k as f64) - (half - 1.0) - frac;
                let sinc = if x.abs() < 1e-12 {
                    cutoff
                } else {
                    (PI * cutoff * x).sin() / (PI * x)
                };
                // Blackman window over [-half, +half]
                let u = ((x + half) / (2.0 * half)).clamp(0.0, 1.0);
                let win = 0.42 - 0.5 * (2.0 * PI * u).cos() + 0.08 * (4.0 * PI * u).cos();
                let v = sinc * win;
                *slot = v;
                sum += v;
            }
            if sum.abs() > 1e-12 {
                let inv = 1.0 / sum;
                for slot in row.iter_mut() {
                    *slot *= inv;
                }
            }
        }

        Self { coeffs }
    }

    #[inline]
    fn sample_kernel(&self, buf: &[f64], head: usize, mask: usize, center_offset: isize, frac: f64) -> f64 {
        let scaled = frac.clamp(0.0, 1.0) * (LUT_PHASES as f64);
        let p0 = scaled.floor() as usize;
        let p1 = (p0 + 1).min(LUT_PHASES);
        let alpha = scaled - (p0 as f64);
        let row0 = &self.coeffs[p0 * KERNEL_LEN..(p0 + 1) * KERNEL_LEN];
        let row1 = &self.coeffs[p1 * KERNEL_LEN..(p1 + 1) * KERNEL_LEN];

        let base = (head as isize + center_offset - (SINC_HALF_TAPS as isize - 1)) as usize;
        let mut acc = 0.0;
        for k in 0..KERNEL_LEN {
            let idx = base.wrapping_add(k) & mask;
            let w = row0[k] + (row1[k] - row0[k]) * alpha;
            acc += buf[idx] * w;
        }
        acc
    }
}

/// Pre-allocated per-channel streaming resampler.
#[derive(Debug, Clone)]
pub struct ChannelResampler {
    buf: Vec<f64>,
    head: usize,
    tail: usize,
    len: usize,
    pos: f64, // fractional position relative to `head`
}

impl ChannelResampler {
    pub fn new(capacity: usize) -> Self {
        let cap = capacity.max(KERNEL_LEN * 4).next_power_of_two();
        Self {
            buf: vec![0.0; cap],
            head: 0,
            tail: 0,
            len: 0,
            pos: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.buf.fill(0.0);
        self.head = 0;
        self.tail = 0;
        self.len = 0;
        self.pos = 0.0;
    }

    #[inline]
    pub fn available_input(&self) -> usize {
        self.len
    }

    #[inline]
    pub fn push(&mut self, sample: f64) {
        let mask = self.buf.len() - 1;
        if self.len == self.buf.len() {
            // Overwrite oldest if caller ever exceeds capacity (should not happen with sizing)
            self.head = (self.head + 1) & mask;
            self.len -= 1;
        }
        self.buf[self.tail] = sample;
        self.tail = (self.tail + 1) & mask;
        self.len += 1;
    }

    /// Resamples available input with `step = input_rate / output_rate` (i.e. `pitch_scale`).
    /// Pushes produced output samples directly via `emit`.
    pub fn process<F: FnMut(f64)>(&mut self, table: &SincTable, step: f64, flush: bool, mut emit: F) {
        let step = step.clamp(0.01, 100.0);
        let mask = self.buf.len() - 1;
        let guard = if flush { 0 } else { SINC_HALF_TAPS + 2 };

        while self.len > guard {
            let center = self.pos.floor() as isize;
            let frac = self.pos - (center as f64);

            if !flush && (center as usize + SINC_HALF_TAPS + 1 >= self.len) {
                break;
            }
            if flush && (center as usize >= self.len) {
                break;
            }

            let y = if flush && (center < SINC_HALF_TAPS as isize || center as usize + SINC_HALF_TAPS >= self.len) {
                // Linear fallback at very tail during flush to avoid reading stale ring cells
                let i0 = (self.head + (center.max(0) as usize).min(self.len - 1)) & mask;
                let i1 = (self.head + ((center.max(0) as usize) + 1).min(self.len - 1)) & mask;
                self.buf[i0] + (self.buf[i1] - self.buf[i0]) * frac
            } else {
                table.sample_kernel(&self.buf, self.head, mask, center, frac)
            };
            emit(y);

            self.pos += step;
            let advance = self.pos.floor() as usize;
            if advance > 0 {
                let actual = advance.min(self.len);
                self.head = (self.head + actual) & mask;
                self.len -= actual;
                self.pos -= advance as f64;
            }
        }
    }
}
