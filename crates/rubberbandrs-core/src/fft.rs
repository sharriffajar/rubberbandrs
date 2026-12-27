//! Pure-Rust pre-allocated radix-2 Cooley-Tukey FFT and window utilities.
//! Zero `libfftw3`, zero allocation on transform calls.

use core::f64::consts::PI;

#[derive(Debug, Clone, Copy, Default)]
pub struct Complex {
    pub re: f64,
    pub im: f64,
}

impl Complex {
    #[inline]
    pub fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    #[inline]
    pub fn mag(self) -> f64 {
        (self.re * self.re + self.im * self.im).sqrt()
    }

    #[inline]
    pub fn phase(self) -> f64 {
        self.im.atan2(self.re)
    }

    #[inline]
    pub fn from_polar(mag: f64, phase: f64) -> Self {
        let (s, c) = phase.sin_cos();
        Self {
            re: mag * c,
            im: mag * s,
        }
    }
}

/// Precomputed radix-2 Cooley-Tukey FFT plan (zero-allocation forward & inverse).
#[derive(Debug, Clone)]
pub struct FftPlan {
    size: usize,
    inv_size: f64,
    bit_rev: Vec<usize>,
    twiddles_fwd: Vec<Complex>,
    twiddles_inv: Vec<Complex>,
}

impl FftPlan {
    /// Creates a new FFT plan for a power-of-two `size`.
    pub fn new(size: usize) -> Self {
        assert!(size >= 2 && size.is_power_of_two(), "FFT size must be power of 2");
        let log_n = size.trailing_zeros();

        let mut bit_rev = vec![0usize; size];
        for (i, slot) in bit_rev.iter_mut().enumerate() {
            let mut x = i;
            let mut r = 0usize;
            for _ in 0..log_n {
                r = (r << 1) | (x & 1);
                x >>= 1;
            }
            *slot = r;
        }

        let mut twiddles_fwd = Vec::with_capacity(size);
        let mut twiddles_inv = Vec::with_capacity(size);
        let mut half = 1usize;
        while half < size {
            let step = half * 2;
            let base_angle = -PI / (half as f64);
            for k in 0..half {
                let angle = base_angle * (k as f64);
                let (s, c) = angle.sin_cos();
                twiddles_fwd.push(Complex::new(c, s));
                twiddles_inv.push(Complex::new(c, -s));
            }
            half = step;
        }

        Self {
            size,
            inv_size: 1.0 / (size as f64),
            bit_rev,
            twiddles_fwd,
            twiddles_inv,
        }
    }

    #[inline]
    pub fn size(&self) -> usize {
        self.size
    }

    #[inline]
    pub fn forward(&self, buf: &mut [Complex]) {
        self.transform(buf, false);
    }

    #[inline]
    pub fn inverse(&self, buf: &mut [Complex]) {
        self.transform(buf, true);
        let inv_n = self.inv_size;
        for v in buf.iter_mut() {
            v.re *= inv_n;
            v.im *= inv_n;
        }
    }

    fn transform(&self, buf: &mut [Complex], inverse: bool) {
        let n = self.size;
        debug_assert_eq!(buf.len(), n);

        // Bit-reversal permutation
        for (i, &j) in self.bit_rev.iter().enumerate().take(n) {
            if i < j {
                buf.swap(i, j);
            }
        }

        let twiddles = if inverse {
            &self.twiddles_inv
        } else {
            &self.twiddles_fwd
        };

        let mut tw_offset = 0usize;
        let mut half = 1usize;
        while half < n {
            let step = half * 2;
            for start in (0..n).step_by(step) {
                for k in 0..half {
                    let w = twiddles[tw_offset + k];
                    let even = buf[start + k];
                    let odd = buf[start + k + half];
                    let tre = odd.re * w.re - odd.im * w.im;
                    let tim = odd.re * w.im + odd.im * w.re;
                    buf[start + k] = Complex::new(even.re + tre, even.im + tim);
                    buf[start + k + half] = Complex::new(even.re - tre, even.im - tim);
                }
            }
            tw_offset += half;
            half = step;
        }
    }
}

/// Generates a periodic Hann window of length `size`.
pub fn hann_window(size: usize) -> Vec<f64> {
    let mut w = Vec::with_capacity(size);
    let denom = size as f64;
    for i in 0..size {
        w.push(0.5 * (1.0 - (2.0 * PI * (i as f64) / denom).cos()));
    }
    w
}

/// Generates a periodic Blackman-Harris 4-term window of length `size`.
pub fn blackman_harris_window(size: usize) -> Vec<f64> {
    const A0: f64 = 0.35875;
    const A1: f64 = 0.48829;
    const A2: f64 = 0.14128;
    const A3: f64 = 0.01168;
    let mut w = Vec::with_capacity(size);
    let denom = size as f64;
    for i in 0..size {
        let t = 2.0 * PI * (i as f64) / denom;
        w.push(A0 - A1 * t.cos() + A2 * (2.0 * t).cos() - A3 * (3.0 * t).cos());
    }
    w
}

