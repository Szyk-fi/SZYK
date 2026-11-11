//! The wear engine: what makes analog analog, as data and pure functions. Nothing here allocates, locks or reads the
//! clock, so every block may call it from the control-rate update on the audio thread.
//!
//! * `rng`: seeded by SERIAL, no global generator
//! * `catalog`, `part`: `PartSpec`, `Part`, `PartState` and the single effective-value rule
//! * `thermal`: self-heating nodes and the warm-up
//! * `rails`: reservoir ripple and sag
//! * `noise`: part-based noise sources
//! * `expconv`: the exponential converter, the first circuit built from parts
pub mod catalog;
pub mod expconv;
pub mod noise;
pub mod part;
pub mod rails;
pub mod rng;
pub mod thermal;

pub use part::{Grade, Part, PartKind, Wear};

/// The environment every part sees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Env {
    /// ambient temperature, Celsius
    pub t_amb: f32,
    /// global AGE, 0 (new, premium parts) to 1 (a very tired instrument)
    pub age: f32,
    /// scales only the random draws (tolerances): 0 is idealised, 1 is as drawn
    pub chaos: f32,
    /// the unit: same design, different tolerances
    pub serial: u32,
}

impl Env {
    /// Freshly built at the calibration temperature, tolerances as drawn.
    pub const NEW: Env = Env { t_amb: 25.0, age: 0.0, chaos: 1.0, serial: 1 };
}

pub const AGE_MAX_YEARS: f32 = 60.0;

/// The AGE control's years display: 0..1 maps to 0..60 years on a log-ish curve (0.5 is about 14 years).
pub fn age_years(age: f32) -> f32 {
    AGE_MAX_YEARS * (10f32.powf(age.clamp(0.0, 1.0)) - 1.0) / 9.0
}
