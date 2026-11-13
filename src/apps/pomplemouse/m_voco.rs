//! VOCO: a vocoder and formant voice synthesizer. Eight carrier voices (detuned saw or pulse with breath) are shaped
//! either by a 14-band channel vocoder that listens to the voice input or to a built-in talking source, or by three
//! formant resonators set to a vowel you can sweep and modulate. Inspired by the sound of the small keyboard vocoders
//! and robot-voice effects.

use super::dsp::*;
use super::model::*;
use super::params::*;

slots! {
    MODE: pick("Mode", &["VOCODER", "FORMANT"], 0).g(0),
    CARRIER: pick("Carrier", &["SAW", "PULSE", "SAW+HISS"], 0).g(0),
    DETUNE: amt("Detune", 0.3).g(0),
    NOISE: amt("Breath", 0.15).g(0),
    SHIFT: lin("Formant Shift", -12.0, 12.0, "st", 0.0).g(1),
    BAND: amt("Bandwidth", 0.5).g(1),
    FOLLOW: time("Follower", 0.005, 0.5, 0.04).g(1),
    INGAIN: amt("Input Gain", 0.6).g(1),
    SOURCE: pick("Source", &["VOICE IN", "SPEECH", "BOTH"], 2).g(1),
    VOWEL: lin("Vowel", 0.0, 4.0, "", 0.0).g(1),
    VOW_RATE: exp("Vowel LFO", 0.1, 8.0, "Hz", 0.8).g(3),
    VOW_DEPTH: amt("Vowel Depth", 0.0).g(3),
    SIBIL: amt("Sibilance", 0.3).g(1),
    ATTACK: time("Attack", 0.001, 2.0, 0.02).g(2).sl(),
    RELEASE: time("Release", 0.02, 4.0, 0.3).g(2).sl(),
    VIBRATO: amt("Vibrato", 0.0).g(3),
    DRY: amt("Dry Carrier", 0.0).g(4),
    TILT: bi("Brightness", 0.0).g(4),
    SPEECH_RATE: exp("Speech Rate", 0.5, 8.0, "Hz", 2.5).g(3),
    LEVEL: amt("Level", 0.8).g(4),
}

const N: usize = 8;
const BANDS: usize = 14;
const VOWELS: [[f32; 3]; 5] = [[800.0, 1150.0, 2900.0], [400.0, 1700.0, 2600.0], [270.0, 2140.0, 2950.0], [450.0, 800.0, 2830.0], [325.0, 700.0, 2700.0]];

/// The three formants at a vowel position 0 (A) .. 4 (U), interpolated.
pub fn formants(pos: f32) -> [f32; 3] {
    let p = pos.clamp(0.0, 4.0);
    let i = (p.floor() as usize).min(3);
    let t = p - i as f32;
    std::array::from_fn(|k| VOWELS[i][k] * (1.0 - t) + VOWELS[i + 1][k] * t)
}

fn band_centre(i: usize) -> f32 {
    150.0 * (7500.0f32 / 150.0).powf(i as f32 / (BANDS - 1) as f32)
}

#[derive(Clone, Copy)]
struct V {
    p1: Phase,
    p2: Phase,
    env: Env,
    vel: f32,
    inc: f32,
}

pub struct Voco {
    sr: f32,
    book: Book<N>,
    v: [V; N],
    mode_formant: bool,
    carrier: usize,
    detune: f32,
    noise: f32,
    shift: f32,
    q: f32,
    follow: f32,
    ingain: f32,
    source: usize,
    vowel: f32,
    vow_hz: f32,
    vow_depth: f32,
    sibil: f32,
    vibrato: f32,
    dry: f32,
    tilt: f32,
    speech_hz: f32,
    level: f32,
    bend: f32,
    ana: [Svf; BANDS],
    syn: [Svf; BANDS],
    env: [f32; BANDS],
    fm: [Svf; 3],
    sp_fm: [Svf; 3],
    sp_ph: Phase,
    sp_syl: Phase,
    sp_amp: f32,
    sp_idx: usize,
    sp_vow: f32,
    hf_env: f32,
    hp: OnePole,
    tilt_lp: OnePole,
    vib: Lfo,
    vowl: Lfo,
    vow_v: f32,
    rng: Rng,
    ctl: u32,
    tel: Tel,
    att_a: f32,
    rel_a: f32,
}

