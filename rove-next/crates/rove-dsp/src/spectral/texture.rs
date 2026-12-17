//! Original ROVE frame-domain texture effects.
//! No allocator; all processing uses positive-frequency bins.

use super::{Complex, MAX_COMPONENT, MAX_FFT};

fn valid(bins: &[Complex]) -> bool {
    (2..=MAX_FFT / 2 + 1).contains(&bins.len()) && bins.iter().all(|bin| bin.valid())
}

fn magnitude(bin: Complex) -> f64 {
    let power = bin.power();
    if power < 1e-24 {
        return 0.0;
    }
    let mut root = f64::from_bits((power.to_bits() >> 1) + 0x1ff8_0000_0000_0000);
    for _ in 0..6 {
        root = 0.5 * (root + power / root);
    }
    root
}

fn unit(bin: Complex) -> Option<Complex> {
    let mag = magnitude(bin);
    (mag > 0.0).then(|| Complex {
        re: bin.re / mag,
        im: bin.im / mag,
    })
}

fn scaled(bin: Complex, scale: f64) -> Complex {
    Complex {
        re: (bin.re * scale).clamp(-MAX_COMPONENT, MAX_COMPONENT),
        im: (bin.im * scale).clamp(-MAX_COMPONENT, MAX_COMPONENT),
    }
}

/// One-pass three-bin magnitude blur. Keeps the original phase of nonzero
/// bins; a silent bin borrows a neighboring phase. Edges repeat themselves.
/// This is spectral smoothing, not temporal diffusion.
pub fn blur(bins: &mut [Complex], amount: f64) -> Option<()> {
    if !valid(bins) || !(0.0..=1.0).contains(&amount) {
        return None;
    }
    if amount == 0.0 {
        return Some(());
    }
    let mut previous = *bins.first()?;
    let count = bins.len();
    for index in 0..count {
        let current = *bins.get(index)?;
        let next = bins.get(index + 1).copied().unwrap_or(current);
        let mag = magnitude(current);
        let smooth = 0.25 * magnitude(previous) + 0.5 * mag + 0.25 * magnitude(next);
        let target = (1.0 - amount) * mag + amount * smooth;
        let phase = unit(current)
            .or_else(|| unit(previous))
            .or_else(|| unit(next))
            .unwrap_or(Complex { re: 1.0, im: 0.0 });
        *bins.get_mut(index)? = scaled(phase, target);
        previous = current;
    }
    bins.first_mut()?.im = 0.0;
    bins.last_mut()?.im = 0.0;
    Some(())
}

/// Autonomous fixed-hop phase freeze. Capture two adjacent analysis
/// spectra, then advance each bin by the measured complex phase ratio.
/// The host must render with the same hop and FFT size as the capture.
/// No phase unwrapping, transient detection, or inter-bin phase locking.
pub struct PhaseFreeze<const B: usize> {
    phase: [Complex; B],
    advance: [Complex; B],
    magnitude: [f64; B],
    ready: bool,
}

impl<const B: usize> PhaseFreeze<B> {
    pub fn new() -> Option<Self> {
        if !(2..=MAX_FFT / 2 + 1).contains(&B) || !(B - 1).is_power_of_two() {
            return None;
        }
        Some(Self {
            phase: [Complex::ZERO; B],
            advance: [Complex::ZERO; B],
            magnitude: [0.0; B],
            ready: false,
        })
    }

    /// The two frames must contain DC and Nyquist as real bins.
    /// The first rendered frame advances one hop past the newer capture.
    pub fn capture(&mut self, previous: &[Complex], current: &[Complex]) -> Option<()> {
        if previous.len() != B || current.len() != B || !valid(previous) || !valid(current) {
            return None;
        }
        if [previous, current].iter().any(|frame| {
            frame.first().is_some_and(|bin| bin.im != 0.0)
                || frame.last().is_some_and(|bin| bin.im != 0.0)
        }) {
            return None;
        }
        let identity = Complex { re: 1.0, im: 0.0 };
        for ((((phase, advance), mag), old), new) in self
            .phase
            .iter_mut()
            .zip(&mut self.advance)
            .zip(&mut self.magnitude)
            .zip(previous)
            .zip(current)
        {
            *mag = magnitude(*new);
            *phase = unit(*new).unwrap_or(identity);
            *advance = match (unit(*old), unit(*new)) {
                (Some(a), Some(b)) => unit(b.product(a.conjugate())).unwrap_or(identity),
                _ => identity,
            };
        }
        self.ready = true;
        Some(())
    }

    pub fn clear(&mut self) {
        self.ready = false;
    }

    pub fn render(&mut self, output: &mut [Complex]) -> Option<()> {
        if !self.ready || output.len() != B {
            return None;
        }
        for (((out, phase), step), mag) in output
            .iter_mut()
            .zip(&mut self.phase)
            .zip(&self.advance)
            .zip(&self.magnitude)
        {
            *phase = unit(phase.product(*step)).unwrap_or(*phase);
            *out = scaled(*phase, *mag);
        }
        output.first_mut()?.im = 0.0;
        output.last_mut()?.im = 0.0;
        Some(())
    }
}

/// Per-bin frame delay with a shared write clock and individual delays.
/// Memory is borrowed exclusively and cleared at construction. Delay
/// values are in STFT hops, not samples. Feedback is complex and bounded;
/// changing delays abruptly may cause phase discontinuities.
pub struct SpectralDelayEngine<M> {
    memory: M,
    bins: usize,
    frames: usize,
    write: usize,
}

