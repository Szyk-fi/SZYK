//! The phrase renderer: a probability score picks a few notes from the key and mode, and a source turns them into
//! audio (mono, 32 kHz) that is written into a tape bank. It runs on a worker thread, never on the audio thread, and
//! is a pure function of its spec: the same spec and seed give the same samples, bit for bit.
//!
//! The sources are written for this app from textbook ideas, with no recordings and no third-party code:
//! SYNTH detuned band-limited saws through a slowly opening low-pass; BOWED an additive string-like tone (harmonics
//! with slow independent swells, a vibrato that grows in, bow noise, two body resonances; NOT a waveguide model);
//! CHOIR a formant model (a jittered, vibrato'd glottal-like buzz through three vowel resonances, three voices in
//! an ensemble, with breath); PIANO a modal model (inharmonic partials in two slightly detuned strings, each with its
//! own decay, a hammer that darkens soft notes); SAMPLE a stretch of a WAV from the card, or, with none there, an
//! "air" texture made from moving filtered noise.

use super::horizon::unit;
use super::model::*;
use crate::apps::pedalboard::dsp::Biquad;
use crate::apps::voice_kit::{vowel_formants, Formants, Hiss};
use crate::app::music_scales;
use std::f32::consts::TAU;

pub const RATE: f32 = TAPE_RATE as f32;
pub const MAX_NOTES: usize = 12;

