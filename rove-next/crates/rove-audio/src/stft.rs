//! Prepared windowed transforms and weighted overlap-add reconstruction.
//! Control-side building block; not yet approved for the audio callback.

use crate::fft::{Complex, FftPlan};

pub struct Stft {
    plan: FftPlan,
    window: Vec<f64>,
    work: Vec<Complex>,
    hop: usize,
    ready: bool,
    sum: Vec<f64>,
    weight: Vec<f64>,
}

impl Stft {
    /// Periodic Hann window, with overlapping hops that divide the size.
    /// Two windows are applied (analysis and synthesis).
    pub fn new(size: usize, hop: usize) -> Option<Self> {
        let plan = FftPlan::new(size)?;
        if hop == 0 || hop > size / 2 || !size.is_multiple_of(hop) {
            return None;
        }
        let window = (0..size)
            .map(|i| {
                let phase = core::f64::consts::TAU * i as f64 / size as f64;
                0.5 - 0.5 * phase.cos()
            })
            .collect();
        Some(Self {
            plan,
            window,
            work: vec![Complex::default(); size],
            hop,
            ready: false,
            sum: vec![0.0; size],
            weight: vec![0.0; size],
        })
    }

    pub fn reset(&mut self) {
        self.ready = false;
        self.work.fill(Complex::default());
        self.sum.fill(0.0);
        self.weight.fill(0.0);
    }

    /// Return the full complex spectrum for editing. A real-valued
    /// reconstruction requires conjugate symmetry, including DC/Nyquist.
    pub fn analyze(&mut self, frame: &[f32]) -> Option<&mut [Complex]> {
        if frame.len() != self.plan.size() {
            return None;
        }
        for ((bin, &input), &weight) in self.work.iter_mut().zip(frame).zip(&self.window) {
            *bin = Complex {
                re: f64::from(rove_dsp::finite_sample(input)) * weight,
                im: 0.0,
            };
        }
        if !self.plan.forward(&mut self.work) {
            return None;
        }
        self.ready = true;
        Some(&mut self.work)
    }

    /// Reconstruct one hop from the most recent analyzed/edited frame.
    /// Consecutive input frames must advance by exactly hop samples.
    /// A zero-weight startup sample returns silence; caller handles padding.
    pub fn synthesize(&mut self, output: &mut [f32]) -> bool {
        if !self.ready
            || output.len() != self.hop
            || self.work.iter().any(|bin| {
                !bin.re.is_finite()
                    || !bin.im.is_finite()
                    || bin.re.abs() > 1e30
                    || bin.im.abs() > 1e30
            })
        {
            return false;
        }
        if !self.plan.inverse(&mut self.work) {
            return false;
        }
        for (((sum, weight), bin), &window) in self
            .sum
            .iter_mut()
            .zip(&mut self.weight)
            .zip(&self.work)
            .zip(&self.window)
        {
            *sum += bin.re * window;
            *weight += window * window;
        }
        for ((out, &sum), &weight) in output.iter_mut().zip(&self.sum).zip(&self.weight) {
            *out = if weight > 1e-12 {
                rove_dsp::finite_sample((sum / weight) as f32)
            } else {
                0.0
            };
        }
        self.sum.rotate_left(self.hop);
        self.weight.rotate_left(self.hop);
        let tail = self.plan.size() - self.hop;
        self.sum[tail..].fill(0.0);
        self.weight[tail..].fill(0.0);
        self.ready = false;
        true
    }
}
