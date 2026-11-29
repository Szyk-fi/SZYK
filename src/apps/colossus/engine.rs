//! COLOSSUS's synthesis engine: eight voices, each carrying two independent layers (I and II). A layer is the chain
//! VCO (saw, pulse, sub, noise) -> ring modulator -> high-pass -> low-pass -> VCA (+ a post-filter sine), with a
//! multi-stage envelope on the filter and on the amplifier, a sine LFO with delay, velocity and per-key aftertouch.
//! The ribbon, the bend lever and the brilliance control act on all voices; the stereo ensemble closes the chain.
//!
//! `Engine` is pure (no atomics, no buses) so tests drive it directly; `Processor` wraps it for the audio thread.

use super::dsp::*;
use super::params::*;
use crate::audio::AudioProcessor;
use crate::util::AtomicF32;
use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

pub const VOICES: usize = 8;
/// Control-rate chunk: filter coefficients, LFOs and the analog wander are updated every this many samples.
const CTRL: usize = 8;
/// Octaves of filter travel for a full-scale envelope level.
const ENV_OCT: f32 = 6.0;

/// Things that come from the player's hands and the patch bay rather than from a control.
#[derive(Clone, Copy, Debug)]
pub struct Ext {
    /// -1..1, the bend lever (panel, stick, MIDI)
    pub bend: f32,
    /// semitones of ribbon pitch, already smoothed
    pub rib_st: f32,
    /// octaves of ribbon filter sweep, already smoothed
    pub rib_oct: f32,
    /// V/Oct jack, semitones
    pub voct_st: f32,
    /// extra brilliance (stick up, right hand), octaves
    pub push_oct: f32,
    /// extra vibrato (left hand, mod wheel), 0..1
    pub vib: f32,
}

