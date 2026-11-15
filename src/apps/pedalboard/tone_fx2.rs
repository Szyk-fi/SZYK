//! Filter / synth pedals (step filter, random filter, vowel talker, pitch-tracked growl synth) and utilities
//! (wide mood stereo widener, clean buffer, swell volume, trance gate). Preallocated, finite, denormal-safe.

use super::defs::*;
use super::dsp::*;
use super::tone_fx::Zc;

fn div_secs(c: &Ctx, div: usize, free_hz: f32) -> f32 {
    // seconds per step: free rate, or a note length of the board tempo
    if div == 0 { 1.0 / free_hz.max(0.05) } else { 60.0 / c.bpm.max(20.0) * [1.0f32, 0.5, 0.25][(div - 1).min(2)] }
}

// ---------------------------------------------------------------- Step Filter
static STEPF_CTLS: [Ctl; 5] = [knob("RATE", 0.4, Unit::log(0.5, 12.0, " Hz")), knob("RANGE", 0.6, Unit::pct()), knob("RESO", 0.5, Unit::pct()), knob("MIX", 0.8, Unit::pct()), sw("SYNC", &["FREE", "1/4", "1/8", "1/16"], 0)];
const STEPS: [f32; 8] = [0.15, 0.55, 0.3, 0.85, 0.45, 1.0, 0.2, 0.65];
pub struct StepF { f: Svf, t: f32, i: usize, sm: Sm, side: usize }
impl StepF { pub fn new(sr: f32) -> Self { StepF { f: Svf::new(800.0, 2.0, sr), t: 0.0, i: 0, sm: Sm::new(0.3, 0.004, sr), side: 0 } } }
impl Pedal for StepF {
    fn set_right(&mut self, _sr: f32) { self.side = 3; self.i = 3; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let step = div_secs(c, v[4] as usize, v[0]) * c.sr;
        let q = 0.7 + 7.0 * v[2];
        let StepF { f, t, i, sm, .. } = self;
        for s in io.iter_mut() {
            *t += 1.0;
            if *t >= step { *t = 0.0; *i = (*i + 1) % 8; }
            let pos = sm.next(STEPS[*i]);
            let fc = 60.0 * (5000.0f32 / 60.0).powf((1.0 - 1.25 * v[1] * (1.0 - pos)).clamp(0.0, 1.0));
            f.set(fc.min(c.sr * 0.4), q, c.sr);
            let o = f.run(*s);
            *s = *s * (1.0 - v[3]) + o.lp * v[3] * (1.0 / (0.6 + 0.4 * q));
        }
    }
}
mk!(make_stepf, StepF);

// ---------------------------------------------------------------- Random Filter (sample & hold)
static RANDF_CTLS: [Ctl; 5] = [knob("RATE", 0.4, Unit::log(0.3, 16.0, " Hz")), knob("RESO", 0.5, Unit::pct()), knob("GLIDE", 0.4, Unit::pct()), knob("MIX", 0.8, Unit::pct()), sw("TYPE", &["LOW-PASS", "BAND-PASS"], 1)];
pub struct RandF { f: Svf, n: Noise, t: f32, tgt: f32, cur: f32, side: bool }
impl RandF { pub fn new(sr: f32) -> Self { RandF { f: Svf::new(800.0, 2.0, sr), n: Noise::new(321), t: 0.0, tgt: 0.5, cur: 0.5, side: false } } }
impl Pedal for RandF {
    fn set_right(&mut self, _sr: f32) { self.n = Noise::new(654); self.side = true; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let step = c.sr / v[0];
        let g = 1.0 - (-1.0 / (c.sr * (0.001 + 0.15 * v[2]))).exp();
        let q = 0.7 + 8.0 * v[1];
        let RandF { f, n, t, tgt, cur, .. } = self;
        for s in io.iter_mut() {
            *t += 1.0;
            if *t >= step { *t = 0.0; *tgt = n.uni(); }
            *cur += (*tgt - *cur) * g;
            f.set((200.0 * 20f32.powf(*cur)).min(c.sr * 0.4), q, c.sr);
            let o = f.run(*s);
            let w = if v[4] > 0.5 { o.bp * (0.5 + 0.5 * q * 0.3) } else { o.lp * (1.0 / (0.6 + 0.4 * q)) };
            *s = *s * (1.0 - v[3]) + w * v[3];
        }
    }
}
mk!(make_randf, RandF);

