//! The cabinet: a uniform-partitioned FFT convolver, the WAV impulse-response loader and the built-in
//! "modelled" cabinets (impulse responses synthesised from filters, never measurements of a real speaker).
//!
//! Convolution: overlap-save with 128-sample partitions. The spectrum of every IR partition is computed once, off
//! the audio thread (`CabSet::new`). Per block the audio thread does one forward FFT, a complex multiply-accumulate
//! against the frequency-delay line, and one inverse FFT; it allocates nothing (rustfft's plans and scratch are
//! built in `Convolver::new`). Latency is one partition (128 samples, 2.7 ms at 48 kHz).
//!
//! Mic blend: convolution is linear, so blending two microphone IRs is a blend of their spectra,
//! `H = (1-t) Ha + t Hb`, done once per change of the knob, not a second convolution.

use super::dsp::{Biquad, Coef};
use super::neural::Resampler;
use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use std::path::Path;
use std::sync::Arc;

pub const BLOCK: usize = 128;
const N: usize = 2 * BLOCK;
pub const MAX_PARTS: usize = 48;
/// Longest impulse response kept: 6144 taps = 128 ms at 48 kHz.
pub const MAX_IR: usize = MAX_PARTS * BLOCK;

type C = Complex<f32>;

/// Two microphone impulse responses, ready as partition spectra, plus what the screen needs to draw them.
pub struct CabSet {
    pub name_a: String,
    pub name_b: String,
    pub parts_a: usize,
    pub parts_b: usize,
    spec_a: Vec<C>,
    spec_b: Vec<C>,
    /// Magnitude in dB at 64 log-spaced frequencies (30 Hz to 18 kHz) for each microphone.
    pub curve_a: Vec<f32>,
    pub curve_b: Vec<f32>,
    pub length_a: usize,
    pub length_b: usize,
}

pub const CURVE_POINTS: usize = 64;

fn plan() -> (Arc<dyn Fft<f32>>, Arc<dyn Fft<f32>>) {
    let mut p = FftPlanner::<f32>::new();
    (p.plan_fft_forward(N), p.plan_fft_inverse(N))
}

fn spectra(ir: &[f32], fwd: &Arc<dyn Fft<f32>>) -> (Vec<C>, usize) {
    let ir = &ir[..ir.len().min(MAX_IR)];
    let parts = ir.len().div_ceil(BLOCK).max(1);
    let mut out = vec![C::new(0.0, 0.0); parts * N];
    for p in 0..parts {
        let seg = &ir[p * BLOCK..ir.len().min((p + 1) * BLOCK)];
        let buf = &mut out[p * N..(p + 1) * N];
        for (i, v) in seg.iter().enumerate() {
            buf[i] = C::new(*v, 0.0);
        }
        fwd.process(buf);
    }
    (out, parts)
}

/// dB magnitude of an impulse response at `CURVE_POINTS` log-spaced frequencies (a direct DFT: 64 points over at
/// most 6144 taps, run once when a cabinet is chosen).
pub fn response_curve(ir: &[f32], sr: f32) -> Vec<f32> {
    (0..CURVE_POINTS)
        .map(|k| {
            let f = 30.0 * (18_000.0f32 / 30.0).powf(k as f32 / (CURVE_POINTS - 1) as f32);
            let w = std::f32::consts::TAU * f / sr;
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for (i, v) in ir.iter().enumerate() {
                let a = (w * i as f32) as f64;
                re += *v as f64 * a.cos();
                im -= *v as f64 * a.sin();
            }
            (20.0 * (re * re + im * im).sqrt().max(1e-6).log10()) as f32
        })
        .collect()
}

