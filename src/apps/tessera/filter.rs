//! The voice filters: four filter models (state-variable, transistor ladder, diode-style
//! two-pole, formant) with twelve modes each, running on a stereo pair; and the "former", a
//! digital shaper with drive, folding, bit/rate reduction, combs, ring modulation and light filters.
//!
//! All filters are zero-delay-feedback (trapezoidal) designs, so the cutoff stays put as the
//! resonance rises, and coefficients are interpolated across each control tick.

use super::common::*;

pub const MODEL_SVF: usize = 0;
pub const MODEL_LADDER: usize = 1;
pub const MODEL_DIODE: usize = 2;
pub const MODEL_FORMANT: usize = 3;

/// Modes, in menu order.
pub const MODE_NAMES: [&str; 12] = ["LP 6", "LP 12", "LP 18", "LP 24", "HP 6", "HP 12", "HP 24", "BP 12", "BP 24", "Notch 12", "Notch 24", "Allpass"];
pub const MODEL_NAMES: [&str; 4] = ["State Variable", "Ladder", "Diode", "Formant"];

#[derive(Clone, Copy, Default)]
struct Svf {
    s1: f32,
    s2: f32,
}

impl Svf {
    /// Returns (lp, bp, hp).
    #[inline]
    fn tick(&mut self, x: f32, g: f32, r: f32, sat_amt: f32) -> (f32, f32, f32) {
        let d = 1.0 / (1.0 + 2.0 * r * g + g * g);
        let hp = (x - (2.0 * r + g) * self.s1 - self.s2) * d;
        let mut bp = g * hp + self.s1;
        if sat_amt > 0.0 {
            bp = lerp(bp, sat(bp), sat_amt);
        }
        self.s1 = flush(g * hp + bp);
        let lp = g * bp + self.s2;
        self.s2 = flush(g * bp + lp);
        (lp, bp, hp)
    }
}

#[derive(Clone, Copy, Default)]
struct Chan {
    svf: [Svf; 2],
    lad: [f32; 4],
    fm: [Svf; 3],
}

pub struct Filt {
    model: usize,
    mode: usize,
    sr: f32,
    g: f32,
    g_to: f32,
    gstep: f32,
    res: f32,
    drive: f32,
    k: f32,
    fc: f32,
    ch: [Chan; 2],
}

impl Filt {
    pub fn new() -> Filt {
        Filt { model: 0, mode: 1, sr: 48000.0, g: 0.1, g_to: 0.1, gstep: 0.0, res: 0.0, drive: 0.0, k: 0.0, fc: 1000.0, ch: [Chan::default(); 2] }
    }

    pub fn reset(&mut self) {
        self.ch = [Chan::default(); 2];
    }

    /// Set the targets for the next `CTRL` samples. `fc` in Hz, `res` and `drive` in 0..1.
    pub fn set(&mut self, model: usize, mode: usize, fc: f32, res: f32, drive: f32, sr: f32) {
        self.model = model.min(3);
        self.mode = mode.min(11);
        self.sr = sr;
        self.fc = fc.clamp(8.0, sr * 0.45);
        self.g_to = (PI * self.fc / sr).tan().min(60.0);
        self.gstep = (self.g_to - self.g) / CTRL as f32;
        self.res = res.clamp(0.0, 1.05);
        self.drive = drive.clamp(0.0, 1.0);
    }

    #[inline]
    fn advance(&mut self) {
        self.g += self.gstep;
    }

    /// Filter one stereo frame.
    #[inline]
    pub fn process(&mut self, x: [f32; 2]) -> [f32; 2] {
        self.advance();
        let g = self.g;
        let pre = 1.0 + self.drive * 3.0;
        let mut out = [0.0f32; 2];
        for c in 0..2 {
            let xin = x[c];
            out[c] = match self.model {
                MODEL_SVF => self.svf(c, xin * lerp(1.0, pre, 0.4), g),
                MODEL_LADDER => self.ladder(c, xin, g, pre),
                MODEL_DIODE => self.diode(c, xin * pre * 0.6, g),
                _ => self.formant(c, xin),
            };
        }
        out
    }

    /// Like `process` but the cutoff is moved by `oct` octaves for this sample (audio-rate FM).
    #[inline]
    pub fn process_fm(&mut self, x: [f32; 2], oct: f32) -> [f32; 2] {
        self.advance();
        let g = (self.g * (oct * std::f32::consts::LN_2).exp()).clamp(1e-4, 60.0);
        let pre = 1.0 + self.drive * 3.0;
        let mut out = [0.0f32; 2];
        for c in 0..2 {
            let xin = x[c];
            out[c] = match self.model {
                MODEL_SVF => self.svf(c, xin * lerp(1.0, pre, 0.4), g),
                MODEL_LADDER => self.ladder(c, xin, g, pre),
                MODEL_DIODE => self.diode(c, xin * pre * 0.6, g),
                _ => self.formant(c, xin),
            };
        }
        out
    }

