//! Conservative transient and regular-pulse estimator; not a beat grid.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tempo {
    pub bpm: f64,
    /// Fraction of onset intervals within 10% of the median.
    pub regularity: f64,
}

pub(super) fn onsets(
    flux: &[f64],
    rate: u32,
    hop: usize,
    window: usize,
    frames: usize,
) -> Vec<usize> {
    if flux.is_empty() {
        return Vec::new();
    }
    let mean = flux.iter().sum::<f64>() / flux.len() as f64;
    let variance = flux.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / flux.len() as f64;
    let threshold = (mean + variance.sqrt() * 0.75).max(1e-4);
    let spacing = (f64::from(rate) * 0.07 / hop as f64).ceil() as usize;
    let mut peaks: Vec<(usize, f64)> = Vec::new();
    for (i, &value) in flux.iter().enumerate() {
        let before = i
            .checked_sub(1)
            .and_then(|j| flux.get(j))
            .copied()
            .unwrap_or(0.0);
        let after = flux.get(i + 1).copied().unwrap_or(0.0);
        if value < threshold || value < before || value <= after {
            continue;
        }
        if let Some(last) = peaks.last_mut() {
            if i - last.0 < spacing {
                if value > last.1 {
                    *last = (i, value);
                }
                continue;
            }
        }
        peaks.push((i, value));
    }
    // Assign the window center; the localization is approximate.
    peaks
        .into_iter()
        .map(|(i, _)| (i * hop + window / 2).min(frames - 1))
        .collect()
}

pub(super) fn tempo(onsets: &[usize], rate: u32) -> Option<Tempo> {
    if onsets.len() < 5 {
        return None;
    }
    let mut intervals: Vec<f64> = onsets
        .windows(2)
        .map(|p| (p[1] - p[0]) as f64 / f64::from(rate))
        .collect();
    intervals.sort_by(f64::total_cmp);
    let mid = intervals.len() / 2;
    let median = if intervals.len().is_multiple_of(2) {
        (intervals[mid - 1] + intervals[mid]) * 0.5
    } else {
        intervals[mid]
    };
    if !(0.125..=2.0).contains(&median) {
        return None;
    }
    let regularity = intervals
        .iter()
        .filter(|&&v| (v / median - 1.0).abs() <= 0.1)
        .count() as f64
        / intervals.len() as f64;
    if regularity < 0.75 {
        return None;
    }
    let mut bpm = 60.0 / median;
    while bpm < 60.0 {
        bpm *= 2.0;
    }
    while bpm > 180.0 {
        bpm *= 0.5;
    }
    Some(Tempo { bpm, regularity })
}
