//! The sound pads: four banks of eight (JINGLES, STINGERS, FX, BEDS). Every sound is synthesised here (so the app has
//! a full set with an empty card), and a file named `A1.wav` ... `D8.wav` in `sd/podcast/pads/` replaces its pad.
//! A pad plays one-shot, loops (a bed), plays while held, or toggles; a stopped pad fades out in 8 ms.

use std::f32::consts::TAU;
use std::path::Path;

pub const BANKS: usize = 4;
pub const PER_BANK: usize = 8;
pub const N_PADS: usize = BANKS * PER_BANK;
pub const RATE: f32 = 48_000.0;
pub const BANK_NAMES: [&str; BANKS] = ["JINGLES", "STINGERS", "FX", "BEDS"];
pub const MODE_NAMES: [&str; 4] = ["ONE SHOT", "LOOP", "HOLD", "TOGGLE"];
pub const M_ONE: u8 = 0;
pub const M_LOOP: u8 = 1;
pub const M_HOLD: u8 = 2;
pub const M_TOGGLE: u8 = 3;

const NAMES: [[&str; PER_BANK]; BANKS] = [
    ["CHIME UP", "BRIGHT", "WARM", "FALL", "SPARKLE", "SOFT", "TRIPLE", "OPEN"],
    ["RISE", "SINK", "DROP", "HIT", "STAB", "RISER", "IMPACT", "PLUCK"],
    ["DING", "BUZZER", "APPLAUSE", "WHOOSH", "TICKS", "SIREN", "POP", "SWEEP"],
    ["CALM", "WARM", "DRIVE", "LIGHT", "DEEP", "GLOW", "TENSE", "OPEN"],
];

pub fn pad_name(i: usize) -> &'static str {
    NAMES[(i / PER_BANK).min(BANKS - 1)][i % PER_BANK]
}

pub fn pad_file(i: usize) -> String {
    format!("{}{}.wav", (b'A' + (i / PER_BANK) as u8) as char, i % PER_BANK + 1)
}

pub fn default_mode(i: usize) -> u8 {
    if i / PER_BANK == 3 {
        M_LOOP
    } else {
        M_ONE
    }
}

pub struct Bank {
    pub samples: Vec<Vec<f32>>,
    pub user: [bool; N_PADS],
}

struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        ((self.0 >> 8) as f32 / 8_388_608.0) - 1.0
    }
}

fn n_of(secs: f32) -> usize {
    (secs * RATE) as usize
}

fn midi(n: f32) -> f32 {
    440.0 * 2f32.powf((n - 69.0) / 12.0)
}

fn level(v: &mut [f32], peak: f32) {
    let m = v.iter().fold(0.0f32, |a, b| a.max(b.abs())).max(1e-6);
    for x in v.iter_mut() {
        *x *= peak / m;
    }
}

fn chimes(notes: &[f32], gap: f32, tail: f32) -> Vec<f32> {
    let mut v = vec![0.0; n_of(gap * notes.len() as f32 + tail)];
    for (k, n) in notes.iter().enumerate() {
        let f = midi(*n);
        let at = n_of(gap * k as f32);
        for i in 0..(v.len() - at).min(n_of(tail)) {
            let t = i as f32 / RATE;
            let e = (-t * 4.5).exp() * (1.0 - (-t * 600.0).exp());
            v[at + i] += ((TAU * f * t).sin() + 0.35 * (TAU * 2.0 * f * t).sin() + 0.12 * (TAU * 3.01 * f * t).sin()) * e;
        }
    }
    level(&mut v, 0.6);
    v
}

fn swoosh(secs: f32, up: bool, seed: u32) -> Vec<f32> {
    let mut rng = Rng(seed);
    let n = n_of(secs);
    let (mut lp, mut bp) = (0.0f32, 0.0f32);
    let mut v = vec![0.0; n];
    for (i, o) in v.iter_mut().enumerate() {
        let t = i as f32 / n as f32;
        let sweep = if up { t } else { 1.0 - t };
        let f = 0.01 + 0.35 * sweep * sweep;
        let x = rng.next();
        lp += f * (x - lp);
        bp += f * (lp - bp);
        let env = if up { t * t } else { (1.0 - t).powi(2) * (1.0 - (-t * 30.0).exp()) };
        *o = (lp - bp) * 6.0 * env;
    }
    level(&mut v, 0.6);
    v
}

