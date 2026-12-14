//! Original ROVE scale-template heuristic, not a trained key model.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Major,
    Minor,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Key {
    /// C = 0, C sharp = 1, ... B = 11.
    pub tonic: u8,
    pub mode: Mode,
    pub score: f64,
    pub margin: f64,
}

const MAJOR: [f64; 12] = [
    1.0, 0.0, 0.35, 0.0, 0.75, 0.4, 0.0, 0.8, 0.0, 0.35, 0.0, 0.3,
];
const MINOR: [f64; 12] = [
    1.0, 0.0, 0.35, 0.75, 0.0, 0.4, 0.0, 0.8, 0.35, 0.0, 0.3, 0.0,
];

pub fn estimate(chroma: &[f64; 12]) -> Option<Key> {
    if chroma.iter().any(|v| !v.is_finite() || *v < 0.0) {
        return None;
    }
    let sum = chroma.iter().sum::<f64>();
    if !sum.is_finite() || sum <= 0.0 {
        return None;
    }
    let normalized = chroma.map(|v| v / sum);
    // A single note or triad does not establish a key.
    if normalized.iter().filter(|&&v| v >= 0.035).count() < 4 {
        return None;
    }
    let mean = 1.0 / 12.0;
    let norm = normalized
        .iter()
        .map(|v| (v - mean).powi(2))
        .sum::<f64>()
        .sqrt();
    if norm < 0.06 {
        return None;
    }
    let mut best = None;
    let mut second = -1.0_f64;
    for (mode, template) in [(Mode::Major, MAJOR), (Mode::Minor, MINOR)] {
        let avg = template.iter().sum::<f64>() / 12.0;
        let template_norm = template
            .iter()
            .map(|v| (v - avg).powi(2))
            .sum::<f64>()
            .sqrt();
        for tonic in 0..12 {
            let score = normalized
                .iter()
                .cycle()
                .skip(tonic)
                .zip(template)
                .map(|(value, weight)| (value - mean) * (weight - avg))
                .sum::<f64>()
                / (norm * template_norm);
            let candidate = Key {
                tonic: tonic as u8,
                mode,
                score,
                margin: 0.0,
            };
            if best.is_none_or(|b: Key| score > b.score) {
                if let Some(b) = best {
                    second = second.max(b.score);
                }
                best = Some(candidate);
            } else {
                second = second.max(score);
            }
        }
    }
    let mut best = best?;
    best.margin = best.score - second;
    (best.score >= 0.65 && best.margin >= 0.08).then_some(best)
}