/// A small, fast, seeded generator (xorshift64*).
#[derive(Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    #[inline]
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    /// 0..1.
    #[inline]
    pub fn uni(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.uni()
    }
    /// -1..1.
    pub fn bi(&mut self) -> f32 {
        self.uni() * 2.0 - 1.0
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Note {
    pub midi: i32,
    pub start: f32,
    pub dur: f32,
    pub vel: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Notes {
    pub n: usize,
    pub note: [Note; MAX_NOTES],
}

impl Notes {
    pub fn new() -> Notes {
        Notes { n: 0, note: [Note::default(); MAX_NOTES] }
    }
    pub fn pcs(&self) -> u16 {
        let mut m = 0u16;
        for k in 0..self.n {
            m |= 1 << (self.note[k].midi.rem_euclid(12));
        }
        m
    }
}

/// Everything a phrase is made from.
#[derive(Clone, Debug)]
pub struct Spec {
    pub voice: usize,
    pub source: u8,
    pub key: i32,
    pub mode: usize,
    pub degs: [u8; NCELL],
    pub probs: [u8; NCELL],
    pub rest: u8,
    pub harmony: u8,
    /// How many of the other voices' phrases hold each pitch class.
    pub others: [u8; 12],
    pub octave: i32,
    /// Re-roll: how many scale steps a note may be moved at random (0 = none).
    pub shift: i32,
    pub reroll: bool,
    pub phrase_s: f32,
    /// 0..1: how many notes (the scene's density lane and the weather).
    pub density: f32,
    pub seed: u64,
    pub sample: u8,
}

/// How well a pitch class sits with the pitch classes the other voices hold: 1 = as good as it gets.
pub fn harmony_weight(pc: i32, others: &[u8; 12]) -> f32 {
    const CONS: [f32; 7] = [1.0, 0.3, 0.5, 0.85, 0.9, 0.85, 0.25];
    let mut sum = 0.0;
    let mut n = 0.0;
    for q in 0..12 {
        if others[q] == 0 {
            continue;
        }
        let iv = (pc - q as i32).rem_euclid(12);
        let ic = iv.min(12 - iv) as usize;
        sum += CONS[ic] * others[q] as f32;
        n += others[q] as f32;
    }
    if n == 0.0 {
        1.0
    } else {
        sum / n
    }
}

/// The lowest note of a source's range (MIDI) before the voice's octave setting.
pub fn base_midi(source: u8) -> i32 {
    match source {
        0 => 55,
        1 => 52,
        2 => 52,
        3 => 60,
        _ => 57,
    }
}

/// How long a note of a source sustains, seconds (min, max).
pub fn note_span(source: u8) -> (f32, f32) {
    match source {
        0 => (2.5, 5.0),
        1 => (4.0, 7.5),
        2 => (4.5, 8.0),
        3 => (3.0, 6.0),
        _ => (4.0, 8.0),
    }
}

/// The score: a few notes drawn from the cells' degrees, in the key and mode, weighted by chance and by harmony.
pub fn plan(s: &Spec) -> Notes {
    let mut rng = Rng::new(s.seed ^ 0xA5A5_1234);
    let mut out = Notes::new();
    let base = base_midi(s.source) + s.key.rem_euclid(12) + 12 * s.octave;
    let (smin, smax) = note_span(s.source);
    let dens = s.density.clamp(0.0, 1.0);
    let rest = (s.rest as f32 / 100.0).clamp(0.0, 1.0);
    let mut t = rng.range(0.0, 0.8);
    let mut guard = 0;
    while t < s.phrase_s - 1.2 && out.n < MAX_NOTES && guard < 64 {
        guard += 1;
        // a rest: longer when density is low
        if rng.uni() < rest * (1.3 - dens) {
            t += rng.range(0.8, 2.6) * (1.5 - dens);
            continue;
        }
        let mut w = [0.0f32; NCELL];
        let mut tot = 0.0;
        for k in 0..NCELL {
            let semis = music_scales::degree(s.mode, s.degs[k] as usize);
            let pc = (base + semis).rem_euclid(12);
            let hw = harmony_weight(pc, &s.others);
            let h = s.harmony as f32 / 100.0;
            w[k] = s.probs[k] as f32 / 100.0 * (1.0 - h + h * hw.powi(3));
            tot += w[k];
        }
        if tot <= 0.0 {
            break;
        }
        let mut pick = rng.uni() * tot;
        let mut cell = NCELL - 1;
        for k in 0..NCELL {
            if pick < w[k] {
                cell = k;
                break;
            }
            pick -= w[k];
        }
        let mut deg = s.degs[cell] as i32;
        if s.reroll && s.shift > 0 {
            let m = rng.range(-(s.shift as f32) - 0.49, s.shift as f32 + 0.49).round() as i32;
            deg = (deg + m).max(0);
        }
        let midi = base + music_scales::degree(s.mode, deg as usize);
        let dur = rng.range(smin, smax).min(s.phrase_s - t);
        if dur < 0.5 {
            break;
        }
        out.note[out.n] = Note { midi, start: t, dur, vel: rng.range(0.55, 1.0) };
        out.n += 1;
        t += dur * rng.range(0.3, 0.75) / (0.6 + 0.8 * dens);
    }
    out
}

fn hz(midi: i32) -> f32 {
    440.0 * 2f32.powf((midi as f32 - 69.0) / 12.0)
}

/// The shape of a note: a smooth rise over `att` seconds, then (from `sus` seconds on) an exponential fall over `rel`.
#[inline]
fn shape(t: f32, att: f32, sus: f32, rel: f32) -> f32 {
    let a = (t / att).clamp(0.0, 1.0);
    let a = a * a * (3.0 - 2.0 * a);
    if t < sus {
        a
    } else {
        a * (-6.0 * (t - sus) / rel).exp()
    }
}

#[inline]
fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

// ---------------------------------------------------------------------------------------------- the sources

/// Adds a note of `source` into `out` (which starts at the note's start). `len` is the sounding length including the release.
fn add_note(source: u8, n: &Note, seed: u64, out: &mut [f32]) {
    let f0 = hz(n.midi);
    match source {
        0 => synth(f0, n, seed, out),
        1 => bowed(f0, n, seed, out),
        2 => choir(f0, n, seed, out),
        _ => piano(f0, n, seed, out),
    }
}

/// The release time of a source, seconds.
fn release(source: u8) -> f32 {
    match source {
        0 => 2.5,
        1 => 3.0,
        2 => 2.8,
        _ => 1.2,
    }
}

fn synth(f0: f32, n: &Note, seed: u64, out: &mut [f32]) {
    let mut rng = Rng::new(seed);
    let det = [-0.0035f32, 0.0, 0.0042];
    let mut ph = [rng.uni(), rng.uni(), rng.uni()];
    let drift_rate = [rng.range(0.05, 0.12), rng.range(0.05, 0.12), rng.range(0.05, 0.12)];
    let drift_ph = [rng.uni(), rng.uni(), rng.uni()];
    let rel = release(0);
    let mut lp1 = 0.0f32;
    let mut lp2 = 0.0f32;
    let mut sub = 0.0f32;
    for (i, o) in out.iter_mut().enumerate() {
        let t = i as f32 / RATE;
        let e = shape(t, 1.2, n.dur, rel);
        if e < 1e-5 && t > n.dur {
            break;
        }
        let mut s = 0.0;
        for k in 0..3 {
            let f = f0 * (1.0 + det[k] + 0.0012 * (TAU * (t * drift_rate[k] + drift_ph[k])).sin());
            let dt = (f / RATE).min(0.45);
            ph[k] += dt;
            if ph[k] >= 1.0 {
                ph[k] -= 1.0;
            }
            s += 2.0 * ph[k] - 1.0 - blep(ph[k], dt);
        }
        sub += f0 * 0.5 / RATE;
        if sub >= 1.0 {
            sub -= 1.0;
        }
        s = s * 0.3 + (TAU * sub).sin() * 0.25;
        // a low-pass that opens with the note and breathes
        let open = (t / 3.0).min(1.0);
        let cut = (f0 * 2.5 + 500.0 + 2200.0 * open * n.vel + 400.0 * (TAU * t * 0.17).sin()).clamp(200.0, 9000.0);
        let a = 1.0 - (-TAU * cut / RATE).exp();
        lp1 += a * (s - lp1);
        lp2 += a * (lp1 - lp2);
        *o += lp2 * e * n.vel;
    }
}

fn bowed(f0: f32, n: &Note, seed: u64, out: &mut [f32]) {
    let mut rng = Rng::new(seed);
    let nh = ((RATE * 0.45 / f0) as usize).clamp(1, 22);
    let mut amp = [0.0f32; 22];
    let mut rate = [0.0f32; 22];
    let mut php = [0.0f32; 22];
    let mut swell = [0.0f32; 22];
    for h in 0..nh {
        amp[h] = 1.0 / ((h + 1) as f32).powf(1.12);
        rate[h] = rng.range(0.08, 0.7);
        php[h] = rng.uni();
        swell[h] = rng.range(0.1, 0.35);
    }
    let vib_hz = rng.range(4.8, 5.6);
    let rel = release(1);
    let mut body = [Biquad::peak(300.0, 1.4, 6.0, RATE), Biquad::peak(1100.0, 1.2, 4.0, RATE)];
    let mut noise = Hiss::new((seed & 0xFFFF_FFFF) as u32 | 1);
    let (mut nl1, mut nl2) = (0.0f32, 0.0f32);
    let mut phase = 0.0f32;
    for (i, o) in out.iter_mut().enumerate() {
        let t = i as f32 / RATE;
        let e = shape(t, 0.9, n.dur, rel);
        if e < 1e-5 && t > n.dur {
            break;
        }
        let vib = (t / 1.4).min(1.0) * 0.0045 * (TAU * vib_hz * t).sin();
        phase += f0 * (1.0 + vib) / RATE;
        if phase > 1.0 {
            phase -= 1.0;
        }
        let mut s = 0.0;
        for h in 0..nh {
            let m = 1.0 + swell[h] * (TAU * (t * rate[h] + php[h])).sin();
            s += amp[h] * m * (TAU * phase * (h + 1) as f32).sin();
        }
        s *= 0.35;
        // bow noise, band-limited, strongest at the bite of the attack
        let w = noise.next();
        nl1 += 0.28 * (w - nl1);
        nl2 += 0.28 * (nl1 - nl2);
        let bite = 0.012 + 0.05 * (-t * 14.0).exp();
        s += (nl1 - nl2) * 4.0 * bite;
        let s0 = body[0].run(s);
        let s = body[1].run(s0);
        *o += s * e * n.vel;
    }
}

fn choir(f0: f32, n: &Note, seed: u64, out: &mut [f32]) {
    let mut rng = Rng::new(seed);
    const VOICES: usize = 3;
    let vowels = [0.0f32, 3.0, 4.0, 0.0, 3.0];
    let v0 = vowels[(rng.next() % 5) as usize];
    let v1 = vowels[(rng.next() % 5) as usize];
    let mut ph = [0.0f32; VOICES];
    let mut fm: Vec<Formants> = (0..VOICES).map(|_| Formants::default()).collect();
    let det = [-0.0045f32, 0.0006, 0.0047];
    let vib_hz = [rng.range(4.9, 5.7), rng.range(4.9, 5.7), rng.range(4.9, 5.7)];
    let vib_ph = [rng.uni(), rng.uni(), rng.uni()];
    let mut jit = [0.0f32; VOICES];
    let mut breath = Hiss::new((seed >> 3) as u32 | 1);
    let rel = release(2);
    for (i, o) in out.iter_mut().enumerate() {
        let t = i as f32 / RATE;
        let e = shape(t, 1.4, n.dur, rel);
        if e < 1e-5 && t > n.dur {
            break;
        }
        if i % 64 == 0 {
            // the vowel moves slowly from one to the next over the note
            let m = (t / (n.dur + 1.0)).clamp(0.0, 1.0);
            let pos = v0 + (v1 - v0) * m;
            for k in 0..VOICES {
                let mut f = vowel_formants(pos + 0.12 * (TAU * (t * 0.21 + vib_ph[k])).sin());
                let sc = 1.0 + 0.04 * (k as f32 - 1.0);
                for x in f.iter_mut() {
                    *x *= sc;
                }
                fm[k].tune(f, RATE);
            }
        }
        let vib = (t / 1.2).min(1.0) * 0.006;
        let mut s = 0.0;
        for k in 0..VOICES {
            jit[k] += 0.02 * (breath.next() * 0.003 - jit[k]);
            let f = f0 * (1.0 + det[k] + vib * (TAU * (vib_hz[k] * t + vib_ph[k])).sin() + jit[k]);
            ph[k] += f / RATE;
            if ph[k] >= 1.0 {
                ph[k] -= 1.0;
            }
            // a glottal-like pulse: a saw squared and band-limited a little by the formants themselves
            let g = {
                let x = 1.0 - ph[k];
                x * x * 2.0 - 0.6
            };
            let src = g + breath.next() * 0.04;
            s += fm[k].run(src) * 0.55;
        }
        *o += s * e * n.vel * 0.45;
    }
}

fn piano(f0: f32, n: &Note, seed: u64, out: &mut [f32]) {
    let mut rng = Rng::new(seed);
    let nyq = RATE * 0.46;
    let b = 0.00035 * (f0 / 261.6).powi(2).max(0.2);
    let t0 = (9.0 - 1.5 * (f0 / 55.0).log2().max(0.0)).clamp(2.0, 9.0);
    let mut parts: Vec<(f32, f32, f32, f32, f32)> = Vec::with_capacity(48);
    for k in 1..=30 {
        let kf = k as f32;
        let f = f0 * kf * (1.0 + b * kf * kf).sqrt();
        if f > nyq {
            break;
        }
        // the hammer: soft notes are dull
        let hammer = 1.0 / (1.0 + (f / (700.0 + 4500.0 * n.vel)).powi(2));
        let a = hammer / kf.powf(0.85) * (1.0 + 0.2 * rng.bi());
        let decay = t0 / (1.0 + 0.16 * kf);
        for (s, d) in [(0usize, -0.0004f32), (1, 0.0004)] {
            let _ = s;
            parts.push((f * (1.0 + d + 0.0002 * rng.bi()), a * 0.5, decay * rng.range(0.9, 1.1), rng.uni(), 0.0));
        }
    }
    let rel = release(3);
    for (i, o) in out.iter_mut().enumerate() {
        let t = i as f32 / RATE;
        let damp = if t > n.dur { (-6.0 * (t - n.dur) / rel).exp() } else { 1.0 };
        if damp < 1e-4 {
            break;
        }
        let att = (t / 0.006).min(1.0);
        let mut s = 0.0;
        for p in parts.iter() {
            let env = 0.65 * (-t / (p.2 * 0.18)).exp() + 0.35 * (-t / p.2).exp();
            s += p.1 * env * (TAU * (p.0 * t + p.3)).sin();
        }
        *o += s * att * damp * n.vel * 0.5;
    }
}

/// A sample for SAMPLE voices: mono audio at the tape's rate.
pub struct Sample {
    pub name: String,
    pub data: Vec<f32>,
}

/// An "air" texture: moving filtered noise, for a SAMPLE voice when the card has no WAV.
fn air(seed: u64, out: &mut [f32]) {
    let mut rng = Rng::new(seed);
    let mut noise = Hiss::new((seed & 0xFFFF_FFFF) as u32 | 1);
    let mut f = [Biquad::bandpass(500.0, 3.0, RATE), Biquad::bandpass(1400.0, 3.0, RATE), Biquad::bandpass(2600.0, 2.5, RATE)];
    let ph = [rng.uni(), rng.uni(), rng.uni()];
    let rate = [rng.range(0.03, 0.08), rng.range(0.04, 0.1), rng.range(0.05, 0.12)];
    let base = [450.0f32, 1300.0, 2400.0];
    let mut brown = 0.0f32;
    for (i, o) in out.iter_mut().enumerate() {
        let t = i as f32 / RATE;
        if i % 128 == 0 {
            for k in 0..3 {
                let c = base[k] * (1.0 + 0.45 * (TAU * (t * rate[k] + ph[k])).sin());
                f[k].retune(Biquad::bandpass(c, 3.0, RATE));
            }
        }
        let w = noise.next();
        brown += 0.02 * (w - brown);
        let mut s = 0.0;
        for k in 0..3 {
            s += f[k].run(w) * (0.5 - 0.15 * k as f32);
        }
        *o += (s + brown * 6.0) * 0.5;
    }
}

fn sample_segment(smp: &Sample, s: &Spec, out: &mut [f32]) {
    if smp.data.len() < 64 {
        return;
    }
    let mut rng = Rng::new(s.seed ^ 0x5A5A);
    let ratio = 2f32.powi(s.octave);
    let want = ((s.phrase_s * RATE) as usize).min(out.len());
    let span = (want as f32 * ratio) as usize;
    let max_start = smp.data.len().saturating_sub(span);
    let start = if max_start > 0 { (rng.uni() * max_start as f32) as usize } else { 0 };
    let fade = (0.5 * RATE) as usize;
    for i in 0..want {
        let p = start as f32 + i as f32 * ratio;
        let k = p as usize;
        if k + 1 >= smp.data.len() {
            break;
        }
        let fr = p - k as f32;
        let v = smp.data[k] * (1.0 - fr) + smp.data[k + 1] * fr;
        let g = ((i as f32 / fade as f32).min(1.0)).min(((want - i) as f32 / fade as f32).min(1.0));
        out[i] += v * g;
    }
}

/// Renders the phrase of `s` into `out` (cleared first); returns how many samples are used and the notes played.
pub fn render(s: &Spec, smp: Option<&Sample>, out: &mut [f32]) -> (usize, Notes) {
    out.iter_mut().for_each(|v| *v = 0.0);
    let cap = ((s.phrase_s.clamp(0.5, MAX_PHRASE_S) * RATE) as usize).min(out.len());
    let mut used = 0usize;
    let mut notes = Notes::new();
    if s.source == 4 {
        match smp {
            Some(d) => sample_segment(d, s, &mut out[..cap]),
            None => air(s.seed, &mut out[..cap]),
        }
        used = cap;
    } else {
        notes = plan(s);
        for k in 0..notes.n {
            let n = notes.note[k];
            let start = (n.start * RATE) as usize;
            if start >= cap {
                continue;
            }
            let end = (start + ((n.dur + release(s.source)) * RATE) as usize).min(cap);
            add_note(s.source, &n, s.seed ^ (k as u64 * 0x9E37), &mut out[start..end]);
            used = used.max(end);
        }
    }
    if used == 0 {
        return (0, notes);
    }
    // level: a steady loudness for every phrase, with room to spare
    let (mut sq, mut pk) = (0.0f64, 0.0f32);
    for v in &out[..used] {
        sq += (*v as f64) * (*v as f64);
        pk = pk.max(v.abs());
    }
    let rms = (sq / used as f64).sqrt() as f32;
    if rms < 1e-9 || !rms.is_finite() {
        out[..used].iter_mut().for_each(|v| *v = 0.0);
        return (used, notes);
    }
    let g = (0.13 / rms).min(0.9 / pk.max(1e-9));
    let fin = ((0.03 * RATE) as usize).min(used / 2);
    let fout = ((0.35 * RATE) as usize).min(used / 2);
    for (i, v) in out[..used].iter_mut().enumerate() {
        let mut m = g;
        if i < fin {
            m *= i as f32 / fin as f32;
        }
        if used - i <= fout {
            let x = (used - i) as f32 / fout as f32;
            m *= x * x * (3.0 - 2.0 * x);
        }
        *v *= m;
    }
    (used, notes)
}

/// A WAV file on the card read as a mono sample at the tape's rate (None where it cannot be read).
pub fn load_sample(path: &std::path::Path) -> Option<Sample> {
    let mut r = hound::WavReader::open(path).ok()?;
    let spec = r.spec();
    let ch = spec.channels.max(1) as usize;
    let mut mono: Vec<f32> = Vec::new();
    let mut frame = Vec::with_capacity(ch);
    match spec.sample_format {
        hound::SampleFormat::Float => {
            for s in r.samples::<f32>() {
                frame.push(s.ok()?);
                if frame.len() == ch {
                    mono.push(frame.iter().sum::<f32>() / ch as f32);
                    frame.clear();
                }
            }
        }
        hound::SampleFormat::Int => {
            let scale = 1.0 / (1u64 << (spec.bits_per_sample.max(2) - 1)) as f32;
            for s in r.samples::<i32>() {
                frame.push(s.ok()? as f32 * scale);
                if frame.len() == ch {
                    mono.push(frame.iter().sum::<f32>() / ch as f32);
                    frame.clear();
                }
            }
        }
    }
    if mono.is_empty() || spec.sample_rate == 0 {
        return None;
    }
    // at most 90 s are kept, resampled to 32 kHz
    let ratio = spec.sample_rate as f32 / RATE;
    let n = ((mono.len() as f32 / ratio) as usize).min(90 * RATE as usize);
    let mut data = Vec::with_capacity(n);
    for i in 0..n {
        let p = i as f32 * ratio;
        let k = p as usize;
        if k + 1 >= mono.len() {
            break;
        }
        let fr = p - k as f32;
        data.push(mono[k] * (1.0 - fr) + mono[k + 1] * fr);
    }
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    Some(Sample { name, data })
}

/// The WAV files on the card that a SAMPLE voice can pick from, sorted by name (at most 16).
pub fn sample_files() -> Vec<std::path::PathBuf> {
    let dir = crate::apps::sd_browser::sd_root().join("samples");
    let mut v: Vec<std::path::PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("wav"))).collect();
    v.sort();
    v.truncate(16);
    v
}

