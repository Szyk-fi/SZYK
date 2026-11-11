//! The acceptance harness every preset bank passes (docs/PRESETS.md): audio features of a rendered sound, the two
//! distances (parameters and audio) that reject near-duplicates, and the generic checks. An app's own test renders each
//! preset through its real audio processor (a note held, then released) and hands the mono result to `violations`.
//!
//! None of this replaces listening; it finds presets that are silent, clipped, stuck, or the same sound twice.

/// What is measured of one rendered sound.
#[derive(Clone, Copy, Debug, Default)]
pub struct Features {
    pub peak: f32,
    pub rms: f32,
    /// Hz, magnitude-weighted over the held part.
    pub centroid: f32,
    /// 0 (a pure tone) .. 1 (white noise).
    pub flatness: f32,
    /// Share of the held part's energy below 250 Hz.
    pub low_ratio: f32,
    /// ms until the envelope first reaches 90% of its maximum.
    pub attack_ms: f32,
    /// ms from the envelope maximum until it falls below 25% of it (the window's length if it never does).
    pub decay_ms: f32,
    /// Onsets per second of the held part (a rhythmic or arpeggiated preset has several).
    pub onsets: f32,
    /// Fraction of 25 ms frames of the held part above -50 dB.
    pub activity: f32,
}

/// A rendered preset: `mono` is the note held for `held` samples, then released.
#[derive(Clone)]
pub struct Sample {
    pub name: String,
    pub category: String,
    pub mono: Vec<f32>,
    pub held: usize,
}

fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * std::f32::consts::PI / len as f32;
        let (wr, wi) = (ang.cos(), ang.sin());
        for s in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (a, b) = (s + k, s + k + len / 2);
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let nr = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = nr;
            }
        }
        len <<= 1;
    }
}