impl CabSet {
    pub fn new(name_a: &str, ir_a: &[f32], name_b: &str, ir_b: &[f32], sr: f32) -> CabSet {
        let (fwd, _) = plan();
        let (spec_a, parts_a) = spectra(ir_a, &fwd);
        let (spec_b, parts_b) = spectra(ir_b, &fwd);
        CabSet {
            name_a: name_a.into(),
            name_b: name_b.into(),
            parts_a,
            parts_b,
            spec_a,
            spec_b,
            curve_a: response_curve(&ir_a[..ir_a.len().min(MAX_IR)], sr),
            curve_b: response_curve(&ir_b[..ir_b.len().min(MAX_IR)], sr),
            length_a: ir_a.len().min(MAX_IR),
            length_b: ir_b.len().min(MAX_IR),
        }
    }

    /// The identity: a unit impulse, so an inactive cabinet still routes through the same path.
    pub fn identity() -> CabSet {
        let mut ir = vec![0.0; BLOCK];
        ir[0] = 1.0;
        CabSet::new("Off", &ir, "Off", &ir, 48_000.0)
    }
}

pub struct Convolver {
    fwd: Arc<dyn Fft<f32>>,
    inv: Arc<dyn Fft<f32>>,
    scratch: Vec<C>,
    /// The frequency-delay line: `MAX_PARTS` spectra, newest at `head`.
    fdl: Vec<C>,
    head: usize,
    mix: Vec<C>,
    mix_parts: usize,
    mix_t: f32,
    inbuf: Vec<f32>,
    acc: Vec<C>,
    fill: usize,
    out: Vec<f32>,
    set: Box<CabSet>,
    dirty: bool,
}

impl Convolver {
    pub fn new() -> Self {
        let (fwd, inv) = plan();
        let scratch = vec![C::new(0.0, 0.0); fwd.get_inplace_scratch_len().max(inv.get_inplace_scratch_len())];
        let mut c = Convolver {
            fwd,
            inv,
            scratch,
            fdl: vec![C::new(0.0, 0.0); MAX_PARTS * N],
            head: 0,
            mix: vec![C::new(0.0, 0.0); MAX_PARTS * N],
            mix_parts: 1,
            mix_t: -1.0,
            inbuf: vec![0.0; N],
            acc: vec![C::new(0.0, 0.0); N],
            fill: 0,
            out: vec![0.0; BLOCK],
            set: Box::new(CabSet::identity()),
            dirty: true,
        };
        c.blend(0.0);
        c
    }

    /// Takes a new pair of IRs and hands back the old (so the audio thread never frees memory).
    pub fn swap(&mut self, new: Box<CabSet>) -> Box<CabSet> {
        let old = std::mem::replace(&mut self.set, new);
        self.mix_t = -1.0;
        self.dirty = true;
        old
    }

    pub fn set_ref(&self) -> &CabSet {
        &self.set
    }

    /// Rebuilds the blended spectrum when the blend moved by more than a hair.
    pub fn blend(&mut self, t: f32) {
        let t = t.clamp(0.0, 1.0);
        if !self.dirty && (t - self.mix_t).abs() < 0.004 {
            return;
        }
        self.mix_t = t;
        self.dirty = false;
        let parts = self.set.parts_a.max(self.set.parts_b).min(MAX_PARTS);
        self.mix_parts = parts;
        let (a, b) = (&self.set.spec_a, &self.set.spec_b);
        for p in 0..parts {
            for k in 0..N {
                let va = if p < self.set.parts_a { a[p * N + k] } else { C::new(0.0, 0.0) };
                let vb = if p < self.set.parts_b { b[p * N + k] } else { C::new(0.0, 0.0) };
                self.mix[p * N + k] = va * (1.0 - t) + vb * t;
            }
        }
    }

