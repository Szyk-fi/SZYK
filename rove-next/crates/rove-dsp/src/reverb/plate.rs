//! Original ROVE plate-inspired stereo reverb.
//! A diffused eight-line orthogonal feedback network, not a measured
//! plate model or a port of a specific reverb design.

use super::diffusion::DiffuserEngine;
use crate::{delay::DelayCursor, finite_sample};

#[derive(Clone, Copy, Debug)]
pub struct Control {
    feedback: f64,
    damping: f64,
    mix: f64,
}

impl Control {
    pub fn new(feedback: f32, damping: f32, mix: f32) -> Option<Self> {
        if !(0.0..=0.98).contains(&feedback)
            || !(0.0..=0.999).contains(&damping)
            || !(0.0..=1.0).contains(&mix)
        {
            return None;
        }
        Some(Self {
            feedback: f64::from(feedback),
            damping: f64::from(damping),
            mix: f64::from(mix),
        })
    }
}

/// Caller chooses delay lengths for the desired sample rate and room
/// size. Prefer distinct, non-commensurate lengths for a dense tail.
/// All buffers are cleared at construction; no allocation.
pub struct PlateEngine<M> {
    diffusion: DiffuserEngine<M>,
    memory: [M; 8],
    cursors: [DelayCursor; 8],
    low: [f64; 8],
    control: Control,
}

impl<M: AsRef<[f32]> + AsMut<[f32]>> PlateEngine<M> {
    pub fn new(
        diffusion: DiffuserEngine<M>,
        mut memory: [M; 8],
        control: Control,
    ) -> Option<Self> {
        if memory
            .iter()
            .any(|line| !(2..=1_000_000).contains(&line.as_ref().len()))
        {
            return None;
        }
        for line in &mut memory {
            line.as_mut().fill(0.0);
        }
        let mut plate = Self {
            diffusion,
            memory,
            cursors: core::array::from_fn(|_| DelayCursor::default()),
            low: [0.0; 8],
            control,
        };
        plate.diffusion.reset();
        Some(plate)
    }

    pub(super) fn is_wet_only(&self) -> bool {
        self.control.mix == 1.0
    }

    pub fn reset(&mut self) {
        self.diffusion.reset();
        for (cursor, line) in self.cursors.iter_mut().zip(&mut self.memory) {
            cursor.reset(line.as_mut());
        }
        self.low.fill(0.0);
    }

    /// Stereo dry input, mono excitation, decorrelated stereo wet
    /// output. The orthogonal feedback matrix has unit operator norm;
    /// fixed gain below unity and lowpass damping bound feedback energy.
    /// No implicit output limiter or delay modulation.
    pub fn tick(&mut self, input: [f32; 2]) -> Option<[f32; 2]> {
        let [l, r] = input.map(|v| finite_sample(v).clamp(-1.0, 1.0));
        let excitation = f64::from(self.diffusion.tick((l + r) * 0.5)?);
        let mut delayed = [0.0_f64; 8];
        for ((value, line), cursor) in delayed.iter_mut().zip(&self.memory).zip(&self.cursors) {
            *value = f64::from(cursor.read(line.as_ref(), line.as_ref().len())?);
        }
        for (low, value) in self.low.iter_mut().zip(delayed) {
            *low += (1.0 - self.control.damping) * (value - *low);
        }
        let feedback = hadamard(self.low);
        let norm = core::f64::consts::FRAC_1_SQRT_2 * 0.5;
        let injection = [1.0, -1.0, 1.0, -1.0, -1.0, 1.0, -1.0, 1.0];
        for (((line, cursor), value), sign) in self
            .memory
            .iter_mut()
            .zip(&mut self.cursors)
            .zip(feedback)
            .zip(injection)
        {
            cursor.write_sample(
                line.as_mut(),
                finite_sample((excitation * norm * sign + value * self.control.feedback) as f32),
            )?;
        }
        let [a, b, c, d, e, f, g, h] = delayed;
        let wet_l = norm * (a + b - c - d + e + f - g - h);
        let wet_r = norm * (a - b + c - d + e - f + g - h);
        let mix = self.control.mix;
        Some([
            finite_sample(((1.0 - mix) * f64::from(l) + mix * wet_l) as f32),
            finite_sample(((1.0 - mix) * f64::from(r) + mix * wet_r) as f32),
        ])
    }
}

/// Borrowed-storage compatibility alias.
pub type Plate<'a> = PlateEngine<&'a mut [f32]>;

fn hadamard(mut data: [f64; 8]) -> [f64; 8] {
    for width in [1, 2, 4] {
        for group in data.chunks_exact_mut(2 * width) {
            let (left, right) = group.split_at_mut(width);
            for (a, b) in left.iter_mut().zip(right) {
                let x = *a;
                let y = *b;
                *a = x + y;
                *b = x - y;
            }
        }
    }
    data.map(|v| v * core::f64::consts::FRAC_1_SQRT_2 * 0.5)
}

#[cfg(test)]
mod tests {
    use super::{hadamard, Control, Plate};
    use crate::reverb::diffusion::Diffuser;

    #[test]
    fn orthogonal_feedback_preserves_energy() {
        let source = [0.2, -0.5, 0.7, 0.9, -0.3, 0.1, 0.8, -0.4];
        let result = hadamard(source);
        let energy = |x: [f64; 8]| x.iter().map(|v| v * v).sum::<f64>();
        assert!((energy(source) - energy(result)).abs() < 1e-12);
        for (a, b) in hadamard(result).into_iter().zip(source) {
            assert!((a - b).abs() < 1e-12);
        }
    }

    #[test]
    fn plate_tail_decays_and_reset_clears_state() -> Result<(), &'static str> {
        let (mut a, mut b, mut c, mut d) = ([0.0; 3], [0.0; 5], [0.0; 7], [0.0; 11]);
        let diffuser =
            Diffuser::new([&mut a, &mut b, &mut c, &mut d], [0.5; 4]).ok_or("diffuser")?;
        let (mut e, mut f, mut g, mut h) = ([0.0; 13], [0.0; 17], [0.0; 19], [0.0; 23]);
        let (mut i, mut j, mut k, mut l) = ([0.0; 29], [0.0; 31], [0.0; 37], [0.0; 41]);
        let control = Control::new(0.9, 0.2, 1.0).ok_or("control")?;
        let mut plate = Plate::new(
            diffuser,
            [
                &mut e, &mut f, &mut g, &mut h, &mut i, &mut j, &mut k, &mut l,
            ],
            control,
        )
        .ok_or("plate")?;
        let mut energy = 0.0_f64;
        for n in 0..32768 {
            let [left, right] = plate
                .tick(if n == 0 { [1.0; 2] } else { [0.0; 2] })
                .ok_or("tick")?;
            assert!(left.is_finite() && right.is_finite());
            energy += f64::from(left) * f64::from(left) + f64::from(right) * f64::from(right);
            if n > 30000 {
                assert!(left.abs() < 1e-5 && right.abs() < 1e-5);
            }
        }
        assert!(energy > 0.001);
        plate.reset();
        assert_eq!(plate.tick([0.0; 2]), Some([0.0; 2]));
        assert!(Control::new(1.0, 0.2, 1.0).is_none());
        Ok(())
    }
}