// ---------------------------------------------------------------- Vowel Talker
static VOWEL_CTLS: [Ctl; 5] = [knob("VOWEL", 0.0, Unit::lin(0.0, 4.0, "", 2)), knob("SWEEP", 0.3, Unit::pct()), knob("RATE", 0.35, Unit::log(0.2, 6.0, " Hz")), knob("MIX", 0.85, Unit::pct()), hknob("FOCUS", 0.5, Unit::pct())];
// formant triples (F1, F2, F3) for a e i o u
const FORM: [[f32; 3]; 5] = [[800.0, 1150.0, 2900.0], [400.0, 1700.0, 2600.0], [350.0, 2000.0, 2800.0], [450.0, 800.0, 2830.0], [325.0, 700.0, 2530.0]];
pub struct Vowel { f: [Svf; 3], ph: Phase, g: Env }
impl Vowel { pub fn new(sr: f32) -> Self { Vowel { f: [Svf::new(800.0, 6.0, sr), Svf::new(1150.0, 6.0, sr), Svf::new(2900.0, 6.0, sr)], ph: Phase(0.0), g: Env::new(0.005, 0.1, sr) } } }
impl Pedal for Vowel {
    fn set_right(&mut self, _sr: f32) { self.ph.0 = 0.5; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let q = 4.0 + 10.0 * v[4];
        let Vowel { f, ph, .. } = self;
        for s in io.iter_mut() {
            let pos = (v[0] + v[1] * 2.0 * sine(ph.step(v[2], c.sr))).clamp(0.0, 3.999);
            let i = pos as usize;
            let fr = pos - i as f32;
            let mut y = 0.0;
            let gains = [1.0f32, 0.7, 0.35];
            for k in 0..3 {
                let fc = FORM[i][k] + (FORM[i + 1][k] - FORM[i][k]) * fr;
                f[k].set(fc, q, c.sr);
                y += f[k].run(*s).bp * gains[k];
            }
            *s = *s * (1.0 - v[3]) + knee(y * 0.9, 2.0) * v[3];
        }
    }
}
mk!(make_vowel, Vowel);

// ---------------------------------------------------------------- Growl Synth (pitch-tracked oscillator)
static GROWL_CTLS: [Ctl; 6] = [knob("FILTER", 0.55, Unit::pct()), knob("BLEND", 0.7, Unit::pct()), knob("GLIDE", 0.3, Unit::pct()), knob("LEVEL", 0.5, Unit::db(-12.0, 12.0)), sw("WAVE", &["SAW", "SQUARE", "PULSE"], 0), sw("OCTAVE", &["-1", "0", "+1"], 1)];
pub struct Growl { zc: Zc, f: f32, ph: f32, env: Env, lp: Svf, dc: DcBlock }
impl Growl { pub fn new(sr: f32) -> Self { Growl { zc: Zc::new(sr), f: 110.0, ph: 0.0, env: Env::new(0.004, 0.12, sr), lp: Svf::new(1500.0, 1.0, sr), dc: DcBlock::default() } } }
impl Pedal for Growl {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let mul = [0.5f32, 1.0, 2.0][(v[5] as usize).min(2)];
        let gl = 1.0 - (-1.0 / (c.sr * (0.002 + 0.1 * v[2]))).exp();
        let lvl = db(v[3]);
        let Growl { zc, f, ph, env, lp, dc } = self;
        for s in io.iter_mut() {
            let x = *s;
            let p = zc.run(x);
            if p > 50.0 && p < 1000.0 { *f += (p - *f) * gl; }
            let e = env.run(x);
            *ph += (*f * mul / c.sr).min(0.45);
            *ph -= ph.floor();
            let o = match v[4] as usize { 0 => 2.0 * *ph - 1.0, 1 => if *ph < 0.5 { 1.0 } else { -1.0 }, _ => if *ph < 0.2 { 1.0 } else { -1.0 } };
            let fc = (150.0 + 5000.0 * v[0] * v[0] * (0.3 + (e * 6.0).min(1.0))).min(c.sr * 0.4);
            lp.set(fc, 1.2, c.sr);
            let y = lp.run(o).lp * (e * 8.0).min(1.0) * 0.5;
            let y = dc.run(y);
            *s = (x * (1.0 - v[1]) * 0.7 + y * v[1] * 1.5) * lvl;
        }
    }
}
mk!(make_growl, Growl);