    #[inline]
    fn run_block(&mut self) {
        for i in 0..N {
            self.acc[i] = C::new(self.inbuf[i], 0.0);
        }
        self.fwd.process_with_scratch(&mut self.acc, &mut self.scratch);
        self.head = (self.head + MAX_PARTS - 1) % MAX_PARTS;
        self.fdl[self.head * N..(self.head + 1) * N].copy_from_slice(&self.acc);
        for v in self.acc.iter_mut() {
            *v = C::new(0.0, 0.0);
        }
        for p in 0..self.mix_parts {
            let slot = (self.head + p) % MAX_PARTS;
            let x = &self.fdl[slot * N..(slot + 1) * N];
            let h = &self.mix[p * N..(p + 1) * N];
            for k in 0..N {
                self.acc[k] += x[k] * h[k];
            }
        }
        self.inv.process_with_scratch(&mut self.acc, &mut self.scratch);
        let g = 1.0 / N as f32;
        for i in 0..BLOCK {
            self.out[i] = self.acc[BLOCK + i].re * g;
        }
        // overlap-save: keep the newest block as the head of the next window
        self.inbuf.copy_within(BLOCK..N, 0);
    }

    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        self.inbuf[BLOCK + self.fill] = x;
        let y = self.out[self.fill];
        self.fill += 1;
        if self.fill == BLOCK {
            self.fill = 0;
            self.run_block();
        }
        y
    }

    pub fn clear(&mut self) {
        self.fdl.fill(C::new(0.0, 0.0));
        self.inbuf.fill(0.0);
        self.out.fill(0.0);
        self.fill = 0;
    }
}

/// Built-in cabinet voicings. Each is a pair of synthesised impulse responses: microphone A "close, on the cone"
/// and microphone B "further out, off axis". They are filter models, not measurements.
pub const CAB_NAMES: [&str; 5] = ["1x12 Open", "2x12 Closed", "4x12 Vintage", "4x12 Modern", "1x15 Bass"];

struct CabVoice {
    f0: f32,
    q0: f32,
    lp: f32,
    peaks: [(f32, f32, f32); 3],
    box_echo: [(f32, f32); 3],
}

fn voice(i: usize) -> CabVoice {
    match i {
        0 => CabVoice { f0: 95.0, q0: 0.9, lp: 5200.0, peaks: [(1900.0, 3.5, 1.3), (3100.0, 2.0, 1.5), (780.0, -2.5, 0.9)], box_echo: [(0.00045, -0.18), (0.0011, 0.10), (0.0021, -0.06)] },
        1 => CabVoice { f0: 110.0, q0: 1.05, lp: 4800.0, peaks: [(2100.0, 4.0, 1.4), (3400.0, 1.0, 1.8), (520.0, -2.0, 0.8)], box_echo: [(0.0004, -0.16), (0.0009, 0.12), (0.0018, -0.07)] },
        2 => CabVoice { f0: 82.0, q0: 1.15, lp: 4300.0, peaks: [(1500.0, 4.5, 1.1), (2700.0, 2.5, 1.6), (360.0, -2.0, 0.8)], box_echo: [(0.0006, -0.22), (0.0014, 0.14), (0.0027, -0.08)] },
        3 => CabVoice { f0: 90.0, q0: 1.3, lp: 5600.0, peaks: [(2400.0, 5.0, 1.5), (3900.0, 2.0, 2.0), (420.0, -4.0, 0.9)], box_echo: [(0.0005, -0.14), (0.0012, 0.09), (0.0024, -0.05)] },
        _ => CabVoice { f0: 48.0, q0: 0.8, lp: 4000.0, peaks: [(900.0, 3.0, 0.9), (2200.0, 2.0, 1.2), (250.0, -2.0, 0.8)], box_echo: [(0.0005, -0.12), (0.0013, 0.08), (0.0025, -0.05)] },
    }
}

