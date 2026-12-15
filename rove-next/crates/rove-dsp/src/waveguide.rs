//! Original bounded Karplus-Strong/waveguide utility.
//! Caller-owned delay storage is exclusively borrowed for the voice lifetime.
//! Delay is explicit; damping and dispersion contribute additional phase lag.

use crate::{delay::DelayCursor, finite_sample, stmlib::Random};

#[derive(Clone, Copy, Debug)]
pub struct StringControl {
    delay: f64,
    feedback: f32,
    damping: f32,
    dispersion: Option<f32>,
}

impl StringControl {
    /// Delay in samples; feedback is the per-round-trip gain.
    /// Damping blends the previous tap (0..=0.5). Some(a) enables a
    /// first-order allpass with coefficient a; None bypasses it.
    pub fn new(
        delay: f64,
        feedback: f32,
        damping: f32,
        dispersion: Option<f32>,
    ) -> Option<Self> {
        if !delay.is_finite()
            || delay < 2.0
            || !(0.0..1.0).contains(&feedback)
            || !(0.0..=0.5).contains(&damping)
            || dispersion.is_some_and(|a| !(-0.8..=0.8).contains(&a))
        {
            return None;
        }
        Some(Self {
            delay,
            feedback,
            damping,
            dispersion,
        })
    }

    /// Convert requested frequency to the nominal delay. Does not
    /// compensate for phase delay from damping or allpass dispersion.
    pub fn from_frequency(
        sample_rate: u32,
        hz: f64,
        feedback: f32,
        damping: f32,
        dispersion: Option<f32>,
    ) -> Option<Self> {
        if sample_rate == 0 || !hz.is_finite() || hz <= 0.0 {
            return None;
        }
        Self::new(f64::from(sample_rate) / hz, feedback, damping, dispersion)
    }
}

#[derive(Default)]
struct Dispersion {
    input: f32,
    output: f32,
}

impl Dispersion {
    fn tick(&mut self, input: f32, coefficient: Option<f32>) -> f32 {
        if let Some(a) = coefficient {
            let output = finite_sample(a * input + self.input - a * self.output);
            self.input = input;
            self.output = output;
            output
        } else {
            *self = Self::default();
            input
        }
    }
}

/// Detached state for a prepared, exclusively owned delay buffer.
/// Reset invalidates history in constant time; stale slots are never read.
pub struct WaveguideState {
    capacity: usize,
    valid: usize,
    cursor: DelayCursor,
    previous_tap: f32,
    dispersion: Dispersion,
    random: Random,
    remaining_noise: usize,
    accent: f32,
}

impl WaveguideState {
    pub fn new(capacity: usize, seed: u32) -> Option<Self> {
        if capacity < 3 {
            return None;
        }
        Some(Self {
            capacity,
            valid: 0,
            cursor: DelayCursor::default(),
            previous_tap: 0.0,
            dispersion: Dispersion::default(),
            random: Random::new(seed),
            remaining_noise: 0,
            accent: 0.0,
        })
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Arm a finite noise burst, replacing any pending burst. The caller
    /// chooses the length, normally approximately one nominal period.
    pub fn pluck(&mut self, samples: usize, accent: f32) -> bool {
        if samples == 0 || samples > self.capacity() || !(0.0..=1.0).contains(&accent) {
            return false;
        }
        self.remaining_noise = samples;
        self.accent = accent;
        true
    }

    /// Constant-time logical reset; retains the current PRNG sequence.
    pub fn reset(&mut self) {
        self.cursor = DelayCursor::default();
        self.valid = 0;
        self.previous_tap = 0.0;
        self.dispersion = Dispersion::default();
        self.remaining_noise = 0;
        self.accent = 0.0;
    }

    fn read(&self, storage: &[f32], delay: usize) -> Option<f32> {
        if delay > self.valid {
            Some(0.0)
        } else {
            self.cursor.read(storage, delay)
        }
    }

    /// Return (delayed string signal, dry excitation). Rejected delay
    /// controls consume neither cursor nor random state. No allocation.
    /// Keep coefficients static or smoothly modulated for predictable
    /// loop behavior; abrupt changes can create audible transients.
    pub fn tick(
        &mut self,
        storage: &mut [f32],
        input: f32,
        control: StringControl,
    ) -> Option<(f32, f32)> {
        if storage.len() != self.capacity || control.delay > (self.capacity() - 1) as f64 {
            return None;
        }
        let whole = control.delay as usize;
        let fraction = (control.delay - whole as f64) as f32;
        let a = self.read(storage, whole)?;
        let b = self.read(storage, whole.checked_add(1)?)?;
        let tap = finite_sample(a + (b - a) * fraction);
        let damped = tap * (1.0 - control.damping) + self.previous_tap * control.damping;
        self.previous_tap = tap;
        let dispersed = self.dispersion.tick(damped, control.dispersion);
        let noise = if self.remaining_noise > 0 {
            self.remaining_noise -= 1;
            (2.0 * self.random.unit() - 1.0) * self.accent
        } else {
            0.0
        };
        let excitation = (finite_sample(input) + noise).clamp(-8.0, 8.0);
        let write = (excitation + dispersed * control.feedback).clamp(-8.0, 8.0);
        self.cursor.write_sample(storage, write)?;
        self.valid = self.valid.saturating_add(1).min(self.capacity);
        Some((tap, excitation))
    }
}

/// Borrowing convenience wrapper around the same detached waveguide state.
pub struct Waveguide<'a> {
    storage: &'a mut [f32],
    state: WaveguideState,
}

impl<'a> Waveguide<'a> {
    pub fn new(storage: &'a mut [f32], seed: u32) -> Option<Self> {
        let state = WaveguideState::new(storage.len(), seed)?;
        storage.fill(0.0);
        Some(Self { storage, state })
    }

    pub fn capacity(&self) -> usize {
        self.state.capacity()
    }

    pub fn pluck(&mut self, samples: usize, accent: f32) -> bool {
        self.state.pluck(samples, accent)
    }

    /// Retain the original explicit clearing behavior.
    pub fn reset(&mut self) {
        self.storage.fill(0.0);
        self.state.reset();
    }

    pub fn tick(&mut self, input: f32, control: StringControl) -> Option<(f32, f32)> {
        self.state.tick(self.storage, input, control)
    }
}
