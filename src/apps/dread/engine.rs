//! DREAD's shared state and its audio-thread engine.
//!
//! `Shared` holds every control as a normalised atomic, the note queue from the UI thread, the expression inputs and
//! the telemetry the screen draws (a ring of the last output samples, the peak, the voice count). `Engine` is the
//! audio side: it plays notes in six modes (poly, mono, legato, drone, arp, hit), runs up to 8 voices of up to 32
//! unison oscillators each through the mod matrix and macros, then the effects bus and the limiter.
//!
//! Real-time rules: `process` takes no lock and allocates nothing; every buffer is built in `Engine::new`.
#![allow(dead_code)]

use super::dsp::*;
use super::fx::*;
use super::params::*;
use super::voice::*;
use std::sync::atomic::{AtomicU32, Ordering::*};

pub const ID: &str = "dread";
pub const NAME: &str = "Dread";
pub const N_VOICES: usize = 8;
pub const SCOPE_N: usize = 4096;

/// A float that can be shared between threads.
pub struct Af(AtomicU32);
impl Af {
    pub fn new(x: f32) -> Af {
        Af(AtomicU32::new(x.to_bits()))
    }
    #[inline]
    pub fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Relaxed))
    }
    #[inline]
    pub fn set(&self, x: f32) {
        self.0.store(x.to_bits(), Relaxed)
    }
}

const QN: usize = 512;
/// Single-producer single-consumer event ring (the UI thread writes, the audio thread reads), lock free.
pub struct EventQ {
    slots: Vec<AtomicU32>,
    head: AtomicU32,
    tail: AtomicU32,
}
pub const EV_ON: u32 = 1;
pub const EV_OFF: u32 = 2;
impl EventQ {
    pub fn new() -> EventQ {
        EventQ { slots: (0..QN).map(|_| AtomicU32::new(0)).collect(), head: AtomicU32::new(0), tail: AtomicU32::new(0) }
    }
    pub fn push(&self, kind: u32, note: u8, vel: u8) {
        let h = self.head.load(Relaxed);
        let t = self.tail.load(Acquire);
        if h.wrapping_sub(t) as usize >= QN {
            return;
        }
        self.slots[h as usize % QN].store(kind << 16 | (note as u32) << 8 | vel as u32, Relaxed);
        self.head.store(h.wrapping_add(1), Release);
    }
    pub fn pop(&self) -> Option<(u32, u8, u8)> {
        let t = self.tail.load(Relaxed);
        if t == self.head.load(Acquire) {
            return None;
        }
        let v = self.slots[t as usize % QN].load(Relaxed);
        self.tail.store(t.wrapping_add(1), Release);
        Some((v >> 16, (v >> 8) as u8, v as u8))
    }
}

/// Expression inputs (set by the UI thread each frame)
pub const X_STICKX: usize = 0;
pub const X_STICKY: usize = 1;
pub const X_HANDL: usize = 2;
pub const X_HANDR: usize = 3;
pub const X_WHEEL: usize = 4;
pub const X_AT: usize = 5;
pub const X_PRESS: usize = 6;
pub const X_BEND: usize = 7;
/// Mod-bus inputs: cutoff, then the five macros
pub const N_EXT: usize = 6;
/// Mod outputs
pub const N_MODS: usize = 6;
pub const MOD_NAMES: [&str; N_MODS] = ["Dread: Env", "Dread: LFO 1", "Dread: LFO 2", "Dread: Evolve", "Dread: Level", "Dread: Gate"];

pub struct Shared {
    pub v: Vec<Af>,
    pub q: EventQ,
    pub expr: [Af; 8],
    pub ext: [Af; N_EXT],
    /// semitones from the V/Oct jack, added to every voice's pitch
    pub voct: Af,
    /// the key last struck, for a bare gate on the Trig jack
    pub last_note: AtomicU32,
    pub tempo: Af,
    pub panic: AtomicU32,
    pub scope_l: Vec<Af>,
    pub scope_r: Vec<Af>,
    pub scope_pos: AtomicU32,
    pub peak: Af,
    pub reduction: Af,
    pub voices: AtomicU32,
    pub mods: [Af; N_MODS],
    pub blocks: AtomicU32,
}

