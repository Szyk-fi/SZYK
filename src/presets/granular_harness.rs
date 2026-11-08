//! Test harness for the effect banks that process an input (Clouds, Beads). Each preset is loaded into a fresh app and
//! three inputs are played through the real audio processor: a plucked riff, two noise bursts and a sustained chord. Each
//! runs IN_S seconds with the input on, then TAIL_S seconds with it off, so tails and modulation are measured, not only the
//! level. `PRESET_BANK_FILE=path.json` tests a candidate bank without recompiling; `PRESET_DUMP=path` writes one line per preset.
use super::bank::{Bank, GPreset};
use super::features::{self, Features, Limits, Sample};
use crate::app::Param;

pub const SR: f32 = 48_000.0;
pub const BLOCK: usize = 480;
pub const IN_S: usize = 4;
pub const TAIL_S: usize = 6;
pub const NAMES: [&str; 3] = ["pluck", "burst", "chord"];

pub fn held() -> usize {
    IN_S * SR as usize
}
pub fn total() -> usize {
    (IN_S + TAIL_S) * SR as usize
}

/// The three test inputs, each IN_S seconds long.
pub fn inputs() -> [Vec<f32>; 3] {
    let n = held();
    let tau = std::f32::consts::TAU;
    let mut pluck = vec![0.0f32; n];
    for (k, f) in [220.0f32, 277.2, 329.6, 220.0].iter().enumerate() {
        for i in 0..(SR as usize) {
            let t = i as f32 / SR;
            let env = (1.0 - (-t * 300.0).exp()) * (-t * 5.0).exp();
            let s = 0.5 * (tau * f * t).sin() + 0.25 * (tau * 2.0 * f * t).sin() + 0.12 * (tau * 3.0 * f * t).sin();
            pluck[k * SR as usize + i] += 0.6 * env * s;
        }
    }
    let mut burst = vec![0.0f32; n];
    let mut r = 12345u32;
    for (start, len) in [(0.3f32, 0.15f32), (2.0, 0.1)] {
        for i in 0..(len * SR) as usize {
            r = r.wrapping_mul(1664525).wrapping_add(1013904223);
            let w = ((r >> 8) as f32 / 8_388_608.0) - 1.0;
            let fade = (i as f32 / 200.0).min(1.0).min((len * SR - i as f32) / 200.0);
            burst[(start * SR) as usize + i] = 0.5 * w * fade.max(0.0);
        }
    }
    let mut chord = vec![0.0f32; n];
    for i in 0..n {
        let t = i as f32 / SR;
        let fade = (t / 0.02).min(1.0).min((IN_S as f32 - t) / 0.02).max(0.0);
        chord[i] = fade * 0.2 * ((tau * 220.0 * t).sin() + (tau * 277.2 * t).sin() + (tau * 329.6 * t).sin());
    }
    [pluck, burst, chord]
}

pub fn params_of(v: &[(String, f32)]) -> Vec<Param> {
    v.iter().map(|(l, n)| Param { label: l.clone(), value: String::new(), norm: Some(*n) }).collect()
}

/// The bank under test: `PRESET_BANK_FILE` if set, else the compiled-in one.
pub fn bank(app: &str) -> Bank {
    match std::env::var("PRESET_BANK_FILE") {
        Ok(p) => Bank::parse(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p}: {e}"))).unwrap_or_else(|e| panic!("{p}: {e}")),
        Err(_) => Bank::for_app(app).unwrap_or_else(|| panic!("assets/presets/{app}.json parses")),
    }
}

/// The preset as a full parameter vector (init under it).
pub fn full(b: &Bank, p: &GPreset) -> Vec<(String, f32)> {
    b.init.iter().map(|(l, v)| (l.clone(), p.values.iter().find(|(k, _)| k == l).map_or(*v, |(_, x)| *x))).chain(p.values.iter().filter(|(k, _)| !b.init.iter().any(|(l, _)| l == k)).cloned()).collect()
}

pub fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}
fn peak(x: &[f32]) -> f32 {
    x.iter().fold(0.0f32, |m, v| m.max(v.abs()))
}

/// What one preset measured as, per input.
pub struct M {
    pub f: [Features; 3],
    pub dry: [Features; 3],
    /// Peak 0.5..2.5 s after the input stops, relative to the held peak.
    pub tail: [f32; 3],
    /// RMS of (output - input) relative to the input's RMS over the held part: how much the effect changed the sound.
    pub diff: [f32; 3],
    /// Onsets counted in the first IN_S seconds of the burst render.
    pub onsets_burst: f32,
    pub outs: [Vec<f32>; 3],
}