// ================================================================ utility
// ---------------------------------------------------------------- Wide Mood
static WIDEM_CTLS: [Ctl; 4] = [knob("WIDTH", 0.6, Unit::pct()), knob("BASS KEEP", 0.5, Unit::log(60.0, 600.0, " Hz")), knob("LEVEL", 0.5, Unit::db(-12.0, 12.0)), knob("AIR", 0.4, Unit::pct())];
pub struct WideM { d: Delay, ap: [Ap1; 4], hp: OnePole, side: f32 }
impl WideM { pub fn new(sr: f32) -> Self { WideM { d: Delay::new((sr * 0.03) as usize), ap: [Ap1::default(); 4], hp: OnePole::lp(200.0, sr), side: 1.0 } } }
impl Pedal for WideM {
    fn set_right(&mut self, _sr: f32) { self.side = -1.0; }
    fn wide(&self) -> bool { true }
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        self.hp.set(v[1], c.sr);
        let lvl = db(v[2]);
        let t = (0.004 + 0.012 * v[3]) * c.sr;
        let WideM { d, ap, hp, side } = self;
        for s in io.iter_mut() {
            let x = *s;
            let hi = hp.highpass(x);
            d.push(hi);
            let mut y = d.cubic(t);
            for (k, st) in ap.iter_mut().enumerate() { y = st.run(y, 0.35 + 0.12 * k as f32); }
            *s = (x + *side * y * v[0] * 1.2) * lvl;
        }
    }
}
mk!(make_widem, WideM);

// ---------------------------------------------------------------- Clean Buffer
static BUF_CTLS: [Ctl; 4] = [knob("LEVEL", 0.5, Unit::db(-12.0, 12.0)), knob("TILT", 0.6, Unit::pct()), knob("HIGH CUT", 0.8, Unit::log(2000.0, 20000.0, " Hz")), knob("WARMTH", 0.3, Unit::pct())];
pub struct Buf { lo: Biquad, hi: Biquad, lp: OnePole, sat: f32 }
impl Buf { pub fn new(sr: f32) -> Self { Buf { lo: Biquad::lowshelf(250.0, 0.0, sr), hi: Biquad::highshelf(3000.0, 0.0, sr), lp: OnePole::lp(16000.0, sr), sat: 0.0 } } }
impl Pedal for Buf {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let tilt = (v[1] - 0.5) * 12.0;
        self.lo.retune(Biquad::lowshelf(250.0, -tilt, c.sr));
        self.hi.retune(Biquad::highshelf(3000.0, tilt, c.sr));
        self.lp.set(v[2].min(c.sr * 0.45), c.sr);
        let lvl = db(v[0]);
        let Buf { lo, hi, lp, sat } = self;
        let k = 1.0 + 3.0 * v[3];
        for s in io.iter_mut() {
            let y = hi.run(lo.run(*s));
            let y = lp.lowpass(y);
            *sat = k;
            *s = (y * k).tanh() / k * lvl;
        }
    }
}
mk!(make_buf, Buf);

// ---------------------------------------------------------------- Swell Volume
static SWELL_CTLS: [Ctl; 4] = [knob("ATTACK", 0.5, Unit::log(0.05, 3.0, " s")), knob("SENSE", 0.5, Unit::pct()), knob("LEVEL", 0.5, Unit::db(-12.0, 12.0)), knob("CURVE", 0.5, Unit::pct())];
pub struct Swell { fast: Env, slow: Env, g: f32, armed: bool, t: f32 }
impl Swell { pub fn new(sr: f32) -> Self { Swell { fast: Env::new(0.001, 0.05, sr), slow: Env::new(0.1, 0.4, sr), g: 1.0, armed: true, t: 1.0 } } }
impl Pedal for Swell {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let lvl = db(v[2]);
        let rate = 1.0 / (v[0] * c.sr);
        let pw = 0.5 + 2.0 * v[3];
        let Swell { fast, slow, g, armed, t } = self;
        for s in io.iter_mut() {
            let x = *s;
            let f = fast.run(x);
            let sl = slow.run(x);
            if *armed && f > sl * 1.5 + 0.003 + 0.2 * (1.0 - v[1]) * (1.0 - v[1]) { *t = 0.0; *armed = false; }
            if f < sl * 1.05 { *armed = true; }
            *t = (*t + rate).min(1.0);
            *g = t.powf(pw);
            *s = x * *g * lvl;
        }
    }
}
mk!(make_swell, Swell);