impl Voco {
    pub fn new() -> Self {
        let v = V { p1: Phase::default(), p2: Phase::default(), env: Env::default(), vel: 1.0, inc: 0.0 };
        Voco {
            sr: 48_000.0,
            book: Book::default(),
            v: [v; N],
            mode_formant: false,
            carrier: 0,
            detune: 0.0,
            noise: 0.0,
            shift: 0.0,
            q: 6.0,
            follow: 0.04,
            ingain: 0.5,
            source: 2,
            vowel: 0.0,
            vow_hz: 0.8,
            vow_depth: 0.0,
            sibil: 0.0,
            vibrato: 0.0,
            dry: 0.0,
            tilt: 0.0,
            speech_hz: 2.5,
            level: 0.8,
            bend: 0.0,
            ana: [Svf::default(); BANDS],
            syn: [Svf::default(); BANDS],
            env: [0.0; BANDS],
            fm: [Svf::default(); 3],
            sp_fm: [Svf::default(); 3],
            sp_ph: Phase::default(),
            sp_syl: Phase::default(),
            sp_amp: 0.0,
            sp_idx: 0,
            sp_vow: 0.0,
            hf_env: 0.0,
            hp: OnePole::default(),
            tilt_lp: OnePole::default(),
            vib: Lfo::new(19),
            vowl: Lfo::new(23),
            vow_v: 0.0,
            rng: Rng::new(51),
            ctl: 0,
            tel: Tel::default(),
            att_a: 0.1,
            rel_a: 0.001,
        }
    }

    fn tune_bands(&mut self) {
        let k = (self.shift / 12.0).exp2();
        for i in 0..BANDS {
            let c = band_centre(i);
            self.ana[i].set(c, self.q, self.sr);
            self.syn[i].set((c * k).min(self.sr * 0.42), self.q, self.sr);
        }
    }
}

const SYLLABLE_VOWELS: [f32; 8] = [0.0, 3.0, 1.0, 2.0, 0.4, 4.0, 1.6, 2.6];

impl Model for Voco {
    fn set(&mut self, n: &[f32], c: &Ctx) {
        let r = |s: usize| rs(7, n, s);
        let new_q = 3.0 + r(BAND) * 10.0;
        let new_shift = r(SHIFT);
        let rate_changed = (c.sr - self.sr).abs() > 1.0;
        self.sr = c.sr;
        self.mode_formant = r(MODE) >= 0.5;
        self.carrier = r(CARRIER) as usize;
        self.detune = r(DETUNE);
        self.noise = r(NOISE);
        self.follow = r(FOLLOW);
        self.ingain = r(INGAIN);
        self.source = r(SOURCE) as usize;
        self.vowel = r(VOWEL);
        self.vow_hz = r(VOW_RATE);
        self.vow_depth = r(VOW_DEPTH);
        self.sibil = r(SIBIL);
        self.vibrato = r(VIBRATO);
        self.dry = r(DRY);
        self.tilt = r(TILT);
        self.speech_hz = r(SPEECH_RATE);
        self.level = r(LEVEL);
        self.bend = c.bend_st;
        self.att_a = 1.0 - (-1.0 / (0.0012 * c.sr)).exp();
        self.rel_a = coef_t(self.follow, c.sr).min(0.5);
        for v in self.v.iter_mut() {
            v.env.set(r(ATTACK), 0.2, 1.0, r(RELEASE), c.sr);
        }
        if (new_q - self.q).abs() > 1e-4 || (new_shift - self.shift).abs() > 1e-4 || rate_changed {
            self.q = new_q;
            self.shift = new_shift;
            self.tune_bands();
        }
    }

    fn note_on(&mut self, note: u8, vel: f32, _legato: bool, _accent: bool) {
        let i = self.book.alloc(note, N);
        self.v[i].vel = 0.5 + 0.5 * vel;
        self.v[i].env.on();
    }

    fn note_off(&mut self, note: u8) {
        for i in 0..N {
            if self.book.state[i] == 2 && self.book.note[i] == note {
                self.v[i].env.off();
            }
        }
        self.book.release(note, false);
    }

    fn all_off(&mut self) {
        for v in self.v.iter_mut() {
            v.env.kill();
        }
        self.book.clear();
        for i in 0..BANDS {
            self.ana[i].clear();
            self.syn[i].clear();
            self.env[i] = 0.0;
        }
    }

