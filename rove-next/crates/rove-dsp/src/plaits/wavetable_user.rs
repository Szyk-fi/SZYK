//! User 8-by-8 bank of 128-sample signed PCM cycles. Prepared off the audio path.
use crate::stmlib::hermite;

pub const WAVES: usize = 64;
pub const SAMPLES: usize = 128;
pub const BYTES: usize = WAVES * SAMPLES;

#[derive(Clone, Debug)]
pub struct Bank {
    integrated: [[f32; SAMPLES]; WAVES],
}

impl Bank {
    /// Remove DC, integrate each periodic cycle, then center the integral.
    /// Input is row-major signed 8-bit PCM; no external resource access.
    pub fn from_pcm(pcm: &[u8]) -> Option<Self> {
        if pcm.len() != BYTES {
            return None;
        }
        let mut integrated = [[0.0; SAMPLES]; WAVES];
        for (wave, input) in integrated.iter_mut().zip(pcm.chunks_exact(SAMPLES)) {
            let mean = input.iter().map(|&s| f32::from(s as i8)).sum::<f32>()
                / SAMPLES as f32;
            let mut accumulator = 0.0;
            for (dst, &sample) in wave.iter_mut().zip(input) {
                *dst = accumulator;
                accumulator += (f32::from(sample as i8) - mean) * 8.0;
            }
            let dc = wave.iter().sum::<f32>() / SAMPLES as f32;
            for sample in wave {
                *sample -= dc;
            }
        }
        Some(Self { integrated })
    }

    pub(super) fn read(&self, index: usize, phase: f32) -> Option<f32> {
        if !(0.0..1.0).contains(&phase) {
            return None;
        }
        let wave = self.integrated.get(index)?;
        let p = phase * SAMPLES as f32;
        let i = p as usize;
        let sample = |offset: usize| wave.get((i + offset) % SAMPLES).copied();
        hermite(
            [sample(127)?, sample(0)?, sample(1)?, sample(2)?],
            p - i as f32,
        )
    }
}
