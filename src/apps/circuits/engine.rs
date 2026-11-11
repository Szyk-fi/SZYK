//! The audio side of Circuits (M0/M1): `Shared` is what the UI thread and the audio thread both see (controls as
//! atomics, a lock-free note queue, readings), `Engine` is eight reference oscillator voices.
//!
//! A voice is a sine whose pitch comes from a real exponential converter built from parts (`model::expconv`): its two
//! transistors, its tempco resistor and its scale resistor are drawn from the SERIAL, wear with AGE, follow TEMP and
//! warm up with their own thermal time constants. Nothing is added to the sound as an effect: the pitch error is the
//! consequence of the parts. The wear model runs at control rate (100 to 400 Hz by QUALITY), the sine at audio rate.
//! Nothing here allocates or locks after `Engine::new`.
use super::model::expconv::{ExpConv, Rises};
use super::model::thermal::ThermalNode;
use super::model::{Env, Grade};
use super::params::*;
use std::sync::atomic::{AtomicU32, Ordering::*};

pub const N_VOICES: usize = 8;
pub const N_EXT: usize = 2;
pub const CV_IN: [&str; N_EXT] = ["Circuits: Age", "Circuits: Temp"];
/// How far a full-scale cable moves TEMP, in kelvin.
pub const TEMP_CV_SPAN: f32 = 27.5;
/// Thermal behaviour of the reference oscillator: a case warms up in minutes. The two transistors of a pair on one die
/// differ by about one percent in time constant. The tempco resistor is clamped against the pair (that is how it is
/// fitted, so it sees the same temperature), and follows it a little late.
pub const TAU_PAIR_S: f32 = 240.0;
pub const TAU_PAIR_B_S: f32 = TAU_PAIR_S * 1.01;
pub const RISE_PAIR_K: f32 = 6.0;
pub const TAU_RES_S: f32 = TAU_PAIR_S * 1.05;
pub const RISE_RES_K: f32 = RISE_PAIR_K;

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

