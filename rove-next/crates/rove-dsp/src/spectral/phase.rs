//! Original ROVE inter-frame instantaneous-frequency estimator.
//! A building block for a phase vocoder, not a time-stretch processor.

use super::{sin_cos, Complex, MAX_FFT};

const PI: f64 = core::f64::consts::PI;
const TAU: f64 = core::f64::consts::TAU;

pub(super) fn rotation(cycles: f64) -> Complex {
    let angle = cycles * TAU;
    let (sin, cos) = if angle <= PI {
        sin_cos(angle)
    } else {
        let (sin, cos) = sin_cos(TAU - angle);
        (-sin, cos)
    };
    Complex { re: cos, im: sin }
}

/// Arctangent for |x| <= 1, with range reduction to |z| <= tan(pi/8).
fn atan_unit(x: f64) -> f64 {
    let (z, offset) = if x > 0.414_213_562_373_095 {
        ((x - 1.0) / (x + 1.0), PI * 0.25)
    } else {
        (x, 0.0)
    };
    let square = -z * z;
    let mut term = z;
    let mut sum = z;
    for n in 1..=16 {
        term *= square;
        sum += term / f64::from(2 * n + 1);
    }
    offset + sum
}

pub(super) fn argument(value: Complex) -> f64 {
    let x = value.re.abs();
    let y = value.im.abs();
    if x == 0.0 && y == 0.0 {
        return 0.0;
    }
    let angle = if y <= x {
        atan_unit(y / x)
    } else {
        PI * 0.5 - atan_unit(x / y)
    };
    let angle = if value.re < 0.0 { PI - angle } else { angle };
    if value.im < 0.0 {
        -angle
    } else {
        angle
    }
}

/// Frequency expressed in FFT bin units. Convert to Hz by multiplying
/// by sample_rate / FFT_size. Ambiguity is +/- FFT_size/(2*hop).
/// A reliable flag indicates two non-silent frames, not pitch confidence.
#[derive(Clone, Copy, Debug, Default)]
pub struct Estimate {
    pub bin: f64,
    pub reliable: bool,
}

/// Tracks adjacent analysis frames at one fixed hop size. DC/Nyquist and
/// silent or first-frame bins report their nominal bin and reliable=false.
pub struct PhaseTracker<const B: usize> {
    previous: [Complex; B],
    expected_conjugate: [Complex; B],
    correction: f64,
    ready: bool,
}

impl<const B: usize> PhaseTracker<B> {
    /// B must equal FFT_size/2 + 1. Hop size must match actual analysis.
    pub fn new(hop: usize) -> Option<Self> {
        if !(2..=MAX_FFT / 2 + 1).contains(&B) || !(B - 1).is_power_of_two() {
            return None;
        }
        let size = 2 * (B - 1);
        if !(1..=size).contains(&hop) {
            return None;
        }
        Some(Self {
            previous: [Complex::ZERO; B],
            expected_conjugate: core::array::from_fn(|i| {
                rotation(((i * hop) % size) as f64 / size as f64).conjugate()
            }),
            correction: size as f64 / (TAU * hop as f64),
            ready: false,
        })
    }

    pub fn reset(&mut self) {
        self.previous.fill(Complex::ZERO);
        self.ready = false;
    }

    /// Reject mismatched or invalid frames without touching output or
    /// history. Power below 1e-24 is considered silent.
    pub fn process(&mut self, current: &[Complex], output: &mut [Estimate]) -> Option<()> {
        if current.len() != B || output.len() != B || current.iter().any(|bin| !bin.valid()) {
            return None;
        }
        for (index, (((old, expected), new), estimate)) in self
            .previous
            .iter_mut()
            .zip(&self.expected_conjugate)
            .zip(current)
            .zip(output)
            .enumerate()
        {
            let reliable = self.ready
                && index > 0
                && index + 1 < B
                && old.power() >= 1e-24
                && new.power() >= 1e-24;
            let residual = if reliable {
                argument(new.product(old.conjugate()).product(*expected))
            } else {
                0.0
            };
            *estimate = Estimate {
                bin: index as f64 + self.correction * residual,
                reliable,
            };
            *old = *new;
        }
        self.ready = true;
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::{argument, rotation, Complex, Estimate, PhaseTracker, PI};

    #[test]
    fn principal_angles_cover_quadrants() {
        for n in 0..1024 {
            let angle = f64::from(n) / 1024.0;
            let expected = if angle <= 0.5 {
                angle * 2.0 * PI
            } else {
                (angle - 1.0) * 2.0 * PI
            };
            let actual = argument(rotation(angle));
            // The two signs of pi represent the same principal boundary.
            let error = (actual - expected).abs();
            assert!(error < 1e-11 || (error - 2.0 * PI).abs() < 1e-11);
        }
    }

    #[test]
    fn off_bin_frequency_survives_phase_wraps() -> Result<(), &'static str> {
        let mut tracker = PhaseTracker::<33>::new(16).ok_or("tracker")?;
        let mut estimates = [Estimate::default(); 33];
        for frame in 0..128 {
            let mut bins = [Complex::ZERO; 33];
            let cycles = (f64::from(frame) * 5.25 * 0.25) % 1.0;
            *bins.get_mut(5).ok_or("bin")? = rotation(cycles);
            tracker.process(&bins, &mut estimates).ok_or("frame")?;
            let estimate = estimates.get(5).ok_or("estimate")?;
            assert_eq!(estimate.reliable, frame != 0);
            let expected = if frame == 0 { 5.0 } else { 5.25 };
            assert!((estimate.bin - expected).abs() < 1e-11);
            assert!(!estimates.get(4).ok_or("silent")?.reliable);
        }
        tracker.reset();
        tracker
            .process(&[Complex::ZERO; 33], &mut estimates)
            .ok_or("reset")?;
        assert!(estimates.iter().all(|e| !e.reliable));
        assert!(PhaseTracker::<32>::new(16).is_none());
        Ok(())
    }
}
