//! Offline, bounded descriptive audio analysis. No callback entry points.
//! Uses the existing FFT and immutable decoded samples.
use crate::{
    sample::Sample,
    spectrum::{Spectrum, Window},
};

pub mod beat_grid;
pub mod characterize;
pub mod inference;
pub mod key;
mod pitch;
mod rhythm;
pub mod slicing;

pub use pitch::Pitch;
pub use rhythm::Tempo;

const WINDOW: usize = 2048;
const HOP: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Features {
    pub peak: f64,
    pub rms: f64,
    pub dc: [f64; 2],
    pub stereo_correlation: Option<f64>,
    pub centroid_hz: Option<f64>,
    pub bandwidth_hz: Option<f64>,
    pub rolloff_hz: Option<f64>,
    pub flatness: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    pub rate: u32,
    pub frames: usize,
    pub features: Features,
    /// Relative pitch-class energy, C through B. Not a key detector.
    pub chroma: [f64; 12],
    /// Approximate transient positions (original sample indices).
    pub onsets: Vec<usize>,
    pub tempo: Option<Tempo>,
    /// Monophonic estimate from one high-energy region, not transcription.
    pub pitch: Option<Pitch>,
}

fn levels(frames: &[[f32; 2]]) -> Features {
    let n = frames.len() as f64;
    let (mut peak, mut l, mut r, mut ll, mut rr, mut lr) = (0.0_f64, 0.0, 0.0, 0.0, 0.0, 0.0);
    for &[a, b] in frames {
        let (a, b) = (f64::from(a), f64::from(b));
        peak = peak.max(a.abs()).max(b.abs());
        l += a;
        r += b;
        ll += a * a;
        rr += b * b;
        lr += a * b;
    }
    let variance_l = (ll - l * l / n).max(0.0);
    let variance_r = (rr - r * r / n).max(0.0);
    let denom = (variance_l * variance_r).sqrt();
    Features {
        peak,
        rms: ((ll + rr) / (2.0 * n)).sqrt(),
        dc: [l / n, r / n],
        stereo_correlation: (denom > 1e-12).then(|| ((lr - l * r / n) / denom).clamp(-1.0, 1.0)),
        centroid_hz: None,
        bandwidth_hz: None,
        rolloff_hz: None,
        flatness: None,
    }
}

struct Spectral {
    power: f64,
    moment: f64,
    moment2: f64,
    rolloff: f64,
    flatness: f64,
    windows: usize,
    chroma: [f64; 12],
}

impl Default for Spectral {
    fn default() -> Self {
        Self {
            power: 0.0,
            moment: 0.0,
            moment2: 0.0,
            rolloff: 0.0,
            flatness: 0.0,
            windows: 0,
            chroma: [0.0; 12],
        }
    }
}

impl Spectral {
    fn add(&mut self, powers: &[f64], bin_hz: f64) {
        let sum: f64 = powers.iter().skip(1).sum();
        if sum <= 1e-12 {
            return;
        }
        let mut cumulative = 0.0;
        let mut roll = None;
        let mut logarithm = 0.0;
        for (i, &power) in powers.iter().enumerate().skip(1) {
            let hz = i as f64 * bin_hz;
            self.moment += power * hz;
            self.moment2 += power * hz * hz;
            cumulative += power;
            if roll.is_none() && cumulative >= 0.85 * sum {
                roll = Some(hz);
            }
            logarithm += power.max(1e-20).ln();
        }
        let count = (powers.len() - 1) as f64;
        self.power += sum;
        self.rolloff += roll.unwrap_or(0.0);
        self.flatness += ((logarithm / count).exp() / (sum / count)).min(1.0);
        self.windows += 1;

        // Local spectral peaks only, with quadratic interpolation of log power.
        // Energy from harmonics can influence chroma; no chord/key inference.
        for (i, window) in powers.windows(3).enumerate() {
            let [a, b, c] = window else {
                continue;
            };
            if *b <= *a || *b <= *c || *b < sum * 0.001 {
                continue;
            }
            let (a, b_log, c) = (a.max(1e-20).ln(), b.max(1e-20).ln(), c.max(1e-20).ln());
            let denom = a - 2.0 * b_log + c;
            let offset = if denom.abs() > 1e-12 {
                (0.5 * (a - c) / denom).clamp(-0.5, 0.5)
            } else {
                0.0
            };
            let hz = (i as f64 + 1.0 + offset) * bin_hz;
            if (65.0..=5000.0).contains(&hz) {
                let note = (69.0 + 12.0 * (hz / 440.0).log2()).round() as i32;
                if let Some(slot) = self.chroma.get_mut(note.rem_euclid(12) as usize) {
                    *slot += *b;
                }
            }
        }
    }

    fn finish(mut self, features: &mut Features) -> [f64; 12] {
        if self.windows > 0 {
            let centroid = self.moment / self.power;
            features.centroid_hz = Some(centroid);
            features.bandwidth_hz = Some(
                (self.moment2 / self.power - centroid * centroid)
                    .max(0.0)
                    .sqrt(),
            );
            features.rolloff_hz = Some(self.rolloff / self.windows as f64);
            features.flatness = Some(self.flatness / self.windows as f64);
        }
        let sum: f64 = self.chroma.iter().sum();
        if sum > 0.0 {
            for value in &mut self.chroma {
                *value /= sum;
            }
        }
        self.chroma
    }
}

/// Entire validated media asset, bounded by the sample decoder's frame cap.
/// FFT scratch is reused. Stereo power avoids cancellation of antiphase
/// content. The zero-padded final window can affect short-clip estimates.
pub fn analyze(sample: &Sample) -> Option<Report> {
    let frames = sample.frames();
    let rate = sample.rate();
    let mut features = levels(frames);
    let mut fft = Spectrum::new(WINDOW, Window::Hann)?;
    let mut input = [0.0; WINDOW];
    let mut powers = vec![0.0; WINDOW / 2 + 1];
    let mut previous = powers.clone();
    let mut flux = Vec::new();
    let mut spectral = Spectral::default();
    for start in (0..frames.len()).step_by(HOP) {
        powers.fill(0.0);
        for channel in 0..2 {
            input.fill(0.0);
            for (dst, frame) in input.iter_mut().zip(frames.iter().skip(start)) {
                *dst = frame[channel];
            }
            for (dst, &amplitude) in powers.iter_mut().zip(fft.analyze(&input)?) {
                *dst += amplitude * amplitude * 0.5;
            }
        }
        spectral.add(&powers, f64::from(rate) / WINDOW as f64);
        let mut rise = 0.0;
        for (&power, old) in powers.iter().zip(&mut previous).skip(1) {
            let value = (10.0 * power.sqrt()).ln_1p();
            rise += (value - *old).max(0.0);
            *old = value;
        }
        flux.push(rise);
    }
    let chroma = spectral.finish(&mut features);
    let onsets = rhythm::onsets(&flux, rate, HOP, WINDOW, frames.len());
    let tempo = rhythm::tempo(&onsets, rate);
    Some(Report {
        rate,
        frames: frames.len(),
        features,
        chroma,
        onsets,
        tempo,
        pitch: pitch::estimate(frames, rate),
    })
}
