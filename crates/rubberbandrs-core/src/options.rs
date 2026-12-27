//! Exact `RubberBandOption*` bitflags and typed DSP configuration enums.
//!
//! Values match `/lib/x86_64-linux-gnu/librubberband.so.2` (`rubberband-c.h`)
//! and FFmpeg's `libavfilter/af_rubberband.c`.

pub const OPTION_PROCESS_OFFLINE: i32 = 0x0000_0000;
pub const OPTION_PROCESS_REALTIME: i32 = 0x0000_0001;

pub const OPTION_STRETCH_ELASTIC: i32 = 0x0000_0000;
pub const OPTION_STRETCH_PRECISE: i32 = 0x0000_0010;

pub const OPTION_TRANSIENTS_CRISP: i32 = 0x0000_0000;
pub const OPTION_TRANSIENTS_MIXED: i32 = 0x0000_0100;
pub const OPTION_TRANSIENTS_SMOOTH: i32 = 0x0000_0200;

pub const OPTION_DETECTOR_COMPOUND: i32 = 0x0000_0000;
pub const OPTION_DETECTOR_PERCUSSIVE: i32 = 0x0000_0400;
pub const OPTION_DETECTOR_SOFT: i32 = 0x0000_0800;

pub const OPTION_PHASE_LAMINAR: i32 = 0x0000_0000;
pub const OPTION_PHASE_INDEPENDENT: i32 = 0x0000_2000;

pub const OPTION_THREADING_AUTO: i32 = 0x0000_0000;
pub const OPTION_THREADING_NEVER: i32 = 0x0001_0000;
pub const OPTION_THREADING_ALWAYS: i32 = 0x0002_0000;

pub const OPTION_WINDOW_STANDARD: i32 = 0x0000_0000;
pub const OPTION_WINDOW_SHORT: i32 = 0x0010_0000;
pub const OPTION_WINDOW_LONG: i32 = 0x0020_0000;

pub const OPTION_SMOOTHING_OFF: i32 = 0x0000_0000;
pub const OPTION_SMOOTHING_ON: i32 = 0x0080_0000;

pub const OPTION_FORMANT_SHIFTED: i32 = 0x0000_0000;
pub const OPTION_FORMANT_PRESERVED: i32 = 0x0100_0000;

pub const OPTION_PITCH_HIGH_SPEED: i32 = 0x0000_0000;
pub const OPTION_PITCH_HIGH_QUALITY: i32 = 0x0200_0000;
pub const OPTION_PITCH_HIGH_CONSISTENCY: i32 = 0x0400_0000;

pub const OPTION_CHANNELS_APART: i32 = 0x0000_0000;
pub const OPTION_CHANNELS_TOGETHER: i32 = 0x1000_0000;

pub const OPTION_ENGINE_FASTER: i32 = 0x0000_0000;
pub const OPTION_ENGINE_FINER: i32 = 0x2000_0000;

const MASK_TRANSIENTS: i32 = OPTION_TRANSIENTS_MIXED | OPTION_TRANSIENTS_SMOOTH;
const MASK_DETECTOR: i32 = OPTION_DETECTOR_PERCUSSIVE | OPTION_DETECTOR_SOFT;
const MASK_PHASE: i32 = OPTION_PHASE_INDEPENDENT;
const MASK_WINDOW: i32 = OPTION_WINDOW_SHORT | OPTION_WINDOW_LONG;
const MASK_FORMANT: i32 = OPTION_FORMANT_PRESERVED;
const MASK_PITCH: i32 = OPTION_PITCH_HIGH_QUALITY | OPTION_PITCH_HIGH_CONSISTENCY;

/// Processing mode matching `RubberBandOptionProcess*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProcessMode {
    Offline,
    #[default]
    RealTime,
}

/// Transient detection sensitivity matching `RubberBandOptionTransients*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TransientsMode {
    #[default]
    Crisp,
    Mixed,
    Smooth,
}

/// Transient detector algorithm matching `RubberBandOptionDetector*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DetectorMode {
    #[default]
    Compound,
    Percussive,
    Soft,
}

/// Phase-locking mode matching `RubberBandOptionPhase*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PhaseMode {
    #[default]
    Laminar,
    Independent,
}

