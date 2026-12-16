//! Phase-continuous oscillators, including polynomial BLEP and additive synthesis.

pub mod additive;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Waveform {
    Saw,
    Pulse,
    Triangle,
}

/// Frequencies are expressed as cycles per sample. No transcendentals in tick.
/// Saw and pulse use PolyBLEP; triangle is an uncorrected reference waveform.
pub struct Oscillator {
    phase: f64,
    increment: f64,
    width: f64,
    waveform: Waveform,
}

impl Oscillator {
    pub fn new(waveform: Waveform) -> Self {
        Self {
            phase: 0.0,
            increment: 0.0,
            width: 0.5,
            waveform,
        }
    }

    pub fn set_increment(&mut self, increment: f64) -> bool {
        if !(0.0..0.5).contains(&increment) {
            return false;
        }
        self.increment = increment;
        true
    }

    pub fn set_width(&mut self, width: f64) -> bool {
        if !(0.05..=0.95).contains(&width) {
            return false;
        }
        self.width = width;
        true
    }

    pub fn set_waveform(&mut self, waveform: Waveform) {
        self.waveform = waveform;
    }

    pub fn reset(&mut self, phase: f64) -> bool {
        if !(0.0..1.0).contains(&phase) {
            return false;
        }
        self.phase = phase;
        true
    }

    pub fn phase(&self) -> f64 {
        self.phase
    }

    pub fn tick(&mut self) -> f32 {
        let t = self.phase;
        let dt = self.increment;
        let sample = match self.waveform {
            Waveform::Saw => 2.0 * t - 1.0 - poly_blep(t, dt),
            Waveform::Pulse => {
                let base = if t < self.width { 1.0 } else { -1.0 };
                let edge = if t >= self.width {
                    t - self.width
                } else {
                    t + 1.0 - self.width
                };
                base + poly_blep(t, dt) - poly_blep(edge, dt)
            }
            Waveform::Triangle => 1.0 - 4.0 * (t - 0.5).abs(),
        };
        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        crate::finite_sample(sample as f32)
    }
}

fn poly_blep(phase: f64, increment: f64) -> f64 {
    if increment <= 0.0 {
        0.0
    } else if phase < increment {
        let x = phase / increment;
        x + x - x * x - 1.0
    } else if phase > 1.0 - increment {
        let x = (phase - 1.0) / increment;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}