impl Default for Ext {
    fn default() -> Self {
        Ext { bend: 0.0, rib_st: 0.0, rib_oct: 0.0, voct_st: 0.0, push_oct: 0.0, vib: 0.0 }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct LayerBlock {
    pub gain: f32,
    pub pan: [f32; 2],
    /// semitones added to the note: footage, fine tune, bend, ribbon, V/Oct
    pub st: f32,
    pub saw: f32,
    pub pulse: f32,
    pub pw: f32,
    pub pwm: f32,
    pub sub: f32,
    pub noise: f32,
    pub ring: f32,
    pub ring_ratio: f32,
    pub ring_attack: f32,
    pub ring_decay: f32,
    pub sine: f32,
    pub hpf: f32,
    pub hres: f32,
    pub lpf: f32,
    pub lres: f32,
    pub key: f32,
    pub bright_oct: f32,
    pub f_il: f32,
    pub f_al: f32,
    pub f_a: f32,
    pub f_d: f32,
    pub f_r: f32,
    pub a_il: f32,
    pub a_al: f32,
    pub a_a: f32,
    pub a_d: f32,
    pub a_s: f32,
    pub a_r: f32,
    pub lfo_rate: f32,
    pub lfo_delay: f32,
    pub lfo_pit: f32,
    pub lfo_fil: f32,
    pub vel_lev: f32,
    pub vel_bri: f32,
    pub at_lev: f32,
    pub at_bri: f32,
    pub at_pit: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Block {
    pub l: [LayerBlock; 2],
    pub master: f32,
    pub split_mode: bool,
    pub split: u8,
    pub drift: f32,
    pub res_add: f32,
    pub chorus_mix: f32,
    pub chorus_rate: f32,
    pub chorus_depth: f32,
    pub sr: f32,
}

impl Block {
    /// Derive everything the audio loop needs from the (effective) control positions.
    pub fn new(n: &[f32; N_PARAMS], e: &Ext, sr: f32) -> Block {
        let r = |i: usize| real(i, n[i]);
        let mix = r(G_MIX);
        let th = (mix + 1.0) * std::f32::consts::FRAC_PI_4;
        let mix_gain = [th.cos() * std::f32::consts::SQRT_2, th.sin() * std::f32::consts::SQRT_2];
        let brill = r(G_BRILL) * 3.0;
        let mut b = Block {
            master: r(G_MASTER).powi(2) * 2.2,
            split_mode: r(G_MODE) >= 0.5,
            split: r(G_SPLIT) as u8,
            drift: r(G_DRIFT),
            res_add: r(G_RES) * 0.6,
            chorus_mix: r(G_CMIX),
            chorus_rate: r(G_CRATE),
            chorus_depth: r(G_CDEPTH),
            sr,
            ..Default::default()
        };
        let rmode = pick_of(RIBBON_MODES.len(), n[G_RMODE]);
        let bend_st = e.bend * r(G_BEND);
        let rib_st = if rmode != 1 { e.rib_st } else { 0.0 };
        let rib_oct = if rmode != 0 { e.rib_oct } else { 0.0 };
        for l in 0..2 {
            let p = |off: usize| real(lp(l, off), n[lp(l, off)]);
            let pn = |off: usize| n[lp(l, off)];
            let pan = p(L_PAN);
            let a = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
            let feet = [-12.0, 0.0, 12.0, 24.0][pick_of(4, pn(L_FEET))];
            let lb = &mut b.l[l];
            lb.gain = p(L_LEVEL).powi(2) * 1.4 * mix_gain[l];
            lb.pan = [a.cos() * std::f32::consts::SQRT_2, a.sin() * std::f32::consts::SQRT_2];
            lb.st = feet + p(L_FINE) / 100.0 + bend_st + rib_st + e.voct_st;
            lb.saw = p(L_SAW);
            lb.pulse = p(L_PULSE);
            lb.pw = p(L_WIDTH) / 100.0;
            lb.pwm = p(L_PWM);
            lb.sub = p(L_SUB);
            lb.noise = p(L_NOISE);
            lb.ring = p(L_RING);
            lb.ring_ratio = p(L_RPITCH);
            lb.ring_attack = p(L_RATK);
            lb.ring_decay = p(L_RDEC);
            lb.sine = p(L_SINE);
            lb.hpf = p(L_HPF);
            lb.hres = pn(L_HRES);
            lb.lpf = p(L_LPF);
            lb.lres = pn(L_LRES);
            lb.key = p(L_KEY);
            lb.bright_oct = brill + rib_oct + e.push_oct;
            lb.f_il = p(L_FIL);
            lb.f_al = p(L_FAL);
            lb.f_a = p(L_FA);
            lb.f_d = p(L_FD);
            lb.f_r = p(L_FR);
            lb.a_il = p(L_AIL);
            lb.a_al = p(L_AAL);
            lb.a_a = p(L_AA);
            lb.a_d = p(L_AD);
            lb.a_s = p(L_AS);
            lb.a_r = p(L_AR);
            lb.lfo_rate = p(L_LRATE);
            lb.lfo_delay = p(L_LDEL);
            lb.lfo_pit = p(L_LPIT).powi(2) * 1.2 + e.vib * 0.8;
            lb.lfo_fil = p(L_LFIL) * 2.0;
            lb.vel_lev = p(L_VLEV);
            lb.vel_bri = p(L_VBRI);
            lb.at_lev = p(L_TLEV);
            lb.at_bri = p(L_TBRI);
            lb.at_pit = p(L_TPIT);
        }
        b
    }

    fn layers_for(&self, note: u8) -> [bool; 2] {
        if self.split_mode {
            if note < self.split { [true, false] } else { [false, true] }
        } else {
            [true, true]
        }
    }
}

#[derive(Clone, Copy)]
struct Lv {
    on: bool,
    ph: f32,
    sub_ph: f32,
    ring_ph: f32,
    sine_ph: f32,
    vcf: Env,
    vca: Env,
    ring: Env,
    hp: Svf,
    lp: Svf,
    lfo_t: f32,
}

impl Lv {
    fn new(seed: f32) -> Lv {
        Lv { on: false, ph: seed, sub_ph: seed * 0.5, ring_ph: 0.0, sine_ph: seed * 0.3, vcf: Env::default(), vca: Env::default(), ring: Env::default(), hp: Svf::default(), lp: Svf::default(), lfo_t: 0.0 }
    }
}

#[derive(Clone, Copy)]
struct Voice {
    id: usize,
    note: u8,
    vel: f32,
    gate: bool,
    age: u64,
    t_on: f32,
    t_off: f32,
    press: f32,
    press_t: f32,
    drift: f32,
    drift_t: f32,
    drift_cnt: u32,
    rng: Rng,
    lv: [Lv; 2],
}

impl Voice {
    fn new(id: usize) -> Voice {
        let seed = |k: u32| ((scatter(id, 0, k) + 1.0) * 0.5).fract();
        Voice { id, note: 0, vel: 0.0, gate: false, age: 0, t_on: 0.0, t_off: 0.0, press: 0.0, press_t: 0.0, drift: 0.0, drift_t: 0.0, drift_cnt: 1, rng: Rng(0xA511_E9B3 ^ (id as u32 + 1).wrapping_mul(0x9E37_79B1)), lv: [Lv::new(seed(11)), Lv::new(seed(12))] }
    }
    fn active(&self) -> bool {
        self.lv[0].on || self.lv[1].on
    }
}

/// Envelope parameter sets of one layer for one voice: (filter, amplifier, ring).
fn envs(b: &LayerBlock, slow: f32, sr: f32) -> (EnvP, EnvP, EnvP) {
    let f = EnvP::new(-b.f_il, b.f_al, 0.0, -b.f_il, b.f_a, b.f_d, b.f_r, slow, sr);
    let a = EnvP::new(b.a_il, b.a_al, b.a_s, 0.0, b.a_a, b.a_d, b.a_r, slow, sr);
    let ring_decay = b.ring_decay;
    let mut r = EnvP::new(0.0, 1.0, 0.0, 0.0, b.ring_attack, if ring_decay.is_finite() { ring_decay } else { 1.0 }, b.a_r, slow, sr);
    if !ring_decay.is_finite() {
        r.hold = true;
        r.sl = 1.0;
    }
    (f, a, r)
}

/// What the screen and the mod outputs read after a block.
#[derive(Clone, Copy, Debug, Default)]
pub struct Tele {
    pub voices: usize,
    pub mask: u32,
    pub lfo: [f32; 2],
    /// filter envelope level of the newest voice per layer, -1..1
    pub env_f: [f32; 2],
    /// amplifier envelope level of the newest voice per layer
    pub env_a: [f32; 2],
    /// seconds since the newest note started, since its key came up, and whether the key is still down
    pub age: f32,
    pub rel: f32,
    pub gate: bool,
}

pub struct Engine {
    pub sr: f32,
    voices: [Voice; VOICES],
    lfo_ph: [f32; 2],
    ens: Ensemble,
    counter: u64,
    noise: Rng,
    pub tele: Tele,
}

#[inline]
fn soft_limit(x: f32) -> f32 {
    const KNEE: f32 = 0.6;
    let a = x.abs();
    if a <= KNEE { x } else { x.signum() * (KNEE + (1.0 - KNEE) * tanh_a((a - KNEE) / (1.0 - KNEE))) }
}

impl Engine {
    pub fn new() -> Engine {
        Engine { sr: 48_000.0, voices: std::array::from_fn(Voice::new), lfo_ph: [0.13, 0.57], ens: Ensemble::new(), counter: 0, noise: Rng(0x1234_5678), tele: Tele::default() }
    }

    pub fn active(&self) -> usize {
        self.voices.iter().filter(|v| v.active()).count()
    }

    /// Notes that are sounding (held or still in their release).
    pub fn sounding(&self) -> Vec<u8> {
        self.voices.iter().filter(|v| v.active()).map(|v| v.note).collect()
    }

    pub fn silence(&mut self) {
        for v in self.voices.iter_mut() {
            v.gate = false;
            for lv in v.lv.iter_mut() {
                lv.on = false;
                lv.vcf = Env::default();
                lv.vca = Env::default();
                lv.ring = Env::default();
                lv.hp.reset();
                lv.lp.reset();
            }
        }
        self.ens.reset();
    }

    fn pick_voice(&self, note: u8) -> usize {
        if let Some(i) = self.voices.iter().position(|v| v.active() && v.note == note) {
            return i;
        }
        if let Some(i) = self.voices.iter().position(|v| !v.active()) {
            return i;
        }
        let released = self.voices.iter().enumerate().filter(|(_, v)| !v.gate).min_by_key(|(_, v)| v.age).map(|(i, _)| i);
        released.unwrap_or_else(|| self.voices.iter().enumerate().min_by_key(|(_, v)| v.age).map(|(i, _)| i).unwrap_or(0))
    }

    pub fn note_on(&mut self, note: u8, vel: u8, blk: &Block) {
        let i = self.pick_voice(note);
        let on = blk.layers_for(note);
        self.counter += 1;
        let sr = self.sr;
        let v = &mut self.voices[i];
        v.note = note;
        v.vel = (vel as f32 / 127.0).clamp(0.0, 1.0);
        v.gate = true;
        v.age = self.counter;
        v.t_on = 0.0;
        v.t_off = 0.0;
        for l in 0..2 {
            let lv = &mut v.lv[l];
            if on[l] {
                let (f, a, r) = envs(&blk.l[l], 1.0, sr);
                if !lv.on {
                    lv.hp.reset();
                    lv.lp.reset();
                    lv.vcf = Env::default();
                    lv.vca = Env::default();
                    lv.ring = Env::default();
                }
                lv.on = true;
                lv.lfo_t = 0.0;
                lv.ring = Env::default();
                lv.vcf.gate_on(&f);
                lv.vca.gate_on(&a);
                lv.ring.gate_on(&r);
            } else if lv.on {
                lv.vcf.gate_off();
                lv.vca.gate_off();
                lv.ring.gate_off();
            }
        }
    }

    pub fn note_off(&mut self, note: u8) {
        for v in self.voices.iter_mut() {
            if v.active() && v.gate && v.note == note {
                v.gate = false;
                for lv in v.lv.iter_mut() {
                    lv.vcf.gate_off();
                    lv.vca.gate_off();
                    lv.ring.gate_off();
                }
            }
        }
    }

    /// Per-key pressure, 0..1 (polyphonic aftertouch). Moves only the voices playing that key.
    pub fn pressure(&mut self, note: u8, p: f32) {
        for v in self.voices.iter_mut() {
            if v.gate && v.note == note {
                v.press_t = p.clamp(0.0, 1.0);
            }
        }
    }

    /// Render `l.len()` frames (the two slices are the same length) into `l` and `r`, overwriting them.
    pub fn render(&mut self, blk: &Block, l: &mut [f32], r: &mut [f32]) {
        let sr = self.sr;
        let n = l.len().min(r.len());
        let mut i = 0;
        // the LFOs and the telemetry advance per chunk
        while i < n {
            let m = CTRL.min(n - i);
            let lfo = [(TAU * self.lfo_ph[0]).sin(), (TAU * self.lfo_ph[1]).sin()];
            for k in 0..2 {
                self.lfo_ph[k] = (self.lfo_ph[k] + blk.l[k].lfo_rate * m as f32 / sr).fract();
            }
            self.tele.lfo = lfo;
            let (lo, ro) = (&mut l[i..i + m], &mut r[i..i + m]);
            lo.fill(0.0);
            ro.fill(0.0);
            for v in self.voices.iter_mut() {
                if v.active() {
                    Self::voice_chunk(v, blk, lfo, sr, &mut self.noise, lo, ro);
                }
            }
            i += m;
        }
        let master = blk.master;
        for s in 0..n {
            let (a, b) = self.ens.process(l[s], r[s], blk.chorus_mix, blk.chorus_rate, blk.chorus_depth, sr);
            l[s] = soft_limit(a * master);
            r[s] = soft_limit(b * master);
        }
        // telemetry from the newest sounding voice
        let newest = self.voices.iter().filter(|v| v.active()).max_by_key(|v| v.age);
        let mut t = Tele { lfo: self.tele.lfo, ..Default::default() };
        t.voices = self.active();
        for (k, v) in self.voices.iter().enumerate() {
            if v.active() {
                t.mask |= 1 << k;
            }
        }
        if let Some(v) = newest {
            for q in 0..2 {
                t.env_f[q] = v.lv[q].vcf.x;
                t.env_a[q] = v.lv[q].vca.x;
            }
            t.age = v.t_on;
            t.rel = v.t_off;
            t.gate = v.gate;
        }
        self.tele = t;
    }

    fn voice_chunk(v: &mut Voice, blk: &Block, lfo: [f32; 2], sr: f32, noise: &mut Rng, lo: &mut [f32], ro: &mut [f32]) {
        let m = lo.len();
        let dt_s = m as f32 / sr;
        v.t_on += dt_s;
        if !v.gate {
            v.t_off += dt_s;
        }
        // pressure follows the finger over about 15 ms
        v.press += (v.press_t - v.press) * 0.1;
        // the analog wander: a slow random walk toward a new target every second or so
        v.drift_cnt = v.drift_cnt.saturating_sub(1);
        if v.drift_cnt == 0 {
            v.drift_t = v.rng.bi();
            v.drift_cnt = 4000 + (v.rng.next() % 4000);
        }
        v.drift += (v.drift_t - v.drift) * 0.0008;
        let at = ((v.press - 0.12) / 0.88).clamp(0.0, 1.0);
        for q in 0..2 {
            if !v.lv[q].on {
                continue;
            }
            let b = &blk.l[q];
            let slow = 1.0 + 0.07 * scatter(v.id, q, 5) * blk.drift;
            let (fp, ap, rp) = envs(b, slow, sr);
            let lv = &mut v.lv[q];
            // ---- control-rate values
            let lfo_gain = if b.lfo_delay <= 0.001 { 1.0 } else { (lv.lfo_t / b.lfo_delay).min(1.0) };
            lv.lfo_t += dt_s;
            let cents = (v.drift * 10.0 + scatter(v.id, q, 1) * 8.0) * blk.drift;
            let st = v.note as f32 + b.st + lfo[q] * lfo_gain * b.lfo_pit + cents / 100.0 + at * b.at_pit;
            let f = midi_hz(st);
            let dt = (f / sr).min(0.45);
            let pw = (b.pw + lfo[q] * b.pwm * 0.4).clamp(0.05, 0.95);
            let kt = b.key * (v.note as f32 - 60.0) / 12.0;
            let tol = scatter(v.id, q, 2) * 0.08 * blk.drift;
            let oct = kt + b.bright_oct + (v.vel - 0.6) * b.vel_bri * 3.0 + at * b.at_bri * 3.0 + lv.vcf.x * ENV_OCT + lfo[q] * lfo_gain * b.lfo_fil + tol;
            // the high-pass follows the same envelope, a little less (it thins the sound instead of opening it)
            let hc = SvfCoef::new(b.hpf * (oct * 0.6).exp2(), b.hres + blk.res_add * 0.5, sr);
            let lc = SvfCoef::new(b.lpf * oct.exp2(), b.lres + blk.res_add, sr);
            let touch = ((1.0 - b.vel_lev) + b.vel_lev * v.vel) * (1.0 + at * b.at_lev * 0.7);
            let amp_tol = 1.0 + scatter(v.id, q, 3) * 0.015 * blk.drift;
            let ring_inc = dt * b.ring_ratio;
            let sine_gain = 0.25 * b.sine;
            let layer_gain = b.gain * touch * amp_tol;
            for s in 0..m {
                lv.ph += dt;
                if lv.ph >= 1.0 {
                    lv.ph -= 1.0;
                }
                lv.sub_ph += dt * 0.5;
                if lv.sub_ph >= 1.0 {
                    lv.sub_ph -= 1.0;
                }
                lv.ring_ph = (lv.ring_ph + ring_inc).fract();
                lv.sine_ph += dt;
                if lv.sine_ph >= 1.0 {
                    lv.sine_ph -= 1.0;
                }
                let mut x = 0.0;
                if b.saw > 0.0 {
                    x += saw(lv.ph, dt) * 0.3 * b.saw;
                }
                if b.pulse > 0.0 {
                    x += pulse(lv.ph, pw, dt) * 0.3 * b.pulse;
                }
                if b.sub > 0.0 {
                    x += pulse(lv.sub_ph, 0.5, dt * 0.5) * 0.25 * b.sub;
                }
                if b.noise > 0.0 {
                    x += noise.bi() * 0.22 * b.noise;
                }
                let renv = lv.ring.tick(&rp);
                let a = b.ring * renv;
                if a > 1e-4 {
                    x = x * (1.0 - a) + x * (TAU * lv.ring_ph).sin() * 1.8 * a;
                }
                let (hp, _, _) = lv.hp.tick(x, &hc);
                let (_, _, lp) = lv.lp.tick(hp, &lc);
                lv.vcf.tick(&fp);
                let amp = lv.vca.tick(&ap);
                let mut y = lp;
                if sine_gain > 0.0 {
                    y += (TAU * lv.sine_ph).sin() * sine_gain;
                }
                y = y * amp * layer_gain;
                // the VCA's soft saturation
                y = tanh_a(y * 1.4) / 1.4;
                lo[s] += y * b.pan[0];
                ro[s] += y * b.pan[1];
            }
            if lv.vca.idle() && !v.gate {
                lv.on = false;
                lv.hp.reset();
                lv.lp.reset();
            }
        }
    }
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------- shared state and the audio thread

pub const N_CV: usize = 7;
pub const CV_NAMES: [&str; N_CV] = ["I Cutoff", "II Cutoff", "Brilliance", "Layer Mix", "Chorus Mix", "Ribbon", "Bend"];
pub const OUT_NAMES: [&str; 5] = ["LFO I", "LFO II", "Filter Env", "Amp Env", "Ribbon"];

fn cv_target(slot: usize) -> Option<usize> {
    Some(match slot {
        0 => lp(0, L_LPF),
        1 => lp(1, L_LPF),
        2 => G_BRILL,
        3 => G_MIX,
        4 => G_CMIX,
        _ => return None,
    })
}

pub struct Shared {
    pub vals: Vec<AtomicF32>,
    pub cv: Vec<Arc<AtomicF32>>,
    /// what is held, by MIDI note: velocity (0 is up) and pressure (0..255)
    pub key_vel: Vec<AtomicU8>,
    pub key_press: Vec<AtomicU8>,
    pub chan_at: AtomicF32,
    pub bend: AtomicF32,
    pub wheel: AtomicF32,
    pub hands: [AtomicF32; 2],
    pub push: AtomicF32,
    pub ribbon_x: AtomicF32,
    pub ribbon_on: AtomicBool,
    pub mix_level: Arc<AtomicF32>,
    pub ext_mix_level: Arc<AtomicF32>,
    pub output: Arc<Mutex<Vec<f32>>>,
    pub jacks: crate::modbus::ModuleJacks,
    pub peak: [AtomicF32; 2],
    pub voices: AtomicUsize,
    pub mask: AtomicU32,
    pub lfo: [AtomicF32; 2],
    pub env_f: [AtomicF32; 2],
    pub env_a: [AtomicF32; 2],
    pub age: AtomicF32,
    pub rel: AtomicF32,
    pub gate: AtomicBool,
    pub rib_out: AtomicF32,
    pub flush: AtomicBool,
}

impl Shared {
    pub fn new(mods: &crate::modbus::ModBus, name: &str, output: Arc<Mutex<Vec<f32>>>, mix: (Arc<AtomicF32>, Arc<AtomicF32>)) -> Shared {
        let jacks = crate::modbus::ModuleJacks::register(mods, name, crate::modbus::jack::ALL);
        let cv = CV_NAMES.iter().map(|n| mods.register(format!("{name}: {n}"))).collect();
        Shared {
            vals: defs().iter().map(|d| AtomicF32::new(d.def)).collect(),
            cv,
            key_vel: (0..128).map(|_| AtomicU8::new(0)).collect(),
            key_press: (0..128).map(|_| AtomicU8::new(0)).collect(),
            chan_at: AtomicF32::new(0.0),
            bend: AtomicF32::new(0.0),
            wheel: AtomicF32::new(0.0),
            hands: [AtomicF32::new(0.0), AtomicF32::new(0.0)],
            push: AtomicF32::new(0.0),
            ribbon_x: AtomicF32::new(0.5),
            ribbon_on: AtomicBool::new(false),
            mix_level: mix.0,
            ext_mix_level: mix.1,
            output,
            jacks,
            peak: [AtomicF32::new(0.0), AtomicF32::new(0.0)],
            voices: AtomicUsize::new(0),
            mask: AtomicU32::new(0),
            lfo: [AtomicF32::new(0.0), AtomicF32::new(0.0)],
            env_f: [AtomicF32::new(0.0), AtomicF32::new(0.0)],
            env_a: [AtomicF32::new(0.0), AtomicF32::new(0.0)],
            age: AtomicF32::new(0.0),
            rel: AtomicF32::new(0.0),
            gate: AtomicBool::new(false),
            rib_out: AtomicF32::new(0.0),
            flush: AtomicBool::new(false),
        }
    }

    pub fn n(&self, i: usize) -> f32 {
        self.vals[i].get()
    }
    pub fn set(&self, i: usize, v: f32) {
        self.vals[i].set(v.clamp(0.0, 1.0));
    }
    /// The control with its patched modulation input added.
    pub fn eff(&self, i: usize) -> f32 {
        let mut v = self.vals[i].get();
        if let Some(s) = (0..N_CV).find(|s| cv_target(*s) == Some(i)) {
            v += self.cv[s].get() * if i == G_MIX { 1.0 } else { 0.5 };
        }
        v.clamp(0.0, 1.0)
    }
}

pub struct Wiring {
    pub modbus: Arc<crate::modbus::ModBus>,
    pub src: [usize; 5],
}

const SCRATCH: usize = 1024;

pub struct Processor {
    sh: Arc<Shared>,
    eng: Engine,
    w: Wiring,
    seen: [u8; 128],
    trig: crate::modbus::TrigNote,
    jacks: crate::modbus::ModuleJacks,
    rib_ref: f32,
    rib_was: bool,
    rib: f32,
    bend_s: f32,
    master_prev: f32,
    raw_prev: f32,
    scratch: [Vec<f32>; 2],
}

impl Processor {
    pub fn new(sh: Arc<Shared>, w: Wiring) -> Processor {
        let jacks = sh.jacks.clone();
        Processor {
            sh,
            eng: Engine::new(),
            w,
            seen: [0; 128],
            trig: crate::modbus::TrigNote::new(),
            jacks,
            rib_ref: 0.5,
            rib_was: false,
            rib: 0.0,
            bend_s: 0.0,
            master_prev: 0.0,
            raw_prev: 0.0,
            scratch: [vec![0.0; SCRATCH], vec![0.0; SCRATCH]],
        }
    }
    pub fn engine(&self) -> &Engine {
        &self.eng
    }
}

impl AudioProcessor for Processor {
    fn process(&mut self, out: &mut [f32], channels: usize, rate: f32) {
        out.fill(0.0);
        if channels == 0 || !rate.is_finite() || rate < 1000.0 {
            return;
        }
        self.eng.sr = rate;
        let sh = Arc::clone(&self.sh);
        if sh.flush.swap(false, Ordering::Relaxed) {
            self.eng.silence();
            self.seen = [0; 128];
        }
        let frames = out.len() / channels;
        let block_s = frames as f32 / rate;
        // ---- controls and hands, once per block
        let mut n = [0.0f32; N_PARAMS];
        for (i, v) in n.iter_mut().enumerate() {
            *v = sh.eff(i);
        }
        let glide = real(G_RGLIDE, n[G_RGLIDE]);
        let span = real(G_RSPAN, n[G_RSPAN]);
        let touching = sh.ribbon_on.load(Ordering::Relaxed);
        let x = (sh.ribbon_x.get() + sh.cv[5].get() * 0.5).clamp(0.0, 1.0);
        if touching && !self.rib_was {
            // the first touch is the reference: no centre detent
            self.rib_ref = x;
        }
        self.rib_was = touching;
        let target = if touching { x - self.rib_ref } else { 0.0 };
        let a = 1.0 - (-block_s / glide.max(0.002)).exp();
        self.rib += (target - self.rib) * a;
        self.sh.rib_out.set(self.rib.clamp(-1.0, 1.0));
        let bend_target = (sh.bend.get() + sh.cv[6].get()).clamp(-1.0, 1.0);
        self.bend_s += (bend_target - self.bend_s) * (1.0 - (-block_s / 0.012).exp());
        let ext = Ext {
            bend: self.bend_s,
            rib_st: self.rib * span,
            rib_oct: self.rib * 3.0 * (span / 24.0).clamp(0.3, 1.5),
            voct_st: self.jacks.semitones(),
            push_oct: sh.push.get() * 2.0,
            vib: sh.wheel.get().max(sh.hands[0].get()),
        };
        let blk = Block::new(&n, &ext, rate);
        // ---- keys: the screen writes velocity and pressure per note; edges become note events
        let fired = self.jacks.poll_trig();
        let chan_at = sh.chan_at.get();
        for k in 0..128 {
            let vel = sh.key_vel[k].load(Ordering::Relaxed);
            if vel > 0 && self.seen[k] == 0 {
                self.trig.played(k as u8);
                self.eng.note_on(k as u8, vel, &blk);
            } else if vel == 0 && self.seen[k] > 0 {
                self.eng.note_off(k as u8);
            }
            self.seen[k] = vel;
            if vel > 0 {
                let p = (sh.key_press[k].load(Ordering::Relaxed) as f32 / 255.0).max(chan_at);
                self.eng.pressure(k as u8, p);
            }
        }
        for ev in self.trig.step(&self.jacks, fired, 0.0).into_iter().flatten() {
            match ev {
                crate::modbus::NoteEdge::On(nn) => self.eng.note_on(nn, 100, &blk),
                crate::modbus::NoteEdge::Off(nn) => self.eng.note_off(nn),
            }
        }
        // ---- render
        let (g0, g1) = self.jacks.level_span();
        let raw = 1.0;
        let master = (sh.mix_level.get() + sh.ext_mix_level.get()).clamp(0.0, 2.0);
        let m_from = self.master_prev;
        self.master_prev = master;
        let r_from = self.raw_prev;
        self.raw_prev = raw;
        let mut bus = sh.output.try_lock().ok();
        if let Some(b) = bus.as_mut() {
            b.clear();
        }
        let mut peak = [0.0f32; 2];
        let mut done = 0usize;
        while done < frames {
            let m = (frames - done).min(SCRATCH);
            let [sl, sr_] = &mut self.scratch;
            self.eng.render(&blk, &mut sl[..m], &mut sr_[..m]);
            for i in 0..m {
                let t = (done + i + 1) as f32 / frames as f32;
                let jack = g0 + (g1 - g0) * t;
                let gain = (m_from + (master - m_from) * t) * jack;
                let rawg = (r_from + (raw - r_from) * t) * jack;
                let (l, r) = (sl[i], sr_[i]);
                let (ol, or) = (if (l * gain).is_finite() { l * gain } else { 0.0 }, if (r * gain).is_finite() { r * gain } else { 0.0 });
                peak[0] = peak[0].max(ol.abs());
                peak[1] = peak[1].max(or.abs());
                let frame = &mut out[(done + i) * channels..(done + i + 1) * channels];
                if channels == 1 {
                    frame[0] = (ol + or) * 0.5;
                } else {
                    frame[0] = ol;
                    frame[1] = or;
                }
                if let Some(b) = bus.as_mut() {
                    b.push((l + r) * 0.5 * rawg);
                }
            }
            done += m;
        }
        sh.peak[0].set(peak[0]);
        sh.peak[1].set(peak[1]);
        let t = self.eng.tele;
        sh.voices.store(t.voices, Ordering::Relaxed);
        sh.mask.store(t.mask, Ordering::Relaxed);
        for q in 0..2 {
            sh.lfo[q].set(t.lfo[q]);
            sh.env_f[q].set(t.env_f[q]);
            sh.env_a[q].set(t.env_a[q]);
        }
        sh.gate.store(t.gate, Ordering::Relaxed);
        sh.age.set(t.age);
        sh.rel.set(t.rel);
        let f_env = t.env_f.iter().cloned().fold(0.0f32, f32::max).max(0.0);
        let a_env = t.env_a.iter().cloned().fold(0.0f32, f32::max);
        let vals = [t.lfo[0], t.lfo[1], f_env, a_env, self.rib.clamp(-1.0, 1.0)];
        for (i, v) in vals.iter().enumerate() {
            self.w.modbus.set_source(self.w.src[i], *v);
        }
    }
}