/// One built-in impulse response: `mic` 0 = close dynamic, 1 = off-axis ribbon.
pub fn builtin_ir(cab: usize, mic: usize, sr: f32) -> Vec<f32> {
    let v = voice(cab.min(4));
    let len = 2048usize.max((sr * 0.04) as usize);
    let mut chain: Vec<Biquad> = Vec::new();
    chain.push(Biquad::new(Coef::highpass(v.f0, v.q0, sr)));
    chain.push(Biquad::new(Coef::highpass(v.f0 * 0.8, 0.6, sr)));
    for (f, g, q) in v.peaks {
        chain.push(Biquad::new(Coef::peaking(f, g, q, sr)));
    }
    chain.push(Biquad::new(Coef::lowpass(v.lp, 0.75, sr)));
    chain.push(Biquad::new(Coef::lowpass(v.lp * 1.15, 0.6, sr)));
    if mic == 0 {
        chain.push(Biquad::new(Coef::peaking(4600.0, 4.5, 1.2, sr)));
        chain.push(Biquad::new(Coef::lowshelf(130.0, 3.0, sr)));
    } else {
        chain.push(Biquad::new(Coef::lowpass(3300.0, 0.7, sr)));
        chain.push(Biquad::new(Coef::peaking(1100.0, 2.5, 0.8, sr)));
        chain.push(Biquad::new(Coef::lowshelf(180.0, 4.0, sr)));
    }
    let mut ir = vec![0.0f32; len];
    for (n, o) in ir.iter_mut().enumerate() {
        let mut x = if n == 0 { 1.0 } else { 0.0 };
        for b in chain.iter_mut() {
            x = b.run(x);
        }
        *o = x;
    }
    // sparse box reflections and the mic's distance (a comb): small delayed copies
    let src = ir.clone();
    for (t, g) in v.box_echo {
        let d = (t * sr) as usize;
        for n in d..len {
            ir[n] += g * src[n - d];
        }
    }
    if mic == 1 {
        let d = (0.00042 * sr) as usize;
        for n in d..len {
            ir[n] += 0.35 * src[n - d];
        }
    }
    finish(&mut ir);
    ir
}

/// Remove DC, fade the tail, normalise the energy so every cabinet has a similar level.
pub fn finish(ir: &mut Vec<f32>) {
    ir.truncate(MAX_IR);
    if ir.is_empty() {
        ir.push(1.0);
    }
    let dc = ir.iter().sum::<f32>() / ir.len() as f32;
    if dc.abs() < 0.1 {
        for v in ir.iter_mut() {
            *v -= dc;
        }
    }
    let n = ir.len();
    let fade = (n / 6).max(1);
    for i in 0..fade {
        let w = 0.5 + 0.5 * (std::f32::consts::PI * i as f32 / fade as f32).cos();
        ir[n - fade + i] *= w;
    }
    let e: f32 = ir.iter().map(|v| v * v).sum::<f32>().sqrt();
    if e > 1e-9 {
        // an IR's energy is its gain for white noise; guitar sits low, so target about 0.45
        for v in ir.iter_mut() {
            *v *= 0.45 / e;
        }
    }
}

/// Reads a WAV (16/24/32-bit int or 32-bit float, mono or stereo, any rate), returns mono at `sr`.
pub fn load_wav(path: &Path, sr: f32) -> Result<Vec<f32>, String> {
    let mut r = hound::WavReader::open(path).map_err(|e| format!("cannot read WAV: {e}"))?;
    let spec = r.spec();
    if spec.channels == 0 || spec.channels > 8 {
        return Err("unsupported channel count".into());
    }
    if r.duration() as usize > 4_000_000 {
        return Err("impulse response too long".into());
    }
    let ch = spec.channels as usize;
    let raw: Vec<f32> = match (spec.sample_format, spec.bits_per_sample) {
        (hound::SampleFormat::Float, 32) => r.samples::<f32>().map(|s| s.map_err(|e| e.to_string())).collect::<Result<_, _>>()?,
        (hound::SampleFormat::Int, b) if (8..=32).contains(&b) => {
            let scale = 1.0 / (1u64 << (b - 1)) as f32;
            r.samples::<i32>().map(|s| s.map(|v| v as f32 * scale).map_err(|e| e.to_string())).collect::<Result<_, _>>()?
        }
        _ => return Err("unsupported WAV format".into()),
    };
    // first channel only: stereo IRs are usually two mics, and summing would comb-filter them
    let mut mono: Vec<f32> = raw.chunks(ch).map(|f| f[0]).collect();
    if mono.iter().any(|v| !v.is_finite()) {
        return Err("WAV contains NaN".into());
    }
    if (spec.sample_rate as f32 - sr).abs() > 1.0 {
        let mut rs = Resampler::new(spec.sample_rate as f64 / sr as f64);
        let mut out = vec![0.0; (mono.len() as f64 * sr as f64 / spec.sample_rate as f64) as usize + 8];
        let n = rs.process(&mono, &mut out);
        out.truncate(n);
        mono = out;
    }
    // trim leading silence so the latency of a long-pre-delay IR does not add up
    let peak = mono.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    if peak < 1e-6 {
        return Err("the impulse response is silent".into());
    }
    let start = mono.iter().position(|v| v.abs() > peak * 0.02).unwrap_or(0).saturating_sub(4);
    mono.drain(..start);
    finish(&mut mono);
    Ok(mono)
}