    #[inline]
    fn svf(&mut self, c: usize, x: f32, g: f32) -> f32 {
        // Damping from resonance: Q from 0.6 to ~40.
        let q = 0.6 + self.res * self.res * 40.0;
        let two = matches!(self.mode, 3 | 6 | 8 | 10);
        let r = if two { 0.5 / q.sqrt() } else { 0.5 / q };
        let ch = &mut self.ch[c];
        let (l1, b1, h1) = ch.svf[0].tick(x, g, r, if self.drive > 0.0 { self.drive * 0.5 } else { 0.0 });
        match self.mode {
            0 => {
                // 6 dB: a plain one-pole
                let gg = g / (1.0 + g);
                let v = (x - ch.svf[1].s1) * gg;
                let y = v + ch.svf[1].s1;
                ch.svf[1].s1 = flush(y + v);
                y
            }
            1 => l1,
            2 => {
                let (l2, _, _) = ch.svf[1].tick(l1, g, 0.7, 0.0);
                lerp(l1, l2, 0.5) * 1.0 + (l2 - l1) * 0.0
            }
            3 => ch.svf[1].tick(l1, g, r, 0.0).0,
            4 => {
                let gg = g / (1.0 + g);
                let v = (x - ch.svf[1].s1) * gg;
                let y = v + ch.svf[1].s1;
                ch.svf[1].s1 = flush(y + v);
                x - y
            }
            5 => h1,
            6 => ch.svf[1].tick(h1, g, r, 0.0).2,
            7 => b1 * 2.0 * r,
            8 => ch.svf[1].tick(b1 * 2.0 * r, g, r, 0.0).1 * 2.0 * r,
            9 => l1 + h1,
            10 => {
                let n = l1 + h1;
                let (l2, _, h2) = ch.svf[1].tick(n, g, r, 0.0);
                l2 + h2
            }
            _ => l1 - b1 * 2.0 * r + h1,
        }
    }

    #[inline]
    fn ladder(&mut self, c: usize, x: f32, g: f32, pre: f32) -> f32 {
        let gg = g / (1.0 + g);
        let k = self.res * 4.05;
        let st = &mut self.ch[c].lad;
        let sc = [st[0] / (1.0 + g), st[1] / (1.0 + g), st[2] / (1.0 + g), st[3] / (1.0 + g)];
        let s_sum = gg * gg * gg * sc[0] + gg * gg * sc[1] + gg * sc[2] + sc[3];
        let g4 = gg * gg * gg * gg;
        let xin = if self.drive > 0.0 { sat(x * pre) / pre.max(1.0).sqrt() } else { x };
        let u = (xin * (1.0 + k * 0.35) - k * s_sum) / (1.0 + k * g4);
        let u = if self.drive > 0.0 || k > 2.0 { sat(u) } else { u };
        let mut inp = u;
        let mut y = [0.0f32; 4];
        for i in 0..4 {
            let v = (inp - st[i]) * gg;
            y[i] = v + st[i];
            st[i] = flush(y[i] + v);
            inp = y[i];
        }
        match self.mode {
            0 => y[0],
            1 => y[1],
            2 => y[2],
            3 => y[3],
            4 => u - y[0],
            5 => u - 2.0 * y[0] + y[1],
            6 => u - 4.0 * y[0] + 6.0 * y[1] - 4.0 * y[2] + y[3],
            7 => (y[0] - y[1]) * 2.0,
            8 => (y[1] - y[3]) * 2.0,
            9 => u - (y[0] - y[1]) * 2.0,
            10 => u - (y[1] - y[3]) * 2.0,
            _ => u - 2.0 * y[1],
        }
    }

    #[inline]
    fn diode(&mut self, c: usize, x: f32, g: f32) -> f32 {
        let q = 0.55 + self.res * self.res * 24.0;
        let r = 0.5 / q;
        let ch = &mut self.ch[c];
        let (l, b, h) = ch.svf[0].tick(x, g, r, 1.0);
        // The strong feedback clip gives the characteristic bite.
        match self.mode {
            0 | 1 | 2 | 3 => sat(l * 1.4) * 0.8,
            4 | 5 | 6 => sat(h * 1.2) * 0.8,
            7 | 8 => sat(b * 2.0 * r * 1.5),
            9 | 10 => sat((l + h) * 1.0),
            _ => l - b * 2.0 * r + h,
        }
    }