/// A seed for one phrase: the run's seed, the voice and the pass (frozen phrases always use pass 0).
pub fn phrase_seed(seed: u64, voice: usize, pass: u64) -> u64 {
    let a = unit(seed, voice as u64, pass) as f64;
    let b = unit(seed ^ 0xFEED, voice as u64 + 11, pass + 5) as f64;
    ((a * 16_777_216.0) as u64) << 24 | (b * 16_777_216.0) as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn spec(source: u8, seed: u64) -> Spec {
        Spec { voice: 0, source, key: 2, mode: 3, degs: [0, 2, 4, 1, 5, 3, 6, 4], probs: [100, 60, 40, 40, 25, 25, 10, 10], rest: 35, harmony: 50, others: [0; 12], octave: 0, shift: 0, reroll: false, phrase_s: 10.0, density: 0.5, seed, sample: 0 }
    }

    fn peak_rms(v: &[f32]) -> (f32, f32) {
        let pk = v.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        (pk, (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt())
    }

    #[test]
    fn the_score_is_seeded_in_key_and_inside_the_phrase() {
        let a = plan(&spec(2, 5));
        let b = plan(&spec(2, 5));
        assert_eq!(a.n, b.n);
        assert!(a.n >= 1);
        for k in 0..a.n {
            assert_eq!(a.note[k], b.note[k]);
        }
        let c = plan(&spec(2, 6));
        assert!((0..a.n.min(c.n)).any(|k| a.note[k] != c.note[k]) || a.n != c.n, "another seed, another phrase");
        // every note is a note of D dorian
        let scale = music_scales::intervals(3);
        for s in 0..40u64 {
            let p = plan(&spec(3, s));
            for k in 0..p.n {
                let n = p.note[k];
                let pc = (n.midi - 2).rem_euclid(12);
                assert!(scale.contains(&pc), "midi {} is not in D dorian", n.midi);
                assert!(n.start >= 0.0 && n.start + n.dur <= 10.0 + 1e-3);
            }
        }
    }

    #[test]
    fn cells_with_no_chance_are_never_played_and_the_first_cell_wins_often() {
        let mut s = spec(3, 1);
        s.probs = [100, 0, 0, 0, 0, 0, 0, 0];
        s.harmony = 0;
        s.degs = [0, 1, 2, 3, 4, 5, 6, 0];
        for seed in 0..30 {
            s.seed = seed;
            let p = plan(&s);
            for k in 0..p.n {
                assert_eq!((p.note[k].midi - base_midi(3) - 2).rem_euclid(12), 0, "only the first cell's degree sounds");
            }
        }
        s.probs = [0; 8];
        assert_eq!(plan(&s).n, 0);
    }

    #[test]
    fn harmony_leans_towards_what_the_others_hold() {
        let mut others = [0u8; 12];
        others[2] = 1;
        others[9] = 1;
        assert!(harmony_weight(2, &others) > harmony_weight(3, &others), "a unison beats a semitone");
        assert!(harmony_weight(5, &others) > harmony_weight(3, &others));
        assert_eq!(harmony_weight(4, &[0; 12]), 1.0);
        // over many phrases a high harmony weight picks consonant notes more often
        let count = |h: u8| -> f32 {
            let mut s = spec(3, 0);
            s.degs = [0, 1, 2, 3, 4, 5, 6, 0];
            s.probs = [50; 8];
            s.others = others;
            s.harmony = h;
            let mut tot = 0.0;
            let mut n = 0.0;
            for seed in 0..200 {
                s.seed = seed;
                let p = plan(&s);
                for k in 0..p.n {
                    tot += harmony_weight(p.note[k].midi.rem_euclid(12), &others);
                    n += 1.0;
                }
            }
            tot / n
        };
        assert!(count(100) > count(0) + 0.03, "{} vs {}", count(100), count(0));
    }

    #[test]
    fn every_source_renders_a_bounded_finite_phrase_that_is_deterministic() {
        let mut a = vec![0.0f32; MAX_PHRASE];
        let mut b = vec![0.0f32; MAX_PHRASE];
        for source in 0..5u8 {
            let s = spec(source, 11);
            let (ua, _) = render(&s, None, &mut a);
            let (ub, _) = render(&s, None, &mut b);
            assert_eq!(ua, ub, "source {source}");
            assert!(ua > 32_000, "source {source} has sound: {ua} samples");
            assert!(a[..ua] == b[..ub], "source {source} renders the same twice, bit for bit");
            let (pk, rms) = peak_rms(&a[..ua]);
            assert!(a[..ua].iter().all(|v| v.is_finite()), "source {source}");
            assert!(pk <= 0.9 + 1e-4 && rms > 0.03, "source {source}: peak {pk} rms {rms}");
            assert!(a[ua..].iter().all(|v| *v == 0.0), "nothing after the end");
            assert!(a[0].abs() < 0.05 && a[ua - 1].abs() < 0.05, "source {source} starts and ends softly");
        }
    }

    #[test]
    fn the_sources_sound_different_from_one_another() {
        // the share of energy above 2 kHz tells a dull choir from a bright piano or bowed tone
        let bright = |source: u8| -> f32 {
            let mut out = vec![0.0f32; MAX_PHRASE];
            let (u, _) = render(&spec(source, 3), None, &mut out);
            let (mut lo, mut hi) = (0.0f32, 0.0f32);
            let mut z = 0.0f32;
            for v in &out[..u] {
                z += 0.35 * (v - z);
                lo += z * z;
                hi += (v - z) * (v - z);
            }
            hi / (lo + hi)
        };
        let (s, b, c, p) = (bright(0), bright(1), bright(2), bright(3));
        assert!((s - b).abs() > 0.005 || (c - p).abs() > 0.005, "{s} {b} {c} {p}");
        assert!(c != p && s != c && b != p);
    }

    #[test]
    fn the_piano_pitch_is_the_note_asked_for() {
        // a lone A3 (220 Hz): the strongest component of the half second after the attack sits at 220 Hz. The two strings
        // of a note beat against each other (as on a piano), so a seed can by chance cancel the fundamental for a while:
        // most seeds must find it.
        let mut hits = 0;
        for seed in 1..=8u64 {
            let mut out = vec![0.0f32; 64_000];
            let n = Note { midi: 57, start: 0.0, dur: 3.0, vel: 0.8 };
            piano(hz(57), &n, seed, &mut out);
            let seg = &out[2000..2000 + 16_000];
            let (mut best, mut best_f) = (0.0f32, 0.0f32);
            for f in (100..600).step_by(2) {
                let (mut re, mut im) = (0.0f32, 0.0f32);
                for (i, v) in seg.iter().enumerate() {
                    let a = TAU * f as f32 * i as f32 / RATE;
                    re += v * a.cos();
                    im += v * a.sin();
                }
                let m = re * re + im * im;
                if m > best {
                    best = m;
                    best_f = f as f32;
                }
            }
            if (best_f - 220.0).abs() <= 4.0 {
                hits += 1;
            }
        }
        assert!(hits >= 6, "{hits} of 8 seeds put the strongest partial at 220 Hz");
    }

    #[test]
    fn a_sample_voice_uses_the_card_s_wav_and_falls_back_to_air() {
        let dir = std::env::temp_dir().join(format!("fathom-wav-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tone.wav");
        {
            let spec = hound::WavSpec { channels: 2, sample_rate: 44_100, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
            let mut w = hound::WavWriter::create(&path, spec).unwrap();
            for i in 0..(44_100 * 6) {
                let v = ((TAU * 330.0 * i as f32 / 44_100.0).sin() * 12_000.0) as i16;
                w.write_sample(v).unwrap();
                w.write_sample(v).unwrap();
            }
            w.finalize().unwrap();
        }
        let smp = load_sample(&path).unwrap();
        assert_eq!(smp.name, "tone.wav");
        assert!((smp.data.len() as f32 - 6.0 * RATE).abs() < 4.0, "resampled to the tape's rate: {}", smp.data.len());
        let mut out = vec![0.0f32; MAX_PHRASE];
        let (u, _) = render(&spec(4, 1), Some(&smp), &mut out);
        assert_eq!(u, (10.0 * RATE) as usize);
        let (_, rms) = peak_rms(&out[..u]);
        assert!(rms > 0.03);
        let (u2, _) = render(&spec(4, 1), None, &mut out);
        assert!(u2 > 0 && out[..u2].iter().all(|v| v.is_finite()));
        assert!(load_sample(&dir.join("missing.wav")).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn phrase_seeds_differ_by_voice_and_pass_and_never_collide_in_a_row() {
        let mut seen = std::collections::HashSet::new();
        for v in 0..6 {
            for p in 0..50 {
                assert!(seen.insert(phrase_seed(9, v, p)));
            }
        }
        assert_eq!(phrase_seed(9, 2, 3), phrase_seed(9, 2, 3));
    }
}
