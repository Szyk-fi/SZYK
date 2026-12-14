//! Non-destructive slice and tuning suggestions for bounded sample assets.
use super::{pitch, Pitch, Report};
use crate::{sample::Sample, sample_player::MAX_ZONES};

pub const MAX_SLICES: usize = MAX_ZONES;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RootNote {
    pub midi: u8,
    /// Correction applied to the playback rate at the proposed root.
    pub correction_cents: f64,
    pub periodicity: f64,
}

pub fn root_note(pitch: Pitch) -> Option<RootNote> {
    if !pitch.hz.is_finite()
        || pitch.hz <= 0.0
        || !(0.0..=127.0).contains(&pitch.midi)
        || !(0.9..=1.0).contains(&pitch.periodicity)
    {
        return None;
    }
    let note = pitch.midi.round();
    Some(RootNote {
        midi: note as u8,
        correction_cents: (note - pitch.midi) * 100.0,
        periodicity: pitch.periodicity,
    })
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Region {
    pub start: usize,
    /// Exclusive frame end.
    pub end: usize,
    pub root: Option<RootNote>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Capacity,
}

/// Find a low-energy stereo cut near a proposed marker. Prefer the
/// earlier frame on ties, preserving quiet pre-roll where possible.
fn snap(frames: &[[f32; 2]], start: usize, end: usize) -> Option<usize> {
    let candidate = frames.get(start..=end)?;
    candidate
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            (a[0].abs() + a[1].abs()).total_cmp(&(b[0].abs() + b[1].abs()))
        })
        .map(|(i, _)| start + i)
}

/// Build a complete contiguous partition. Merge markers that would create
/// undersized regions. More than MAX_SLICES surviving regions is an error,
/// not a truncated result. Minimum duration is 10..500 ms; short clips
/// still return one full region. Suggestions do not modify audio.
pub fn plan(sample: &Sample, report: &Report, minimum_ms: u32) -> Result<Vec<Region>, Error> {
    let frames = sample.frames();
    let len = frames.len();
    if report.rate != sample.rate()
        || report.frames != len
        || !(10..=500).contains(&minimum_ms)
        || report.onsets.len() > len
        || report.onsets.iter().any(|&i| i >= len)
        || report.onsets.windows(2).any(|p| p[0] >= p[1])
    {
        return Err(Error::Invalid);
    }
    let minimum = (u64::from(sample.rate()) * u64::from(minimum_ms)).div_ceil(1000) as usize;
    let radius = (sample.rate() / 500) as usize;
    let mut boundaries = vec![0];
    for &onset in &report.onsets {
        let last = *boundaries.last().ok_or(Error::Invalid)?;
        let lo = onset.saturating_sub(radius).max(last + minimum);
        let hi = onset
            .saturating_add(radius)
            .min(len.saturating_sub(minimum));
        if lo > hi || hi >= len || len < minimum * 2 {
            continue;
        }
        let cut = snap(frames, lo, hi).ok_or(Error::Invalid)?;
        if boundaries.len() >= MAX_SLICES {
            return Err(Error::Capacity);
        }
        boundaries.push(cut);
    }
    boundaries.push(len);
    boundaries
        .windows(2)
        .map(|pair| {
            let [start, end] = pair else {
                return Err(Error::Invalid);
            };
            let region = frames.get(*start..*end).ok_or(Error::Invalid)?;
            let root = pitch::estimate(region, sample.rate()).and_then(root_note);
            Ok(Region {
                start: *start,
                end: *end,
                root,
            })
        })
        .collect()
}
