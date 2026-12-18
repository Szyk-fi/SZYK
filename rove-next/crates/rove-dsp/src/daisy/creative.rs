//! DaisySP, Electrosmith, Corp (2020), Nick Donaldson (wavefolder), Emilie
//! Gillet (limiter); MIT notice in parent module. Tremolo attribution: Ben
//! Sergentanis, based on Christian Floisand's tremolo article.
//! Source/Effects/{decimator,wavefolder,tremolo}.cpp and Dynamics/limiter.cpp,
//! pinned 2c72eaf9eac5fc0dca1919d65d606da907832618.

use crate::plaits::sine::sine;

#[derive(Clone, Copy)]
pub enum Crush {
    Bits(u8),
    Smooth(f32),
}

/// Stepped sample hold and signed fixed-point truncation. Full resolution
/// still quantizes to the upstream 16-bit fractional representation.
#[derive(Default)]
pub struct Decimator {
    held: f32,
    elapsed: u32,
}

impl Decimator {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn tick(&mut self, input: f32, amount: f32, crush: Crush) -> Option<f32> {
        if !(-1.0..=1.0).contains(&input) || !(0.0..=1.0).contains(&amount) {
            return None;
        }
        let (shift, scale) = match crush {
            Crush::Bits(bits) if bits <= 16 => (u32::from(bits), 1.0),
            Crush::Smooth(value) if (0.0..=1.0).contains(&value) => {
                let v = value * 16.0;
                let bits = v as u32;
                (bits + 1, 2.0 - v + bits as f32)
            }
            _ => return None,
        };
        let threshold = (amount * amount * 96.0) as u32;
        self.elapsed += 1;
        if self.elapsed > threshold {
            self.held = input;
            self.elapsed = 0;
        }
        let fixed = (self.held * 65536.0 * scale) as i32;
        let truncated = (fixed >> shift) * (1_i32 << shift);
        Some(truncated as f32 / (65536.0 * scale))
    }
}

/// Offset and signed gain let the piecewise-linear folding boundaries move.
/// Bounded controls avoid integer overflow and imprecise modulo arithmetic.
pub fn wavefold(input: f32, gain: f32, offset: f32) -> Option<f32> {
    if !(-16.0..=16.0).contains(&input)
        || !(-32.0..=32.0).contains(&gain)
        || !(-16.0..=16.0).contains(&offset)
    {
        return None;
    }
    let x = (input + offset) * gain;
    let v = (x + 1.0) * 0.5;
    let i = v as i32;
    let fold = if v < i as f32 { i - 1 } else { i };
    let sign = if fold % 2 == 0 { 1.0 } else { -1.0 };
    Some(sign * (x - 2.0 * fold as f32))
}

/// Source instantaneous peak follower and rational soft limiting.
/// Not a lookahead or brickwall limiter: transient peaks can exceed unity.
pub struct SoftPeakLimiter {
    peak: f32,
}

impl Default for SoftPeakLimiter {
    fn default() -> Self {
        Self { peak: 0.5 }
    }
}

impl SoftPeakLimiter {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn tick(&mut self, input: f32, pre_gain: f32) -> Option<f32> {
        if !(-1.0..=1.0).contains(&input) || !(0.0..=16.0).contains(&pre_gain) {
            return None;
        }
        let pre = input * pre_gain;
        let error = pre.abs() - self.peak;
        let slope = if error > 0.0 { 0.05 } else { 0.00002 };
        self.peak += slope * error;
        let gain = 1.0 / self.peak.max(1.0);
        let x = pre * gain * 0.7;
        let square = x * x;
        Some(x * (27.0 + square) / (27.0 + 9.0 * square))
    }
}

#[derive(Clone, Copy)]
pub enum TremoloWave {
    Sine,
    Triangle,
    Saw,
    Ramp,
    Square,
}

/// Normalized amplitude modulation, with the dry component complementing
/// the LFO depth. Non-bandlimited waveform shapes for low-frequency use.
#[derive(Default)]
pub struct Tremolo {
    phase: f32,
}

impl Tremolo {
    pub fn reset(&mut self) {
        self.phase = 0.0;
    }

    pub fn tick(
        &mut self,
        input: f32,
        frequency: f32,
        depth: f32,
        wave: TremoloWave,
    ) -> Option<f32> {
        if !(-16.0..=16.0).contains(&input)
            || !(0.0..=0.25).contains(&frequency)
            || !(0.0..=1.0).contains(&depth)
        {
            return None;
        }
        let p = self.phase;
        let lfo = match wave {
            TremoloWave::Sine => sine(p)?,
            TremoloWave::Triangle => 2.0 * ((2.0 * p - 1.0).abs() - 0.5),
            TremoloWave::Saw => 1.0 - 2.0 * p,
            TremoloWave::Ramp => 2.0 * p - 1.0,
            TremoloWave::Square => {
                if p < 0.5 {
                    1.0
                } else {
                    -1.0
                }
            }
        };
        let next = p + frequency;
        self.phase = if next > 1.0 { next - 1.0 } else { next };
        Some(input * (1.0 - depth * 0.5 + lfo * depth * 0.5))
    }
}