const QN: usize = 256;
pub const EV_ON: u32 = 1;
pub const EV_OFF: u32 = 2;
/// Single-producer single-consumer event ring (the UI thread writes, the audio thread reads), lock free.
pub struct EventQ {
    slots: Vec<AtomicU32>,
    head: AtomicU32,
    tail: AtomicU32,
}
impl Default for EventQ {
    fn default() -> Self {
        Self::new()
    }
}
impl EventQ {
    pub fn new() -> EventQ {
        EventQ { slots: (0..QN).map(|_| AtomicU32::new(0)).collect(), head: AtomicU32::new(0), tail: AtomicU32::new(0) }
    }
    pub fn push(&self, kind: u32, note: u8, vel: u8) {
        let h = self.head.load(Relaxed);
        if h.wrapping_sub(self.tail.load(Acquire)) as usize >= QN {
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

pub struct Shared {
    pub v: [Af; N_PARAMS],
    pub q: EventQ,
    /// modulation cables in: AGE, TEMP, each -1..1
    pub ext: [Af; N_EXT],
    /// COLD START requested: restart the warm-up clock
    pub cold: AtomicU32,
    /// SERVICE requested: cancel the offset of every oscillator
    pub trim: AtomicU32,
    pub panic: AtomicU32,
    pub peak: Af,
    pub voices: AtomicU32,
    /// readings for the screen: thermal rise of the pair transistors and of the divider resistors, kelvin
    pub rise: [Af; 3],
    /// the AGE and TEMP in force after the cables
    pub age_eff: Af,
    pub temp_eff: Af,
    /// the serial in force, and how many times SERVICE has run (the screen rebuilds its copy of the model on a change)
    pub serial_eff: AtomicU32,
    pub service_count: AtomicU32,
    /// the offset SERVICE cancelled in oscillator 1, in octaves (the screen copies it into its own model)
    pub trim0: Af,
    /// V/Oct input in semitones (the audio thread writes it each block); the converter turns it into pitch
    pub voct: Af,
    /// the last key struck, what a bare Trig plays
    pub last_note: AtomicU32,
}

impl Shared {
    pub fn new() -> Shared {
        Shared {
            v: std::array::from_fn(|i| Af::new(DEFS[i].def)),
            q: EventQ::new(),
            ext: std::array::from_fn(|_| Af::new(0.0)),
            cold: AtomicU32::new(0),
            trim: AtomicU32::new(0),
            panic: AtomicU32::new(0),
            peak: Af::new(0.0),
            voices: AtomicU32::new(0),
            rise: std::array::from_fn(|_| Af::new(0.0)),
            age_eff: Af::new(0.0),
            temp_eff: Af::new(25.0),
            serial_eff: AtomicU32::new(1),
            service_count: AtomicU32::new(0),
            trim0: Af::new(0.0),
            voct: Af::new(0.0),
            last_note: AtomicU32::new(60),
        }
    }
    pub fn n(&self, i: usize) -> f32 {
        self.v[i].get()
    }
    pub fn set(&self, i: usize, n: f32) {
        self.v[i].set(if n.is_finite() { n.clamp(0.0, 1.0) } else { DEFS[i].def });
    }
    pub fn val(&self, i: usize) -> f32 {
        value(i, self.n(i))
    }
    pub fn pick(&self, i: usize) -> usize {
        self.val(i) as usize
    }
    pub fn note_on(&self, note: u8, vel: u8) {
        self.last_note.store(note.min(127) as u32, Relaxed);
        self.q.push(EV_ON, note.min(127), vel.clamp(1, 127));
    }
    pub fn note_off(&self, note: u8) {
        self.q.push(EV_OFF, note.min(127), 0);
    }
    pub fn defaults(&self) {
        for (i, d) in DEFS.iter().enumerate() {
            self.v[i].set(d.def);
        }
    }
    /// The environment the controls ask for, before cables.
    pub fn env_from_controls(&self) -> Env {
        Env { t_amb: self.val(P_TEMP), age: self.n(P_AGE), chaos: self.n(P_CHAOS), serial: self.val(P_SERIAL) as u32 }
    }
    /// The environment in force on the audio thread (cables applied); the screen reads it for its own model copy.
    pub fn env_now(&self) -> Env {
        Env { t_amb: self.temp_eff.get(), age: self.age_eff.get(), chaos: self.n(P_CHAOS), serial: self.serial_eff.load(Relaxed) }
    }
    pub fn rises(&self) -> Rises {
        Rises { q1: self.rise[0].get(), q2: self.rise[1].get(), res: self.rise[2].get() }
    }
}

impl Default for Shared {
    fn default() -> Self {
        Self::new()
    }
}

/// The oscillator of voice `k` for unit `serial`: premium parts, a matched pair on one die.
pub fn converter(serial: u32, k: usize) -> ExpConv {
    // calibrated at 25 C ambient with the unit warm, the way a technician sets one
    ExpConv::new_at(serial, 0x6000 + k as u32, Grade::Premium, true, 25.0 + RISE_PAIR_K)
}

#[derive(Clone, Copy, Default)]
struct Voice {
    note: u8,
    held: bool,
    amp: f32,
    vel: f32,
    phase: f32,
    inc: f32,
    inc_target: f32,
    age: u32,
}

pub struct Engine {
    sr: f32,
    voices: [Voice; N_VOICES],
    conv: [ExpConv; N_VOICES],
    env: Env,
    voct: f32,
    serial: u32,
    pair_a: ThermalNode,
    pair_b: ThermalNode,
    res: ThermalNode,
    ctrl_every: usize,
    ctrl_count: usize,
    stamp: u32,
}

impl Engine {
    pub fn new(sr: f32) -> Engine {
        let mut e = Engine {
            sr,
            voices: [Voice::default(); N_VOICES],
            conv: std::array::from_fn(|k| converter(1, k)),
            env: Env::NEW,
            voct: 0.0,
            serial: 1,
            pair_a: ThermalNode::new(TAU_PAIR_S, RISE_PAIR_K),
            pair_b: ThermalNode::new(TAU_PAIR_B_S, RISE_PAIR_K),
            res: ThermalNode::new(TAU_RES_S, RISE_RES_K),
            ctrl_every: 120,
            ctrl_count: 0,
            stamp: 0,
        };
        e.settle();
        e
    }

    fn settle(&mut self) {
        self.pair_a.settle();
        self.pair_b.settle();
        self.res.settle();
    }

    fn rises(&self) -> Rises {
        Rises { q1: self.pair_a.rise(), q2: self.pair_b.rise(), res: self.res.rise() }
    }

    /// The pitch of voice slot `i` from its own converter, at control rate.
    fn control_voice(&mut self, i: usize) {
        let note = self.voices[i].note as f32 + self.voct;
        let cents = self.conv[i].error_cents((note - 60.0) / 12.0, &self.env, &self.rises());
        let hz = 440.0 * 2f32.powf((note - 69.0) / 12.0 + cents / 1200.0);
        self.voices[i].inc_target = (hz / self.sr).clamp(0.0, 0.45);
    }

    pub fn play(&mut self, note: u8, vel: u8, on: bool) {
        if !on {
            for v in self.voices.iter_mut() {
                if v.held && v.note == note {
                    v.held = false;
                }
            }
            return;
        }
        self.stamp = self.stamp.wrapping_add(1);
        let i = self
            .voices
            .iter()
            .position(|v| v.held && v.note == note)
            .or_else(|| self.voices.iter().position(|v| !v.held && v.amp < 1e-4))
            .unwrap_or_else(|| {
                // steal the quietest released voice, else the oldest
                (0..N_VOICES)
                    .filter(|k| !self.voices[*k].held)
                    .min_by(|a, b| self.voices[*a].amp.total_cmp(&self.voices[*b].amp))
                    .unwrap_or_else(|| (0..N_VOICES).min_by_key(|k| self.voices[*k].age).unwrap_or(0))
            });
        let v = &mut self.voices[i];
        v.note = note;
        v.held = true;
        v.vel = vel as f32 / 127.0;
        v.age = self.stamp;
        self.control_voice(i);
        self.voices[i].inc = self.voices[i].inc_target;
    }

    /// A control-rate step: the thermal nodes advance (when WARM-UP is on) and every sounding voice re-reads its parts.
    fn control(&mut self, sh: &Shared, warm: bool) {
        if warm {
            let dt = self.ctrl_every as f32 / self.sr;
            self.pair_a.step(dt);
            self.pair_b.step(dt);
            self.res.step(dt);
        }
        for i in 0..N_VOICES {
            if self.voices[i].held || self.voices[i].amp > 1e-4 {
                self.control_voice(i);
            }
        }
        sh.rise[0].set(self.pair_a.rise());
        sh.rise[1].set(self.pair_b.rise());
        sh.rise[2].set(self.res.rise());
        sh.trim0.set(self.conv[0].trim_oct);
    }

    pub fn process(&mut self, sh: &Shared, buf: &mut [f32], channels: usize, rate: f32) {
        if !rate.is_finite() || rate < 1000.0 || channels == 0 {
            return;
        }
        self.sr = rate;
        let q = sh.pick(P_QUALITY).min(QUALITY_CTRL_HZ.len() - 1);
        self.ctrl_every = ((rate / QUALITY_CTRL_HZ[q]) as usize).max(1);
        // the environment: controls plus cables
        let cv = |k: usize| {
            let x = sh.ext[k].get();
            if x.is_finite() {
                x.clamp(-1.0, 1.0)
            } else {
                0.0
            }
        };
        let serial = sh.val(P_SERIAL) as u32;
        self.env = Env {
            t_amb: (sh.val(P_TEMP) + cv(1) * TEMP_CV_SPAN).clamp(TEMP_MIN, TEMP_MAX),
            age: (sh.n(P_AGE) + cv(0)).clamp(0.0, 1.0),
            chaos: sh.n(P_CHAOS),
            serial,
        };
        let vo = sh.voct.get();
        self.voct = if vo.is_finite() { vo.clamp(-120.0, 120.0) } else { 0.0 };
        sh.age_eff.set(self.env.age);
        sh.temp_eff.set(self.env.t_amb);
        sh.serial_eff.store(serial, Relaxed);
        if serial != self.serial {
            self.serial = serial;
            self.conv = std::array::from_fn(|k| converter(serial, k));
        }
        let warm = sh.pick(P_WARM) == 1;
        if !warm {
            self.settle();
        }
        if sh.cold.swap(0, Relaxed) != 0 {
            self.pair_a.cold();
            self.pair_b.cold();
            self.res.cold();
        }
        if sh.trim.swap(0, Relaxed) != 0 {
            let r = self.rises();
            for c in self.conv.iter_mut() {
                c.trim(&self.env, &r);
            }
            sh.service_count.fetch_add(1, Relaxed);
        }
        if sh.panic.swap(0, Relaxed) != 0 {
            self.voices = [Voice::default(); N_VOICES];
        }
        while let Some((kind, note, vel)) = sh.q.pop() {
            self.play(note, vel, kind == EV_ON);
        }
        let level = sh.n(P_LEVEL) * 0.25;
        let up = 1.0 - (-1.0 / (0.005 * rate)).exp();
        let down = 1.0 - (-1.0 / (0.15 * rate)).exp();
        let mut peak = 0.0f32;
        for frame in buf.chunks_mut(channels) {
            if self.ctrl_count == 0 {
                self.control(sh, warm);
                self.ctrl_count = self.ctrl_every;
            }
            self.ctrl_count -= 1;
            let mut s = 0.0f32;
            for v in self.voices.iter_mut() {
                if !v.held && v.amp < 1e-5 {
                    v.amp = 0.0;
                    continue;
                }
                let target = if v.held { v.vel } else { 0.0 };
                v.amp += (target - v.amp) * if target > v.amp { up } else { down };
                v.inc += (v.inc_target - v.inc) * 0.002;
                v.phase += v.inc;
                if v.phase >= 1.0 {
                    v.phase -= 1.0;
                }
                s += (std::f32::consts::TAU * v.phase).sin() * v.amp;
            }
            let out = s * level;
            peak = peak.max(out.abs());
            for x in frame.iter_mut() {
                *x = out;
            }
        }
        sh.peak.set(peak);
        sh.voices.store(self.voices.iter().filter(|v| v.held || v.amp > 1e-4).count() as u32, Relaxed);
    }

    /// The pitch, in cents from the ideal, that voice slot `i` has now (for tests and the screen).
    pub fn pitch_error_cents(&self, i: usize) -> f32 {
        let note = self.voices[i].note as f32 + self.voct;
        self.conv[i].error_cents((note - 60.0) / 12.0, &self.env, &self.rises())
    }

    /// The phase increment of voice slot `i` in cycles per sample (for tests).
    pub fn voice_inc(&self, i: usize) -> f32 {
        self.voices[i].inc
    }
}