impl Shared {
    pub fn new() -> Shared {
        Shared {
            v: defs().iter().map(|d| Af::new(d.def)).collect(),
            q: EventQ::new(),
            expr: std::array::from_fn(|_| Af::new(0.0)),
            ext: std::array::from_fn(|_| Af::new(0.0)),
            voct: Af::new(0.0),
            last_note: AtomicU32::new(60),
            tempo: Af::new(110.0),
            panic: AtomicU32::new(0),
            scope_l: (0..SCOPE_N).map(|_| Af::new(0.0)).collect(),
            scope_r: (0..SCOPE_N).map(|_| Af::new(0.0)).collect(),
            scope_pos: AtomicU32::new(0),
            peak: Af::new(0.0),
            reduction: Af::new(1.0),
            voices: AtomicU32::new(0),
            mods: std::array::from_fn(|_| Af::new(0.0)),
            blocks: AtomicU32::new(0),
        }
    }
    pub fn n(&self, i: usize) -> f32 {
        let x = self.v[i].get();
        if x.is_finite() {
            x.clamp(0.0, 1.0)
        } else {
            defs()[i].def
        }
    }
    pub fn set(&self, i: usize, n: f32) {
        if i < N_PARAMS {
            self.v[i].set(if n.is_finite() { n.clamp(0.0, 1.0) } else { defs()[i].def });
        }
    }
    pub fn pick(&self, i: usize) -> usize {
        value(i, self.n(i)) as usize
    }
    pub fn val(&self, i: usize) -> f32 {
        value(i, self.n(i))
    }
    pub fn note_on(&self, note: u8, vel: u8) {
        self.last_note.store(note.min(127) as u32, Relaxed);
        self.q.push(EV_ON, note.min(127), vel.clamp(1, 127));
    }
    pub fn note_off(&self, note: u8) {
        self.q.push(EV_OFF, note.min(127), 0);
    }
    pub fn defaults(&self) {
        for (i, d) in defs().iter().enumerate() {
            self.v[i].set(d.def);
        }
    }
    /// The last `n` output samples (mono), oldest first, into `out`.
    pub fn scope_mono(&self, out: &mut [f32]) {
        let n = out.len().min(SCOPE_N);
        let end = self.scope_pos.load(Relaxed) as usize;
        for i in 0..n {
            let idx = (end + SCOPE_N - n + i) % SCOPE_N;
            out[i] = (self.scope_l[idx].get() + self.scope_r[idx].get()) * 0.5;
        }
    }
    pub fn scope_stereo(&self, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len()).min(SCOPE_N);
        let end = self.scope_pos.load(Relaxed) as usize;
        for i in 0..n {
            let idx = (end + SCOPE_N - n + i) % SCOPE_N;
            l[i] = self.scope_l[idx].get();
            r[i] = self.scope_r[idx].get();
        }
    }
}

#[inline]
pub fn midi_hz(m: f32) -> f32 {
    440.0 * ((m - 69.0) / 12.0).exp2()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Poly,
    Mono,
    Legato,
    Drone,
    Arp,
    Hit,
}
impl Mode {
    fn of(i: usize) -> Mode {
        [Mode::Poly, Mode::Mono, Mode::Legato, Mode::Drone, Mode::Arp, Mode::Hit][i.min(5)]
    }
}

struct Arp {
    clock: f32,
    step: u32,
    count: u32,
    pending: [(u8, f32); 8],
    n_pending: usize,
    rng: Rng,
}

pub struct Engine {
    sr: f32,
    tb: &'static Tables,
    voices: Vec<Voice>,
    amp_prev: [f32; N_VOICES],
    eff: [f32; N_PARAMS],
    first: bool,
    lfo2: Lfo,
    evolve: Evolve,
    rng: Rng,
    held: [u8; 32],
    held_vel: [u8; 32],
    held_n: usize,
    latched: [bool; 128],
    last_mode: Mode,
    arp: Arp,
    /// process calls left of a STOP: the output fades out in the first, is held at zero after it, and the effects are emptied each time
    hush: u32,
    voct: f32,
    serial: u32,
    // fx
    grit: Grit,
    df: DriveFold,
    impact: Impact,
    imp_low: SvfCoef,
    imp_sub: SvfCoef,
    freezer: Freezer,
    ens: Ensemble,
    dly: MultiDelay,
    hall: Hall,
    abyss: Abyss,
    lim: Limiter,
    hall_in: (f32, f32),
    pub peak_hold: f32,
    out_gain: f32,
    ceil_lin: f32,
    // per-block fx controls
    fxc: FxCtl,
}

#[derive(Clone, Copy, Default)]
struct FxCtl {
    bits: f32,
    rate: f32,
    grit_mix: f32,
    drive: f32,
    fold: f32,
    impact: f32,
    freeze: bool,
    spec_mix: f32,
    ens_mix: f32,
    ens_depth: f32,
    ens_rate: f32,
    dly_mix: f32,
    dly_time: f32,
    dly_fb: f32,
    dly_tone: f32,
    dly_spread: f32,
    hall_mix: f32,
    abyss_mix: f32,
    width: f32,
    gain: f32,
    ceil: f32,
}

impl Engine {
    pub fn new(sr: f32) -> Engine {
        let tb = tables();
        let sr = if sr.is_finite() && sr >= 8000.0 { sr } else { 48_000.0 };
        let mut e = Engine {
            sr,
            tb,
            voices: (0..N_VOICES).map(|i| Voice::new(0xD3EAD + i as u32 * 977)).collect(),
            amp_prev: [0.0; N_VOICES],
            eff: [0.0; N_PARAMS],
            first: true,
            lfo2: Lfo::new(0xBEEF),
            evolve: Evolve::new(0xFACE),
            rng: Rng::new(0xD0D0),
            held: [0; 32],
            held_vel: [0; 32],
            held_n: 0,
            latched: [false; 128],
            last_mode: Mode::Poly,
            hush: 0,
            voct: 0.0,
            arp: Arp { clock: 0.0, step: 0, count: 0, pending: [(0, 0.0); 8], n_pending: 0, rng: Rng::new(0xA49) },
            serial: 1,
            grit: Grit::default(),
            df: DriveFold::new(),
            impact: Impact::default(),
            imp_low: SvfCoef::new(140.0, 0.707, sr),
            imp_sub: SvfCoef::new(80.0, 0.707, sr),
            freezer: Freezer::new(),
            ens: Ensemble::new(),
            dly: MultiDelay::new(sr),
            hall: Hall::new(sr),
            abyss: Abyss::new(sr),
            lim: Limiter::new(),
            hall_in: (0.0, 0.0),
            peak_hold: 0.0,
            out_gain: 0.0,
            ceil_lin: 0.8,
            fxc: FxCtl::default(),
        };
        e.set_sr(sr);
        e
    }

