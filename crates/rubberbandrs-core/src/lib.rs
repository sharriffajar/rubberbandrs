#![forbid(unsafe_code)]

//! Pure-Rust STFT phase vocoder, transient detector, formant preservation,
//! and windowed-sinc resampler core for `rubberbandrs`.

pub mod fft;
pub mod options;
pub mod resampler;
pub mod stretcher;

pub use options::{
    DetectorMode, EngineMode, FormantMode, PhaseMode, PitchMode, ProcessMode, StretcherConfig,
    StretcherOptions, TransientsMode, WindowMode, OPTION_CHANNELS_APART, OPTION_CHANNELS_TOGETHER,
    OPTION_DETECTOR_COMPOUND, OPTION_DETECTOR_PERCUSSIVE, OPTION_DETECTOR_SOFT,
    OPTION_ENGINE_FASTER, OPTION_ENGINE_FINER, OPTION_FORMANT_PRESERVED, OPTION_FORMANT_SHIFTED,
    OPTION_PHASE_INDEPENDENT, OPTION_PHASE_LAMINAR, OPTION_PITCH_HIGH_CONSISTENCY,
    OPTION_PITCH_HIGH_QUALITY, OPTION_PITCH_HIGH_SPEED, OPTION_PROCESS_OFFLINE,
    OPTION_PROCESS_REALTIME, OPTION_SMOOTHING_OFF, OPTION_SMOOTHING_ON, OPTION_STRETCH_ELASTIC,
    OPTION_STRETCH_PRECISE, OPTION_THREADING_ALWAYS, OPTION_THREADING_AUTO,
    OPTION_THREADING_NEVER, OPTION_TRANSIENTS_CRISP, OPTION_TRANSIENTS_MIXED,
    OPTION_TRANSIENTS_SMOOTH, OPTION_WINDOW_LONG, OPTION_WINDOW_SHORT, OPTION_WINDOW_STANDARD,
};
pub use stretcher::RubberBandStretcher;

/// Version string reported by `rubberbandrs`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
