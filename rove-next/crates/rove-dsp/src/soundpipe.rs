// The MIT License (MIT)
//
// Copyright (c) 2020 Paul Batchelor
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in
// all copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
// THE SOFTWARE.
//
//! Pinned Soundpipe modules/samphold.c and modules/port.c.
//! Coefficient preparation stays outside the sample-domain no_std library.
pub mod buffer_fx;
pub mod envelopes;
pub mod morph_bank;
pub mod oversampled;
pub mod segments;
pub mod sequence;
pub mod signal_math;
pub mod slice_tools;
pub mod stereo_pan;
pub mod timing;

use crate::finite_sample;

/// Unlike edge-triggered sample-and-hold, this updates on every nonzero trigger.
#[derive(Default)]
pub struct TrackHold {
    value: f32,
}

impl TrackHold {
    pub fn tick(&mut self, trigger: f32, input: f32) -> f32 {
        if finite_sample(trigger) != 0.0 {
            self.value = finite_sample(input);
        }
        self.value
    }
}

/// Original half-time smoothing recurrence with a supplied prepared pole.
pub struct Port {
    pole: f32,
    value: f32,
}

impl Port {
    pub fn new(pole: f32) -> Option<Self> {
        (0.0..1.0)
            .contains(&pole)
            .then_some(Self { pole, value: 0.0 })
    }

    pub fn set_pole(&mut self, pole: f32) -> bool {
        if !(0.0..1.0).contains(&pole) {
            return false;
        }
        self.pole = pole;
        true
    }

    pub fn reset(&mut self, value: f32) {
        self.value = finite_sample(value);
    }

    pub fn tick(&mut self, input: f32) -> f32 {
        self.value =
            finite_sample((1.0 - self.pole) * finite_sample(input) + self.pole * self.value);
        self.value
    }
}

/// Soundpipe tgate: a retriggerable gate whose duration is prepared in samples.
/// A true trigger restarts the timer even while the gate is active.
#[derive(Default)]
pub struct TimedGate {
    remaining: u32,
}

impl TimedGate {
    pub fn reset(&mut self) {
        self.remaining = 0;
    }