fn thump(secs: f32, f0: f32, f1: f32, noise: f32) -> Vec<f32> {
    let mut rng = Rng(7);
    let n = n_of(secs);
    let mut ph = 0.0;
    let mut v = vec![0.0; n];
    for (i, o) in v.iter_mut().enumerate() {
        let t = i as f32 / RATE;
        let f = f1 + (f0 - f1) * (-t * 9.0).exp();
        ph += TAU * f / RATE;
        *o = ph.sin() * (-t * 5.0).exp() + noise * rng.next() * (-t * 40.0).exp();
    }
    level(&mut v, 0.7);
    v
}

fn stab(notes: &[f32], secs: f32) -> Vec<f32> {
    let mut v = vec![0.0; n_of(secs)];
    for n in notes {
        let f = midi(*n);
        for (i, o) in v.iter_mut().enumerate() {
            let t = i as f32 / RATE;
            let mut s = 0.0;
            for h in 1..6 {
                s += (TAU * f * h as f32 * t).sin() / h as f32;
            }
            *o += s * (-t * 7.0).exp() * (1.0 - (-t * 800.0).exp());
        }
    }
    level(&mut v, 0.55);
    v
}

fn riser(secs: f32) -> Vec<f32> {
    let n = n_of(secs);
    let mut ph = 0.0;
    let mut v = vec![0.0; n];
    for (i, o) in v.iter_mut().enumerate() {
        let t = i as f32 / n as f32;
        ph += TAU * (200.0 + 1800.0 * t * t) / RATE;
        *o = (ph.sin() + 0.4 * (ph * 2.0).sin()) * t * (1.0 - (1.0 - t) * 0.0);
    }
    level(&mut v, 0.5);
    v
}

fn applause(secs: f32) -> Vec<f32> {
    let mut rng = Rng(99);
    let n = n_of(secs);
    let mut v = vec![0.0; n];
    let mut lp = 0.0f32;
    let mut burst = 0.0f32;
    for (i, o) in v.iter_mut().enumerate() {
        if rng.next() > 0.9985 {
            burst = 1.0;
        }
        burst *= 0.9985;
        let x = rng.next();
        lp += 0.35 * (x - lp);
        let t = i as f32 / n as f32;
        let swell = (t * 12.0).min(1.0) * (1.0 - t).powf(0.7);
        *o = (x - lp) * (0.3 + burst) * swell;
    }
    level(&mut v, 0.55);
    v
}

fn buzzer(secs: f32) -> Vec<f32> {
    let n = n_of(secs);
    let mut v = vec![0.0; n];
    for (i, o) in v.iter_mut().enumerate() {
        let t = i as f32 / RATE;
        let sq = if (TAU * 140.0 * t).sin() >= 0.0 { 1.0 } else { -1.0 };
        let sq2 = if (TAU * 143.0 * t).sin() >= 0.0 { 1.0 } else { -1.0 };
        *o = (sq + sq2) * 0.5 * (1.0 - (-t * 500.0).exp()) * (1.0 - (t / secs).powi(8));
    }
    level(&mut v, 0.35);
    v
}

fn ticks(count: usize, gap: f32) -> Vec<f32> {
    let mut v = vec![0.0; n_of(gap * count as f32 + 0.1)];
    for k in 0..count {
        let at = n_of(gap * k as f32);
        for i in 0..n_of(0.03) {
            let t = i as f32 / RATE;
            v[at + i] += (TAU * 1800.0 * t).sin() * (-t * 250.0).exp();
        }
    }
    level(&mut v, 0.5);
    v
}

fn siren(secs: f32) -> Vec<f32> {
    let n = n_of(secs);
    let mut ph = 0.0;
    let mut v = vec![0.0; n];
    for (i, o) in v.iter_mut().enumerate() {
        let t = i as f32 / RATE;
        let f = 700.0 + 350.0 * (TAU * 1.5 * t).sin();
        ph += TAU * f / RATE;
        *o = ph.sin() * (1.0 - (-t * 200.0).exp()) * (1.0 - (t / secs).powi(6));
    }
    level(&mut v, 0.4);
    v
}

fn pop() -> Vec<f32> {
    let mut v = vec![0.0; n_of(0.25)];
    let mut ph = 0.0;
    for (i, o) in v.iter_mut().enumerate() {
        let t = i as f32 / RATE;
        ph += TAU * (900.0 * (-t * 40.0).exp() + 120.0) / RATE;
        *o = ph.sin() * (-t * 30.0).exp();
    }
    level(&mut v, 0.6);
    v
}