/// Series high-pass and low-pass for the cab's cut controls (4th order each).
pub struct Cuts {
    hp: [Biquad; 2],
    lp: [Biquad; 2],
}

impl Cuts {
    pub fn new() -> Self {
        Cuts { hp: [Biquad::default(); 2], lp: [Biquad::default(); 2] }
    }
    pub fn set(&mut self, low: f32, high: f32, sr: f32) {
        for b in self.hp.iter_mut() {
            b.c = Coef::highpass(low.max(10.0), 0.7071, sr);
        }
        for b in self.lp.iter_mut() {
            b.c = Coef::lowpass(high.min(sr * 0.45), 0.7071, sr);
        }
    }
    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        let mut y = x;
        for b in self.hp.iter_mut().chain(self.lp.iter_mut()) {
            y = b.run(y);
        }
        y
    }
    pub fn clear(&mut self) {
        for b in self.hp.iter_mut().chain(self.lp.iter_mut()) {
            b.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn direct(x: &[f32], h: &[f32]) -> Vec<f32> {
        (0..x.len()).map(|n| h.iter().enumerate().filter(|(k, _)| *k <= n).map(|(k, v)| v * x[n - k]).sum()).collect()
    }

    #[test]
    fn the_partitioned_convolver_equals_direct_convolution_after_one_block_of_latency() {
        let mut seed = 12345u32;
        let mut rnd = || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) as f32 / 8_388_608.0 - 1.0
        };
        let h: Vec<f32> = (0..1000).map(|i| rnd() * (-(i as f32) / 250.0).exp()).collect();
        let x: Vec<f32> = (0..3000).map(|_| rnd() * 0.5).collect();
        let want = direct(&x, &h);
        let mut c = Convolver::new();
        c.swap(Box::new(CabSet::new("t", &h, "t", &h, 48_000.0)));
        c.blend(0.0);
        let got: Vec<f32> = x.iter().map(|v| c.run(*v)).collect();
        let worst = (BLOCK..3000).map(|n| (got[n] - want[n - BLOCK]).abs()).fold(0.0, f32::max);
        assert!(worst < 1e-4, "max difference {worst}");
        assert!(got[..BLOCK].iter().all(|v| *v == 0.0), "output before one block of latency");
    }

    #[test]
    fn blending_two_irs_is_linear_in_the_blend() {
        let mut a = vec![0.0f32; 300];
        a[0] = 1.0;
        let mut b = vec![0.0f32; 300];
        b[5] = 0.5;
        let x: Vec<f32> = (0..2000).map(|i| (i as f32 * 0.05).sin()).collect();
        let run = |t: f32| {
            let mut c = Convolver::new();
            c.swap(Box::new(CabSet::new("a", &a, "b", &b, 48_000.0)));
            c.blend(t);
            x.iter().map(|v| c.run(*v)).collect::<Vec<f32>>()
        };
        let (y0, y1, y5) = (run(0.0), run(1.0), run(0.5));
        for n in 200..1800 {
            assert!((y5[n] - 0.5 * (y0[n] + y1[n])).abs() < 1e-4);
        }
        assert!((0..2000).any(|n| (y0[n] - y1[n]).abs() > 0.1), "the two mics must differ");
    }

    #[test]
    fn built_in_cabinets_roll_off_like_guitar_speakers_and_differ_by_microphone() {
        for cab in 0..CAB_NAMES.len() {
            let (a, b) = (builtin_ir(cab, 0, 48_000.0), builtin_ir(cab, 1, 48_000.0));
            let (ca, cb) = (response_curve(&a, 48_000.0), response_curve(&b, 48_000.0));
            let at = |c: &[f32], f: f32| c[((f / 30.0).ln() / (18_000.0f32 / 30.0).ln() * (CURVE_POINTS - 1) as f32).round() as usize];
            // the highs above 8 kHz and the lows below 50 Hz are far under the 1-3 kHz body
            assert!(at(&ca, 12_000.0) < at(&ca, 2000.0) - 18.0, "{}: highs only {} dB down", CAB_NAMES[cab], at(&ca, 2000.0) - at(&ca, 12_000.0));
            assert!(at(&ca, 35.0) < at(&ca, 2000.0) - if cab == 4 { 3.0 } else { 10.0 }, "{}: lows not rolled off", CAB_NAMES[cab]);
            let diff: f32 = ca.iter().zip(&cb).map(|(x, y)| (x - y).abs()).sum::<f32>() / CURVE_POINTS as f32;
            assert!(diff > 1.5, "{}: the two mics differ by only {diff} dB", CAB_NAMES[cab]);
            let e: f32 = a.iter().map(|v| v * v).sum::<f32>().sqrt();
            assert!((e - 0.45).abs() < 0.02);
        }
        // the four-by-twelve is darker than the open-back one-by-twelve
        let hi = |cab: usize| {
            let c = response_curve(&builtin_ir(cab, 0, 48_000.0), 48_000.0);
            c[45] - c[30]
        };
        assert!(hi(2) < hi(0), "vintage 4x12 should be darker than the open 1x12");
    }

    #[test]
    fn wav_impulse_responses_load_resample_and_refuse_garbage() {
        let dir = std::env::temp_dir().join(format!("amp_ir_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let spec = hound::WavSpec { channels: 2, sample_rate: 44_100, bits_per_sample: 24, sample_format: hound::SampleFormat::Int };
        let p = dir.join("ir.wav");
        {
            let mut w = hound::WavWriter::create(&p, spec).unwrap();
            for i in 0..4410 {
                let v = if i == 30 { 0.8 } else { 0.8 * (-(i as f32) / 400.0).exp() * if i % 7 == 0 { 0.2 } else { 0.0 } };
                let s = (v * 8_388_607.0) as i32;
                w.write_sample(s).unwrap();
                w.write_sample(0).unwrap();
            }
            w.finalize().unwrap();
        }
        let ir = load_wav(&p, 48_000.0).unwrap();
        assert!(ir.len() > 4410 && ir.len() <= MAX_IR, "{}", ir.len());
        let e: f32 = ir.iter().map(|v| v * v).sum::<f32>().sqrt();
        assert!((e - 0.45).abs() < 0.02);
        std::fs::write(dir.join("bad.wav"), b"RIFFnotawav").unwrap();
        assert!(load_wav(&dir.join("bad.wav"), 48_000.0).is_err());
        assert!(load_wav(&dir.join("missing.wav"), 48_000.0).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_convolver_allocates_nothing_while_running() {
        use crate::apps::studio::tests::alloc_guard;
        let mut c = Convolver::new();
        c.swap(Box::new(CabSet::new("a", &builtin_ir(2, 0, 48_000.0), "b", &builtin_ir(2, 1, 48_000.0), 48_000.0)));
        c.blend(0.3);
        let n = alloc_guard::count(|| {
            let mut s = 0.0;
            for i in 0..4000 {
                if i % 700 == 0 {
                    c.blend((i as f32 / 4000.0).min(1.0));
                }
                s += c.run((i as f32 * 0.02).sin());
            }
            s
        })
        .1;
        assert_eq!(n, 0, "convolver allocated {n} times");
    }
}