    fn render(&mut self, l: &mut [f32], r: &mut [f32], input: &[f32]) {
        let sr = self.sr;
        let any = self.book.count() > 0;
        if !any && self.env.iter().all(|e| *e < 1e-5) && !self.mode_formant {
            l.fill(0.0);
            r.fill(0.0);
            return;
        }
        let tilt_a = pole_a(2500.0, sr);
        for i in 0..l.len() {
            if self.ctl % 8 == 0 {
                self.vow_v = self.vowl.run(self.vow_hz * 8.0, 0, sr);
                let vib = self.vib.run(5.4 * 8.0, 0, sr) * self.vibrato * 0.5;
                for k in 0..N {
                    if self.book.state[k] != 0 {
                        self.v[k].inc = (midi_hz(self.book.note[k] as f32 + self.bend + vib) / sr).min(0.4);
                    }
                }
                let pos = (self.vowel + self.vow_v * self.vow_depth * 2.0).clamp(0.0, 4.0);
                let f = formants(pos);
                let kk = (self.shift / 12.0).exp2();
                for j in 0..3 {
                    self.fm[j].set((f[j] * kk).min(sr * 0.4), 5.0 + self.q * 0.6 + j as f32 * 3.0, sr);
                }
                // the talking source: a syllable clock steps through its vowels
                let st = self.speech_hz * 8.0 / sr;
                if self.sp_syl.step(st) {
                    self.sp_idx = (self.sp_idx + 1) % 8;
                    self.sp_amp = 1.0;
                    self.sp_vow = SYLLABLE_VOWELS[self.sp_idx];
                }
                let sf = formants(self.sp_vow);
                for j in 0..3 {
                    self.sp_fm[j].set(sf[j], 7.0 + j as f32 * 2.0, sr);
                }
            }
            self.ctl = self.ctl.wrapping_add(1);
            // ---- carrier
            let mut car = 0.0;
            for k in 0..N {
                if self.book.state[k] == 0 {
                    continue;
                }
                let v = &mut self.v[k];
                let e = v.env.run();
                if v.env.idle() {
                    self.book.free(k);
                    continue;
                }
                v.p1.step(v.inc);
                v.p2.step(v.inc * (1.0 + self.detune * 0.012));
                let s = if self.carrier == 1 { 0.5 * (pulse(v.p1.p, v.inc, 0.35) + pulse(v.p2.p, v.inc, 0.65)) } else { 0.5 * (saw(v.p1.p, v.inc) + saw(v.p2.p, v.inc)) };
                car += s * e * v.vel;
            }
            let hiss = if self.carrier == 2 { 0.25 } else { 0.0 } + self.noise * 0.3;
            car += self.rng.next() * hiss * car.abs().min(1.0).max(if any { 0.2 } else { 0.0 });
            car *= 0.25;
            // ---- the shaped output
            let out = if self.mode_formant {
                let mut s = 0.0;
                let g = [1.0, 0.75, 0.4];
                for j in 0..3 {
                    s += self.fm[j].run(car).1 * g[j];
                }
                s * 0.4
            } else {
                // modulator
                let ext = if input.is_empty() { 0.0 } else { input[i.min(input.len() - 1)] } * self.ingain * 4.0;
                let speech = {
                    let g = self.sp_ph.step(110.0 / sr);
                    let _ = g;
                    self.sp_amp *= 0.99996;
                    let src = saw(self.sp_ph.p, 110.0 / sr) * (0.6 + 0.4 * self.sp_amp) + self.rng.next() * 0.1 * self.sp_amp;
                    let mut s = 0.0;
                    for j in 0..3 {
                        s += self.sp_fm[j].run(src).1 * [1.0, 0.8, 0.5][j];
                    }
                    s * 0.35
                };
                let modu = match self.source {
                    0 => ext,
                    1 => speech,
                    _ => ext + speech,
                };
                let mut acc = 0.0;
                for b in 0..BANDS {
                    let m = self.ana[b].run(modu).1;
                    let a = m.abs();
                    let c = if a > self.env[b] { self.att_a } else { self.rel_a };
                    self.env[b] += (a - self.env[b]) * c;
                    self.env[b] = flush(self.env[b]);
                    let y = self.syn[b].run(car).1;
                    acc += y * self.env[b].min(2.0);
                }
                // sibilance: noise gated by the modulator's highest band
                self.hf_env += (self.env[BANDS - 1] + self.env[BANDS - 2] - self.hf_env) * 0.01;
                let hiss = self.hp.hp(self.rng.next(), 0.6) * self.hf_env.min(1.0) * self.sibil * if any { 1.0 } else { 0.0 };
                acc * 3.0 + hiss * 0.5
            };
            let mut o = out + car * self.dry * 2.0;
            // brightness tilt: a one-pole split blended back
            let lo = self.tilt_lp.lp(o, tilt_a);
            o = lo + (o - lo) * (1.0 + self.tilt) ;
            let o = o * self.level;
            l[i] = o;
            r[i] = o;
        }
        let fpos = (self.vowel + self.vow_v * self.vow_depth * 2.0).clamp(0.0, 4.0);
        self.tel = Tel { cut: formants(fpos)[0], env: self.v.iter().map(|v| v.env.lvl).fold(0.0, f32::max), aux: fpos / 4.0 };
    }

    fn voices(&self) -> usize {
        self.book.count()
    }

    fn tel(&self) -> Tel {
        self.tel
    }
}
