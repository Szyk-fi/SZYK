/*
MIT License

Copyright (c) 2024 Vaclav Mach (Bastl Instruments)

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
*/

//! Adapted Kastle 2 Sequencer swing/humanize scheduling, revision
//! a4a7a0451038bc4ed4719f46573c3eff92e7c7ce.
//! Host clock ticks, not hardware timer or CV output.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Straight,
    Swing,
    Humanize,
}

#[derive(Clone, Copy, Debug)]
pub struct Control {
    mode: Mode,
    amount: f64,
}

impl Control {
    /// Original normalized pot mapping with a central dead zone.
    pub fn from_position(position: f64) -> Option<Self> {
        if !(0.0..=1.0).contains(&position) {
            return None;
        }
        let (mode, amount) = if position > 0.55 {
            (Mode::Swing, (position - 0.55) / (1.0 - 0.55))
        } else if position < 0.45 {
            (Mode::Humanize, (0.45 - position) / 0.45)
        } else {
            (Mode::Straight, 0.0)
        };
        Some(Self {
            mode,
            amount: amount.clamp(0.0, 1.0),
        })
    }

    pub fn mode(self) -> Mode {
        self.mode
    }
}

/// One pending delayed step. Scheduling a replacement cancels the old
/// one; reset cancels pending events and restarts the humanize cycle.
/// Tick once per host clock tick, including the scheduling tick.
#[derive(Default)]
pub struct Swing {
    remaining: Option<u32>,
    humanize_index: usize,
}

impl Swing {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn cancel(&mut self) {
        self.remaining = None;
    }

    pub fn pending(&self) -> bool {
        self.remaining.is_some()
    }

    /// Returns delay in ticks. Consistent parity uses the current
    /// step number (not the next one), matching the upstream convention.
    /// Humanization uses a repeating table, not a random generator.
    pub fn schedule(&mut self, step: u64, ticks: u32, control: Control) -> Option<u32> {
        if ticks == 0 {
            return None;
        }
        let fraction = match control.mode {
            Mode::Straight => 0.0,
            Mode::Swing if step & 1 == 0 => 0.5,
            Mode::Swing => 0.0,
            Mode::Humanize => {
                const PATTERN: [f64; 8] = [0.4, 0.2, 0.32, 0.08, 0.4, 0.2, 0.12, 0.36];
                let value = *PATTERN.get(self.humanize_index)?;
                self.humanize_index = (self.humanize_index + 1) % PATTERN.len();
                value
            }
        };
        let delay = (f64::from(ticks) * control.amount * fraction) as u32;
        self.remaining = Some(delay);
        Some(delay)
    }

    /// A zero-delay event fires on the first tick. Positive delay D
    /// fires after D further ticks. Each event fires exactly once.
    pub fn tick(&mut self) -> bool {
        match self.remaining {
            Some(0) => {
                self.remaining = None;
                true
            }
            Some(n) => {
                self.remaining = Some(n - 1);
                false
            }
            None => false,
        }
    }

    /// Host may prepare CV before the upcoming delayed step.
    pub fn approaching(&self, ticks: u32) -> bool {
        self.remaining.is_some_and(|remaining| remaining <= ticks)
    }
}

#[cfg(test)]
mod tests {
    use super::{Control, Mode, Swing};

    #[test]
    fn swing_delay_and_single_fire() -> Result<(), &'static str> {
        let control = Control::from_position(1.0).ok_or("control")?;
        assert_eq!(control.mode(), Mode::Swing);
        let mut swing = Swing::default();
        assert_eq!(swing.schedule(0, 100, control), Some(50));
        for n in 0..50 {
            assert_eq!(swing.approaching(3), n >= 47);
            assert!(!swing.tick());
        }
        assert!(swing.tick());
        assert!(!swing.tick());
        assert_eq!(swing.schedule(1, 100, control), Some(0));
        assert!(swing.tick());
        Ok(())
    }

    #[test]
    fn humanize_pattern_and_cancel() -> Result<(), &'static str> {
        let control = Control::from_position(0.0).ok_or("control")?;
        let mut swing = Swing::default();
        for delay in [40, 20, 32, 8, 40, 20, 12, 36, 40] {
            assert_eq!(swing.schedule(0, 100, control), Some(delay));
            swing.cancel();
            assert!(!swing.tick());
        }
        swing.reset();
        assert_eq!(swing.schedule(0, 100, control), Some(40));
        assert!(swing.pending());
        let straight = Control::from_position(0.5).ok_or("straight")?;
        assert_eq!(swing.schedule(0, 100, straight), Some(0));
        assert!(swing.tick());
        assert!(Control::from_position(f64::NAN).is_none());
        Ok(())
    }
}