/// A pad: a chord of detuned sines on a 0.25 Hz grid so the 4 s loop closes without a seam.
fn bed(notes: &[f32], lfo_hz: f32, bright: f32) -> Vec<f32> {
    let n = n_of(4.0);
    let mut v = vec![0.0; n];
    for (k, note) in notes.iter().enumerate() {
        let f = (midi(*note) * 4.0).round() / 4.0;
        let det = if k % 2 == 0 { 0.25 } else { -0.25 };
        for (i, o) in v.iter_mut().enumerate() {
            let t = i as f32 / RATE;
            let lfo = 0.75 + 0.25 * (TAU * lfo_hz * t + k as f32).sin();
            *o += ((TAU * f * t).sin() + bright * (TAU * 2.0 * f * t).sin() * 0.5 + (TAU * (f + det) * t).sin()) * lfo;
        }
    }
    level(&mut v, 0.35);
    v
}

fn make(i: usize) -> Vec<f32> {
    match (i / PER_BANK, i % PER_BANK) {
        (0, 0) => chimes(&[72.0, 76.0, 79.0, 84.0], 0.11, 1.6),
        (0, 1) => chimes(&[74.0, 78.0, 81.0, 86.0], 0.09, 1.4),
        (0, 2) => chimes(&[60.0, 64.0, 67.0, 72.0, 76.0], 0.14, 1.8),
        (0, 3) => chimes(&[79.0, 76.0, 72.0, 67.0], 0.12, 1.6),
        (0, 4) => chimes(&[84.0, 88.0, 91.0, 96.0, 91.0, 88.0], 0.07, 1.2),
        (0, 5) => chimes(&[65.0, 69.0, 72.0, 77.0], 0.2, 2.0),
        (0, 6) => chimes(&[84.0, 79.0, 84.0], 0.16, 1.4),
        (0, _) => chimes(&[60.0, 67.0, 72.0, 79.0, 84.0], 0.1, 2.0),
        (1, 0) => swoosh(1.0, true, 1),
        (1, 1) => swoosh(1.0, false, 2),
        (1, 2) => thump(0.9, 220.0, 38.0, 0.0),
        (1, 3) => thump(0.5, 90.0, 55.0, 0.5),
        (1, 4) => stab(&[60.0, 64.0, 67.0, 72.0], 0.6),
        (1, 5) => riser(2.0),
        (1, 6) => thump(1.4, 70.0, 35.0, 1.0),
        (1, _) => stab(&[67.0, 74.0], 0.5),
        (2, 0) => chimes(&[93.0], 0.1, 1.5),
        (2, 1) => buzzer(0.6),
        (2, 2) => applause(2.4),
        (2, 3) => swoosh(0.7, true, 5),
        (2, 4) => ticks(4, 0.25),
        (2, 5) => siren(1.6),
        (2, 6) => pop(),
        (2, _) => swoosh(1.2, false, 8),
        (3, 0) => bed(&[48.0, 55.0, 60.0, 64.0], 0.25, 0.3),
        (3, 1) => bed(&[45.0, 52.0, 57.0, 64.0], 0.25, 0.6),
        (3, 2) => bed(&[40.0, 47.0, 52.0, 59.0], 0.5, 1.2),
        (3, 3) => bed(&[60.0, 64.0, 67.0, 71.0], 0.25, 0.8),
        (3, 4) => bed(&[36.0, 43.0, 48.0], 0.25, 0.2),
        (3, 5) => bed(&[53.0, 57.0, 60.0, 65.0], 0.5, 0.5),
        (3, 6) => bed(&[43.0, 46.0, 50.0, 55.0], 0.5, 1.0),
        _ => bed(&[55.0, 59.0, 62.0, 67.0], 0.25, 0.4),
    }
}

/// The factory sounds.
pub fn factory() -> Bank {
    Bank { samples: (0..N_PADS).map(make).collect(), user: [false; N_PADS] }
}

fn read_mono(path: &Path) -> Option<Vec<f32>> {
    let mut r = hound::WavReader::open(path).ok()?;
    let spec = r.spec();
    let ch = spec.channels.max(1) as usize;
    let raw: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => r.samples::<f32>().filter_map(|s| s.ok()).collect(),
        hound::SampleFormat::Int => {
            let scale = 1.0 / (1u64 << (spec.bits_per_sample.clamp(8, 32) - 1)) as f32;
            r.samples::<i32>().filter_map(|s| s.ok()).map(|s| s as f32 * scale).collect()
        }
    };
    let mono: Vec<f32> = raw.chunks(ch).map(|f| f.iter().sum::<f32>() / ch as f32).collect();
    if (spec.sample_rate as f32 - RATE).abs() < 1.0 || mono.is_empty() {
        return Some(mono);
    }
    // linear resample to the bank's rate
    let ratio = spec.sample_rate as f32 / RATE;
    let n = (mono.len() as f32 / ratio) as usize;
    Some(
        (0..n)
            .map(|i| {
                let p = i as f32 * ratio;
                let k = p as usize;
                let f = p - k as f32;
                mono[k.min(mono.len() - 1)] * (1.0 - f) + mono[(k + 1).min(mono.len() - 1)] * f
            })
            .collect(),
    )
}

