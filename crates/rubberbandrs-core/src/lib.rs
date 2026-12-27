#![forbid(unsafe_code)]

//! Core time-stretching and pitch-shifting abstractions for `rubberbandrs`.

/// Transient detection sensitivity matching `RubberBandOptionTransients*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransientsMode {
    Crisp,
    Mixed,
    Smooth,
}

/// Phase-locking mode matching `RubberBandOptionPhase*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhaseMode {
    Laminar,
    Independent,
}

/// Formant preservation mode matching `RubberBandOptionFormant*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormantMode {
    Shifted,
    Preserved,
}

/// Configuration for a pure-Rust stretcher instance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StretcherConfig {
    pub sample_rate: u32,
    pub channels: usize,
    pub time_ratio: f64,
    pub pitch_scale: f64,
    pub transients: TransientsMode,
    pub phase: PhaseMode,
    pub formant: FormantMode,
}

impl StretcherConfig {
    pub fn new(sample_rate: u32, channels: usize) -> Self {
        Self {
            sample_rate,
            channels,
            time_ratio: 1.0,
            pitch_scale: 1.0,
            transients: TransientsMode::Crisp,
            phase: PhaseMode::Laminar,
            formant: FormantMode::Shifted,
        }
    }
}

/// Version string reported by `rubberbandrs`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
