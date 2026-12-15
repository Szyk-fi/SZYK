//! Prepared, band-limited offline stereo sample-rate conversion.
//! No streaming or audio-callback contract. The caller supplies output storage.

use crate::sample::MAX_SAMPLE_FRAMES;

const TAPS: usize = 128;
const PHASES: usize = 256;
const LEFT: i64 = 63;

pub struct ResamplePlan {
    source_rate: u32,
    target_rate: u32,
    kernels: Vec<[f64; TAPS]>,
}

impl ResamplePlan {
    /// Supports 8–192 kHz and fixed rate ratios from 1/4 to 4.
    /// Preparation builds a normalized Blackman-windowed sinc table.
    pub fn new(source_rate: u32, target_rate: u32) -> Option<Self> {
        if !(8000..=192000).contains(&source_rate)
            || !(8000..=192000).contains(&target_rate)
            || source_rate > target_rate * 4
            || target_rate > source_rate * 4
        {
            return None;
        }
        let cutoff = 0.9 * (f64::from(target_rate) / f64::from(source_rate)).min(1.0);
        let kernels = (0..=PHASES)
            .map(|phase| {
                let fraction = phase as f64 / PHASES as f64;
                let mut kernel = std::array::from_fn(|tap| {
                    let distance = tap as f64 - LEFT as f64 - fraction;
                    let normalized = distance / 64.0;
                    let window = if normalized.abs() < 1.0 {
                        let angle = core::f64::consts::PI * normalized;
                        0.42 + 0.5 * angle.cos() + 0.08 * (2.0 * angle).cos()
                    } else {
                        0.0
                    };
                    let angle = core::f64::consts::PI * cutoff * distance;
                    let sinc = if angle.abs() < 1e-12 {
                        1.0
                    } else {
                        angle.sin() / angle
                    };
                    cutoff * sinc * window
                });
                let sum: f64 = kernel.iter().sum();
                for weight in &mut kernel {
                    *weight /= sum;
                }
                kernel
            })
            .collect();
        Some(Self {
            source_rate,
            target_rate,
            kernels,
        })
    }

    /// Ceil(input_frames * target/source), with the existing media size cap.
    pub fn output_len(&self, input_frames: usize) -> Option<usize> {
        if input_frames == 0 || input_frames > MAX_SAMPLE_FRAMES {
            return None;
        }
        let numerator = input_frames as u64 * u64::from(self.target_rate);
        let length = numerator.div_ceil(u64::from(self.source_rate)) as usize;
        (length <= MAX_SAMPLE_FRAMES).then_some(length)
    }

    /// Zero-phase centered interpolation with endpoint extension.
    /// Output sample zero aligns with input sample zero. No implicit clipping
    /// (band-limited interpolation can overshoot); invalid input is rejected
    /// before writing. Equal-rate conversion is an exact copy.
    pub fn convert(&self, input: &[[f32; 2]], output: &mut [[f32; 2]]) -> bool {
        if self.output_len(input.len()) != Some(output.len())
            || input.iter().flatten().any(|x| !(-1.0..=1.0).contains(x))
        {
            return false;
        }
        if self.source_rate == self.target_rate {
            output.copy_from_slice(input);
            return true;
        }
        let denominator = u64::from(self.target_rate);
        let last = input.len() as i64 - 1;
        for (frame, dst) in output.iter_mut().enumerate() {
            // Exact rational sample positions: no cumulative phase drift.
            let position = frame as u64 * u64::from(self.source_rate);
            let center = (position / denominator) as i64;
            let phase_position = (position % denominator) * PHASES as u64;
            let phase = (phase_position / denominator) as usize;
            let blend = (phase_position % denominator) as f64 / denominator as f64;
            let mut left = 0.0;
            let mut right = 0.0;
            let a = &self.kernels[phase];
            let b = &self.kernels[phase + 1];
            for (tap, (&a, &b)) in a.iter().zip(b).enumerate() {
                let index = (center + tap as i64 - LEFT).clamp(0, last) as usize;
                let weight = a + (b - a) * blend;
                let [l, r] = input[index];
                left += f64::from(l) * weight;
                right += f64::from(r) * weight;
            }
            *dst = [left as f32, right as f32];
        }
        true
    }
}