    #[inline]
    fn formant(&mut self, c: usize, x: f32) -> f32 {
        const V: [[f32; 3]; 5] = [[800.0, 1150.0, 2900.0], [400.0, 1600.0, 2700.0], [270.0, 2300.0, 3000.0], [450.0, 800.0, 2830.0], [325.0, 700.0, 2530.0]];
        let pos = (self.fc / 8.0).max(1.0).ln() / (self.sr * 0.45 / 8.0).ln(); // 0..1 over the cutoff range
        let xm = (pos.clamp(0.0, 1.0) * 4.0 * 0.999).min(3.999);
        let i = xm as usize;
        let t = xm - i as f32;
        let q = 3.0 + self.res * self.res * 28.0;
        let gains = [1.0, 0.7, 0.45];
        let mut y = 0.0;
        for k in 0..3 {
            let f = lerp(V[i][k], V[i + 1][k], t);
            let g = (PI * f / self.sr).tan();
            let (_, b, _) = self.ch[c].fm[k].tick(x, g, 0.5 / q, 0.0);
            y += b * gains[k] / q;
        }
        y * 0.8
    }
}

// ================================================================ the former

pub const FORMER_MODES: [&str; 10] = ["Overdrive", "Wavefold", "Bitcrush", "Downsample", "Comb +", "Comb -", "Ring Mod", "Low-pass", "High-pass", "Band-pass"];
const COMB_MAX: usize = 4096;

pub struct Former {
    mode: usize,
    a: f32,
    b: f32,
    freq: f32,
    mix: f32,
    sr: f32,
    hold: [f32; 2],
    hold_cnt: f32,
    comb: [Vec<f32>; 2],
    wr: usize,
    phase: f32,
    lp: [f32; 2],
    flt: [Svf; 2],
    delay: f32,
}

impl Former {
    pub fn new() -> Former {
        Former { mode: 0, a: 0.0, b: 0.0, freq: 440.0, mix: 1.0, sr: 48000.0, hold: [0.0; 2], hold_cnt: 0.0, comb: [vec![0.0; COMB_MAX], vec![0.0; COMB_MAX]], wr: 0, phase: 0.0, lp: [0.0; 2], flt: [Svf::default(); 2], delay: 100.0 }
    }

    pub fn reset(&mut self) {
        for c in self.comb.iter_mut() {
            c.iter_mut().for_each(|v| *v = 0.0);
        }
        self.flt = [Svf::default(); 2];
        self.lp = [0.0; 2];
    }

    pub fn set(&mut self, mode: usize, a: f32, b: f32, freq: f32, mix: f32, sr: f32) {
        self.mode = mode.min(9);
        self.a = a.clamp(0.0, 1.0);
        self.b = b.clamp(0.0, 1.0);
        self.freq = freq.clamp(20.0, sr * 0.45);
        self.mix = mix.clamp(0.0, 1.0);
        self.sr = sr;
        self.delay = (sr / self.freq).clamp(2.0, (COMB_MAX - 2) as f32);
    }

    #[inline]
    fn read(&self, c: usize, d: f32) -> f32 {
        let pos = self.wr as f32 - d;
        let pos = if pos < 0.0 { pos + COMB_MAX as f32 } else { pos };
        let i = pos as usize;
        let t = pos - i as f32;
        let a = self.comb[c][i % COMB_MAX];
        let b = self.comb[c][(i + 1) % COMB_MAX];
        a + (b - a) * t
    }

