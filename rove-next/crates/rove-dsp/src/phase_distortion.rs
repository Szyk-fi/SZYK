//! Original phase distortion using the prepared MSFA sine lookup.
use crate::{finite_sample, msfa::sine::Sine};

#[derive(Clone, Copy, Debug)]
pub struct PhaseControl {
    increment: f64,
    breakpoint: f64,
    modulation: f64,
}

impl PhaseControl {
    /// Cycles per sample, half-cycle breakpoint, and phase offset in cycles.
    pub fn new(increment: f64, breakpoint: f64, modulation: f64) -> Option<Self> {
        if !(0.0..=0.25).contains(&increment)
            || !(0.05..=0.95).contains(&breakpoint)
            || !(-8.0..=8.0).contains(&modulation)
        {
            return None;
        }
        Some(Self {
            increment,
            breakpoint,
            modulation,
        })
    }
}

/// Continuous monotonic phase map, with 0.5 as the neutral breakpoint.
pub fn distort(phase: f64, breakpoint: f64) -> Option<f64> {
    if !(0.0..=1.0).contains(&phase) || !(0.05..=0.95).contains(&breakpoint) {
        return None;
    }
    Some(warp(phase, breakpoint))
}

fn warp(phase: f64, breakpoint: f64) -> f64 {
    if phase < breakpoint {
        0.5 * phase / breakpoint
    } else {
        0.5 + 0.5 * (phase - breakpoint) / (1.0 - breakpoint)
    }
}

fn sine(table: &Sine, phase: f64) -> f32 {
    // All callers constrain phase to a small finite range.
    let fraction = phase - f64::from(phase as i32);
    let wrapped = if fraction < 0.0 {
        fraction + 1.0
    } else {
        fraction
    };
    let q24 = (wrapped * 16_777_216.0) as u32;
    table.lookup(q24) as f32 / 16_777_216.0
}

/// Independent phase state; the prepared sine table may be shared.
#[derive(Clone, Copy, Debug, Default)]
pub struct PhaseOscillator {
    phase: f64,
}

impl PhaseOscillator {
    pub fn phase(&self) -> f64 {
        self.phase
    }

    pub fn reset(&mut self, phase: f64) -> bool {
        if !(0.0..1.0).contains(&phase) {
            return false;
        }
        self.phase = phase;
        true
    }

    /// Quadrature sine/cosine from the same distorted phase.
    /// Caller smooths controls. Strong distortion and modulation may alias.
    pub fn tick(&mut self, table: &Sine, control: PhaseControl) -> (f32, f32) {
        let phase = warp(self.phase, control.breakpoint) + control.modulation;
        let output = (sine(table, phase), sine(table, phase + 0.25));
        self.phase += control.increment;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        (finite_sample(output.0), finite_sample(output.1))
    }
}