// ---------------------------------------------------------------- Trance Gate
static TRANCE_CTLS: [Ctl; 5] = [knob("RATE", 0.4, Unit::log(1.0, 16.0, " Hz")), knob("DEPTH", 0.9, Unit::pct()), knob("SMOOTH", 0.3, Unit::pct()), knob("MIX", 1.0, Unit::pct()), sw("PATTERN", &["PULSE", "GALLOP", "OFFBEAT", "SYNCOPATE"], 1)];
const PAT: [[f32; 8]; 4] = [[1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0], [1.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 0.0], [0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0], [1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0]];
pub struct Trance { t: f32, i: usize, g: f32 }
impl Trance { pub fn new(_sr: f32) -> Self { Trance { t: 0.0, i: 0, g: 1.0 } } }
impl Pedal for Trance {
    fn process(&mut self, io: &mut [f32], v: &[f32; MAXP], c: &Ctx) {
        let step = if c.tapped { 60.0 / c.bpm.max(20.0) * 0.25 * c.sr } else { c.sr / (v[0] * 2.0) };
        let pat = PAT[(v[4] as usize).min(3)];
        let sm = 1.0 - (-1.0 / (c.sr * (0.0005 + 0.03 * v[2]))).exp();
        let Trance { t, i, g } = self;
        for s in io.iter_mut() {
            *t += 1.0;
            if *t >= step { *t = 0.0; *i = (*i + 1) % 8; }
            let tgt = 1.0 - v[1] * (1.0 - pat[*i]);
            *g += (tgt - *g) * sm;
            *s = *s * (1.0 - v[3]) + *s * *g * v[3];
        }
    }
}
mk!(make_trance, Trance);

pub static DEFS: [PedalDef; 8] = [
    PedalDef { id: "step_filter", name: "Step Filter", cat: Cat::Filter, ctls: &STEPF_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x3D4F2A, 0xD6F5A6, 0x131D0A, 0xEBFFD0, 0xF1FFE0, 0x9CFF3D, Case::Rack), make: make_stepf,
        blurb: "A low-pass filter that hops through an eight-step pattern in time with the board." },
    PedalDef { id: "random_filter", name: "Random Filter", cat: Cat::Filter, ctls: &RANDF_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x4A3A66, 0xE0D0FF, 0x181028, 0xF1E9FF, 0xF6F0FF, 0xA77CFF, Case::Compact), make: make_randf,
        blurb: "Sample-and-hold filter that jumps to a new random cutoff on every tick." },
    PedalDef { id: "vowel_talker", name: "Vowel Talker", cat: Cat::Filter, ctls: &VOWEL_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x8A2E5A, 0xFFC4DE, 0x300A1E, 0xFFE3EF, 0xFFEEF5, 0xFF5C9C, Case::Round), make: make_vowel,
        blurb: "Three formant filters that make your guitar say A, E, I, O and U." },
    PedalDef { id: "growl_synth", name: "Growl Synth", cat: Cat::Filter, ctls: &GROWL_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x1F3D2B, 0x7CFF9B, 0x08150E, 0xD9FFE4, 0xE3FFEB, 0x7CFF9B, Case::Boutique), make: make_growl,
        blurb: "An oscillator that follows your pitch and opens with your picking, for single-note synth leads." },
    PedalDef { id: "wide_mood", name: "Wide Mood", cat: Cat::Utility, ctls: &WIDEM_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x405468, 0xD4E4F7, 0x141D28, 0xEAF3FF, 0xF1F7FF, 0x7FB8FF, Case::Slab), make: make_widem,
        blurb: "Spreads a mono signal across the stereo field while keeping the bass in the centre." },
    PedalDef { id: "clean_buffer", name: "Clean Buffer", cat: Cat::Utility, ctls: &BUF_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x55606B, 0xE3E8EE, 0x1B2128, 0xF3F6F9, 0xF7F9FB, 0x9FB3C8, Case::Compact), make: make_buf,
        blurb: "A transparent line driver with level, a tilt control, a top-end rolloff and a touch of warmth." },
    PedalDef { id: "swell_volume", name: "Swell Volume", cat: Cat::Utility, ctls: &SWELL_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x6B5B2E, 0xFBEAB0, 0x241D08, 0xFFF4CF, 0xFFF8E0, 0xFFD23F, Case::Tall), make: make_swell,
        blurb: "Takes the pick off every note and lets it bloom in like a hand on a volume dial." },
    PedalDef { id: "trance_gate", name: "Trance Gate", cat: Cat::Utility, ctls: &TRANCE_CTLS, trails: false, aux: None, ramp_face: false,
        look: look(0x1E1E2E, 0x5CF2FF, 0x08080F, 0xDDFBFF, 0xE6FCFF, 0x5CF2FF, Case::Wide), make: make_trance,
        blurb: "Chops the sound into a rhythmic pattern that locks to the board tempo." },
];
