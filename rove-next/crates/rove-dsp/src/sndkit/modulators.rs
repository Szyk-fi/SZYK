// The MIT License (MIT)
//
// Copyright (c) 2022 Paul Batchelor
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

//! sndkit dsp/rline.org and dsp/fmpair.org, pinned revision
//! f85a5437de51a6f142e4e0c637e7b28aa770c11a.
//! Explicit unsigned wrapping, validated controls, and borrowed tables.

const CYCLE: u32 = 1 << 24;
const MASK: u32 = CYCLE - 1;

/// A validated 24-bit phase increment, including stopped and one cycle/sample.
#[derive(Clone, Copy, Debug)]
pub struct Rate(u32);

impl Rate {
    pub fn new(cycles_per_sample: f64) -> Option<Self> {
        (0.0..=1.0)
            .contains(&cycles_per_sample)
            .then_some(Self((cycles_per_sample * f64::from(CYCLE)) as u32))
    }
}

/// Random-line generator with the original LCG and segment interpolation.
/// Endpoints are generated at construction and once per phase wrap.
pub struct RandomLine {
    seed: u32,
    phase: u32,
    start: f64,
    end: f64,
}

impl RandomLine {
    pub fn new(seed: u32) -> Self {
        let mut line = Self {
            seed,
            phase: 0,
            start: 0.0,
            end: 0.0,
        };
        line.start = line.draw();
        line.end = line.draw();
        line
    }

    fn draw(&mut self) -> f64 {
        self.seed = self.seed.wrapping_mul(0x343fd).wrapping_add(0x269ec3);
        f64::from(self.seed >> 1) / 2_147_483_647.0
    }

    pub fn reset(&mut self, seed: u32) {
        *self = Self::new(seed);
    }

    pub fn tick(&mut self, rate: Rate) -> f32 {
        let fraction = f64::from(self.phase) / f64::from(CYCLE);
        let sample = self.start + (self.end - self.start) * fraction;
        self.phase += rate.0;
        if self.phase >= CYCLE {
            self.phase &= MASK;
            self.start = self.end;
            self.end = self.draw();
        }
        sample as f32
    }
}

/// Two independent random lines: one controls the other's segment rate.
pub struct Jitter {
    main: RandomLine,
    speed: RandomLine,
}

impl Jitter {
    pub fn new(value_seed: u32, rate_seed: u32) -> Self {
        Self {
            main: RandomLine::new(value_seed),
            speed: RandomLine::new(rate_seed),
        }
    }

    /// The rate range must be ordered. Invalid inputs preserve both RNG states.
    /// Returned modulation is normalized to [0,1].
    pub fn tick(&mut self, minimum: Rate, maximum: Rate, change: Rate) -> Option<f32> {
        if minimum.0 > maximum.0 {
            return None;
        }
        let mix = f64::from(self.speed.tick(change));
        let rate = f64::from(minimum.0) + f64::from(maximum.0 - minimum.0) * mix;
        Some(self.main.tick(Rate(rate as u32)))
    }

    pub fn reset(&mut self, value_seed: u32, rate_seed: u32) {
        *self = Self::new(value_seed, rate_seed);
    }
}

/// Caller-owned, periodic normalized waveform. Power-of-two tables preserve
/// the source's 24-bit fixed-point addressing; no guard sample is required.
#[derive(Clone, Copy)]
pub struct WaveTable<'a> {
    samples: &'a [f32],
    fraction_bits: u32,
}

impl<'a> WaveTable<'a> {
    pub fn new(samples: &'a [f32]) -> Option<Self> {
        let length = samples.len();
        if !(2..=65536).contains(&length)
            || !length.is_power_of_two()
            || samples.iter().any(|v| !(-1.0..=1.0).contains(v))
        {
            return None;
        }
        Some(Self {
            samples,
            fraction_bits: 24 - length.trailing_zeros(),
        })
    }