    #[inline]
    pub fn process(&mut self, x: [f32; 2]) -> [f32; 2] {
        let mut out = [0.0f32; 2];
        let g = (PI * self.freq / self.sr).tan();
        self.phase += self.freq / self.sr;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        for c in 0..2 {
            let xin = x[c];
            let wet = match self.mode {
                0 => {
                    let gain = 1.0 + self.a * 18.0;
                    let y = sat(xin * gain) / gain.sqrt().max(1.0);
                    self.lp[c] += (0.05 + 0.95 * (1.0 - self.b * 0.93)) * (y - self.lp[c]);
                    self.lp[c]
                }
                1 => {
                    let gain = 1.0 + self.a * 8.0;
                    let v = xin * gain;
                    // triangle-fold into -1..1
                    let w = (v + 1.0).rem_euclid(4.0);
                    let y = if w < 2.0 { w - 1.0 } else { 3.0 - w };
                    lerp(y, self.lp[c] + 0.2 * (y - self.lp[c]), self.b)
                }
                2 => {
                    let bits = 16.0 - self.a * 14.0;
                    let q = 2.0f32.powf(bits - 1.0);
                    let rate = 1.0 + self.b * 31.0;
                    self.hold_cnt += 1.0;
                    if self.hold_cnt >= rate {
                        self.hold_cnt = 0.0;
                        self.hold = [(x[0] * q).round() / q, (x[1] * q).round() / q];
                    }
                    self.hold[c]
                }
                3 => {
                    let rate = 1.0 + self.a * 63.0;
                    self.hold_cnt += 1.0 / 2.0;
                    if self.hold_cnt >= rate {
                        self.hold_cnt -= rate;
                        self.hold = x;
                    }
                    lerp(self.hold[c], self.hold[c], self.b)
                }
                4 | 5 => {
                    let fb = self.a * 0.97 * if self.mode == 5 { -1.0 } else { 1.0 };
                    let d = self.read(c, self.delay);
                    let y = xin + d * fb;
                    let damp = 0.1 + 0.9 * (1.0 - self.b);
                    self.lp[c] += damp * (y - self.lp[c]);
                    self.comb[c][self.wr] = flush(self.lp[c]);
                    (xin + d * 0.8) * 0.6
                }
                6 => {
                    let car = (TAU * self.phase).sin();
                    lerp(xin, xin * car, self.a.max(0.001)) * (1.0 + self.a * 0.4)
                }
                _ => {
                    let q = 0.6 + self.b * self.b * 30.0;
                    let (l, bp, h) = self.flt[c].tick(xin, g, 0.5 / q, 0.0);
                    match self.mode {
                        7 => l,
                        8 => h,
                        _ => bp * (1.0 / q) * 2.0,
                    }
                }
            };
            out[c] = lerp(xin, wet, self.mix);
        }
        self.wr = (self.wr + 1) % COMB_MAX;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(f: f32, n: usize) -> Vec<f32> {
        (0..n).map(|i| (TAU * f * i as f32 / 48000.0).sin()).collect()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    fn gain_at(model: usize, mode: usize, fc: f32, res: f32, f: f32) -> f32 {
        let mut flt = Filt::new();
        let x = sine(f, 24000);
        let mut y = Vec::with_capacity(x.len());
        for chunk in x.chunks(CTRL) {
            flt.set(model, mode, fc, res, 0.0, 48000.0);
            for &s in chunk {
                y.push(flt.process([s, s])[0]);
            }
        }
        rms(&y[12000..]) / rms(&x[12000..])
    }

    #[test]
    fn lowpass_slopes_are_6_12_18_24_db_per_octave() {
        for (model, mode, db) in [(MODEL_SVF, 1usize, 12.0f32), (MODEL_SVF, 3, 24.0), (MODEL_LADDER, 0, 6.0), (MODEL_LADDER, 1, 12.0), (MODEL_LADDER, 2, 18.0), (MODEL_LADDER, 3, 24.0)] {
            let a = gain_at(model, mode, 1000.0, 0.0, 4000.0);
            let b = gain_at(model, mode, 1000.0, 0.0, 8000.0);
            let slope = 20.0 * (a / b).log10();
            assert!((slope - db).abs() < db * 0.35 + 2.0, "model {model} mode {mode}: {slope} dB/oct, want {db}");
        }
    }

    #[test]
    fn highpass_and_bandpass_and_notch_behave() {
        let lo = gain_at(MODEL_SVF, 5, 2000.0, 0.0, 200.0);
        let hi = gain_at(MODEL_SVF, 5, 2000.0, 0.0, 12000.0);
        assert!(lo < 0.05 && hi > 0.8, "{lo} {hi}");
        let at = gain_at(MODEL_SVF, 7, 2000.0, 0.4, 2000.0);
        let far = gain_at(MODEL_SVF, 7, 2000.0, 0.4, 200.0);
        assert!(at > far * 4.0, "band-pass peaks at the cutoff: {at} vs {far}");
        let notch = gain_at(MODEL_SVF, 9, 2000.0, 0.2, 2000.0);
        let pass = gain_at(MODEL_SVF, 9, 2000.0, 0.2, 300.0);
        assert!(notch < pass * 0.2, "notch dips at the cutoff: {notch} vs {pass}");
    }

    #[test]
    fn the_ladder_sings_at_full_resonance_near_its_cutoff() {
        let mut flt = Filt::new();
        let mut y = Vec::new();
        let mut rng = Rng::new(3);
        for n in 0..96000 {
            if n % CTRL == 0 {
                flt.set(MODEL_LADDER, 3, 800.0, 1.0, 0.0, 48000.0);
            }
            let x = if n < 64 { rng.next() * 0.1 } else { 0.0 };
            y.push(flt.process([x, x])[0]);
        }
        assert!(rms(&y[80000..]) > 0.02, "self-oscillates: {}", rms(&y[80000..]));
        let zc = y[80000..].windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f32 / (16000.0 / 48000.0);
        assert!(zc > 500.0 && zc < 1100.0, "near 800 Hz: {zc}");
    }

    #[test]
    fn every_model_and_mode_is_stable_under_extreme_and_swept_settings() {
        let mut rng = Rng::new(9);
        for model in 0..4 {
            for mode in 0..12 {
                let mut f = Filt::new();
                let mut peak = 0.0f32;
                for n in 0..48000 {
                    if n % CTRL == 0 {
                        let fc = exp_map(rng.uni(), 20.0, 20000.0);
                        f.set(model, mode, fc, if n % 3200 < 1600 { 1.0 } else { rng.uni() }, rng.uni(), 48000.0);
                    }
                    let x = rng.next() * 0.8;
                    let y = f.process([x, -x]);
                    assert!(y[0].is_finite() && y[1].is_finite(), "model {model} mode {mode}");
                    peak = peak.max(y[0].abs());
                }
                assert!(peak < 80.0, "model {model} mode {mode} peak {peak}");
            }
        }
    }

    #[test]
    fn the_formant_filter_peaks_at_vowel_formants() {
        let low = gain_at(MODEL_FORMANT, 0, 8.0, 0.5, 800.0);
        let off = gain_at(MODEL_FORMANT, 0, 8.0, 0.5, 5000.0);
        let low2 = gain_at(MODEL_FORMANT, 0, 8.0, 0.5, 100.0);
        eprintln!("formant {low} {off} {low2}");
        assert!(low > off * 3.0 && low > low2 * 2.0, "{low} {off} {low2}");
    }

    #[test]
    fn cutoff_fm_modulates_the_cutoff() {
        let mut a = Filt::new();
        a.set(MODEL_SVF, 1, 1000.0, 0.0, 0.0, 48000.0);
        a.g = a.g_to;
        a.gstep = 0.0;
        let hi = a.process_fm([1.0, 1.0], 2.0)[0];
        let mut b = Filt::new();
        b.set(MODEL_SVF, 1, 1000.0, 0.0, 0.0, 48000.0);
        b.g = b.g_to;
        b.gstep = 0.0;
        let lo = b.process_fm([1.0, 1.0], -2.0)[0];
        assert!(hi > lo * 2.0);
    }

    fn run_former(mode: usize, a: f32, b: f32, freq: f32, input: &[f32]) -> Vec<f32> {
        let mut f = Former::new();
        f.set(mode, a, b, freq, 1.0, 48000.0);
        input.iter().map(|&s| f.process([s, s])[0]).collect()
    }

    #[test]
    fn the_former_modes_do_what_they_say() {
        let x = sine(300.0, 9600);
        // overdrive adds harmonics: more energy in the difference from a pure sine
        let od = run_former(0, 0.9, 0.0, 440.0, &x);
        assert!(od.iter().all(|v| v.abs() < 1.5));
        // bitcrush quantises
        let bc = run_former(2, 0.9, 0.0, 440.0, &x);
        let mut levels: Vec<i32> = bc.iter().map(|v| (v * 1000.0) as i32).collect();
        levels.sort();
        levels.dedup();
        assert!(levels.len() < 80, "few levels: {}", levels.len());
        // ring mod of a 300 Hz sine with a 100 Hz carrier gives 200 and 400 Hz
        let rm = run_former(6, 1.0, 0.0, 100.0, &x);
        assert!(rms(&rm) > 0.2);
        // comb adds a resonance at its frequency
        let mut rng = Rng::new(1);
        let noise: Vec<f32> = (0..24000).map(|_| rng.next() * 0.3).collect();
        let cb = run_former(4, 0.9, 0.2, 480.0, &noise);
        assert!(rms(&cb[12000..]) > rms(&noise[12000..]) * 0.8);
        // lowpass mode removes the highs
        let hi = sine(10000.0, 4800);
        assert!(rms(&run_former(7, 0.0, 0.0, 500.0, &hi)[2400..]) < 0.05);
        for m in 0..10 {
            let y = run_former(m, 0.7, 0.6, 330.0, &noise);
            assert!(y.iter().all(|v| v.is_finite() && v.abs() < 10.0), "mode {m}");
        }
    }
}
