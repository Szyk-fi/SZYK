//! Constant-tempo grid from an onset-strength envelope: autocorrelation
//! finds the beat period roughly, phase coherence over the whole track at
//! candidate periods 0.01 BPM apart pins it down (over a few minutes that is far
//! finer than one analysis hop), and the kick band picks which beat of
//! four is the downbeat.
use super::Grid;

const MIN_BPM: f64 = 60.0;
const MAX_BPM: f64 = 200.0;
/// Most dance music sits near here; the prior breaks half/double ties the
/// way DJ software conventionally does (a 70 BPM half-time feel reads 140).
const PRIOR_BPM: f64 = 125.0;
const PRIOR_OCTAVES: f64 = 0.7;
const FINE_STEP: f64 = 0.01;
const FINE_SPAN: f64 = 2.0;

fn prior(bpm: f64) -> f64 {
    let octaves = (bpm / PRIOR_BPM).log2() / PRIOR_OCTAVES;
    (-0.5 * octaves * octaves).exp()
}

/// The envelope with its local mean removed and negatives clipped: steady
/// sustained energy is not a beat.
fn whiten(flux: &[f64]) -> Vec<f64> {
    let half = 8usize;
    let mut sum = 0.0;
    let mut out = Vec::with_capacity(flux.len());
    let mut prefix = Vec::with_capacity(flux.len() + 1);
    prefix.push(0.0);
    for &f in flux {
        sum += f;
        prefix.push(sum);
    }
    for i in 0..flux.len() {
        let (a, b) = (i.saturating_sub(half), (i + half + 1).min(flux.len()));
        let mean = (prefix[b] - prefix[a]) / (b - a) as f64;
        out.push((flux[i] - mean).max(0.0));
    }
    out
}

fn autocorrelation(env: &[f64], lag: usize) -> f64 {
    env.iter()
        .zip(&env[lag.min(env.len())..])
        .map(|(a, b)| a * b)
        .sum()
}

/// Phase coherence of the envelope at `period` hops: each onset is a
/// unit vector at its phase within the beat, weighted by its strength.
/// Returns the sums at the beat (first harmonic) and at half a beat
/// (second), so off-beat hats, which cancel the first, add to the second.
/// Exact at any period, unlike folding into buckets.
fn coherence(env: &[f64], period: f64) -> ([f64; 2], [f64; 2]) {
    let step = core::f64::consts::TAU / period;
    let (c1, s1) = (step.cos(), step.sin());
    let (mut re, mut im) = (1.0f64, 0.0f64);
    let (mut z1, mut z2) = ([0.0; 2], [0.0; 2]);
    for &e in env {
        if e > 0.0 {
            z1[0] += e * re;
            z1[1] += e * im;
            // Doubling the angle: (re + i im)^2.
            z2[0] += e * (re * re - im * im);
            z2[1] += e * 2.0 * re * im;
        }
        (re, im) = (re * c1 - im * s1, re * s1 + im * c1);
    }
    (z1, z2)
}

fn length(z: [f64; 2]) -> f64 {
    z[0].hypot(z[1])
}

/// Where in the beat (0..1) the onsets gather.
fn phase(z: [f64; 2]) -> f64 {
    (z[1].atan2(z[0]) / core::f64::consts::TAU).rem_euclid(1.0)
}