/// Analysis window sizing matching `RubberBandOptionWindow*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WindowMode {
    #[default]
    Standard,
    Short,
    Long,
}

/// Formant preservation mode matching `RubberBandOptionFormant*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FormantMode {
    #[default]
    Shifted,
    Preserved,
}

/// Pitch quality mode matching `RubberBandOptionPitch*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PitchMode {
    #[default]
    HighSpeed,
    HighQuality,
    HighConsistency,
}

/// Engine generation matching `RubberBandOptionEngine*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EngineMode {
    #[default]
    Faster,
    Finer,
}

impl TransientsMode {
    pub fn from_options(bits: i32) -> Self {
        match bits & MASK_TRANSIENTS {
            OPTION_TRANSIENTS_MIXED => Self::Mixed,
            OPTION_TRANSIENTS_SMOOTH => Self::Smooth,
            _ => Self::Crisp,
        }
    }
}

impl DetectorMode {
    pub fn from_options(bits: i32) -> Self {
        match bits & MASK_DETECTOR {
            OPTION_DETECTOR_PERCUSSIVE => Self::Percussive,
            OPTION_DETECTOR_SOFT => Self::Soft,
            _ => Self::Compound,
        }
    }
}

impl PhaseMode {
    pub fn from_options(bits: i32) -> Self {
        match bits & MASK_PHASE {
            OPTION_PHASE_INDEPENDENT => Self::Independent,
            _ => Self::Laminar,
        }
    }
}

impl WindowMode {
    pub fn from_options(bits: i32) -> Self {
        match bits & MASK_WINDOW {
            OPTION_WINDOW_SHORT => Self::Short,
            OPTION_WINDOW_LONG => Self::Long,
            _ => Self::Standard,
        }
    }
}

impl FormantMode {
    pub fn from_options(bits: i32) -> Self {
        match bits & MASK_FORMANT {
            OPTION_FORMANT_PRESERVED => Self::Preserved,
            _ => Self::Shifted,
        }
    }
}

impl PitchMode {
    pub fn from_options(bits: i32) -> Self {
        match bits & MASK_PITCH {
            OPTION_PITCH_HIGH_QUALITY => Self::HighQuality,
            OPTION_PITCH_HIGH_CONSISTENCY => Self::HighConsistency,
            _ => Self::HighSpeed,
        }
    }
}

/// Parsed options for a `RubberBandStretcher`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StretcherOptions {
    pub process: ProcessMode,
    pub precise_stretch: bool,
    pub transients: TransientsMode,
    pub detector: DetectorMode,
    pub phase: PhaseMode,
    pub window: WindowMode,
    pub smoothing: bool,
    pub formant: FormantMode,
    pub pitch: PitchMode,
    pub channels_together: bool,
    pub engine: EngineMode,
}

impl Default for StretcherOptions {
    fn default() -> Self {
        Self::from_bits(OPTION_PROCESS_REALTIME)
    }
}

impl StretcherOptions {
    pub fn from_bits(bits: i32) -> Self {
        Self {
            process: if (bits & OPTION_PROCESS_REALTIME) != 0 {
                ProcessMode::RealTime
            } else {
                ProcessMode::Offline
            },
            precise_stretch: (bits & OPTION_STRETCH_PRECISE) != 0,
            transients: TransientsMode::from_options(bits),
            detector: DetectorMode::from_options(bits),
            phase: PhaseMode::from_options(bits),
            window: WindowMode::from_options(bits),
            smoothing: (bits & OPTION_SMOOTHING_ON) != 0,
            formant: FormantMode::from_options(bits),
            pitch: PitchMode::from_options(bits),
            channels_together: (bits & OPTION_CHANNELS_TOGETHER) != 0,
            engine: if (bits & OPTION_ENGINE_FINER) != 0 {
                EngineMode::Finer
            } else {
                EngineMode::Faster
            },
        }
    }

    pub fn engine_version(self) -> i32 {
        match self.engine {
            EngineMode::Faster => 2,
            EngineMode::Finer => 3,
        }
    }
}

/// Simplified configuration for the high-level Rust facade API.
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

    pub fn to_options(self) -> StretcherOptions {
        StretcherOptions {
            transients: self.transients,
            phase: self.phase,
            formant: self.formant,
            ..StretcherOptions::default()
        }
    }
}
