//! Soundpipe timing adaptations (MIT, Paul Batchelor 2020; notice in parent).
//! Pinned 3efb43bdabd0ed23b17c694292b5a79f1692a3ea:
//! modules/dmetro.c, clock.c, timer.c, dtrig.c and phasor.c.
//! Explicit discrete triggers and validated sample-domain durations.

/// Immediate pulse, then a periodic sample countdown. A true reset
/// emits a pulse immediately and reschedules the next pulse.
pub struct IntervalClock {
    period: u32,
    remaining: u32,
}

impl IntervalClock {
    pub fn new(period: u32) -> Option<Self> {
        (period != 0).then_some(Self {
            period,
            remaining: 0,
        })
    }

    /// Retains Soundpipe's floor(seconds * rate) + 1 convention.
    pub fn period_seconds(sample_rate: u32, seconds: f64) -> Option<u32> {
        if !(8000..=192000).contains(&sample_rate) || !seconds.is_finite() || seconds < 0.0 {
            return None;
        }
        let samples = seconds * f64::from(sample_rate);
        if samples >= f64::from(u32::MAX) {
            return None;
        }
        (samples as u32).checked_add(1)
    }

    /// A tempo is quarter-note BPM, subdivision is pulses per quarter.
    pub fn period_tempo(sample_rate: u32, bpm: f64, subdivision: u32) -> Option<u32> {
        if !bpm.is_finite() || bpm <= 0.0 || !(1..=128).contains(&subdivision) {
            return None;
        }
        let pulses = bpm * f64::from(subdivision);
        if !pulses.is_finite() {
            return None;
        }
        Self::period_seconds(sample_rate, 60.0 / pulses)
    }

    /// Change the period loaded at the next pulse, without resetting phase.
    pub fn set_period(&mut self, period: u32) -> bool {
        if period == 0 {
            return false;
        }
        self.period = period;
        true
    }

    pub fn reset(&mut self) {
        self.remaining = 0;
    }

    pub fn tick(&mut self, reset: bool) -> bool {
        if reset || self.remaining == 0 {
            self.remaining = self.period - 1;
            true
        } else {
            self.remaining -= 1;
            false
        }
    }
}

/// Alternating start/stop triggers measure and hold elapsed sample counts.
/// A saturating 64-bit counter replaces the original limited C counter.
#[derive(Default)]
pub struct TriggerTimer {
    running: bool,
    position: u64,
    elapsed: u64,
}

impl TriggerTimer {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn tick(&mut self, trigger: bool) -> u64 {
        if trigger {
            if self.running {
                self.elapsed = self.position;
                self.running = false;
            } else {
                self.position = 0;
                self.running = true;
            }
        }
        if self.running {
            self.position = self.position.saturating_add(1);
        }
        self.elapsed
    }

    pub fn running(&self) -> bool {
        self.running
    }
}

/// Trigger intervals are exact, nonzero sample counts. The first pulse
/// follows the explicit leading delay; interval i is the time to the
/// next pulse, including the wrap interval in loop mode. A true trigger
/// restarts the sequence. No table is copied or allocated in the callback.
pub struct TriggerPattern<'a> {
    intervals: &'a [u32],
    looped: bool,
    delay: u32,
    next: usize,
    remaining: u32,
    active: bool,
}

impl<'a> TriggerPattern<'a> {
    pub fn new(intervals: &'a [u32], delay: u32, looped: bool) -> Option<Self> {
        if !(1..=65536).contains(&intervals.len()) || intervals.contains(&0) {
            return None;
        }
        Some(Self {
            intervals,
            looped,
            delay,
            next: 0,
            remaining: 0,
            active: false,
        })
    }

    pub fn reset(&mut self) {
        self.next = 0;
        self.remaining = 0;
        self.active = false;
    }

    pub fn tick(&mut self, trigger: bool) -> bool {
        if trigger {
            self.next = 0;
            self.remaining = self.delay;
            self.active = true;
        }
        if !self.active {
            return false;
        }
        if self.remaining != 0 {
            self.remaining -= 1;
            return false;
        }
        let Some(&interval) = self.intervals.get(self.next) else {
            self.active = false;
            return false;
        };
        self.next += 1;
        if self.next == self.intervals.len() {
            if self.looped {
                self.next = 0;
            } else {
                self.active = false;
            }
        }
        self.remaining = interval - 1;
        true
    }
}

