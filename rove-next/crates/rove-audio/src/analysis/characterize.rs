//! Descriptive tags and a versioned, bounded feature representation.
//! These are heuristics, not instrument recognition or learned embeddings.
use super::Report;

pub const DIMENSIONS: usize = 20;
pub const FEATURE_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tag {
    Silent,
    Short,
    Sustained,
    Tonal,
    NoiseLike,
    BassHeavy,
    Bright,
    TransientRich,
    RegularPulse,
}

impl Tag {
    pub fn label(self) -> &'static str {
        match self {
            Self::Silent => "silent",
            Self::Short => "short",
            Self::Sustained => "sustained",
            Self::Tonal => "tonal",
            Self::NoiseLike => "noise-like",
            Self::BassHeavy => "bass-heavy",
            Self::Bright => "bright",
            Self::TransientRich => "transient-rich",
            Self::RegularPulse => "regular-pulse",
        }
    }
}

pub fn tags(report: &Report) -> Vec<Tag> {
    let mut result = Vec::new();
    if report.rate == 0 || !report.features.rms.is_finite() {
        return result;
    }
    if report.features.rms < 1e-5 {
        return vec![Tag::Silent];
    }
    let seconds = report.frames as f64 / f64::from(report.rate);
    if seconds < 0.35 {
        result.push(Tag::Short);
    }
    if seconds >= 1.0 && report.onsets.len() as f64 / seconds < 2.0 {
        result.push(Tag::Sustained);
    }
    if report.pitch.is_some_and(|p| p.periodicity >= 0.85) {
        result.push(Tag::Tonal);
    }
    if report.features.flatness.is_some_and(|v| v >= 0.35) {
        result.push(Tag::NoiseLike);
    }
    if report.features.centroid_hz.is_some_and(|v| v < 350.0) {
        result.push(Tag::BassHeavy);
    }
    if report.features.centroid_hz.is_some_and(|v| v > 3000.0) {
        result.push(Tag::Bright);
    }
    if report.onsets.len() >= 3 && report.onsets.len() as f64 / seconds >= 4.0 {
        result.push(Tag::TransientRich);
    }
    if report.tempo.is_some() {
        result.push(Tag::RegularPulse);
    }
    result
}

/// All coordinates in [0,1]. First eight: log centroid, bandwidth,
/// rolloff, flatness, log duration, crest factor, onset density,
/// periodicity. Last twelve: relative chroma. No absolute RMS dimension.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Descriptor([f64; DIMENSIONS]);

fn hz(value: f64) -> f64 {
    ((1.0 + value / 50.0).log2() / 11.0).clamp(0.0, 1.0)
}

impl Descriptor {
    pub fn from_report(report: &Report) -> Option<Self> {
        let f = report.features;
        if !(8000..=192000).contains(&report.rate)
            || report.frames == 0
            || !(1e-5..=1.0).contains(&f.rms)
            || !(f.rms..=1.0).contains(&f.peak)
        {
            return None;
        }
        let seconds = report.frames as f64 / f64::from(report.rate);
        let nyquist = f64::from(report.rate) * 0.5;
        let spectral = [f.centroid_hz?, f.bandwidth_hz?, f.rolloff_hz?];
        if spectral.iter().any(|v| !(0.0..=nyquist).contains(v)) {
            return None;
        }
        let flatness = f.flatness?;
        let periodicity = report.pitch.map_or(0.0, |p| p.periodicity);
        let mut values = [0.0; DIMENSIONS];
        values[..8].copy_from_slice(&[
            hz(spectral[0]),
            hz(spectral[1]),
            hz(spectral[2]),
            flatness,
            ((1.0 + seconds).log2() / 8.0).min(1.0),
            ((f.peak / f.rms).log2() / 10.0).min(1.0),
            (report.onsets.len() as f64 / seconds / 20.0).min(1.0),
            periodicity,
        ]);
        values[8..].copy_from_slice(&report.chroma);
        Self::new(values)
    }

    pub fn new(values: [f64; DIMENSIONS]) -> Option<Self> {
        values
            .iter()
            .all(|v| (0.0..=1.0).contains(v))
            .then_some(Self(values))
    }

    pub fn values(&self) -> &[f64; DIMENSIONS] {
        &self.0
    }

    /// Weighted mean absolute distance. Half the score describes spectrum,
    /// dynamics and time; half describes the pitch-class distribution.
    /// No calibration as a probability or perceptual distance.
    pub fn distance(&self, other: &Self) -> f64 {
        let (a, ac) = self.0.split_at(8);
        let (b, bc) = other.0.split_at(8);
        let general = a.iter().zip(b).map(|(x, y)| (x - y).abs()).sum::<f64>() / 8.0;
        let chroma = ac.iter().zip(bc).map(|(x, y)| (x - y).abs()).sum::<f64>() * 0.5;
        (general * 0.5 + chroma.min(1.0) * 0.5).clamp(0.0, 1.0)
    }
}