/// Replaces pads with the files found in `dir`; returns how many it took.
pub fn load_user(bank: &mut Bank, dir: &Path) -> usize {
    let mut n = 0;
    for i in 0..N_PADS {
        if let Some(s) = read_mono(&dir.join(pad_file(i))) {
            if !s.is_empty() {
                bank.samples[i] = s;
                bank.user[i] = true;
                n += 1;
            }
        }
    }
    n
}

#[derive(Clone, Copy, Debug, Default)]
struct Voice {
    pad: usize,
    pos: f64,
    on: bool,
    looping: bool,
    fade: f32,
    stopping: bool,
}

/// Up to eight pads at once.
pub struct Voices {
    v: [Voice; 8],
    step: f64,
    pub playing: [bool; N_PADS],
}

impl Voices {
    pub fn new(rate: f32) -> Voices {
        Voices { v: [Voice::default(); 8], step: (RATE / rate.max(8000.0)) as f64, playing: [false; N_PADS] }
    }

    pub fn set_rate(&mut self, rate: f32) {
        self.step = (RATE / rate.max(8000.0)) as f64;
    }

    fn find(&self, pad: usize) -> Option<usize> {
        self.v.iter().position(|v| v.on && v.pad == pad && !v.stopping)
    }

    fn start(&mut self, pad: usize, looping: bool) {
        // retrigger on the pad's own voice, else a free one, else the oldest-faded
        let k = self.find(pad).or_else(|| self.v.iter().position(|v| !v.on)).unwrap_or_else(|| {
            let mut best = 0;
            for (i, v) in self.v.iter().enumerate() {
                if v.pos > self.v[best].pos {
                    best = i;
                }
            }
            best
        });
        self.v[k] = Voice { pad, pos: 0.0, on: true, looping, fade: 0.0, stopping: false };
    }

    pub fn stop(&mut self, pad: usize) {
        for v in self.v.iter_mut() {
            if v.on && v.pad == pad {
                v.stopping = true;
            }
        }
    }

    pub fn stop_all(&mut self) {
        for v in self.v.iter_mut() {
            if v.on {
                v.stopping = true;
            }
        }
    }

    /// A finger or key goes down on `pad`.
    pub fn press(&mut self, pad: usize, mode: u8) {
        let live = self.find(pad).is_some();
        match mode {
            M_LOOP | M_TOGGLE if live => self.stop(pad),
            M_LOOP => self.start(pad, true),
            _ => self.start(pad, false),
        }
    }

    /// ... and comes up (only a HOLD pad cares).
    pub fn release(&mut self, pad: usize, mode: u8) {
        if mode == M_HOLD {
            self.stop(pad);
        }
    }

    pub fn any_effect(&self) -> bool {
        self.v.iter().any(|v| v.on && !v.looping && !v.stopping)
    }

    /// One output sample (mono) of every playing pad.
    #[inline]
    pub fn render(&mut self, bank: &Bank) -> f32 {
        let mut out = 0.0;
        for v in self.v.iter_mut() {
            if !v.on {
                continue;
            }
            let s = &bank.samples[v.pad.min(N_PADS - 1)];
            if s.is_empty() {
                v.on = false;
                continue;
            }
            let k = v.pos as usize;
            if k >= s.len() {
                if v.looping {
                    v.pos -= s.len() as f64;
                } else {
                    v.on = false;
                    continue;
                }
            }
            let k = (v.pos as usize).min(s.len() - 1);
            let f = (v.pos - k as f64) as f32;
            let nxt = if k + 1 < s.len() { s[k + 1] } else if v.looping { s[0] } else { 0.0 };
            let x = s[k] * (1.0 - f) + nxt * f;
            v.fade = if v.stopping { (v.fade - 1.0 / 384.0).max(0.0) } else { (v.fade + 1.0 / 96.0).min(1.0) };
            out += x * v.fade;
            v.pos += self.step;
            if v.stopping && v.fade <= 0.0 {
                v.on = false;
            }
        }
        out
    }

    /// Refreshes which pads sound (for the screen), once per block.
    pub fn refresh(&mut self) {
        self.playing = [false; N_PADS];
        for v in self.v.iter() {
            if v.on && !v.stopping {
                self.playing[v.pad.min(N_PADS - 1)] = true;
            }
        }
    }
}