/// Non-bandlimited phase generator for control and table addressing.
/// Returns the previous phase before advancing. Reverse rate is allowed.
pub struct Phasor {
    phase: f64,
    initial: f64,
    step: f64,
}

impl Phasor {
    pub fn new(sample_rate: u32, frequency: f64, phase: f64) -> Option<Self> {
        if !(0.0..1.0).contains(&phase) {
            return None;
        }
        let mut engine = Self {
            phase,
            initial: phase,
            step: 0.0,
        };
        engine
            .set_frequency(sample_rate, frequency)
            .then_some(engine)
    }

    pub fn set_frequency(&mut self, sample_rate: u32, frequency: f64) -> bool {
        let rate = f64::from(sample_rate);
        if !(8000..=192000).contains(&sample_rate) || !(-rate..=rate).contains(&frequency) {
            return false;
        }
        self.step = frequency / rate;
        true
    }

    pub fn reset(&mut self) {
        self.phase = self.initial;
    }

    pub fn tick(&mut self) -> f64 {
        let output = self.phase;
        self.phase += self.step;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        } else if self.phase < 0.0 {
            self.phase += 1.0;
        }
        // A tiny negative phase may round to exactly 1 after adding 1.
        if self.phase >= 1.0 {
            self.phase = 0.0;
        }
        output
    }
}

#[cfg(test)]
mod tests {
    use super::{IntervalClock, Phasor, TriggerPattern, TriggerTimer};

    #[test]
    fn immediate_periodic_and_forced_pulses() -> Result<(), &'static str> {
        assert_eq!(IntervalClock::period_seconds(48000, 0.5), Some(24001));
        assert_eq!(IntervalClock::period_tempo(48000, 120.0, 4), Some(6001));
        assert!(IntervalClock::period_seconds(48000, f64::MAX).is_none());
        assert!(IntervalClock::period_tempo(48000, f64::MAX, 128).is_none());
        assert!(IntervalClock::new(0).is_none());
        let mut clock = IntervalClock::new(3).ok_or("period")?;
        assert!(clock.tick(false));
        assert!(!clock.tick(false));
        assert!(clock.set_period(2));
        assert!(!clock.set_period(0));
        assert!(!clock.tick(false));
        assert!(clock.tick(false));
        assert!(clock.tick(true));
        assert!(!clock.tick(false));
        assert!(clock.tick(false));
        Ok(())
    }

    #[test]
    fn timer_holds_until_next_measurement() {
        let mut timer = TriggerTimer::default();
        assert_eq!(timer.tick(true), 0);
        assert!(timer.running());
        for _ in 0..7 {
            assert_eq!(timer.tick(false), 0);
        }
        assert_eq!(timer.tick(true), 8);
        assert!(!timer.running());
        assert_eq!(timer.tick(false), 8);
        assert_eq!(timer.tick(true), 8);
        assert_eq!(timer.tick(true), 1);
        timer.reset();
        assert_eq!(timer.tick(false), 0);
    }

    #[test]
    fn delayed_pattern_loops_and_restarts() -> Result<(), &'static str> {
        let intervals = [2, 3];
        let mut pattern = TriggerPattern::new(&intervals, 1, true).ok_or("pattern")?;
        assert!(!pattern.tick(false));
        for (i, expected) in [false, true, false, true, false, false, true]
            .into_iter()
            .enumerate()
        {
            assert_eq!(pattern.tick(i == 0), expected);
        }
        assert!(!pattern.tick(true));
        assert!(pattern.tick(false));
        let mut once = TriggerPattern::new(&intervals, 0, false).ok_or("pattern")?;
        assert!(once.tick(true));
        assert!(!once.tick(false));
        assert!(once.tick(false));
        assert!((0..20).all(|_| !once.tick(false)));
        assert!(TriggerPattern::new(&[1, 0], 0, false).is_none());
        Ok(())
    }

    #[test]
    fn phasor_forward_reverse_reset_and_invalid_rate() -> Result<(), &'static str> {
        let mut phase = Phasor::new(48000, 12000.0, 0.0).ok_or("phase")?;
        for expected in [0.0, 0.25, 0.5, 0.75, 0.0] {
            assert_eq!(phase.tick(), expected);
        }
        assert!(!phase.set_frequency(48000, f64::NAN));
        assert_eq!(phase.tick(), 0.25);
        assert!(phase.set_frequency(48000, -12000.0));
        phase.reset();
        for expected in [0.0, 0.75, 0.5, 0.25, 0.0] {
            assert_eq!(phase.tick(), expected);
        }
        Ok(())
    }
}
