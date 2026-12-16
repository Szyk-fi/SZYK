//! Original ROVE high-band harmonic exciter.
//! Parallel nonlinear residual with DC removal and adjustable wet gain.
//! Not oversampled; high harmonics can alias.

use crate::finite_sample;

#[derive(Clone, Copy, Debug)]
pub struct Control {
    crossover: f64,
    dc: f64,
    drive: f64,
    asymmetry: f64,
    amount: f64,
}

impl Control {
    /// Prepared one-pole update fractions; drive sets cubic strength,
    /// asymmetry adds even harmonics, and amount scales the residual.
    pub fn new(crossover: f32, dc: f32, drive: f32, asymmetry: f32, amount: f32) -> Option<Self> {
        if !(0.000001..=1.0).contains(&crossover)
            || !(0.000001..=1.0).contains(&dc)
            || !(0.0..=1.0).contains(&drive)
            || !(-1.0..=1.0).contains(&asymmetry)
            || !(0.0..=1.0).contains(&amount)
        {
            return None;
        }
        Some(Self {
            crossover: f64::from(crossover),
            dc: f64::from(dc),
            drive: f64::from(drive),
            asymmetry: f64::from(asymmetry),
            amount: f64::from(amount),
        })
    }
}

/// Process the high-frequency residual of a first-order lowpass.
/// A cubic creates odd harmonics; a quadratic creates even harmonics.
/// The residual's DC is tracked and removed before parallel mixing.
/// The input is normalized, but the result is not peak-limited.
#[derive(Default)]
pub struct Exciter {
    low: f64,
    dc: f64,
}

impl Exciter {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn tick(&mut self, input: f32, control: Control) -> f32 {
        let dry = f64::from(finite_sample(input).clamp(-1.0, 1.0));
        self.low += control.crossover * (dry - self.low);
        let high = (dry - self.low).clamp(-1.0, 1.0);
        let residual = control.drive * high * high * (control.asymmetry - high);
        self.dc += control.dc * (residual - self.dc);
        finite_sample((dry + control.amount * (residual - self.dc)) as f32)
    }
}

/// Two independent exciter states; no inter-channel mixing.
#[derive(Default)]
pub struct StereoExciter {
    channels: [Exciter; 2],
}

impl StereoExciter {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn tick(&mut self, input: [f32; 2], control: Control) -> [f32; 2] {
        let [left, right] = &mut self.channels;
        let [l, r] = input;
        [left.tick(l, control), right.tick(r, control)]
    }
}

#[cfg(test)]
mod tests {
    use super::{Control, Exciter, StereoExciter};

    #[test]
    fn zero_amount_is_identity() -> Result<(), &'static str> {
        let control = Control::new(0.1, 0.01, 1.0, 1.0, 0.0).ok_or("control")?;
        let mut exciter = Exciter::default();
        for n in 0..4096 {
            let input = (n % 23) as f32 / 23.0 - 0.5;
            assert_eq!(exciter.tick(input, control), input);
        }
        assert!(Control::new(f32::NAN, 0.01, 1.0, 1.0, 1.0).is_none());
        Ok(())
    }

    #[test]
    fn constant_input_and_stereo_isolation() -> Result<(), &'static str> {
        let control = Control::new(0.1, 0.01, 1.0, 0.5, 1.0).ok_or("control")?;
        let mut exciter = StereoExciter::default();
        for n in 0..4096 {
            let [l, r] = exciter.tick([0.5, 0.0], control);
            assert!(l.is_finite() && r == 0.0);
            if n > 4000 {
                assert!((l - 0.5).abs() < 1e-6);
            }
        }
        exciter.reset();
        assert_eq!(exciter.tick([f32::NAN, 0.0], control), [0.0; 2]);
        Ok(())
    }
}
