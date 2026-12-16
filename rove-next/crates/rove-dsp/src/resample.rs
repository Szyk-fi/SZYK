//! Original ROVE windowed-sinc rational resampler with prepared phase table.
//! Offline/borrowed sample access. No streaming FIFO or allocation.
//! Input/output rates may differ by up to 4:1 in either direction.

const TAPS: usize = 32;
const HALF: usize = TAPS / 2;
const PHASES: usize = 128;

fn sine(angle: f64) -> f64 {
    let pi = core::f64::consts::PI;
    let tau = core::f64::consts::TAU;
    let mut x = angle % tau;
    if x > pi {
        x -= tau;
    } else if x < -pi {
        x += tau;
    }
    let mut term = x;
    let mut sum = x;
    for n in 1..=16 {
        let k = f64::from(n * 2);
        term *= -x * x / (k * (k + 1.0));
        sum += term;
    }
    sum
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        1.0
    } else {
        let angle = core::f64::consts::PI * x;
        sine(angle) / angle
    }
}

/// 129 fractional-phase rows, 32 taps each, with a Blackman window.
/// Prepare off the real-time stack; linear interpolation between rows.
/// Downsampling reduces the cutoff according to the rate ratio.
pub struct SincTable {
    weights: [[f64; TAPS]; PHASES + 1],
    input_rate: u32,
    output_rate: u32,
}

impl SincTable {
    pub fn new(input_rate: u32, output_rate: u32) -> Option<Self> {
        if !(8000..=192000).contains(&input_rate)
            || !(8000..=192000).contains(&output_rate)
            || input_rate > output_rate * 4
            || output_rate > input_rate * 4
        {
            return None;
        }
        let cutoff = 0.9 * (f64::from(output_rate) / f64::from(input_rate)).min(1.0);
        let mut weights = [[0.0; TAPS]; PHASES + 1];
        for (index, row) in weights.iter_mut().enumerate() {
            let frac = index as f64 / PHASES as f64;
            let mut sum = 0.0;
            for (tap, weight) in row.iter_mut().enumerate() {
                let x = tap as f64 - (HALF - 1) as f64 - frac;
                let angle = core::f64::consts::PI * x / HALF as f64;
                let window = 0.42
                    + 0.5 * sine(angle + core::f64::consts::FRAC_PI_2)
                    + 0.08 * sine(2.0 * angle + core::f64::consts::FRAC_PI_2);
                *weight = cutoff * sinc(cutoff * x) * window.max(0.0);
                sum += *weight;
            }
            if sum.abs() < 1e-12 {
                return None;
            }
            for weight in row {
                *weight /= sum;
            }
        }
        Some(Self {
            weights,
            input_rate,
            output_rate,
        })
    }

    /// Output sample count for a finite input, rounded upward.
    pub fn output_len(&self, input_len: usize) -> Option<usize> {
        let scaled = (input_len as u128) * u128::from(self.output_rate);
        usize::try_from(scaled.div_ceil(u128::from(self.input_rate))).ok()
    }

    /// Exact integer-rational source positioning avoids cumulative drift.
    /// The caller can render disjoint output ranges. Samples outside the
    /// source are zero padded; no automatic edge extension or loop.
    pub fn render(&self, source: &[f32], start: usize, output: &mut [f32]) -> Option<()> {
        let end = start.checked_add(output.len())?;
        if end > self.output_len(source.len())? {
            return None;
        }
        for (index, sample) in (start..end).zip(output) {
            let numerator = index as u128 * u128::from(self.input_rate);
            let denominator = u128::from(self.output_rate);
            let whole = usize::try_from(numerator / denominator).ok()?;
            let frac = (numerator % denominator) as f64 / f64::from(self.output_rate);
            let phase = frac * PHASES as f64;
            let row = phase as usize;
            let blend = phase - row as f64;
            let a = self.weights.get(row)?;
            let b = self.weights.get(row + 1)?;
            let mut sum = 0.0;
            for (tap, (first, second)) in a.iter().zip(b).enumerate() {
                let position = if tap < HALF - 1 {
                    whole.checked_sub(HALF - 1 - tap)
                } else {
                    whole.checked_add(tap - (HALF - 1))
                };
                let value = position
                    .and_then(|i| source.get(i))
                    .copied()
                    .map(crate::finite_sample)
                    .unwrap_or(0.0)
                    .clamp(-1.0, 1.0);
                sum += f64::from(value) * (first + (second - first) * blend);
            }
            // Sinc reconstruction can overshoot; preserve headroom.
            *sample = crate::finite_sample(sum as f32);
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::SincTable;

    #[test]
    fn exact_length_and_chunk_independence() -> Result<(), &'static str> {
        let table = SincTable::new(48000, 44100).ok_or("table")?;
        assert_eq!(table.output_len(48000), Some(44100));
        assert_eq!(table.output_len(17), Some(16));
        let source: [f32; 128] = core::array::from_fn(|i| (i % 11) as f32 * 0.05);
        let mut whole = [0.0; 118];
        table.render(&source, 0, &mut whole).ok_or("whole")?;
        let mut chunks = [0.0; 118];
        let (a, b) = chunks.split_at_mut(61);
        table.render(&source, 0, a).ok_or("first")?;
        table.render(&source, 61, b).ok_or("second")?;
        assert_eq!(whole, chunks);
        Ok(())
    }

    #[test]
    fn constant_interior_and_invalid_rates() -> Result<(), &'static str> {
        for (a, b) in [(48000, 12000), (44100, 48000), (48000, 192000)] {
            let table = SincTable::new(a, b).ok_or("table")?;
            let mut out = [0.0; 8];
            let start = table.output_len(32).ok_or("start")?;
            table.render(&[0.5; 128], start, &mut out).ok_or("render")?;
            assert!(out.iter().all(|v| (*v - 0.5).abs() < 1e-6));
        }
        assert!(SincTable::new(8000, 192000).is_none());
        assert!(SincTable::new(0, 48000).is_none());
        Ok(())
    }

    #[test]
    fn attenuates_far_stopband_when_downsampling() -> Result<(), &'static str> {
        let table = SincTable::new(48000, 16000).ok_or("table")?;
        let source: [f32; 256] = core::array::from_fn(|i| if i % 2 == 0 { 1.0 } else { -1.0 });
        let mut output = [0.0; 32];
        table.render(&source, 12, &mut output).ok_or("render")?;
        assert!(output.iter().all(|v| v.abs() < 0.002));
        Ok(())
    }
}