    pub fn set_sr(&mut self, sr: f32) {
        if !(sr.is_finite() && sr >= 8000.0) {
            return;
        }
        self.sr = sr;
        self.imp_low = SvfCoef::new(140.0, 0.707, sr);
        self.imp_sub = SvfCoef::new(80.0, 0.707, sr);
        self.hall.set_sr(sr);
        self.abyss.set_sr(sr);
    }

    /// Stops every voice at once and empties the delay and reverb lines (the shell's stop).
    pub fn silence(&mut self) {
        for v in self.voices.iter_mut() {
            for e in v.env.iter_mut() {
                e.kill();
            }
            v.active = false;
            v.gate = false;
        }
        self.held_n = 0;
        self.latched = [false; 128];
        self.arp.n_pending = 0;
        self.dly.clear();
        self.hall.clear();
        self.abyss.clear();
        self.hush = 3;
    }

    /// A note from outside the event queue (the Trig jack), on the audio thread.
    pub fn play(&mut self, sh: &Shared, note: u8, vel: u8, on: bool) {
        let mode = Mode::of(value(ix(P::Mode), sh.n(ix(P::Mode))) as usize);
        let nv = (value(ix(P::Voices), sh.n(ix(P::Voices))) as usize + 1).min(N_VOICES);
        let sync = value(ix(P::Lfo1Sync), sh.n(ix(P::Lfo1Sync))) as usize == 1;
        if on {
            self.note_on(note, vel, mode, if matches!(mode, Mode::Mono | Mode::Legato) { 1 } else { nv }, sync);
        } else {
            self.note_off(note, mode);
        }
    }

    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.active).count()
    }

    // ---------------------------------------------------------------- notes

    fn alloc(&self, nv: usize) -> usize {
        if let Some(i) = (0..nv).find(|&i| !self.voices[i].active) {
            return i;
        }
        let mut best = 0;
        let mut key = f32::MAX;
        for i in 0..nv {
            let v = &self.voices[i];
            let k = if v.gate { 2.0 + v.age as f32 * 1e-6 } else { v.env[0].level };
            if k < key {
                key = k;
                best = i;
            }
        }
        best
    }

    fn trigger(&mut self, vi: usize, note: u8, vel: f32, glide: bool, one_shot: bool, retrigger: bool) {
        self.serial = self.serial.wrapping_add(1);
        let serial = self.serial;
        let v = &mut self.voices[vi];
        let fresh = !v.active;
        v.age = serial;
        if fresh {
            v.wake(serial);
        }
        v.note = note;
        v.target = note as f32;
        if !glide || fresh {
            v.pitch = v.target;
        }
        v.vel = vel;
        v.rand = self.rng.bi();
        v.gate = true;
        v.active = true;
        if retrigger || fresh {
            for e in v.env.iter_mut() {
                e.gate_on(one_shot);
            }
            v.strike();
        }
    }

    fn release_note(&mut self, note: u8) {
        for v in self.voices.iter_mut() {
            if v.active && v.gate && v.note == note {
                v.gate = false;
                for e in v.env.iter_mut() {
                    e.gate_off();
                }
            }
        }
    }

    fn all_off(&mut self) {
        for v in self.voices.iter_mut() {
            if v.gate {
                v.gate = false;
                for e in v.env.iter_mut() {
                    e.gate_off();
                }
            }
        }
        self.held_n = 0;
        self.latched = [false; 128];
        self.arp.n_pending = 0;
        self.arp.clock = 0.0;
        self.arp.step = 0;
        self.arp.count = 0;
    }

    fn held_add(&mut self, note: u8, vel: u8) {
        self.held_remove(note);
        if self.held_n < 32 {
            self.held[self.held_n] = note;
            self.held_vel[self.held_n] = vel;
            self.held_n += 1;
        }
    }
    fn held_remove(&mut self, note: u8) {
        if let Some(p) = self.held[..self.held_n].iter().position(|&n| n == note) {
            for i in p..self.held_n - 1 {
                self.held[i] = self.held[i + 1];
                self.held_vel[i] = self.held_vel[i + 1];
            }
            self.held_n -= 1;
        }
    }

    fn note_on(&mut self, note: u8, vel: u8, mode: Mode, nv: usize, sync_lfo: bool) {
        let vf = vel as f32 / 127.0;
        match mode {
            Mode::Poly => {
                let vi = self.alloc(nv);
                self.trigger(vi, note, vf, false, false, true);
                if sync_lfo {
                    self.voices[vi].lfo.reset(0.0);
                }
            }
            Mode::Hit => {
                let vi = self.alloc(nv);
                self.trigger(vi, note, vf, false, true, true);
            }
            Mode::Mono | Mode::Legato => {
                let sounding = self.voices[0].active && self.voices[0].gate;
                self.held_add(note, vel);
                let retrig = mode == Mode::Mono || !sounding;
                self.trigger(0, note, vf, true, false, retrig);
            }
            Mode::Drone => {
                let n = note as usize & 127;
                if self.latched[n] {
                    self.latched[n] = false;
                    self.release_note(note);
                } else {
                    self.latched[n] = true;
                    let vi = self.alloc(nv);
                    self.trigger(vi, note, vf, false, false, true);
                }
            }
            Mode::Arp => self.held_add(note, vel),
        }
    }

    fn note_off(&mut self, note: u8, mode: Mode) {
        match mode {
            Mode::Poly => self.release_note(note),
            Mode::Hit | Mode::Drone => {}
            Mode::Mono | Mode::Legato => {
                self.held_remove(note);
                if self.held_n > 0 {
                    let (n, vel) = (self.held[self.held_n - 1], self.held_vel[self.held_n - 1]);
                    self.trigger(0, n, vel as f32 / 127.0, true, false, mode == Mode::Mono);
                } else {
                    self.release_note(self.voices[0].note);
                }
            }
            Mode::Arp => self.held_remove(note),
        }
    }

    fn run_arp(&mut self, e: &[f32; N_PARAMS], bpm: f32, dt: f32, nv: usize) {
        let pick = |p: P| value(ix(p), e[ix(p)]) as usize;
        let step_len = ARP_BEATS[pick(P::ArpRate).min(5)];
        if self.held_n == 0 {
            // fingers up: let the sounding steps go and rewind
            for i in 0..self.arp.n_pending {
                let n = self.arp.pending[i].0;
                self.release_note(n);
            }
            self.arp.n_pending = 0;
            self.arp.clock = 0.0;
            self.arp.step = 0;
            self.arp.count = 0;
            return;
        }
        self.arp.clock += bpm / 60.0 * dt;
        // gate offs that are due
        let mut i = 0;
        while i < self.arp.n_pending {
            if self.arp.clock >= self.arp.pending[i].1 {
                let n = self.arp.pending[i].0;
                self.release_note(n);
                self.arp.n_pending -= 1;
                self.arp.pending[i] = self.arp.pending[self.arp.n_pending];
            } else {
                i += 1;
            }
        }
        let swing = e[ix(P::ArpSwing)];
        loop {
            let k = self.arp.step;
            let due = k as f32 * step_len + if k % 2 == 1 { swing * 0.33 * step_len } else { 0.0 };
            if self.arp.clock < due {
                break;
            }
            self.arp.step += 1;
            let mask = ARP_MASKS[pick(P::ArpPattern).min(7)];
            if mask >> (k % 16) & 1 == 0 {
                continue;
            }
            // the note for this step
            let octs = pick(P::ArpOct) + 1;
            let held = self.held_n;
            let mut seq = [0u8; 32];
            let mut vels = [0u8; 32];
            let dir = pick(P::ArpDir);
            seq[..held].copy_from_slice(&self.held[..held]);
            vels[..held].copy_from_slice(&self.held_vel[..held]);
            if dir != 3 {
                // lowest first
                for a in 1..held {
                    let mut b = a;
                    while b > 0 && seq[b - 1] > seq[b] {
                        seq.swap(b - 1, b);
                        vels.swap(b - 1, b);
                        b -= 1;
                    }
                }
            }
            let len = (held * octs).min(128);
            let at = |idx: usize| -> (u8, u8) {
                let o = idx / held;
                let n = seq[idx % held] as usize + 12 * o;
                (n.min(127) as u8, vels[idx % held])
            };
            let c = self.arp.count as usize;
            let idx = match dir {
                0 | 3 => c % len,
                1 => len - 1 - c % len,
                2 => {
                    let cyc = (2 * len).saturating_sub(2).max(1);
                    let p = c % cyc;
                    if p < len {
                        p
                    } else {
                        cyc - p
                    }
                }
                4 => (self.arp.rng.next() as usize) % len,
                _ => {
                    let j = c % len;
                    if j % 2 == 0 {
                        j / 2
                    } else {
                        len - 1 - j / 2
                    }
                }
            };
            self.arp.count = self.arp.count.wrapping_add(1);
            let (note, vel) = at(idx.min(len - 1));
            let vi = self.alloc(nv);
            self.trigger(vi, note, vel.max(1) as f32 / 127.0, false, false, true);
            let gate = 0.05 + 0.9 * e[ix(P::ArpGate)];
            if self.arp.n_pending < 8 {
                self.arp.pending[self.arp.n_pending] = (note, due + step_len * gate);
                self.arp.n_pending += 1;
            }
        }
        // keep the beat counter bounded without losing the phase: shift whole bars
        if self.arp.clock > 256.0 {
            let shift = 64.0;
            let steps = (shift / step_len).round() as u32;
            self.arp.clock -= steps as f32 * step_len;
            self.arp.step = self.arp.step.saturating_sub(steps);
            for i in 0..self.arp.n_pending {
                self.arp.pending[i].1 -= steps as f32 * step_len;
            }
        }
    }

    // ---------------------------------------------------------------- parameters

    fn read_params(&mut self, sh: &Shared) {
        let mut base = [0.0f32; N_PARAMS];
        for i in 0..N_PARAMS {
            base[i] = sh.n(i);
        }
        for k in 0..5 {
            let m = (base[ix(MACROS[k])] + sh.ext[1 + k].get()).clamp(0.0, 1.0);
            if m != 0.0 {
                for (p, a) in macro_map(k) {
                    base[ix(*p)] += a * m;
                }
            }
        }
        base[ix(P::Cutoff)] += sh.ext[0].get();
        let first = self.first;
        for i in 0..N_PARAMS {
            let b = base[i].clamp(0.0, 1.0);
            if first || is_pick(i) {
                self.eff[i] = b;
            } else {
                self.eff[i] += (b - self.eff[i]) * 0.25;
            }
        }
        self.first = false;
    }

    fn voice_ctl(&self, e: &[f32; N_PARAMS], dst: &[f32; N_DST], pitch: f32, env2: f32, vel: f32, amp0: f32, amp1: f32, drift_ct: f32, bend: f32) -> VoiceCtl {
        let sr = self.sr;
        let n = |p: P, add: f32| (e[ix(p)] + add).clamp(0.0, 1.0);
        let pick = |p: P| value(ix(p), e[ix(p)]) as usize;
        let ps = pitch + self.voct + value(ix(P::Transpose), e[ix(P::Transpose)]) + dst[D_PITCH] * 12.0 + drift_ct / 100.0 + bend * 2.0;
        let osc = |w: P, lv: P, un: P, de: P, sp: P, ta: P, pw: P, fm: P, fr: P, oc: P, tune: f32, add_lv: f32, add_de: f32, add_ta: f32| -> OscCtl {
            let octv = (pick(oc) as f32 - 2.0) * 12.0;
            let f = midi_hz(ps + octv + tune);
            let det = value(ix(de), n(de, add_de));
            let ratio = FM_RATIO_VAL[pick(fr).min(7)];
            let fmax = f * (det * 1.05 / 1200.0).exp2();
            let bw = (0.45 * sr / (fmax * ratio) - 1.0).max(0.0);
            OscCtl {
                wave: pick(w),
                level: n(lv, add_lv),
                n: pick(un) + 1,
                f,
                det,
                spread: n(sp, dst[D_SPREAD]),
                table: n(ta, add_ta),
                pw: n(pw, dst[D_PW]),
                fm_idx: ((n(fm, dst[D_FM]) * 8.0).min(bw)).max(0.0),
                fm_ratio: ratio,
            }
        };
        let a = osc(P::AWave, P::ALevel, P::AVoices, P::ADetune, P::ASpread, P::ATable, P::APw, P::AFm, P::AFmRatio, P::AOct, 0.0, dst[D_ALEVEL], dst[D_ADETUNE], dst[D_ATABLE]);
        let b = osc(P::BWave, P::BLevel, P::BVoices, P::BDetune, P::BSpread, P::BTable, P::BPw, P::BFm, P::BFmRatio, P::BOct, value(ix(P::BTune), e[ix(P::BTune)]), dst[D_BLEVEL], dst[D_BDETUNE], dst[D_ATABLE]);
        let cut_n = (e[ix(P::Cutoff)] + dst[D_CUTOFF] + (e[ix(P::FiltEnv)] * 2.0 - 1.0) * 0.9 * env2 + e[ix(P::KeyTrack)] * (ps - 60.0) / 12.0 * 0.1084).clamp(0.0, 1.0);
        let cutoff = value(ix(P::Cutoff), cut_n);
        let reso = n(P::Reso, dst[D_RESO]);
        let lad = LadderCoef::new(cutoff, reso, e[ix(P::FiltDrive)], sr);
        let f2_mode = pick(P::F2Mode);
        let f2pos = n(P::F2Freq, dst[D_FILT2]);
        let f2res = e[ix(P::F2Res)];
        let choir_level = n(P::ChoirLevel, dst[D_CHOIR]);
        let f_hz = midi_hz(ps);
        let metal_f = midi_hz(ps + (pick(P::MetalOct) as f32 - 1.0) * 12.0);
        let mut c = VoiceCtl {
            a,
            b,
            sub_level: n(P::SubLevel, dst[D_SUB]),
            sub_oct: e[ix(P::SubOct)],
            sub_f: f_hz,
            noise_level: n(P::NoiseLevel, dst[D_NOISE]),
            noise_color: e[ix(P::NoiseColor)],
            choir_level,
            choir_f: f_hz,
            choir: FormantCoef::default(),
            metal_level: e[ix(P::MetalLevel)],
            metal_fb: 0.8 + 0.1995 * e[ix(P::MetalDecay)],
            metal_tone: e[ix(P::MetalTone)],
            metal_delay: sr / metal_f,
            filt_mode: pick(P::FiltMode),
            lad,
            f2_mode,
            f2_mix: e[ix(P::F2Mix)],
            f2_form: FormantCoef::default(),
            comb_delay: sr / midi_hz(ps + (f2pos - 0.5) * 48.0),
            comb_fb: 0.5 + 0.47 * f2res,
            amp0,
            amp1,
        };
        if choir_level > 0.0001 {
            let shift = (((e[ix(P::ChoirShift)] * 2.0 - 1.0) * 0.4).exp2()).clamp(0.5, 2.0);
            c.choir = FormantCoef::new(n(P::Vowel, dst[D_VOWEL]), shift, 1.0, sr);
        }
        if f2_mode == 1 {
            c.f2_form = FormantCoef::new(f2pos, 1.0, 0.6 + 1.2 * f2res, sr);
        }
        let _ = vel;
        c
    }

    // ---------------------------------------------------------------- the block

    fn block(&mut self, sh: &Shared, n: usize, out_l: &mut [f32; BS], out_r: &mut [f32; BS]) {
        let dt = BS as f32 / self.sr;
        let sr = self.sr;
        self.read_params(sh);
        let e = self.eff;
        let pick = |p: P| value(ix(p), e[ix(p)]) as usize;
        let mode = Mode::of(pick(P::Mode));
        let nv = if matches!(mode, Mode::Mono | Mode::Legato) { 1 } else { (pick(P::Voices) + 1).min(N_VOICES) };
        let bpm = sh.tempo.get().clamp(30.0, 300.0);
        // expression
        let x = |i: usize| sh.expr[i].get();
        let bend = x(X_BEND);
        let motion = 1.0 + e[ix(P::MMotion)];
        // global modulators
        let lfo2 = self.lfo2.step(value(ix(P::Lfo2Rate), e[ix(P::Lfo2Rate)]), pick(P::Lfo2Shape), dt) * motion;
        let evolve = self.evolve.step(value(ix(P::EvolveRate), e[ix(P::EvolveRate)]), dt) * motion;
        if mode == Mode::Arp {
            self.run_arp(&e, bpm, dt, nv);
        }
        // the matrix slots
        let mut slots = [(0usize, 0usize, 0.0f32); N_SLOTS];
        for s in 0..N_SLOTS {
            let src = value(mx(s, 0), e[mx(s, 0)]) as usize;
            let dst = value(mx(s, 1), e[mx(s, 1)]) as usize;
            slots[s] = (src, dst, e[mx(s, 2)] * 2.0 - 1.0);
        }
        let mut l_buf = [0.0f32; BS];
        let mut r_buf = [0.0f32; BS];
        let mut avg = [0.0f32; N_SRC];
        let mut n_act = 0.0f32;
        let (lfo1_rate, lfo1_shape, sync) = (value(ix(P::Lfo1Rate), e[ix(P::Lfo1Rate)]), pick(P::Lfo1Shape), pick(P::Lfo1Sync) == 1);
        let _ = sync;
        let mut env_max = 0.0f32;
        let mut lfo1_out = 0.0f32;
        let mut gate_any = false;
        for vi in 0..N_VOICES {
            if !self.voices[vi].active {
                self.amp_prev[vi] = 0.0;
                continue;
            }
            // voices above the voice count finish their release but take no new notes (alloc only picks < nv)
            let glide = value(ix(P::Glide), e[ix(P::Glide)]);
            let v = &mut self.voices[vi];
            if matches!(mode, Mode::Mono | Mode::Legato) {
                let k = 1.0 - (-dt / glide.max(0.0005)).exp();
                v.pitch += (v.target - v.pitch) * k;
            }
            let a = v.env[0].step(dt, value(ix(P::AmpA), e[ix(P::AmpA)]), value(ix(P::AmpD), e[ix(P::AmpD)]), e[ix(P::AmpS)], value(ix(P::AmpR), e[ix(P::AmpR)]));
            let e2 = v.env[1].step(dt, value(ix(P::FltA), e[ix(P::FltA)]), value(ix(P::FltD), e[ix(P::FltD)]), e[ix(P::FltS)], value(ix(P::FltR), e[ix(P::FltR)]));
            let e3 = v.env[2].step(dt, value(ix(P::ModA), e[ix(P::ModA)]), value(ix(P::ModD), e[ix(P::ModD)]), e[ix(P::ModS)], value(ix(P::ModR), e[ix(P::ModR)]));
            let l1 = v.lfo.step(lfo1_rate, lfo1_shape, dt) * motion;
            let drift_ct = v.step_drift(dt) * e[ix(P::Drift)] * 18.0;
            let mut sv = [0.0f32; N_SRC];
            sv[S_ENV2] = e2;
            sv[S_ENV3] = e3;
            sv[S_LFO1] = l1;
            sv[S_LFO2] = lfo2;
            sv[S_EVOLVE] = evolve;
            sv[S_VEL] = v.vel;
            sv[S_KEY] = ((v.note as f32 - 60.0) / 36.0).clamp(-1.0, 1.0);
            sv[S_RAND] = v.rand;
            sv[S_WHEEL] = x(X_WHEEL);
            sv[S_AT] = x(X_AT);
            sv[S_STICKX] = x(X_STICKX);
            sv[S_STICKY] = x(X_STICKY);
            sv[S_HANDL] = x(X_HANDL);
            sv[S_HANDR] = x(X_HANDR);
            sv[S_PRESS] = x(X_PRESS);
            let mut dst = [0.0f32; N_DST];
            for (s, d, amt) in slots.iter() {
                if *s != 0 && *d != 0 {
                    dst[*d] += amt * sv[*s];
                }
            }
            for k in 0..N_SRC {
                avg[k] += sv[k];
            }
            n_act += 1.0;
            let amp1 = (a * (0.35 + 0.65 * v.vel) * (1.0 + dst[D_AMP]).max(0.0)).min(4.0);
            let pitch = v.pitch;
            let vel = v.vel;
            let amp0 = self.amp_prev[vi];
            self.amp_prev[vi] = amp1;
            env_max = env_max.max(a);
            if vi == 0 || lfo1_out == 0.0 {
                lfo1_out = l1;
            }
            let ctl = self.voice_ctl(&e, &dst, pitch, e2, vel, amp0, amp1, drift_ct, bend);
            let tb = self.tb;
            let v = &mut self.voices[vi];
            v.render(&ctl, tb, sr, n, &mut l_buf, &mut r_buf);
            gate_any |= v.gate;
            if !v.env[0].active() && !v.gate {
                v.active = false;
            } else if !v.env[0].active() && v.gate {
                // a gate with no envelope left (a one-shot that decayed): the voice is over
                v.gate = false;
                v.active = false;
            }
        }
        // the effects bus' modulation: voice sources averaged over the sounding voices
        let mut g = [0.0f32; N_DST];
        if n_act > 0.0 {
            for k in 0..N_SRC {
                avg[k] /= n_act;
            }
        } else {
            avg[S_LFO2] = lfo2;
            avg[S_EVOLVE] = evolve;
            avg[S_WHEEL] = x(X_WHEEL);
            avg[S_AT] = x(X_AT);
            avg[S_STICKX] = x(X_STICKX);
            avg[S_STICKY] = x(X_STICKY);
            avg[S_HANDL] = x(X_HANDL);
            avg[S_HANDR] = x(X_HANDR);
            avg[S_PRESS] = x(X_PRESS);
        }
        for (s, d, amt) in slots.iter() {
            if *s != 0 && dst_is_global(*d) {
                g[*d] += amt * avg[*s];
            }
        }
        let c = |p: P, add: f32| (e[ix(p)] + add).clamp(0.0, 1.0);
        let freeze = pick(P::SpecFreeze) == 1;
        let spec_mix = if freeze { c(P::SpecMix, 0.0).max(0.9) } else { c(P::SpecMix, 0.0) };
        self.fxc = FxCtl {
            bits: value(ix(P::GritBits), c(P::GritBits, 0.0)),
            rate: value(ix(P::GritRate), c(P::GritRate, g[D_GRIT] * 0.5)),
            grit_mix: c(P::GritMix, g[D_GRIT]),
            drive: c(P::Drive, g[D_DRIVE]),
            fold: c(P::Fold, g[D_FOLD]),
            impact: c(P::Impact, 0.0),
            freeze,
            spec_mix,
            ens_mix: c(P::EnsMix, 0.0),
            ens_depth: c(P::EnsDepth, 0.0),
            ens_rate: value(ix(P::EnsRate), c(P::EnsRate, 0.0)),
            dly_mix: c(P::DlyMix, g[D_DELAY]),
            dly_time: DLY_BEATS[pick(P::DlyTime).min(7)] * 60.0 / bpm,
            dly_fb: c(P::DlyFdbk, 0.0) * 0.92,
            dly_tone: 0.04 + 0.9 * c(P::DlyTone, 0.0).powi(2),
            dly_spread: c(P::DlySpread, 0.0),
            hall_mix: c(P::HallMix, g[D_HALL]),
            abyss_mix: c(P::AbyssMix, g[D_ABYSS]),
            width: c(P::Width, 0.0),
            gain: {
                let lv = c(P::Level, 0.0);
                // was lv*lv*2.0 (+6 dB at full Level) straight into the limiter, which then sat on the ceiling and
                // sounded crushed; -6 dB of headroom so the limiter only catches peaks.
                lv * lv
            },
            ceil: 10f32.powf(value(ix(P::Ceiling), e[ix(P::Ceiling)]) / 20.0),
        };
        self.hall.update(&HallCtl { size: c(P::HallSize, 0.0), decay_s: value(ix(P::HallDecay), c(P::HallDecay, 0.0)), damp: c(P::HallDamp, 0.0), pre_s: value(ix(P::HallPre), c(P::HallPre, 0.0)) * 0.001, freeze: pick(P::HallFreeze) == 1 });
        self.abyss.update(&AbyssCtl {
            decay_s: value(ix(P::AbyssDecay), c(P::AbyssDecay, 0.0)),
            shimmer: c(P::AbyssShimmer, 0.0),
            ratio: SHIM_RATIO[pick(P::AbyssPitch).min(3)],
            freeze: pick(P::AbyssFreeze) == 1,
        });
        // per-sample bus
        let fx = self.fxc;
        let atk = coef(0.005, sr);
        let rel = coef(0.08, sr);
        let rel_step = 1.0 / (0.15 * sr);
        let mut peak = 0.0f32;
        for s in 0..n {
            let (mut l, mut r) = (l_buf[s], r_buf[s]);
            (l, r) = self.grit.tick(l, r, fx.bits, fx.rate, fx.grit_mix);
            (l, r) = self.df.tick(l, r, fx.drive, fx.fold);
            (l, r) = self.impact.tick(l, r, fx.impact, &self.imp_low, &self.imp_sub, atk, rel);
            (l, r) = self.freezer.tick(l, r, fx.freeze, fx.spec_mix);
            (l, r) = self.ens.tick(l, r, fx.ens_depth, fx.ens_rate, fx.ens_mix, sr);
            let (dl, dr) = if fx.dly_mix > 0.0005 { self.dly.tick(l, r, fx.dly_time, fx.dly_fb, fx.dly_tone, fx.dly_spread, sr) } else { self.dly.tick(l, r, fx.dly_time, 0.0, fx.dly_tone, 0.0, sr) };
            let (dl, dr) = (dl * fx.dly_mix, dr * fx.dly_mix);
            let (hl, hr) = self.hall.tick(l + dl * 0.5, r + dr * 0.5);
            let (al, ar) = self.abyss.tick(l + dl * 0.3, r + dr * 0.3);
            let mut ol = l + dl + hl * fx.hall_mix * 1.4 + al * fx.abyss_mix * 1.6;
            let mut or = r + dr + hr * fx.hall_mix * 1.4 + ar * fx.abyss_mix * 1.6;
            let (m, sd) = ((ol + or) * 0.5, (ol - or) * 0.5);
            let w = fx.width * 2.0;
            ol = m + sd * w;
            or = m - sd * w;
            let (ol, or) = self.lim.tick(ol * fx.gain, or * fx.gain, fx.ceil, rel_step);
            out_l[s] = ol;
            out_r[s] = or;
            peak = peak.max(ol.abs()).max(or.abs());
        }
        self.peak_hold = peak;
        let nvoices = self.active_voices() as u32;
        sh.voices.store(nvoices, Relaxed);
        sh.mods[0].set(env_max);
        sh.mods[1].set(lfo1_out);
        sh.mods[2].set(lfo2);
        sh.mods[3].set(evolve);
        sh.mods[5].set(if gate_any || self.held_n > 0 { 1.0 } else { 0.0 });
    }

    /// Renders `out` (interleaved by `channels`). Called on the audio thread.
    pub fn process(&mut self, sh: &Shared, out: &mut [f32], channels: usize, sr: f32) {
        out.fill(0.0);
        if channels == 0 || !sr.is_finite() || sr < 8000.0 {
            return;
        }
        if (sr - self.sr).abs() > 0.5 {
            self.set_sr(sr);
        }
        if sh.panic.swap(0, Relaxed) != 0 {
            self.silence();
        }
        let mode_now = Mode::of(value(ix(P::Mode), sh.n(ix(P::Mode))) as usize);
        let nv = (value(ix(P::Voices), sh.n(ix(P::Voices))) as usize + 1).min(N_VOICES);
        let sync = value(ix(P::Lfo1Sync), sh.n(ix(P::Lfo1Sync))) as usize == 1;
        if mode_now != self.last_mode {
            // a new play mode starts clean: nothing latched, held or arpeggiated carries over
            self.all_off();
            self.last_mode = mode_now;
        }
        while let Some((kind, note, vel)) = sh.q.pop() {
            match kind {
                EV_ON => self.note_on(note, vel, mode_now, if matches!(mode_now, Mode::Mono | Mode::Legato) { 1 } else { nv }, sync),
                EV_OFF => self.note_off(note, mode_now),
                _ => {}
            }
        }
        self.voct = if sh.voct.get().is_finite() { sh.voct.get().clamp(-120.0, 120.0) } else { 0.0 };
        let frames = out.len() / channels;
        let mut pos = 0;
        let mut bl = [0.0f32; BS];
        let mut br = [0.0f32; BS];
        let mut peak = 0.0f32;
        while pos < frames {
            let n = (frames - pos).min(BS);
            bl.fill(0.0);
            br.fill(0.0);
            self.block(sh, n, &mut bl, &mut br);
            let w0 = sh.scope_pos.load(Relaxed) as usize;
            for s in 0..n {
                let (l, r) = (bl[s], br[s]);
                let (l, r) = if l.is_finite() && r.is_finite() { (l, r) } else { (0.0, 0.0) };
                let frame = &mut out[(pos + s) * channels..(pos + s + 1) * channels];
                if channels == 1 {
                    frame[0] = (l + r) * 0.5;
                } else {
                    frame[0] = l;
                    frame[1] = r;
                }
                let idx = (w0 + s) % SCOPE_N;
                sh.scope_l[idx].set(l);
                sh.scope_r[idx].set(r);
                peak = peak.max(l.abs()).max(r.abs());
            }
            sh.scope_pos.store(((w0 + n) % SCOPE_N) as u32, Relaxed);
            pos += n;
        }
        if self.hush > 0 {
            let first = self.hush == 3;
            for (n, frame) in out.chunks_mut(channels).enumerate() {
                let g = if first { (1.0 - n as f32 / 256.0).max(0.0) } else { 0.0 };
                for s in frame.iter_mut() {
                    *s *= g;
                }
            }
            self.dly.clear();
            self.hall.clear();
            self.abyss.clear();
            self.hush -= 1;
        }
        sh.peak.set(peak.max(sh.peak.get() * 0.9));
        sh.mods[4].set(sh.peak.get().min(1.0));
        sh.reduction.set(self.lim.reduction);
        sh.blocks.fetch_add(1, Relaxed);
    }
}