/// Wraps an angle in radians to `[-pi, pi]`.
#[inline]
pub fn wrap_pi(angle: f64) -> f64 {
    let two_pi = 2.0 * PI;
    let mut a = angle;
    a -= two_pi * ((a + PI) / two_pi).floor();
    a
}

/// Precomputed real-valued FFT plan of size `N` backed by a complex FFT of size `N/2`.
/// Cuts forward and inverse FFT compute nearly in half for real audio signals.
#[derive(Debug, Clone)]
pub struct RealFftPlan {
    n: usize,
    half: usize,
    inner: FftPlan,
    twiddles_fwd: Vec<Complex>, // exp(-i * 2*pi*k / N) for k = 0..N/2
}

impl RealFftPlan {
    pub fn new(size: usize) -> Self {
        assert!(size >= 4 && size.is_power_of_two(), "RFFT size must be power of 2 >= 4");
        let half = size / 2;
        let mut twiddles_fwd = Vec::with_capacity(half);
        for k in 0..half {
            let angle = -2.0 * PI * (k as f64) / (size as f64);
            let (s, c) = angle.sin_cos();
            twiddles_fwd.push(Complex::new(c, s));
        }
        Self {
            n: size,
            half,
            inner: FftPlan::new(half),
            twiddles_fwd,
        }
    }

    #[inline]
    pub fn size(&self) -> usize {
        self.n
    }

    #[inline]
    pub fn bins(&self) -> usize {
        self.half + 1
    }

    /// Computes forward RFFT of `time_in[0..N]` into `spec_out[0..N/2+1]`.
    /// Uses `scratch[0..N/2]` with zero heap allocation.
    pub fn forward_real(&self, time_in: &[f64], spec_out: &mut [Complex], scratch: &mut [Complex]) {
        let m = self.half;
        debug_assert_eq!(time_in.len(), self.n);
        debug_assert_eq!(spec_out.len(), m + 1);
        debug_assert_eq!(scratch.len(), m);

        for (k, slot) in scratch.iter_mut().enumerate() {
            slot.re = time_in[2 * k];
            slot.im = time_in[2 * k + 1];
        }
        self.inner.forward(scratch);

        spec_out[0] = Complex::new(scratch[0].re + scratch[0].im, 0.0);
        spec_out[m] = Complex::new(scratch[0].re - scratch[0].im, 0.0);

        for k in 1..m {
            let zk = scratch[k];
            let zmk = scratch[m - k];
            // Z_e = 0.5 * (Z[k] + conj(Z[m - k]))
            let ze_re = 0.5 * (zk.re + zmk.re);
            let ze_im = 0.5 * (zk.im - zmk.im);
            // Z_o = -0.5 * i * (Z[k] - conj(Z[m - k])) = 0.5 * ( (zk.im + zmk.im) + i * (zmk.re - zk.re) )
            let zo_re = 0.5 * (zk.im + zmk.im);
            let zo_im = 0.5 * (zmk.re - zk.re);
            let w = self.twiddles_fwd[k];
            let wre = w.re * zo_re - w.im * zo_im;
            let wim = w.re * zo_im + w.im * zo_re;
            spec_out[k] = Complex::new(ze_re + wre, ze_im + wim);
        }
    }

    /// Computes inverse RFFT of Hermitian `spec_in[0..N/2+1]` into `time_out[0..N]`.
    /// Uses `scratch[0..N/2]` with zero heap allocation.
    pub fn inverse_real(&self, spec_in: &[Complex], time_out: &mut [f64], scratch: &mut [Complex]) {
        let m = self.half;
        debug_assert_eq!(spec_in.len(), m + 1);
        debug_assert_eq!(time_out.len(), self.n);
        debug_assert_eq!(scratch.len(), m);

        let x0 = spec_in[0].re;
        let xm = spec_in[m].re;
        scratch[0] = Complex::new(0.5 * (x0 + xm), 0.5 * (x0 - xm));

        for k in 1..m {
            let xk = spec_in[k];
            let xmk = spec_in[m - k];
            // Z_e = 0.5 * (X[k] + conj(X[m - k]))
            let ze_re = 0.5 * (xk.re + xmk.re);
            let ze_im = 0.5 * (xk.im - xmk.im);
            // diff = 0.5 * (X[k] - conj(X[m - k]))
            let d_re = 0.5 * (xk.re - xmk.re);
            let d_im = 0.5 * (xk.im + xmk.im);
            // Z_o = conj(W_k) * diff
            let w = self.twiddles_fwd[k];
            let zo_re = w.re * d_re + w.im * d_im;
            let zo_im = w.re * d_im - w.im * d_re;
            // Z[k] = Z_e + i * Z_o
            scratch[k] = Complex::new(ze_re - zo_im, ze_im + zo_re);
        }

        self.inner.inverse(scratch);

        for (k, c) in scratch.iter().enumerate() {
            time_out[2 * k] = c.re;
            time_out[2 * k + 1] = c.im;
        }
    }
}