/// Renders one preset through the app's own `render(full parameter vector, input) -> mono` and measures it.
pub fn measure(ins: &[Vec<f32>; 3], dry: &[Features; 3], mut render: impl FnMut(&[(String, f32)], &[f32]) -> Vec<f32>, params: &[(String, f32)], same_for_all: bool) -> M {
    let h = held();
    let first = render(params, &ins[0]);
    let outs: [Vec<f32>; 3] = if same_for_all { [first.clone(), first.clone(), first] } else { [first, render(params, &ins[1]), render(params, &ins[2])] };
    let f: [Features; 3] = std::array::from_fn(|i| features::analyse(&outs[i][..h], SR));
    let tail: [f32; 3] = std::array::from_fn(|i| {
        let a = h + (0.5 * SR) as usize;
        peak(&outs[i][a..h + (2.5 * SR) as usize]) / peak(&outs[i][..h]).max(1e-6)
    });
    let diff: [f32; 3] = std::array::from_fn(|i| {
        let d: f32 = (0..h).map(|k| (outs[i][k] - ins[i][k]).powi(2)).sum::<f32>() / h as f32;
        d.sqrt() / rms(&ins[i]).max(1e-6)
    });
    let onsets_burst = f[1].onsets * IN_S as f32;
    M { f, dry: *dry, tail, diff, onsets_burst, outs }
}

pub struct Rules<'a> {
    /// Peak band over the held part of the pluck and chord renders.
    pub limits: Limits,
    /// Minimum mean audio distance (over the three inputs) between two presets of one category.
    pub min_audio: f32,
    pub rule: &'a dyn Fn(&str, &M) -> Option<String>,
    /// Categories measured without an input (a synth voice): one render serves all three.
    pub no_input: &'a dyn Fn(&str) -> bool,
}

/// Every violation of the bank; empty means it passes. `render(app_params, input)` plays an input through a fresh app.
pub fn run(b: &Bank, rules: &Rules, mut render: impl FnMut(&str, &[(String, f32)], &[f32]) -> Vec<f32>) -> Vec<String> {
    let ins = inputs();
    let dry: [Features; 3] = std::array::from_fn(|i| features::analyse(&ins[i], SR));
    let mut samples = Vec::new();
    let mut params = Vec::new();
    let mut ms: Vec<M> = Vec::new();
    let mut extra = Vec::new();
    let mut dump = String::new();
    for p in &b.presets {
        let pv = full(b, p);
        let m = measure(&ins, &dry, |pv, input| render(&p.category, pv, input), &pv, (rules.no_input)(&p.category));
        for i in [0usize, 2] {
            if (rules.no_input)(&p.category) && i == 2 {
                continue;
            }
            let pk = m.f[i].peak;
            if pk < rules.limits.peak_lo || pk > rules.limits.peak_hi {
                extra.push(format!("{}: peak {pk:.3} on the {} outside {:.2}..{:.2}", p.name, NAMES[i], rules.limits.peak_lo, rules.limits.peak_hi));
            }
        }
        if !(rules.no_input)(&p.category) {
            if m.f[1].peak < 0.03 {
                extra.push(format!("{}: the noise burst is nearly lost (peak {:.3})", p.name, m.f[1].peak));
            }
            for i in 1..3 {
                let end = m.outs[i].len() - (0.15 * SR) as usize;
                let tp = peak(&m.outs[i][end..]);
                if tp > rules.limits.release_ratio * m.f[i].peak.max(1e-6) {
                    extra.push(format!("{}: still sounding {} s after the {} stops ({:.3} vs {:.3})", p.name, TAIL_S, NAMES[i], tp, m.f[i].peak));
                }
            }
        }
        if let Some(msg) = (rules.rule)(&p.category, &m) {
            extra.push(format!("{} [{}]: {msg}", p.name, p.category));
        }
        dump += &format!(
            "{:24} {:16} pk {:.2}/{:.2}/{:.2} cen {:5.0}/{:5.0}/{:5.0} flat {:.2}/{:.2}/{:.2} on {:.1}/{:.1}/{:.1} tail {:.2}/{:.2}/{:.2} diff {:.2}/{:.2}/{:.2}\n",
            p.name, p.category, m.f[0].peak, m.f[1].peak, m.f[2].peak, m.f[0].centroid, m.f[1].centroid, m.f[2].centroid, m.f[0].flatness, m.f[1].flatness, m.f[2].flatness, m.f[0].onsets, m.f[1].onsets, m.f[2].onsets, m.tail[0], m.tail[1], m.tail[2], m.diff[0], m.diff[1], m.diff[2]
        );
        samples.push(Sample { name: p.name.clone(), category: p.category.clone(), mono: m.outs[0].clone(), held: held() });
        params.push(pv);
        ms.push(m);
    }
    if let Ok(path) = std::env::var("PRESET_DUMP") {
        let _ = std::fs::write(path, &dump);
    }
    // the shared checks: non-finite output, the release of the first input, parameter distance (audio distance is ours, below)
    let lim = Limits { peak_lo: 0.0, peak_hi: 10.0, min_audio: 0.0, ..rules.limits };
    let mut v = features::violations(&samples, &params, SR, &lim, &|_, _, _| None);
    v.extend(extra);
    for i in 0..ms.len() {
        for j in i + 1..ms.len() {
            if b.presets[i].category != b.presets[j].category {
                continue;
            }
            let k = if (rules.no_input)(&b.presets[i].category) { 1 } else { 3 };
            let d: f32 = (0..k).map(|n| features::audio_distance(&ms[i].f[n], &ms[j].f[n])).sum::<f32>() / k as f32;
            if d < rules.min_audio {
                v.push(format!("{} and {} ({}): mean audio distance {d:.3} over {} inputs < {}", b.presets[i].name, b.presets[j].name, b.presets[i].category, k, rules.min_audio));
            }
        }
    }
    v
}