    pub fn tick(&mut self, trigger: bool, duration: u32) -> bool {
        if trigger {
            self.remaining = duration;
        }
        if self.remaining == 0 {
            false
        } else {
            self.remaining -= 1;
            true
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountMode {
    Loop,
    Once,
}

/// Soundpipe count: -1 before the first trigger, 0..length-1 during
/// a sequence and -2 after the extra trigger in one-shot mode.
pub struct TriggerCounter {
    length: i32,
    position: i32,
    mode: CountMode,
}

impl TriggerCounter {
    pub fn new(length: i32, mode: CountMode) -> Option<Self> {
        (length > 0).then_some(Self {
            length,
            position: -1,
            mode,
        })
    }

    /// Reconfiguration starts a new sequence. Invalid length changes nothing.
    pub fn configure(&mut self, length: i32, mode: CountMode) -> bool {
        if length <= 0 {
            return false;
        }
        self.length = length;
        self.mode = mode;
        self.reset();
        true
    }

    pub fn reset(&mut self) {
        self.position = -1;
    }

    pub fn tick(&mut self, trigger: bool) -> i32 {
        if trigger && self.position != -2 {
            if self.position == self.length - 1 {
                self.position = match self.mode {
                    CountMode::Loop => 0,
                    CountMode::Once => -2,
                };
            } else {
                self.position += 1;
            }
        }
        self.position
    }
}

/// Soundpipe trand: choose a value on each nonzero trigger and hold it.
/// Uses the shared per-instance stmlib RNG, not Soundpipe's global RNG.
pub struct TriggerRandom {
    random: crate::stmlib::Random,
    minimum: f32,
    maximum: f32,
    value: f32,
}

impl TriggerRandom {
    pub fn new(seed: u32) -> Self {
        Self {
            random: crate::stmlib::Random::new(seed),
            minimum: 0.0,
            maximum: 1.0,
            value: 0.0,
        }
    }

    /// New bounds apply on the next trigger. The currently held value remains.
    pub fn configure(&mut self, minimum: f32, maximum: f32) -> bool {
        if !minimum.is_finite() || !maximum.is_finite() || minimum > maximum {
            return false;
        }
        self.minimum = minimum;
        self.maximum = maximum;
        true
    }

    pub fn reset(&mut self, seed: u32) {
        self.random = crate::stmlib::Random::new(seed);
        self.value = 0.0;
    }

    pub fn tick(&mut self, trigger: bool) -> f32 {
        if trigger {
            // f64 avoids overflow even for opposite-sign extreme f32 bounds.
            let fraction = f64::from(self.random.word()) / 4_294_967_296.0;
            let minimum = f64::from(self.minimum);
            let maximum = f64::from(self.maximum);
            self.value = (minimum + fraction * (maximum - minimum)) as f32;
        }
        self.value
    }
}

/// Soundpipe switch: toggle between two inputs on each true trigger.
/// Pass discrete pulses for edge-triggered use. No automatic crossfade.
#[derive(Default)]
pub struct TriggerSwitch {
    second: bool,
}

impl TriggerSwitch {
    pub fn reset(&mut self) {
        self.second = false;
    }

    pub fn tick(&mut self, trigger: bool, first: f32, second: f32) -> f32 {
        if trigger {
            self.second = !self.second;
        }
        finite_sample(if self.second { second } else { first })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbabilityMode {
    Pulse,
    Hold,
}

/// Soundpipe maygate: randomly accept or reject triggers, optionally holding
/// the result between triggers. Uses an instance-local random stream.
pub struct ProbabilityGate {
    random: crate::stmlib::Random,
    probability: f32,
    mode: ProbabilityMode,
    held: bool,
}

impl ProbabilityGate {
    pub fn new(seed: u32) -> Self {
        Self {
            random: crate::stmlib::Random::new(seed),
            probability: 0.0,
            mode: ProbabilityMode::Hold,
            held: false,
        }
    }

    pub fn configure(&mut self, probability: f32, mode: ProbabilityMode) -> bool {
        if !(0.0..=1.0).contains(&probability) {
            return false;
        }
        self.probability = probability;
        self.mode = mode;
        true
    }

    pub fn reset(&mut self, seed: u32) {
        self.random = crate::stmlib::Random::new(seed);
        self.held = false;
    }

    pub fn tick(&mut self, trigger: bool) -> bool {
        if trigger {
            let draw = f64::from(self.random.word()) / 4_294_967_296.0;
            self.held = draw < f64::from(self.probability);
            self.held
        } else {
            self.mode == ProbabilityMode::Hold && self.held
        }
    }
}

#[cfg(test)]
mod trigger_tests {
    use super::{
        CountMode, ProbabilityGate, ProbabilityMode, TimedGate, TriggerCounter, TriggerRandom,
        TriggerSwitch,
    };

    #[test]
    fn timed_gate_retrigger_and_zero_length() {
        let mut gate = TimedGate::default();
        assert!(!gate.tick(false, 3));
        assert!(gate.tick(true, 3));
        assert!(gate.tick(false, 3));
        assert!(gate.tick(true, 2));
        assert!(gate.tick(false, 99));
        assert!(!gate.tick(false, 99));
        assert!(gate.tick(true, u32::MAX));
        assert!(!gate.tick(true, 0));
        assert!(gate.tick(true, 2));
        gate.reset();
        assert!(!gate.tick(false, 2));
    }

    #[test]
    fn count_loop_and_one_shot() -> Result<(), &'static str> {
        let mut counter = TriggerCounter::new(3, CountMode::Loop).ok_or("counter")?;
        assert_eq!(counter.tick(false), -1);
        assert_eq!(
            core::array::from_fn::<_, 5, _>(|_| counter.tick(true)),
            [0, 1, 2, 0, 1]
        );
        assert!(!counter.configure(0, CountMode::Once));
        assert_eq!(counter.tick(false), 1);
        assert!(counter.configure(2, CountMode::Once));
        assert_eq!(
            core::array::from_fn::<_, 4, _>(|_| counter.tick(true)),
            [0, 1, -2, -2]
        );
        assert_eq!(counter.tick(false), -2);
        counter.reset();
        assert_eq!(counter.tick(false), -1);
        assert_eq!(counter.tick(true), 0);
        assert!(TriggerCounter::new(-1, CountMode::Loop).is_none());
        Ok(())
    }

    #[test]
    fn random_hold_range_and_reproducibility() {
        let mut a = TriggerRandom::new(7);
        let mut b = TriggerRandom::new(7);
        assert!(a.configure(-2.0, 3.0));
        assert!(b.configure(-2.0, 3.0));
        assert_eq!(a.tick(false), 0.0);
        for _ in 0..4096 {
            let value = a.tick(true);
            assert!((-2.0..=3.0).contains(&value));
            assert_eq!(value, b.tick(true));
            assert_eq!(value, a.tick(false));
        }
        assert!(!a.configure(3.0, -2.0));
        assert!(!a.configure(f32::NAN, 1.0));
        assert_eq!(a.tick(true), b.tick(true));
        assert!(a.configure(-f32::MAX, f32::MAX));
        for _ in 0..4096 {
            assert!(a.tick(true).is_finite());
        }
        assert!(a.configure(0.5, 0.5));
        assert_eq!(a.tick(true), 0.5);
        a.reset(7);
        assert!(a.configure(-2.0, 3.0));
        b.reset(7);
        assert_eq!(a.tick(true), b.tick(true));
    }

    #[test]
    fn switch_toggles_and_sanitizes_selected_input() {
        let mut switch = TriggerSwitch::default();
        assert_eq!(switch.tick(false, 0.25, 0.75), 0.25);
        assert_eq!(switch.tick(true, 0.25, 0.75), 0.75);
        assert_eq!(switch.tick(false, 0.5, 1.0), 1.0);
        assert_eq!(switch.tick(true, 0.5, 1.0), 0.5);
        assert_eq!(switch.tick(true, 0.5, f32::NAN), 0.0);
        switch.reset();
        assert_eq!(switch.tick(false, 0.25, 0.75), 0.25);
    }

    #[test]
    fn probability_endpoints_hold_and_seed() {
        let mut gate = ProbabilityGate::new(123);
        assert!((0..100).all(|_| !gate.tick(true)));
        assert!(gate.configure(1.0, ProbabilityMode::Hold));
        assert!(gate.tick(true));
        assert!(gate.tick(false));
        assert!(!gate.configure(f32::NAN, ProbabilityMode::Pulse));
        assert!(gate.tick(false));
        assert!(gate.configure(1.0, ProbabilityMode::Pulse));
        assert!(gate.tick(true));
        assert!(!gate.tick(false));

        let mut other = ProbabilityGate::new(123);
        gate.reset(123);
        assert!(gate.configure(0.25, ProbabilityMode::Pulse));
        assert!(other.configure(0.25, ProbabilityMode::Pulse));
        let mut hits = 0;
        for _ in 0..4096 {
            let hit = gate.tick(true);
            assert_eq!(hit, other.tick(true));
            assert!(!gate.tick(false));
            hits += i32::from(hit);
        }
        assert!((850..=1200).contains(&hits));
    }
}
