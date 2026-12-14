//! Constant-tempo beat-grid suggestions for short, regular audio clips.
//! No downbeat, meter, variable-tempo or full-track inference.
use super::Report;
use crate::sample::MAX_SAMPLE_FRAMES;

pub const MAX_BEATS: usize = 512;

#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    pub bpm: f64,
    /// First predicted beat in the clip; fractional source frames.
    pub phase: f64,
    pub period_frames: f64,
    /// Fraction of observed onsets within 8% of the grid period.
    pub alignment: f64,
    pub beats: Vec<usize>,
}

fn residual(frame: usize, origin: f64, period: f64) -> f64 {
    let delta = frame as f64 - origin;
    delta - (delta / period).round() * period
}

/// Estimate phase from the median residual around the first onset.
/// Reject inconsistent or octave-folded onset evidence rather than
/// presenting an arbitrary meter or downbeat as a detected fact.
pub fn estimate(report: &Report) -> Option<Grid> {
    let tempo = report.tempo?;
    if !(8000..=192000).contains(&report.rate)
        || !(1..=MAX_SAMPLE_FRAMES).contains(&report.frames)
        || !(60.0..=180.0).contains(&tempo.bpm)
        || !(0.75..=1.0).contains(&tempo.regularity)
        || report.onsets.len() < 5
        || report.onsets.len() > report.frames
        || report.onsets.iter().any(|&x| x >= report.frames)
        || report.onsets.windows(2).any(|p| p[0] >= p[1])
    {
        return None;
    }
    let period = f64::from(report.rate) * 60.0 / tempo.bpm;
    let origin = *report.onsets.first()? as f64;
    let mut offsets: Vec<_> = report
        .onsets
        .iter()
        .map(|&frame| residual(frame, origin, period))
        .collect();
    offsets.sort_by(f64::total_cmp);
    let mid = offsets.len() / 2;
    let correction = if offsets.len().is_multiple_of(2) {
        (offsets[mid - 1] + offsets[mid]) * 0.5
    } else {
        offsets[mid]
    };
    let phase = (origin + correction).rem_euclid(period);
    let alignment = report
        .onsets
        .iter()
        .filter(|&&frame| residual(frame, phase, period).abs() <= period * 0.08)
        .count() as f64
        / report.onsets.len() as f64;
    if alignment < 0.75 {
        return None;
    }
    let mut beats = Vec::new();
    for i in 0..MAX_BEATS {
        let frame = (phase + i as f64 * period).round() as usize;
        if frame >= report.frames {
            return Some(Grid {
                bpm: tempo.bpm,
                phase,
                period_frames: period,
                alignment,
                beats,
            });
        }
        beats.push(frame);
    }
    None
}
