//! Original ROVE feedforward shimmer-style reverb.
//! A wet plate-inspired tail and its pitch-shifted mono component.
//! No pitch-shifted feedback recursion or transparent pitch-shift claim.

use super::plate::Plate;
use crate::{finite_sample, pitch_shift::PitchShift};

pub struct Shimmer<'a> {
    plate: Plate<'a>,
    shift: PitchShift<'a>,
    amount: f64,
    mix: f64,
}

impl<'a> Shimmer<'a> {
    /// Supply a fully wet Plate. Ratio must be at least unity.
    /// Amount blends the original tail and the shifted mono tail.
    /// Prepared static controls; no additional memory is allocated.
    pub fn new(plate: Plate<'a>, shift: PitchShift<'a>, amount: f32, mix: f32) -> Option<Self> {
        if !plate.is_wet_only()
            || shift.ratio() < 1.0
            || !(0.0..=1.0).contains(&amount)
            || !(0.0..=1.0).contains(&mix)
        {
            return None;
        }
        let mut effect = Self {
            plate,
            shift,
            amount: f64::from(amount),
            mix: f64::from(mix),
        };
        effect.reset();
        Some(effect)
    }

    pub fn reset(&mut self) {
        self.plate.reset();
        self.shift.reset();
    }

    /// The shifted tail has variable delay. No compensation or phase
    /// alignment with the original tail, and no internal output limiter.
    pub fn tick(&mut self, input: [f32; 2]) -> Option<[f32; 2]> {
        let dry = input.map(|v| finite_sample(v).clamp(-1.0, 1.0));
        let wet = self.plate.tick(dry)?;
        let [l, r] = wet;
        let mono = ((f64::from(l) + f64::from(r)) * 0.5) as f32;
        let shifted = f64::from(self.shift.tick(mono)?);
        let mut output = [0.0; 2];
        for ((target, dry), wet) in output.iter_mut().zip(dry).zip(wet) {
            let tail = (1.0 - self.amount) * f64::from(wet) + self.amount * shifted;
            *target = finite_sample(((1.0 - self.mix) * f64::from(dry) + self.mix * tail) as f32);
        }
        Some(output)
    }
}

#[cfg(test)]
mod tests {
    use super::{PitchShift, Plate, Shimmer};
    use crate::reverb::{diffusion::Diffuser, plate::Control};

    #[test]
    fn shifted_tail_is_finite_and_resettable() -> Result<(), &'static str> {
        let (mut a, mut b, mut c, mut d) = ([0.0; 3], [0.0; 5], [0.0; 7], [0.0; 11]);
        let diffuser =
            Diffuser::new([&mut a, &mut b, &mut c, &mut d], [0.5; 4]).ok_or("diffuser")?;
        let (mut e, mut f, mut g, mut h) = ([0.0; 13], [0.0; 17], [0.0; 19], [0.0; 23]);
        let (mut i, mut j, mut k, mut l) = ([0.0; 29], [0.0; 31], [0.0; 37], [0.0; 41]);
        let control = Control::new(0.8, 0.2, 1.0).ok_or("control")?;
        let plate = Plate::new(
            diffuser,
            [
                &mut e, &mut f, &mut g, &mut h, &mut i, &mut j, &mut k, &mut l,
            ],
            control,
        )
        .ok_or("plate")?;
        let mut pitch_memory = [0.0; 257];
        let pitch = PitchShift::new(&mut pitch_memory, 2.0).ok_or("pitch")?;
        let mut shimmer = Shimmer::new(plate, pitch, 1.0, 1.0).ok_or("shimmer")?;
        let mut energy = 0.0_f64;
        for n in 0..16384 {
            let [left, right] = shimmer
                .tick(if n == 0 { [1.0; 2] } else { [0.0; 2] })
                .ok_or("tick")?;
            assert_eq!(left, right);
            assert!(left.is_finite());
            energy += f64::from(left) * f64::from(left);
            if n > 15000 {
                assert!(left.abs() < 1e-5);
            }
        }
        assert!(energy > 0.000001);
        shimmer.reset();
        assert_eq!(shimmer.tick([0.0; 2]), Some([0.0; 2]));
        Ok(())
    }
}