impl<M: AsRef<[Complex]> + AsMut<[Complex]>> SpectralDelayEngine<M> {
    pub fn new(mut memory: M, bins: usize) -> Option<Self> {
        if !(2..=MAX_FFT / 2 + 1).contains(&bins) || !memory.as_ref().len().is_multiple_of(bins) {
            return None;
        }
        let frames = memory.as_ref().len() / bins;
        if !(1..=256).contains(&frames) {
            return None;
        }
        memory.as_mut().fill(Complex::ZERO);
        Some(Self {
            memory,
            bins,
            frames,
            write: 0,
        })
    }

    pub fn reset(&mut self) {
        self.memory.as_mut().fill(Complex::ZERO);
        self.write = 0;
    }

    /// Return wet/dry blend. Every delay must be in 1..=capacity.
    /// Invalid arguments do not change memory or cursor.
    pub fn process(
        &mut self,
        bins: &mut [Complex],
        delays: &[usize],
        feedback: f64,
        mix: f64,
    ) -> Option<()> {
        if bins.len() != self.bins
            || delays.len() != self.bins
            || !valid(bins)
            || delays
                .iter()
                .any(|delay| !(1..=self.frames).contains(delay))
            || !(-0.95..=0.95).contains(&feedback)
            || !(0.0..=1.0).contains(&mix)
        {
            return None;
        }
        for (index, (bin, delay)) in bins.iter_mut().zip(delays).enumerate() {
            let frame = (self.write + self.frames - *delay) % self.frames;
            let wet = *self.memory.as_ref().get(frame * self.bins + index)?;
            let dry = *bin;
            *self
                .memory
                .as_mut()
                .get_mut(self.write * self.bins + index)? = Complex {
                re: (dry.re + feedback * wet.re).clamp(-MAX_COMPONENT, MAX_COMPONENT),
                im: (dry.im + feedback * wet.im).clamp(-MAX_COMPONENT, MAX_COMPONENT),
            };
            *bin = Complex {
                re: (1.0 - mix) * dry.re + mix * wet.re,
                im: (1.0 - mix) * dry.im + mix * wet.im,
            };
        }
        self.write = (self.write + 1) % self.frames;
        Some(())
    }
}

/// Borrowed-storage compatibility alias.
pub type SpectralDelay<'a> = SpectralDelayEngine<&'a mut [Complex]>;

#[cfg(test)]
mod tests {
    use super::{blur, PhaseFreeze, SpectralDelay};
    use crate::spectral::Complex;

    #[test]
    fn blur_spreads_isolated_bin() -> Result<(), &'static str> {
        let mut bins = [Complex::ZERO; 5];
        *bins.get_mut(2).ok_or("bin")? = Complex { re: 4.0, im: 0.0 };
        blur(&mut bins, 1.0).ok_or("blur")?;
        assert_eq!(bins.map(|bin| bin.re), [0.0, 1.0, 2.0, 1.0, 0.0]);
        let saved = bins;
        assert!(blur(&mut bins, f64::NAN).is_none());
        assert_eq!(bins, saved);
        Ok(())
    }

    #[test]
    fn autonomous_phase_freeze_rotates_and_preserves_level() -> Result<(), &'static str> {
        let mut freeze = PhaseFreeze::<3>::new().ok_or("freeze")?;
        let old = [Complex::ZERO, Complex { re: 2.0, im: 0.0 }, Complex::ZERO];
        let new = [Complex::ZERO, Complex { re: 0.0, im: 2.0 }, Complex::ZERO];
        freeze.capture(&old, &new).ok_or("capture")?;
        let mut out = [Complex::ZERO; 3];
        for n in 0..4096 {
            freeze.render(&mut out).ok_or("render")?;
            let bin = out.get(1).ok_or("bin")?;
            assert!((bin.power() - 4.0).abs() < 1e-10);
            let expected = match n % 4 {
                0 => Complex { re: -2.0, im: 0.0 },
                1 => Complex { re: 0.0, im: -2.0 },
                2 => Complex { re: 2.0, im: 0.0 },
                _ => Complex { re: 0.0, im: 2.0 },
            };
            assert!((bin.re - expected.re).abs() < 1e-10);
            assert!((bin.im - expected.im).abs() < 1e-10);
        }
        freeze.clear();
        assert!(freeze.render(&mut out).is_none());
        Ok(())
    }

    #[test]
    fn spectral_delay_distinct_taps_and_feedback() -> Result<(), &'static str> {
        let mut memory = [Complex::ZERO; 8];
        let mut delay = SpectralDelay::new(&mut memory, 2).ok_or("delay")?;
        for n in 0..16 {
            let impulse = if n == 0 {
                Complex { re: 1.0, im: 0.0 }
            } else {
                Complex::ZERO
            };
            let mut bins = [impulse; 2];
            delay.process(&mut bins, &[1, 4], 0.5, 1.0).ok_or("frame")?;
            let [a, b] = bins;
            let expected_a = if n == 0 {
                0.0
            } else {
                1.0 / f64::from(1_u32 << (n - 1))
            };
            let expected_b = if n == 0 || n % 4 != 0 {
                0.0
            } else {
                1.0 / f64::from(1_u32 << (n / 4 - 1))
            };
            assert!((a.re - expected_a).abs() < 1e-12);
            assert!((b.re - expected_b).abs() < 1e-12);
        }
        delay.reset();
        let mut bins = [Complex::ZERO; 2];
        assert!(delay.process(&mut bins, &[0, 4], 0.5, 1.0).is_none());
        delay.process(&mut bins, &[1, 4], 0.5, 1.0).ok_or("reset")?;
        assert_eq!(bins, [Complex::ZERO; 2]);
        Ok(())
    }
}