    fn sample(self, phase: u32) -> f32 {
        let index = (phase >> self.fraction_bits) as usize;
        let next = (index + 1) & (self.samples.len() - 1);
        let scale = 1_u32 << self.fraction_bits;
        let fraction = (phase & (scale - 1)) as f32 / scale as f32;
        let a = self.samples.get(index).copied().unwrap_or(0.0);
        let b = self.samples.get(next).copied().unwrap_or(a);
        a + (b - a) * fraction
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FmControl {
    carrier: f64,
    modulator: f64,
    index: f64,
    feedback: f64,
}

impl FmControl {
    /// Frequencies are cycles per sample. Modulation index is the ratio of
    /// frequency deviation to modulator frequency. Feedback is a bounded
    /// recursive addition to the modulator, not a phase offset.
    pub fn new(carrier: f64, modulator: f64, index: f64, feedback: f64) -> Option<Self> {
        if !(0.0..=0.45).contains(&carrier)
            || !(0.0..=0.45).contains(&modulator)
            || !(0.0..=8.0).contains(&index)
            || !(-0.75..=0.75).contains(&feedback)
        {
            return None;
        }
        Some(Self {
            carrier,
            modulator,
            index,
            feedback,
        })
    }
}

/// Direct frequency modulation, including negative instantaneous frequency.
/// This is not a bandlimited oscillator; high index and pitch can alias.
pub struct FmPair<'a> {
    carrier: WaveTable<'a>,
    modulator: WaveTable<'a>,
    carrier_phase: u32,
    modulator_phase: u32,
    previous: f64,
}

impl<'a> FmPair<'a> {
    pub fn new(carrier: WaveTable<'a>, modulator: WaveTable<'a>) -> Self {
        Self {
            carrier,
            modulator,
            carrier_phase: 0,
            modulator_phase: 0,
            previous: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.carrier_phase = 0;
        self.modulator_phase = 0;
        self.previous = 0.0;
    }

    pub fn tick(&mut self, control: FmControl) -> f32 {
        let modulation = f64::from(self.modulator.sample(self.modulator_phase))
            + control.feedback * self.previous;
        self.previous = modulation;
        let frequency = control.carrier + control.modulator * control.index * modulation;
        let output = self.carrier.sample(self.carrier_phase);
        self.carrier_phase = advance(self.carrier_phase, frequency);
        self.modulator_phase = advance(self.modulator_phase, control.modulator);
        output
    }
}

fn advance(phase: u32, frequency: f64) -> u32 {
    // All callers have bounded frequency. Match floor rather than truncation
    // for negative increments, then use defined modular arithmetic.
    let scaled = frequency * f64::from(CYCLE);
    let truncated = scaled as i64;
    let increment = if scaled < truncated as f64 {
        truncated - 1
    } else {
        truncated
    };
    phase.wrapping_add(increment as u32) & MASK
}

#[cfg(test)]
mod tests {
    use super::{FmControl, FmPair, Jitter, RandomLine, Rate, WaveTable};

    #[test]
    fn random_line_endpoints_and_reset() -> Result<(), &'static str> {
        let quarter = Rate::new(0.25).ok_or("rate")?;
        let whole = Rate::new(1.0).ok_or("rate")?;
        let mut line = RandomLine::new(17);
        let mut reference = RandomLine::new(17);
        let start = reference.tick(whole);
        let end = reference.tick(whole);
        for n in 0..5 {
            let expected = start + (end - start) * (n as f32 * 0.25);
            assert!((line.tick(quarter) - expected).abs() < 0.000001);
        }
        line.reset(17);
        assert_eq!(line.tick(quarter), start);
        assert!(Rate::new(f64::NAN).is_none());
        Ok(())
    }

    #[test]
    fn jitter_is_seeded_and_rejects_reversed_range() -> Result<(), &'static str> {
        let low = Rate::new(0.001).ok_or("low")?;
        let high = Rate::new(0.1).ok_or("high")?;
        let speed = Rate::new(0.01).ok_or("speed")?;
        let mut a = Jitter::new(1, 2);
        let mut b = Jitter::new(1, 2);
        assert!(a.tick(high, low, speed).is_none());
        for _ in 0..8192 {
            let sample = a.tick(low, high, speed).ok_or("sample")?;
            assert!((0.0..=1.0).contains(&sample));
            assert_eq!(Some(sample), b.tick(low, high, speed));
        }
        a.reset(1, 2);
        b.reset(1, 2);
        assert_eq!(a.tick(low, high, speed), b.tick(low, high, speed));
        Ok(())
    }

    #[test]
    fn fm_pair_wraps_and_supports_negative_frequency() -> Result<(), &'static str> {
        let carrier = WaveTable::new(&[0.0, 1.0, 0.0, -1.0]).ok_or("carrier")?;
        let modulator = WaveTable::new(&[-1.0, -1.0]).ok_or("modulator")?;
        let mut pair = FmPair::new(carrier, modulator);
        let reverse = FmControl::new(0.0, 0.25, 1.0, 0.0).ok_or("control")?;
        assert_eq!(
            core::array::from_fn::<_, 5, _>(|_| pair.tick(reverse)),
            [0.0, -1.0, 0.0, 1.0, 0.0]
        );
        pair.reset();
        let forward = FmControl::new(0.25, 0.0, 0.0, 0.0).ok_or("control")?;
        assert_eq!(
            core::array::from_fn::<_, 5, _>(|_| pair.tick(forward)),
            [0.0, 1.0, 0.0, -1.0, 0.0]
        );
        assert!(WaveTable::new(&[0.0, 0.1, 0.2]).is_none());
        assert!(WaveTable::new(&[0.0, f32::NAN]).is_none());
        assert!(FmControl::new(0.25, 0.25, 1.0, 1.0).is_none());
        Ok(())
    }

    #[test]
    fn fm_feedback_stays_bounded() -> Result<(), &'static str> {
        let table = WaveTable::new(&[0.0, 1.0, 0.0, -1.0]).ok_or("table")?;
        for feedback in [-0.75, 0.75] {
            let control = FmControl::new(0.45, 0.45, 8.0, feedback).ok_or("control")?;
            let mut a = FmPair::new(table, table);
            let mut b = FmPair::new(table, table);
            for _ in 0..48000 {
                let sample = a.tick(control);
                assert!((-1.0..=1.0).contains(&sample));
                assert_eq!(sample, b.tick(control));
            }
        }
        Ok(())
    }
}