/// Features of a mono signal.
pub fn analyse(x: &[f32], sr: f32) -> Features {
    if x.is_empty() || x.iter().any(|v| !v.is_finite()) {
        return Features::default();
    }
    let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let rms = (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
    // Envelope in 5 ms hops (peak of each hop).
    let hop = ((sr * 0.005) as usize).max(1);
    let env: Vec<f32> = x.chunks(hop).map(|c| c.iter().fold(0.0f32, |m, v| m.max(v.abs()))).collect();
    let emax = env.iter().cloned().fold(0.0f32, f32::max);
    let hop_ms = 1000.0 * hop as f32 / sr;
    let (mut attack_ms, mut decay_ms) = (0.0, env.len() as f32 * hop_ms);
    if emax > 0.0 {
        let a = env.iter().position(|&e| e >= 0.9 * emax).unwrap_or(0);
        attack_ms = a as f32 * hop_ms;
        let top = env.iter().position(|&e| e >= emax).unwrap_or(a);
        if let Some(d) = env[top..].iter().position(|&e| e < 0.25 * emax) {
            decay_ms = d as f32 * hop_ms;
        } else {
            decay_ms = (env.len() - top) as f32 * hop_ms;
        }
    }
    // Onsets: the envelope climbing 6 dB or more above a smoothed floor after being low.
    let mut onsets = 0usize;
    let mut floor = 0.0f32;
    let mut armed = true;
    for &e in &env {
        if armed && e > 2.0 * floor + 0.02 * emax.max(1e-6) && e > 0.05 * emax {
            onsets += 1;
            armed = false;
        }
        if e < 0.5 * floor.max(0.02 * emax) {
            armed = true;
        }
        floor = floor * 0.9 + e * 0.1;
    }
    let frame = ((sr * 0.025) as usize).max(1);
    let frames: Vec<&[f32]> = x.chunks(frame).collect();
    let active = frames.iter().filter(|c| (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt() > 0.00316).count();
    // Spectrum: average magnitude over 2048-point Hann frames.
    let n = 2048usize;
    let mut mag = vec![0.0f32; n / 2];
    let mut count = 0;
    let mut i = 0;
    while i + n <= x.len() {
        let mut re: Vec<f32> = (0..n).map(|k| x[i + k] * (0.5 - 0.5 * (2.0 * std::f32::consts::PI * k as f32 / n as f32).cos())).collect();
        let mut im = vec![0.0f32; n];
        fft(&mut re, &mut im);
        for k in 0..n / 2 {
            mag[k] += (re[k] * re[k] + im[k] * im[k]).sqrt();
        }
        count += 1;
        i += n / 2;
    }
    let (mut centroid, mut flatness, mut low_ratio) = (0.0, 0.0, 0.0);
    if count > 0 {
        let bin = sr / n as f32;
        let tot: f32 = mag.iter().skip(1).sum();
        if tot > 0.0 {
            centroid = mag.iter().enumerate().skip(1).map(|(k, m)| k as f32 * bin * m).sum::<f32>() / tot;
            let lg: f32 = mag.iter().skip(1).map(|m| (m / count as f32 + 1e-9).ln()).sum::<f32>() / (n / 2 - 1) as f32;
            flatness = lg.exp() / (tot / count as f32 / (n / 2 - 1) as f32 + 1e-9);
            let e_tot: f32 = mag.iter().skip(1).map(|m| m * m).sum();
            let e_low: f32 = mag.iter().enumerate().skip(1).filter(|(k, _)| (*k as f32) * bin < 250.0).map(|(_, m)| m * m).sum();
            low_ratio = if e_tot > 0.0 { e_low / e_tot } else { 0.0 };
        }
    }
    Features {
        peak,
        rms,
        centroid,
        flatness: flatness.clamp(0.0, 1.0),
        low_ratio,
        attack_ms,
        decay_ms,
        onsets: onsets as f32 / (x.len() as f32 / sr).max(0.1),
        activity: active as f32 / frames.len().max(1) as f32,
    }
}

/// A point for the audio-distance test: log-scaled so a doubling of the centroid or of the attack counts the same.
pub fn vector(f: &Features) -> [f32; 7] {
    [
        (f.centroid.max(40.0)).log2() / 4.0,
        f.flatness * 2.0,
        f.low_ratio * 2.0,
        (f.attack_ms + 5.0).log2() / 3.0,
        (f.decay_ms + 5.0).log2() / 3.0,
        (f.onsets + 0.25).log2() / 2.0,
        (f.rms.max(1e-4)).log2() / 3.0,
    ]
}

pub fn audio_distance(a: &Features, b: &Features) -> f32 {
    let (va, vb) = (vector(a), vector(b));
    va.iter().zip(vb.iter()).map(|(x, y)| (x - y) * (x - y)).sum::<f32>().sqrt()
}

/// Normalised distance between two parameter sets (positions 0..1): root of the mean square difference over the union
/// of their labels; a label one of them lacks counts as the middle (0.5).
pub fn param_distance(a: &[(String, f32)], b: &[(String, f32)]) -> f32 {
    let mut labels: Vec<&str> = a.iter().chain(b.iter()).map(|(l, _)| l.as_str()).collect();
    labels.sort();
    labels.dedup();
    if labels.is_empty() {
        return 0.0;
    }
    let get = |s: &[(String, f32)], l: &str| s.iter().find(|(k, _)| k == l).map_or(0.5, |(_, v)| *v);
    (labels.iter().map(|l| (get(a, l) - get(b, l)).powi(2)).sum::<f32>() / labels.len() as f32).sqrt()
}

/// A tab-separated listening aid for a bank (`PRESET_REPORT=<file>` in the preset tests): per preset the held peak, RMS,
/// spectral centroid, attack and decay, and the nearest other preset of the whole bank by audio distance.
pub fn report(samples: &[Sample], sr: f32) -> String {
    let fs: Vec<Features> = samples.iter().map(|s| analyse(&s.mono[..s.held.min(s.mono.len())], sr)).collect();
    let mut out = String::from("name\tcategory\tpeak\trms\tcentroid_hz\tattack_ms\tdecay_ms\tnearest\tdistance\n");
    for (i, f) in fs.iter().enumerate() {
        let (mut best, mut bd) = (0usize, f32::MAX);
        for (j, g) in fs.iter().enumerate() {
            let d = audio_distance(f, g);
            if j != i && d < bd {
                best = j;
                bd = d;
            }
        }
        out += &format!("{}\t{}\t{:.3}\t{:.3}\t{:.0}\t{:.0}\t{:.0}\t{}\t{:.3}\n", samples[i].name, samples[i].category, f.peak, f.rms, f.centroid, f.attack_ms, f.decay_ms, samples.get(best).map_or("", |s| s.name.as_str()), bd);
    }
    out
}

/// What a bank must satisfy.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub peak_lo: f32,
    pub peak_hi: f32,
    /// Peak of the last 150 ms of the release, relative to the held part's peak (silence after release).
    pub release_ratio: f32,
    /// Minimum parameter distance between any two presets.
    pub min_param: f32,
    /// Minimum audio distance between any two presets of one category (different categories may sound alike).
    pub min_audio: f32,
}

impl Limits {
    pub const SYNTH: Limits = Limits { peak_lo: 0.25, peak_hi: 0.9, release_ratio: 0.1, min_param: 0.02, min_audio: 0.08 };
}

/// Every violation found: empty means the bank passes.
pub fn violations(samples: &[Sample], params: &[Vec<(String, f32)>], sr: f32, lim: &Limits, category_rule: &dyn Fn(&str, &Features, &Features) -> Option<String>) -> Vec<String> {
    let mut out = Vec::new();
    let mut held_f: Vec<Features> = Vec::new();
    for s in samples {
        let held = &s.mono[..s.held.min(s.mono.len())];
        let tail = &s.mono[s.held.min(s.mono.len())..];
        if s.mono.iter().any(|v| !v.is_finite()) {
            out.push(format!("{}: non-finite output", s.name));
        }
        let f = analyse(held, sr);
        if f.peak < lim.peak_lo || f.peak > lim.peak_hi {
            out.push(format!("{}: peak {:.3} outside {:.2}..{:.2}", s.name, f.peak, lim.peak_lo, lim.peak_hi));
        }
        let end = tail.len().saturating_sub((sr * 0.15) as usize);
        let tail_peak = tail[end..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        if f.peak > 0.0 && tail_peak > lim.release_ratio * f.peak {
            out.push(format!("{}: still sounding after release ({:.3} vs {:.3})", s.name, tail_peak, f.peak));
        }
        let ft = analyse(tail, sr);
        if let Some(m) = category_rule(&s.category, &f, &ft) {
            out.push(format!("{} [{}]: {m}", s.name, s.category));
        }
        held_f.push(f);
    }
    for i in 0..samples.len() {
        for j in i + 1..samples.len() {
            if let (Some(a), Some(b)) = (params.get(i), params.get(j)) {
                let d = param_distance(a, b);
                if d < lim.min_param {
                    out.push(format!("{} and {}: parameter distance {d:.3} < {}", samples[i].name, samples[j].name, lim.min_param));
                }
            }
            if samples[i].category == samples[j].category {
                let d = audio_distance(&held_f[i], &held_f[j]);
                if d < lim.min_audio {
                    out.push(format!("{} and {} ({}): audio distance {d:.3} < {}", samples[i].name, samples[j].name, samples[i].category, lim.min_audio));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    const SR: f32 = 48_000.0;
    fn sine(f: f32, n: usize, a: f32) -> Vec<f32> {
        (0..n).map(|i| a * (2.0 * std::f32::consts::PI * f * i as f32 / SR).sin()).collect()
    }
    fn noise(n: usize, a: f32) -> Vec<f32> {
        let mut r = super::super::Rng(7);
        (0..n).map(|_| a * (r.unit() * 2.0 - 1.0)).collect()
    }
    #[test]
    fn a_sine_has_its_frequency_as_centroid_and_is_not_flat() {
        let f = analyse(&sine(1000.0, 48_000, 0.5), SR);
        assert!((f.centroid - 1000.0).abs() < 60.0, "centroid {}", f.centroid);
        assert!(f.flatness < 0.1, "flatness {}", f.flatness);
        assert!((f.peak - 0.5).abs() < 0.01);
        assert!(f.low_ratio < 0.05);
    }
    #[test]
    fn noise_is_flat_and_a_low_sine_is_low() {
        assert!(analyse(&noise(48_000, 0.5), SR).flatness > 0.5);
        assert!(analyse(&sine(80.0, 48_000, 0.5), SR).low_ratio > 0.9);
    }
    #[test]
    fn attack_and_decay_are_measured() {
        let mut x = sine(440.0, 48_000, 1.0);
        for (i, v) in x.iter_mut().enumerate() {
            let t = i as f32 / SR;
            *v *= if t < 0.2 { t / 0.2 } else { (-(t - 0.2) * 6.0).exp() };
        }
        let f = analyse(&x, SR);
        assert!(f.attack_ms > 100.0 && f.attack_ms < 260.0, "attack {}", f.attack_ms);
        assert!(f.decay_ms > 100.0 && f.decay_ms < 600.0, "decay {}", f.decay_ms);
    }
    #[test]
    fn onsets_are_counted() {
        let mut x = vec![0.0; 48_000];
        for k in 0..4 {
            let s = sine(300.0, 4_000, 0.8);
            for (i, v) in s.iter().enumerate() {
                x[k * 12_000 + i] = *v * (1.0 - i as f32 / 4_000.0);
            }
        }
        let f = analyse(&x, SR);
        assert!(f.onsets >= 3.0 && f.onsets <= 5.0, "onsets {}", f.onsets);
    }
    #[test]
    fn silent_clipped_and_stuck_sounds_are_caught_and_duplicates_too() {
        let held = 24_000;
        let mk = |name: &str, a: f32, stuck: bool, f: f32| {
            let mut m = sine(f, held, a);
            let rel = sine(f, 24_000, if stuck { a } else { 0.0 });
            m.extend(rel);
            Sample { name: name.into(), category: "Bass".into(), mono: m, held }
        };
        let s = vec![mk("good", 0.5, false, 200.0), mk("quiet", 0.05, false, 330.0), mk("loud", 0.99, false, 500.0), mk("stuck", 0.5, true, 800.0), mk("twin", 0.5, false, 200.0)];
        let p = vec![vec![("a".to_string(), 0.1)], vec![("a".to_string(), 0.2)], vec![("a".to_string(), 0.3)], vec![("a".to_string(), 0.4)], vec![("a".to_string(), 0.1)]];
        let v = violations(&s, &p, SR, &Limits::SYNTH, &|_, _, _| None);
        let all = v.join("\n");
        assert!(all.contains("quiet: peak"), "{all}");
        assert!(all.contains("loud: peak"), "{all}");
        assert!(all.contains("stuck: still sounding"), "{all}");
        assert!(all.contains("parameter distance"), "{all}");
        assert!(all.contains("audio distance"), "{all}");
        assert!(!all.contains("good: peak"), "{all}");
    }
    #[test]
    fn parameter_distance_is_zero_for_equal_sets_and_one_for_opposites() {
        let a = vec![("x".to_string(), 0.0), ("y".to_string(), 0.0)];
        let b = vec![("x".to_string(), 1.0), ("y".to_string(), 1.0)];
        assert_eq!(param_distance(&a, &a), 0.0);
        assert!((param_distance(&a, &b) - 1.0).abs() < 1e-6);
    }
}