pub(super) fn grid(flux: &[f64], kick: &[f64], hop: f64, offset: f64) -> Option<Grid> {
    // Fewer than about 8 s of audio holds too few beats to call a tempo.
    if flux.len() < (8.0 / hop) as usize {
        return None;
    }
    let env = whiten(flux);
    let lag_of = |bpm: f64| 60.0 / (bpm * hop);
    let (lo, hi) = (
        lag_of(MAX_BPM).floor() as usize,
        lag_of(MIN_BPM).ceil() as usize,
    );
    let zero = autocorrelation(&env, 0);
    if zero <= 0.0 {
        return None;
    }
    let mut coarse = None;
    let mut best = 0.0;
    for lag in lo.max(2)..=hi {
        // A true beat period also correlates at two and four beats.
        let score = autocorrelation(&env, lag)
            + 0.5 * autocorrelation(&env, 2 * lag)
            + 0.25 * autocorrelation(&env, 4 * lag);
        let weighted = score * prior(60.0 / (lag as f64 * hop));
        if weighted > best {
            best = weighted;
            coarse = Some(60.0 / (lag as f64 * hop));
        }
    }
    let coarse = coarse?;
    let total: f64 = env.iter().sum();
    let score = |bpm: f64| {
        let (z1, z2) = coherence(&env, lag_of(bpm));
        (length(z1) + length(z2)) / (2.0 * total)
    };
    let mut fine = (0.0, coarse);
    let steps = (2.0 * FINE_SPAN / FINE_STEP) as i64;
    for s in 0..=steps {
        let bpm = coarse - FINE_SPAN + s as f64 * FINE_STEP;
        if !(MIN_BPM..=MAX_BPM).contains(&bpm) {
            continue;
        }
        let strength = score(bpm);
        if strength > fine.0 {
            fine = (strength, bpm);
        }
    }
    let (strength, mut bpm) = fine;
    // Produced music is almost always at a whole BPM: prefer it when it
    // lines up nearly as well as the best fractional candidate.
    let whole = bpm.round();
    if (whole - bpm).abs() < 0.05 && score(whole) >= strength * 0.98 {
        bpm = whole;
    }
    // Beat lines sit on the kicks, not the off-beat hats that often carry
    // more broadband flux; fall back to everything when there is no kick.
    let kick_env = whiten(kick);
    let (k1, _) = coherence(&kick_env, lag_of(bpm));
    let kick_total: f64 = kick_env.iter().sum();
    let (onsets, rough) = if kick_total > 0.0 && length(k1) / kick_total > 0.15 {
        (&kick_env, phase(k1))
    } else {
        (&env, phase(coherence(&env, lag_of(bpm)).0))
    };
    let at = peak_phase(onsets, lag_of(bpm), rough);
    // Onsets at random times give a coherence near 1/sqrt(count), a few
    // percent; a beat track's sit at 0.2 and up.
    let confidence = ((strength - 0.1) / 0.3).clamp(0.0, 1.0);
    // A held pad's partials beat against each other and the hop, which
    // gives a weak, regular pattern; real beats line up far better and
    // rise far above the noise floor of the envelope.
    let mut sorted = env.clone();
    sorted.sort_by(f64::total_cmp);
    let loud = sorted[sorted.len() * 99 / 100];
    if strength < 0.15 || loud < 5.0 {
        return None;
    }
    let period = 60.0 / bpm;
    let first = at * period + offset;
    Some(Grid {
        bpm,
        anchor: downbeat(kick, hop, offset, first, period),
        confidence,
    })
}

/// The circular mean lands a little late, pulled by each onset's decay;
/// the grid line belongs on the envelope's peak. Comb the envelope (read
/// between hops) at offsets within three hops of the rough phase and take
/// the best, in phase units 0..1.
fn peak_phase(env: &[f64], period: f64, rough: f64) -> f64 {
    let read = |x: f64| {
        let i = x.floor();
        let t = x - i;
        let at = |j: f64| env.get(j as usize).copied().unwrap_or(0.0);
        if i < 0.0 {
            0.0
        } else {
            at(i) * (1.0 - t) + at(i + 1.0) * t
        }
    };
    let beats = (env.len() as f64 / period) as usize;
    let mut best = (f64::MIN, rough);
    for step in -30..=30 {
        let start = rough * period + f64::from(step) * 0.1;
        let sum: f64 = (0..beats).map(|k| read(start + k as f64 * period)).sum();
        if sum > best.0 {
            best = (sum, start / period);
        }
    }
    best.1.rem_euclid(1.0)
}

/// Which beat of four carries the most kick-band onset energy: the bar
/// line. Returns its first time at or after zero.
pub(super) fn downbeat(kick: &[f64], hop: f64, offset: f64, first: f64, period: f64) -> f64 {
    let mut sums = [0.0f64; 4];
    let mut t = first;
    let mut k = 0usize;
    let duration = kick.len() as f64 * hop;
    while t < duration {
        let at = ((t - offset) / hop).round().max(0.0) as usize;
        // Take the strongest hop within +-1 of the grid line.
        let peak = (at.saturating_sub(1)..=(at + 1).min(kick.len() - 1))
            .map(|i| kick[i])
            .fold(0.0, f64::max);
        sums[k % 4] += peak;
        t += period;
        k += 1;
    }
    let (best, _) = sums
        .iter()
        .enumerate()
        .fold((0, f64::MIN), |b, (i, &v)| if v > b.1 { (i, v) } else { b });
    (first + best as f64 * period).rem_euclid(4.0 * period)
}
