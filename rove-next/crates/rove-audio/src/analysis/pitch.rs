//! Offline monophonic fundamental estimate using normalized squared differences.
//! Selects the highest AC-energy channel/window, avoiding stereo cancellation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pitch {
    pub hz: f64,
    pub midi: f64,
    /// One minus the normalized difference at the selected trough.
    pub periodicity: f64,
}

const LIMIT: usize = 8192;

fn energy(frames: &[[f32; 2]], channel: usize) -> f64 {
    let n = frames.len() as f64;
    let (mut sum, mut squares) = (0.0, 0.0);
    for frame in frames {
        let v = f64::from(frame[channel]);
        sum += v;
        squares += v * v;
    }
    (squares / n - (sum / n).powi(2)).max(0.0)
}

pub(super) fn estimate(frames: &[[f32; 2]], rate: u32) -> Option<Pitch> {
    let mut best = None;
    let mut max_energy = 1e-8;
    for chunk in frames.chunks(LIMIT) {
        if chunk.len() < 256 {
            continue;
        }
        for channel in 0..2 {
            let e = energy(chunk, channel);
            if e > max_energy {
                max_energy = e;
                best = Some((chunk, channel));
            }
        }
    }
    let (chunk, channel) = best?;
    let min_lag = (rate as usize / 2000).max(2);
    let max_lag = (rate as usize / 50).min(chunk.len() / 3);
    if max_lag <= min_lag + 1 {
        return None;
    }
    let count = chunk.len() - max_lag;
    let mut curve = vec![1.0; max_lag + 1];
    let mut sum = 0.0;
    for (lag, normalized) in curve.iter_mut().enumerate().skip(1) {
        let d = chunk[..count]
            .iter()
            .zip(&chunk[lag..lag + count])
            .map(|(a, b)| {
                let delta = f64::from(a[channel]) - f64::from(b[channel]);
                delta * delta
            })
            .sum::<f64>();
        sum += d;
        if sum > 1e-20 {
            *normalized = d * lag as f64 / sum;
        }
    }
    // First sufficiently periodic trough avoids choosing arbitrary multiples.
    let index = (min_lag..max_lag)
        .find(|&i| curve[i] < 0.15 && curve[i] <= curve[i - 1] && curve[i] < curve[i + 1])?;
    let (a, b, c) = (curve[index - 1], curve[index], curve[index + 1]);
    let denom = a - 2.0 * b + c;
    let offset = if denom.abs() > 1e-12 {
        (0.5 * (a - c) / denom).clamp(-0.5, 0.5)
    } else {
        0.0
    };
    let hz = f64::from(rate) / (index as f64 + offset);
    Some(Pitch {
        hz,
        midi: 69.0 + 12.0 * (hz / 440.0).log2(),
        periodicity: (1.0 - b).clamp(0.0, 1.0),
    })
}
