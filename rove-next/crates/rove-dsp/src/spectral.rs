//! Original ROVE radix-2 FFT and spectral frame utilities.
//! No allocator, platform math dependency, or third-party FFT implementation.

pub mod convolution;
pub mod cross;
pub mod effects;
pub mod partitioned;
pub mod phase;
pub mod stft;
pub mod texture;
pub mod transient;
pub mod vocoder;

pub const MAX_FFT: usize = 4096;
const MAX_COMPONENT: f64 = 1.0e12;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Complex {
    pub re: f64,
    pub im: f64,
}

impl Complex {
    pub const ZERO: Self = Self { re: 0.0, im: 0.0 };

    pub fn power(self) -> f64 {
        self.re * self.re + self.im * self.im
    }

    pub fn conjugate(self) -> Self {
        Self {
            re: self.re,
            im: -self.im,
        }
    }

    fn product(self, other: Self) -> Self {
        Self {
            re: self.re * other.re - self.im * other.im,
            im: self.re * other.im + self.im * other.re,
        }
    }

    fn valid(self) -> bool {
        self.re.abs() <= MAX_COMPONENT && self.im.abs() <= MAX_COMPONENT
    }

    fn sanitized(self) -> Self {
        if self.valid() {
            self
        } else {
            Self::ZERO
        }
    }
}

pub fn valid_size(size: usize) -> bool {
    (2..=MAX_FFT).contains(&size) && size.is_power_of_two()
}

/// Taylor series evaluated only at angles in [0,pi]. Used once per
/// radix stage, and when preparing a window; no per-bin trig in butterflies.
fn sin_cos(angle: f64) -> (f64, f64) {
    let square = angle * angle;
    let mut s = angle;
    let mut c = 1.0;
    let mut st = angle;
    let mut ct = 1.0;
    for n in 1..=16 {
        let k = f64::from(n * 2);
        st *= -square / (k * (k + 1.0));
        ct *= -square / ((k - 1.0) * k);
        s += st;
        c += ct;
    }
    (s, c)
}

/// In-place complex FFT, forward unnormalized and inverse scaled by 1/N.
/// Invalid length or input is rejected before modification. The bounded
/// input domain prevents arithmetic overflow even at the maximum size.
pub fn transform(data: &mut [Complex], inverse: bool) -> Option<()> {
    let size = data.len();
    if !valid_size(size) || data.iter().any(|v| !v.valid()) {
        return None;
    }

    let mut reversed = 0;
    for index in 1..size {
        let mut bit = size >> 1;
        while reversed & bit != 0 {
            reversed ^= bit;
            bit >>= 1;
        }
        reversed ^= bit;
        if index < reversed {
            data.swap(index, reversed);
        }
    }

    let mut width = 2;
    while width <= size {
        let half = width / 2;
        let (sin, cos) = sin_cos(2.0 * core::f64::consts::PI / width as f64);
        let step = Complex {
            re: cos,
            im: if inverse { sin } else { -sin },
        };
        for group in data.chunks_exact_mut(width) {
            let (left, right) = group.split_at_mut(half);
            let mut twiddle = Complex { re: 1.0, im: 0.0 };
            for (a, b) in left.iter_mut().zip(right) {
                let t = b.product(twiddle);
                let old = *a;
                *a = Complex {
                    re: old.re + t.re,
                    im: old.im + t.im,
                };
                *b = Complex {
                    re: old.re - t.re,
                    im: old.im - t.im,
                };
                twiddle = twiddle.product(step);
            }
        }
        width *= 2;
    }

    if inverse {
        let scale = 1.0 / size as f64;
        for value in data {
            value.re *= scale;
            value.im *= scale;
        }
    }
    Some(())
}

/// Prepare a real signal for the complex transform. Output length must match.
/// Non-finite samples are zeroed and normalized samples are clamped.
pub fn analyze(input: &[f32], spectrum: &mut [Complex]) -> Option<()> {
    if input.len() != spectrum.len() || !valid_size(input.len()) {
        return None;
    }
    for (sample, bin) in input.iter().zip(spectrum.iter_mut()) {
        *bin = Complex {
            re: f64::from(crate::finite_sample(*sample).clamp(-1.0, 1.0)),
            im: 0.0,
        };
    }
    transform(spectrum, false)
}

/// Repair a full spectrum after editing its nonnegative frequency bins.
/// DC and Nyquist are real, and the negative frequencies are conjugates.
pub fn mirror_real(spectrum: &mut [Complex]) -> Option<()> {
    let size = spectrum.len();
    if !valid_size(size) {
        return None;
    }
    let half = size / 2;
    let (positive, negative) = spectrum.split_at_mut(half + 1);
    for value in positive.iter_mut() {
        *value = value.sanitized();
    }
    positive.first_mut()?.im = 0.0;
    positive.last_mut()?.im = 0.0;
    for (target, source) in negative.iter_mut().rev().zip(positive.iter().skip(1)) {
        *target = source.conjugate();
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::{analyze, mirror_real, transform, Complex};

    #[test]
    fn impulse_and_inverse() -> Result<(), &'static str> {
        let mut values = [Complex::ZERO; 64];
        *values.first_mut().ok_or("first")? = Complex { re: 1.0, im: 0.0 };
        transform(&mut values, false).ok_or("fft")?;
        assert!(values.iter().all(|v| v.re == 1.0 && v.im == 0.0));
        transform(&mut values, true).ok_or("ifft")?;
        assert!((values.first().ok_or("first")?.re - 1.0).abs() < 1e-10);
        assert!(values.iter().skip(1).all(|v| v.power() < 1e-20));
        Ok(())
    }

    #[test]
    fn roundtrip_and_parseval() -> Result<(), &'static str> {
        let input: [Complex; 1024] = core::array::from_fn(|i| Complex {
            re: (i % 31) as f64 / 31.0 - 0.5,
            im: (i % 17) as f64 / 17.0 - 0.5,
        });
        let mut spectrum = input;
        transform(&mut spectrum, false).ok_or("fft")?;
        let source = input.iter().map(|v| v.power()).sum::<f64>();
        let energy = spectrum.iter().map(|v| v.power()).sum::<f64>() / 1024.0;
        assert!((source - energy).abs() < 1e-8);
        transform(&mut spectrum, true).ok_or("ifft")?;
        for (a, b) in input.iter().zip(spectrum) {
            assert!((a.re - b.re).abs() < 1e-10);
            assert!((a.im - b.im).abs() < 1e-10);
        }
        Ok(())
    }

    #[test]
    fn invalid_fft_and_real_mirror() -> Result<(), &'static str> {
        let mut invalid = [Complex { re: 1.0, im: 2.0 }; 3];
        let saved = invalid;
        assert!(transform(&mut invalid, false).is_none());
        assert_eq!(invalid, saved);
        let mut bins = [Complex::ZERO; 8];
        analyze(&[1.0, 0.0, -1.0, 0.0, 1.0, 0.0, -1.0, 0.0], &mut bins).ok_or("fft")?;
        assert!((bins.get(2).ok_or("bin")?.re - 4.0).abs() < 1e-10);
        *bins.get_mut(2).ok_or("bin")? = Complex { re: 1.0, im: 2.0 };
        mirror_real(&mut bins).ok_or("mirror")?;
        assert_eq!(bins.get(6).copied(), Some(Complex { re: 1.0, im: -2.0 }));
        transform(&mut bins, true).ok_or("ifft")?;
        assert!(bins.iter().all(|v| v.im.abs() < 1e-10));
        Ok(())
    }
}
