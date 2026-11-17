//! Tidepool's sound and its link to the screen. Eight species voices, each a small piece of real DSP with its own
//! preallocated pool (a polyphony cap with voice stealing, the oldest note goes first):
//!
//! | species | voice |
//! |---|---|
//! | PLUCK | Karplus-Strong string: a noise burst round a delay line with a fractional read and a two-point low-pass |
//! | BELL | two-operator FM, an inharmonic 3.5 : 1 modulator whose index and level fall away, and a light upper partial |
//! | PAD | Cairn's six-voice poly with its slow soft pad sound |
//! | KICK | a sine that falls from three and a half times its pitch to the note, with a short click |
//! | HAT | noise through a high-pass with a short (an accent: longer) decay, tilted by the note |
//! | BASS | a saw and a sine an octave down through a two-pole low-pass, with a held amplitude |
//! | GLASS | four sine partials (1, 2, 3, 5) that ring for seconds, each at its own decay |
//! | CHIRP | a band-pass noise burst and a rising sine that settle on the note |
//!
//! A merged creature plays through the rich voice (the same poly, a detuned saw pair, a slower attack): chords.
//!
//! Audio thread: nothing here allocates, locks or panics. The pool is fixed arrays, every voice array is built once,
//! the output is soft-limited, and a sample that is not finite is replaced by silence and the voices are reset.
//! `Shared` is the lock-free link: atomics for the settings and commands going in and for the picture going out.

use super::model::*;
use crate::apps::cairn::engine::{Poly, SOUNDS};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

/// Samples per control step: the pool is stepped this often, and notes start on a step edge (0.7 ms at 48 kHz).
pub const CTRL: usize = 32;
const TAU: f32 = std::f32::consts::TAU;
const PL: usize = 2048;

pub const N_PLUCK: usize = 6;
pub const N_BELL: usize = 6;
pub const N_GLASS: usize = 4;
pub const N_CHIRP: usize = 4;
pub const N_KICK: usize = 3;
pub const N_HAT: usize = 4;
pub const N_BASS: usize = 2;
/// The most voices that can sound at once: the six species pools and the two six-voice polys.
pub const MAX_VOICES: usize = N_PLUCK + N_BELL + N_GLASS + N_CHIRP + N_KICK + N_HAT + N_BASS + 12;

pub fn midi_hz(m: u8) -> f32 {
    440.0 * ((m as f32 - 69.0) / 12.0).exp2()
}

fn pan_gains(p: f32) -> (f32, f32) {
    let a = p.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2;
    (a.cos() * 1.2, a.sin() * 1.2)
}

#[inline]
fn flush(x: f32) -> f32 {
    if x.abs() < 1e-18 {
        0.0
    } else {
        x
    }
}

struct Noise(u32);
impl Noise {
    #[inline]
    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as f32 / 2_147_483_648.0) - 1.0
    }
}

trait Slot {
    fn on(&self) -> bool;
    fn age(&self) -> u32;
}
fn pick<V: Slot>(v: &[V]) -> usize {
    if let Some(i) = v.iter().position(|x| !x.on()) {
        return i;
    }
    let mut best = 0;
    for i in 1..v.len() {
        if v[i].age() < v[best].age() {
            best = i;
        }
    }
    best
}

// ---------------------------------------------------------------------------------------------------- voices

#[derive(Clone, Copy)]
struct Pluck {
    d: [f32; PL],
    wp: usize,
    delay: f32,
    prev: f32,
    decay: f32,
    on: bool,
    env: f32,
    n: u32,
    age: u32,
    gl: f32,
    gr: f32,
}
impl Pluck {
    const fn idle() -> Pluck {
        Pluck { d: [0.0; PL], wp: 0, delay: 100.0, prev: 0.0, decay: 0.997, on: false, env: 0.0, n: 0, age: 0, gl: 0.0, gr: 0.0 }
    }
    fn start(&mut self, hz: f32, vel: f32, bright: f32, pan: f32, noise: &mut Noise, sr: f32, age: u32) {
        self.delay = (sr / hz - 0.5).clamp(4.0, (PL - 4) as f32);
        let n = self.delay.ceil() as usize + 2;
        let c = 0.3 + 0.6 * bright;
        let mut lp = 0.0;
        for k in 0..n {
            lp += c * (noise.next() - lp);
            self.d[(self.wp + PL - n + k) % PL] = lp * vel * 2.2;
        }
        self.prev = 0.0;
        // the string loses a little each trip round the line, so the time it rings is the same on every note:
        // about 2.5 s (dark) to 5.5 s (bright) to fall by 60 dB
        let t60 = 2.5 + 3.0 * bright;
        self.decay = (-6.908 / (t60 * hz.max(20.0))).exp().clamp(0.5, 0.9995);
        self.on = true;
        self.env = 1.0;
        self.n = 0;
        self.age = age;
        let (l, r) = pan_gains(pan);
        self.gl = l;
        self.gr = r;
    }
    #[inline]
    fn tick(&mut self) -> f32 {
        let rp = self.wp as f32 + PL as f32 - self.delay;
        let i0 = rp as usize;
        let fr = rp - i0 as f32;
        let (a, b) = (self.d[i0 % PL], self.d[(i0 + 1) % PL]);
        let s = a + (b - a) * fr;
        let y = flush(0.5 * (s + self.prev) * self.decay);
        self.prev = s;
        self.d[self.wp] = y;
        self.wp = (self.wp + 1) % PL;
        self.env = self.env.max(s.abs()) * 0.9996;
        self.n += 1;
        if self.n > 2000 && self.env < 3e-5 {
            self.on = false;
        }
        s
    }
}
impl Slot for Pluck {
    fn on(&self) -> bool {
        self.on
    }
    fn age(&self) -> u32 {
        self.age
    }
}

#[derive(Clone, Copy, Default)]
struct Bell {
    on: bool,
    pc: f32,
    pm: f32,
    p3: f32,
    ic: f32,
    im: f32,
    i3: f32,
    amp: f32,
    idx: f32,
    da: f32,
    di: f32,
    age: u32,
    gl: f32,
    gr: f32,
}
impl Bell {
    fn start(&mut self, hz: f32, vel: f32, bright: f32, pan: f32, sr: f32, age: u32) {
        self.ic = hz / sr;
        self.im = self.ic * 3.5;
        self.i3 = self.ic * 2.002;
        self.pc = 0.0;
        self.pm = 0.0;
        self.p3 = 0.0;
        self.amp = vel * 0.6;
        self.idx = 0.9 + 2.6 * bright;
        let secs = (2.4 - hz / 900.0).clamp(0.5, 2.4);
        self.da = (-1.0 / (sr * secs)).exp();
        self.di = (-1.0 / (sr * 0.45)).exp();
        self.on = true;
        self.age = age;
        let (l, r) = pan_gains(pan);
        self.gl = l;
        self.gr = r;
    }
    #[inline]
    fn tick(&mut self) -> f32 {
        let m = (TAU * self.pm).sin() * self.idx;
        let o = (TAU * self.pc + m).sin() + 0.22 * (TAU * self.p3).sin();
        self.pc = (self.pc + self.ic).fract();
        self.pm = (self.pm + self.im).fract();
        self.p3 = (self.p3 + self.i3).fract();
        self.amp *= self.da;
        self.idx *= self.di;
        if self.amp < 1e-4 {
            self.on = false;
        }
        o * self.amp
    }
}
impl Slot for Bell {
    fn on(&self) -> bool {
        self.on
    }
    fn age(&self) -> u32 {
        self.age
    }
}

#[derive(Clone, Copy, Default)]
struct Glass {
    on: bool,
    ph: [f32; 4],
    inc: [f32; 4],
    amp: [f32; 4],
    dec: [f32; 4],
    att: f32,
    att_inc: f32,
    age: u32,
    gl: f32,
    gr: f32,
}
impl Glass {
    fn start(&mut self, hz: f32, vel: f32, bright: f32, pan: f32, sr: f32, age: u32) {
        const R: [f32; 4] = [1.0, 2.0, 3.0, 5.0];
        const W: [f32; 4] = [1.0, 0.45, 0.2, 0.1];
        const S: [f32; 4] = [1.0, 0.7, 0.45, 0.3];
        for k in 0..4 {
            self.ph[k] = 0.0;
            let f = (hz * R[k]).min(sr * 0.45);
            self.inc[k] = f / sr;
            self.amp[k] = vel * 0.4 * W[k] * if k == 0 { 1.0 } else { 0.4 + 0.6 * bright };
            self.dec[k] = (-1.0 / (sr * S[k])).exp();
        }
        self.att = 0.0;
        self.att_inc = 1.0 / (0.008 * sr);
        self.on = true;
        self.age = age;
        let (l, r) = pan_gains(pan);
        self.gl = l;
        self.gr = r;
    }
    #[inline]
    fn tick(&mut self) -> f32 {
        let mut o = 0.0;
        for k in 0..4 {
            o += (TAU * self.ph[k]).sin() * self.amp[k];
            self.ph[k] = (self.ph[k] + self.inc[k]).fract();
            self.amp[k] *= self.dec[k];
        }
        self.att = (self.att + self.att_inc).min(1.0);
        if self.amp[0] < 1e-5 {
            self.on = false;
        }
        o * self.att
    }
}
impl Slot for Glass {
    fn on(&self) -> bool {
        self.on
    }
    fn age(&self) -> u32 {
        self.age
    }
}

#[derive(Clone, Copy, Default)]
struct Chirp {
    on: bool,
    hz: f32,
    t: u32,
    ph: f32,
    low: f32,
    band: f32,
    amp: f32,
    sr: f32,
    age: u32,
    gl: f32,
    gr: f32,
}
impl Chirp {
    fn start(&mut self, hz: f32, vel: f32, pan: f32, sr: f32, age: u32) {
        self.hz = hz.min(sr * 0.2);
        self.t = 0;
        self.ph = 0.0;
        self.low = 0.0;
        self.band = 0.0;
        self.amp = vel * 0.7;
        self.sr = sr;
        self.on = true;
        self.age = age;
        let (l, r) = pan_gains(pan);
        self.gl = l;
        self.gr = r;
    }
    #[inline]
    fn tick(&mut self, noise: f32) -> f32 {
        let t = self.t as f32 / self.sr;
        let rise = 1.0 - (-t / 0.035).exp();
        let f = self.hz * (0.5 + 0.5 * rise);
        let env = (-t / 0.16).exp() * (1.0 - (-t / 0.003).exp());
        let f1 = (2.0 * (std::f32::consts::PI * (f * 1.2) / self.sr).sin()).min(1.2);
        self.low = flush(self.low + f1 * self.band);
        let high = noise - self.low - 0.18 * self.band;
        self.band = flush(self.band + f1 * high);
        self.ph = (self.ph + f / self.sr).fract();
        self.t += 1;
        if env < 1e-4 && t > 0.05 {
            self.on = false;
        }
        (self.band * 0.5 + (TAU * self.ph).sin() * 0.35) * env * self.amp
    }
}
impl Slot for Chirp {
    fn on(&self) -> bool {
        self.on
    }
    fn age(&self) -> u32 {
        self.age
    }
}

#[derive(Clone, Copy, Default)]
struct Kick {
    on: bool,
    hz: f32,
    t: u32,
    ph: f32,
    amp: f32,
    sr: f32,
    age: u32,
    gl: f32,
    gr: f32,
}
impl Kick {
    fn start(&mut self, hz: f32, vel: f32, pan: f32, sr: f32, age: u32) {
        self.hz = hz;
        self.t = 0;
        self.ph = 0.0;
        self.amp = vel * 0.95;
        self.sr = sr;
        self.on = true;
        self.age = age;
        let (l, r) = pan_gains(pan);
        self.gl = l;
        self.gr = r;
    }
    #[inline]
    fn tick(&mut self, noise: f32) -> f32 {
        let t = self.t as f32 / self.sr;
        let f = self.hz * (1.0 + 2.5 * (-t / 0.03).exp());
        self.ph = (self.ph + f / self.sr).fract();
        let env = (-t / 0.26).exp();
        let click = noise * (-t / 0.0025).exp() * 0.25;
        self.t += 1;
        if env < 2e-4 {
            self.on = false;
        }
        ((TAU * self.ph).sin() * env + click) * self.amp
    }
}
impl Slot for Kick {
    fn on(&self) -> bool {
        self.on
    }
    fn age(&self) -> u32 {
        self.age
    }
}

#[derive(Clone, Copy, Default)]
struct Hat {
    on: bool,
    lp: f32,
    a: f32,
    env: f32,
    dec: f32,
    amp: f32,
    age: u32,
    gl: f32,
    gr: f32,
}
impl Hat {
    fn start(&mut self, hz: f32, vel: f32, bright: f32, accent: bool, pan: f32, sr: f32, age: u32) {
        self.lp = 0.0;
        self.a = (0.2 + 0.3 * bright + (hz / 4000.0).min(0.2)).clamp(0.1, 0.8);
        self.env = 1.0;
        let secs = if accent { 0.11 } else { 0.045 };
        self.dec = (-1.0 / (sr * secs)).exp();
        self.amp = vel * 0.8;
        self.on = true;
        self.age = age;
        let (l, r) = pan_gains(pan);
        self.gl = l;
        self.gr = r;
    }
    #[inline]
    fn tick(&mut self, noise: f32) -> f32 {
        self.lp += self.a * (noise - self.lp);
        let s = noise - self.lp;
        self.env *= self.dec;
        if self.env < 1e-3 {
            self.on = false;
        }
        s * self.env * self.amp
    }
}
impl Slot for Hat {
    fn on(&self) -> bool {
        self.on
    }
    fn age(&self) -> u32 {
        self.age
    }
}

#[derive(Clone, Copy, Default)]
struct Bass {
    on: bool,
    ph: f32,
    ph2: f32,
    inc: f32,
    y1: f32,
    y2: f32,
    a: f32,
    env: f32,
    t: u32,
    hold: u32,
    rel: f32,
    amp: f32,
    age: u32,
    gl: f32,
    gr: f32,
}
impl Bass {
    fn start(&mut self, hz: f32, vel: f32, bright: f32, hold: u32, pan: f32, sr: f32, age: u32) {
        self.ph = 0.0;
        self.ph2 = 0.0;
        self.inc = hz / sr;
        let fc = (hz * 2.0 + 180.0 + 500.0 * bright).min(sr * 0.2);
        self.a = 1.0 - (-TAU * fc / sr).exp();
        self.y1 = 0.0;
        self.y2 = 0.0;
        self.env = 0.0;
        self.t = 0;
        self.hold = hold.max(200);
        self.rel = (-1.0 / (sr * 0.06)).exp();
        self.amp = vel * 0.9;
        self.on = true;
        self.age = age;
        let (l, r) = pan_gains(pan);
        self.gl = l;
        self.gr = r;
    }
    #[inline]
    fn tick(&mut self, sr: f32) -> f32 {
        let saw = 2.0 * self.ph - 1.0;
        let sub = (TAU * self.ph2).sin();
        self.ph = (self.ph + self.inc).fract();
        self.ph2 = (self.ph2 + self.inc * 0.5).fract();
        self.y1 = flush(self.y1 + self.a * (saw - self.y1));
        self.y2 = flush(self.y2 + self.a * (self.y1 - self.y2));
        if self.t < self.hold {
            self.env = (self.env + 1.0 / (0.004 * sr)).min(1.0);
        } else {
            self.env *= self.rel;
            if self.env < 1e-4 {
                self.on = false;
            }
        }
        self.t += 1;
        (0.6 * self.y2 + 0.55 * sub) * self.env * self.amp
    }
}
impl Slot for Bass {
    fn on(&self) -> bool {
        self.on
    }
    fn age(&self) -> u32 {
        self.age
    }
}

// ---------------------------------------------------------------------------------------------------- the engine

/// One note that sounded, packed for the picture (the ripples): slot 4 bits, note 7, velocity 7, voice 4, flags 5.
pub fn pack_event(e: &NoteEvent) -> u32 {
    let flags = (e.merge as u32) | (e.echo as u32) << 1 | (e.birth as u32) << 2 | (e.answer as u32) << 3 | (e.replay as u32) << 4;
    (e.slot as u32 & 15) | ((e.notes[0] as u32 & 127) << 4) | (((e.vel.clamp(0.0, 1.0) * 127.0) as u32) << 11) | ((e.voice as u32 & 15) << 18) | (flags << 22) | (1 << 31)
}

pub struct Unpacked {
    pub slot: usize,
    pub note: u8,
    pub vel: f32,
    pub voice: u8,
    pub merge: bool,
    pub echo: bool,
    pub birth: bool,
    pub answer: bool,
    pub replay: bool,
}

pub fn unpack_event(w: u32) -> Unpacked {
    Unpacked {
        slot: (w & 15) as usize,
        note: ((w >> 4) & 127) as u8,
        vel: ((w >> 11) & 127) as f32 / 127.0,
        voice: ((w >> 18) & 15) as u8,
        merge: (w >> 22) & 1 == 1,
        echo: (w >> 23) & 1 == 1,
        birth: (w >> 24) & 1 == 1,
        answer: (w >> 25) & 1 == 1,
        replay: (w >> 26) & 1 == 1,
    }
}

pub const RING: usize = 64;

pub struct Engine {
    pub pool: Pool,
    ev: EventBuf,
    sr: f32,
    bpm: f32,
    noise: Noise,
    clock: u32,
    pluck: [Pluck; N_PLUCK],
    bell: [Bell; N_BELL],
    glass: [Glass; N_GLASS],
    chirp: [Chirp; N_CHIRP],
    kick: [Kick; N_KICK],
    hat: [Hat; N_HAT],
    bass: [Bass; N_BASS],
    pad: Poly,
    rich: Poly,
    pad_pan: f32,
    rich_pan: f32,
    norm: f32,
    vol: f32,
    pub peak: f32,
    /// Samples that were not finite (and so were silenced); stays zero.
    pub nan_hits: u32,
    pub ring: [u32; RING],
    pub head: u32,
    summon_seen: u32,
    calm_seen: u32,
    pub triggered: u64,
    restored: bool,
}

impl Engine {
    pub fn new(sr: f32, seed: u32) -> Box<Engine> {
        Box::new(Engine {
            pool: Pool::new(seed),
            ev: EventBuf::new(),
            sr: sr.clamp(8000.0, 192_000.0),
            bpm: 100.0,
            noise: Noise(0x2545_F491),
            clock: 0,
            pluck: [Pluck::idle(); N_PLUCK],
            bell: [Bell::default(); N_BELL],
            glass: [Glass::default(); N_GLASS],
            chirp: [Chirp::default(); N_CHIRP],
            kick: [Kick::default(); N_KICK],
            hat: [Hat::default(); N_HAT],
            bass: [Bass::default(); N_BASS],
            pad: Poly::new(),
            rich: Poly::new(),
            pad_pan: 0.5,
            rich_pan: 0.5,
            norm: 1.0,
            vol: 0.0,
            peak: 0.0,
            nan_hits: 0,
            ring: [0; RING],
            head: 0,
            summon_seen: 0,
            calm_seen: 0,
            triggered: 0,
            restored: false,
        })
    }

    pub fn set_rate(&mut self, sr: f32) {
        if sr.is_finite() && sr >= 8000.0 && (sr - self.sr).abs() > 0.5 {
            self.sr = sr.min(192_000.0);
            self.kill_voices();
        }
    }

    /// Voices sounding now (the two polys count as their six).
    pub fn voices_on(&self) -> usize {
        self.pluck.iter().filter(|v| v.on).count()
            + self.bell.iter().filter(|v| v.on).count()
            + self.glass.iter().filter(|v| v.on).count()
            + self.chirp.iter().filter(|v| v.on).count()
            + self.kick.iter().filter(|v| v.on).count()
            + self.hat.iter().filter(|v| v.on).count()
            + self.bass.iter().filter(|v| v.on).count()
    }

    /// How many voices of each kind are sounding: pluck, bell, glass, chirp, kick, hat, bass (the tests).
    pub fn on_counts(&self) -> [usize; 7] {
        [
            self.pluck.iter().filter(|v| v.on).count(),
            self.bell.iter().filter(|v| v.on).count(),
            self.glass.iter().filter(|v| v.on).count(),
            self.chirp.iter().filter(|v| v.on).count(),
            self.kick.iter().filter(|v| v.on).count(),
            self.hat.iter().filter(|v| v.on).count(),
            self.bass.iter().filter(|v| v.on).count(),
        ]
    }

    /// True while anything is sounding or could start by itself (for the background-audio decision).
    pub fn busy(&self) -> bool {
        self.pool.any_awake() || self.voices_on() > 0 || self.pad.busy() || self.rich.busy()
    }

    pub fn kill_voices(&mut self) {
        for v in self.pluck.iter_mut() {
            v.on = false;
        }
        for v in self.bell.iter_mut() {
            v.on = false;
        }
        for v in self.glass.iter_mut() {
            v.on = false;
        }
        for v in self.chirp.iter_mut() {
            v.on = false;
        }
        for v in self.kick.iter_mut() {
            v.on = false;
        }
        for v in self.hat.iter_mut() {
            v.on = false;
        }
        for v in self.bass.iter_mut() {
            v.on = false;
        }
        self.pad.kill();
        self.rich.kill();
    }

    /// Sounds the events in `ev` and clears it.
    fn trigger_all(&mut self) {
        for k in 0..self.ev.n {
            let e = self.ev.ev[k];
            self.trigger(&e);
        }
        self.ev.clear();
    }

    /// Sounds one event (the pool does this itself; the tests and the picture checks use it to fire a note).
    pub fn trigger_event(&mut self, e: &NoteEvent) {
        self.trigger(e);
    }

    #[cfg(test)]
    pub fn poison(&mut self) {
        self.pluck[0].on = true;
        self.pluck[0].delay = f32::NAN;
        self.pluck[0].d[0] = f32::NAN;
        self.bell[0].on = true;
        self.bell[0].amp = f32::INFINITY;
    }

    fn trigger(&mut self, e: &NoteEvent) {
        if e.n == 0 {
            return;
        }
        self.clock = self.clock.wrapping_add(1);
        self.triggered += 1;
        let sr = self.sr;
        let age = self.clock;
        let hz = midi_hz(e.notes[0]);
        let vel = e.vel.clamp(0.0, 1.0);
        let bright = e.bright.clamp(0.0, 1.0);
        let hold = ((e.dur_beats.max(0.05) as f64 * 60.0 / self.bpm as f64) * sr as f64) as u32;
        self.ring[(self.head as usize) % RING] = pack_event(e);
        self.head = self.head.wrapping_add(1);
        match e.voice {
            Voice::Pluck => {
                let i = pick(&self.pluck);
                self.pluck[i].start(hz, vel, bright, e.pan, &mut self.noise, sr, age);
            }
            Voice::Bell => {
                let i = pick(&self.bell);
                self.bell[i].start(hz, vel, bright, e.pan, sr, age);
            }
            Voice::Glass => {
                let i = pick(&self.glass);
                self.glass[i].start(hz, vel, bright, e.pan, sr, age);
            }
            Voice::Chirp => {
                let i = pick(&self.chirp);
                self.chirp[i].start(hz, vel, e.pan, sr, age);
            }
            Voice::Kick => {
                let i = pick(&self.kick);
                self.kick[i].start(hz, vel, e.pan, sr, age);
            }
            Voice::Hat => {
                let i = pick(&self.hat);
                self.hat[i].start(hz, vel, bright, e.vel > 0.4, e.pan, sr, age);
            }
            Voice::Bass => {
                let i = pick(&self.bass);
                self.bass[i].start(hz, vel, bright, hold, e.pan, sr, age);
            }
            Voice::Pad => {
                self.pad_pan = e.pan;
                for k in 0..e.n as usize {
                    self.pad.note_on(e.notes[k] as i32, vel * 0.8, 1, hold as i32);
                }
            }
            Voice::Rich => {
                self.rich_pan = e.pan;
                for k in 0..e.n as usize {
                    self.rich.note_on(e.notes[k] as i32, vel * 0.7, 1, hold as i32);
                }
            }
        }
    }

    /// A pad press, with the sound it makes.
    pub fn wake(&mut self, pad: usize, ctl: &Controls) {
        self.bpm = ctl.bpm.clamp(40.0, 220.0);
        self.pool.wake(pad, ctl, &mut self.ev);
        self.trigger_all();
    }

    pub fn summon(&mut self, ctl: &Controls) -> Option<Kind> {
        self.pool.summon(ctl)
    }

    /// Stops everything now: creatures asleep, voices silent.
    pub fn calm(&mut self) {
        self.pool.sleep_all();
        self.kill_voices();
    }

    /// Renders `l.len()` samples (both slices the same length). The pool is stepped every `CTRL` samples.
    pub fn render(&mut self, ctl: &Controls, volume: f32, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        self.bpm = ctl.bpm.clamp(40.0, 220.0);
        self.vol = volume.clamp(0.0, 1.5);
        let pad = SOUNDS[0][3];
        let rich = SOUNDS[0][0];
        let (pl, pr) = pan_gains(self.pad_pan);
        let (rl, rr) = pan_gains(self.rich_pan);
        let mut done = 0;
        let sr = self.sr;
        while done < n {
            let m = (n - done).min(CTRL);
            self.pool.step(m as f32 / sr, ctl, &mut self.ev);
            self.trigger_all();
            // loudness: more creatures share the headroom
            let want = self.vol * 0.9 / (self.pool.awake().max(2) as f32).sqrt();
            for i in 0..m {
                self.norm += (want - self.norm) * 0.0008;
                let nz = self.noise.next();
                let (mut a, mut b) = (0.0f32, 0.0f32);
                for v in self.pluck.iter_mut().filter(|v| v.on) {
                    let s = v.tick();
                    a += s * v.gl;
                    b += s * v.gr;
                }
                for v in self.bell.iter_mut().filter(|v| v.on) {
                    let s = v.tick();
                    a += s * v.gl;
                    b += s * v.gr;
                }
                for v in self.glass.iter_mut().filter(|v| v.on) {
                    let s = v.tick();
                    a += s * v.gl;
                    b += s * v.gr;
                }
                for v in self.chirp.iter_mut().filter(|v| v.on) {
                    let s = v.tick(nz);
                    a += s * v.gl;
                    b += s * v.gr;
                }
                for v in self.kick.iter_mut().filter(|v| v.on) {
                    let s = v.tick(nz);
                    a += s * v.gl;
                    b += s * v.gr;
                }
                for v in self.hat.iter_mut().filter(|v| v.on) {
                    let s = v.tick(nz);
                    a += s * v.gl;
                    b += s * v.gr;
                }
                for v in self.bass.iter_mut().filter(|v| v.on) {
                    let s = v.tick(sr);
                    a += s * v.gl;
                    b += s * v.gr;
                }
                let p = self.pad.tick(&pad, sr);
                a += p * pl;
                b += p * pr;
                let q = self.rich.tick(&rich, sr);
                a += q * rl;
                b += q * rr;
                let (mut x, mut y) = (soft(a * self.norm).clamp(-1.0, 1.0), soft(b * self.norm).clamp(-1.0, 1.0));
                if !x.is_finite() || !y.is_finite() {
                    self.nan_hits += 1;
                    self.kill_voices();
                    x = 0.0;
                    y = 0.0;
                    self.norm = 0.2;
                }
                l[done + i] = x;
                r[done + i] = y;
                self.peak = self.peak.max(x.abs()).max(y.abs());
            }
            done += m;
        }
    }

    /// One block the way the app drives it: commands and settings from `sh` in, the picture out.
    pub fn run_block(&mut self, sh: &Shared, l: &mut [f32], r: &mut [f32]) {
        if !self.restored {
            self.restored = true;
            self.pool.progress = sh.progress();
            self.summon_seen = sh.summon.load(Relaxed);
            self.calm_seen = sh.calm.load(Relaxed);
        }
        let ctl = sh.controls(self.pool.progress.unlocked);
        self.bpm = ctl.bpm;
        let calm = sh.calm.load(Relaxed);
        if calm != self.calm_seen {
            self.calm_seen = calm;
            self.calm();
        }
        let sleep = sh.sleep.swap(0, Relaxed);
        let wake = sh.wake.swap(0, Relaxed);
        for pad in 0..SLOTS {
            if sleep >> pad & 1 == 1 {
                self.pool.sleep(pad);
            }
        }
        if sh.on.load(Relaxed) {
            for pad in 0..SLOTS {
                if wake >> pad & 1 == 1 {
                    self.wake(pad, &ctl);
                }
            }
        } else if self.pool.any_awake() {
            self.pool.sleep_all();
        }
        let s = sh.summon.load(Relaxed);
        while self.summon_seen != s {
            self.summon_seen = self.summon_seen.wrapping_add(1);
            if sh.on.load(Relaxed) {
                self.pool.summon(&ctl);
            }
        }
        self.render(&ctl, sh.volume(), l, r);
        sh.publish(self);
    }
}

/// A soft clip: linear to 0.6, then a smooth knee towards 1.
#[inline]
pub fn soft(x: f32) -> f32 {
    let a = x.abs();
    if a < 0.6 {
        x
    } else {
        (0.6 + 0.4 * ((a - 0.6) / 0.4).tanh()).copysign(x)
    }
}

// ---------------------------------------------------------------------------------------------------- the link

const CR_STRIDE: usize = 10;
const PR_BASE: usize = SLOTS * CR_STRIDE; // 160
const PR_STRIDE: usize = 5;
const MISC: usize = PR_BASE + 4 * PR_STRIDE; // 180
const PROG: usize = MISC + 24; // 204
const RING_AT: usize = PROG + 12; // 216
const VIEW_LEN: usize = RING_AT + 1 + RING;

/// What the screen thread and the audio thread share. Everything is an atomic: no lock, no allocation.
pub struct Shared {
    pub key: AtomicU32,
    pub scale: AtomicU32,
    pub bpm: AtomicU32,
    pub mood: AtomicU32,
    /// 0 follows the highest unlocked level; 1 to 6 picks one (never above what is unlocked).
    pub level_row: AtomicU32,
    pub free: AtomicBool,
    /// 0 for the pads' own mix, else 1 + the species index.
    pub species: AtomicU32,
    pub volume: AtomicU32,
    pub stick: [AtomicU32; 2],
    pub jack: [AtomicU32; 2],
    pub wake: AtomicU32,
    pub sleep: AtomicU32,
    pub summon: AtomicU32,
    pub calm: AtomicU32,
    pub on: AtomicBool,
    view: Vec<AtomicU32>,
}

fn f(x: f32) -> u32 {
    x.to_bits()
}

impl Shared {
    pub fn new() -> Shared {
        Shared {
            key: AtomicU32::new(0),
            scale: AtomicU32::new(0),
            bpm: AtomicU32::new(100),
            mood: AtomicU32::new(f(0.5)),
            level_row: AtomicU32::new(0),
            free: AtomicBool::new(false),
            species: AtomicU32::new(0),
            volume: AtomicU32::new(f(0.8)),
            stick: [AtomicU32::new(0), AtomicU32::new(0)],
            jack: [AtomicU32::new(0), AtomicU32::new(0)],
            wake: AtomicU32::new(0),
            sleep: AtomicU32::new(0),
            summon: AtomicU32::new(0),
            calm: AtomicU32::new(0),
            on: AtomicBool::new(false),
            view: (0..VIEW_LEN).map(|_| AtomicU32::new(0)).collect(),
        }
    }

    pub fn set_f(a: &AtomicU32, v: f32) {
        a.store(f(if v.is_finite() { v } else { 0.0 }), Relaxed);
    }
    pub fn get_f(a: &AtomicU32) -> f32 {
        let v = f32::from_bits(a.load(Relaxed));
        if v.is_finite() {
            v
        } else {
            0.0
        }
    }

    pub fn volume(&self) -> f32 {
        Shared::get_f(&self.volume)
    }

    /// What the pool is given this block: the settings, and the level in force.
    pub fn controls(&self, unlocked: u8) -> Controls {
        let free = self.free.load(Relaxed);
        let row = self.level_row.load(Relaxed) as u8;
        let level = if free {
            MAX_LEVEL
        } else if row == 0 {
            unlocked.clamp(1, MAX_LEVEL)
        } else {
            row.min(unlocked).clamp(1, MAX_LEVEL)
        };
        let sp = self.species.load(Relaxed) as usize;
        let jack = [Shared::get_f(&self.jack[0]), Shared::get_f(&self.jack[1])];
        Controls {
            bpm: self.bpm.load(Relaxed).clamp(40, 220) as f32,
            key: (self.key.load(Relaxed) % 12) as u8,
            scale: (self.scale.load(Relaxed) as usize).min(7),
            mood: Shared::get_f(&self.mood).clamp(0.0, 1.0),
            level,
            free,
            stick: [(Shared::get_f(&self.stick[0]) + jack[0]).clamp(-1.0, 1.0), (Shared::get_f(&self.stick[1]) + jack[1]).clamp(-1.0, 1.0)],
            species: if sp >= 1 && sp <= 8 { Some(SPECIES[sp - 1]) } else { None },
        }
    }

    /// Progress as the app last stored it (the audio side reads it once, when it starts).
    pub fn progress(&self) -> Progress {
        let g = |i: usize| self.view[PROG + i].load(Relaxed);
        Progress { unlocked: g(0) as u8, merges: g(1), synced_bars: g(2), max_size: g(3) as u8, pred_kinds: g(4) as u8, pred_eats: g(5), tide_cycles: g(6), poly_bars: g(7), conducted_bars: g(8), loops: g(9) }.sanitised()
    }

    pub fn store_progress(&self, p: &Progress) {
        let s = |i: usize, v: u32| self.view[PROG + i].store(v, Relaxed);
        s(0, p.unlocked as u32);
        s(1, p.merges);
        s(2, p.synced_bars);
        s(3, p.max_size as u32);
        s(4, p.pred_kinds as u32);
        s(5, p.pred_eats);
        s(6, p.tide_cycles);
        s(7, p.poly_bars);
        s(8, p.conducted_bars);
        s(9, p.loops);
    }

    /// The audio thread's picture of the pool, after a block.
    pub fn publish(&self, e: &Engine) {
        let v = &self.view;
        let p = &e.pool;
        for (i, c) in p.c.iter().enumerate() {
            let b = i * CR_STRIDE;
            v[b].store(c.alive as u32, Relaxed);
            v[b + 1].store(c.species.index() as u32, Relaxed);
            v[b + 2].store(c.size as u32, Relaxed);
            v[b + 3].store(c.partner.index() as u32, Relaxed);
            v[b + 4].store(f(c.x), Relaxed);
            v[b + 5].store(f(c.y), Relaxed);
            v[b + 6].store(f((-c.since * 2.5).exp()), Relaxed);
            v[b + 7].store(c.bond as u32, Relaxed);
            v[b + 8].store(f(c.t.fract() as f32), Relaxed);
            v[b + 9].store(c.pat.len as u32, Relaxed);
        }
        for (k, q) in p.preds.iter().enumerate() {
            let b = PR_BASE + k * PR_STRIDE;
            v[b].store(q.active as u32, Relaxed);
            v[b + 1].store(f(q.x), Relaxed);
            v[b + 2].store(f(q.y), Relaxed);
            v[b + 3].store(q.on as u32, Relaxed);
            v[b + 4].store(q.kind.index() as u32, Relaxed);
        }
        let m = MISC;
        v[m].store(f(p.cond[0]), Relaxed);
        v[m + 1].store(f(p.cond[1]), Relaxed);
        v[m + 2].store((p.level_now >= 5) as u32, Relaxed);
        v[m + 3].store(f((p.tide_phase / TIDE_BEATS) as f32), Relaxed);
        v[m + 4].store(f(p.tide_vec[0]), Relaxed);
        v[m + 5].store(f(p.tide_vec[1]), Relaxed);
        v[m + 6].store(f(p.current[0]), Relaxed);
        v[m + 7].store(f(p.current[1]), Relaxed);
        v[m + 8].store(p.key_now as u32, Relaxed);
        v[m + 9].store(p.chord_root as u32, Relaxed);
        v[m + 10].store(p.level_now as u32, Relaxed);
        v[m + 11].store(f((p.loop_beat / LOOP_BEATS) as f32), Relaxed);
        v[m + 12].store(p.memory() as u32, Relaxed);
        v[m + 13].store(p.laps, Relaxed);
        v[m + 14].store(p.awake() as u32, Relaxed);
        v[m + 15].store(f(e.peak), Relaxed);
        v[m + 16].store(p.scale_now as u32, Relaxed);
        v[m + 17].store(p.quarter() as u32, Relaxed);
        v[m + 18].store((e.voices_on() > 0 || e.pad.busy() || e.rich.busy()) as u32, Relaxed);
        self.store_progress(&p.progress);
        for k in 0..RING {
            v[RING_AT + 1 + k].store(e.ring[k], Relaxed);
        }
        v[RING_AT].store(e.head, Relaxed);
    }

    /// A copy of what the audio thread last published.
    pub fn view(&self) -> View {
        let v = &self.view;
        let g = |i: usize| f32::from_bits(v[i].load(Relaxed));
        let u = |i: usize| v[i].load(Relaxed);
        let mut out = View::default();
        for i in 0..SLOTS {
            let b = i * CR_STRIDE;
            out.c[i] = CreatureView { alive: u(b) == 1, species: SPECIES[(u(b + 1) as usize).min(7)], size: u(b + 2) as u8, partner: SPECIES[(u(b + 3) as usize).min(7)], x: g(b + 4), y: g(b + 5), glow: g(b + 6), bond: u(b + 7) as u16, phase: g(b + 8), len: u(b + 9) as u8 };
        }
        for k in 0..4 {
            let b = PR_BASE + k * PR_STRIDE;
            out.pred[k] = PredView { active: u(b) == 1, x: g(b + 1), y: g(b + 2), on: u(b + 3) as u16, kind: KINDS[(u(b + 4) as usize).min(3)] };
        }
        let m = MISC;
        out.cond = [g(m), g(m + 1)];
        out.cond_on = u(m + 2) == 1;
        out.tide = g(m + 3);
        out.tide_vec = [g(m + 4), g(m + 5)];
        out.current = [g(m + 6), g(m + 7)];
        out.key = u(m + 8) as u8;
        out.chord_root = u(m + 9) as i32;
        out.level = u(m + 10) as u8;
        out.loop_phase = g(m + 11);
        out.memory = u(m + 12);
        out.laps = u(m + 13);
        out.awake = u(m + 14);
        out.peak = g(m + 15);
        out.scale = u(m + 16) as usize;
        out.quarter = u(m + 17) as usize;
        out.ringing = u(m + 18) == 1;
        out.progress = self.progress();
        out.head = u(RING_AT);
        out
    }

    /// The notes published since `*tail` (at most the ring), oldest first, for the ripples.
    pub fn new_events(&self, tail: &mut u32, mut each: impl FnMut(Unpacked)) {
        let head = self.view[RING_AT].load(Relaxed);
        let behind = head.wrapping_sub(*tail);
        if behind as usize > RING {
            *tail = head.wrapping_sub(RING as u32);
        }
        while *tail != head {
            let w = self.view[RING_AT + 1 + (*tail as usize) % RING].load(Relaxed);
            if w >> 31 == 1 {
                each(unpack_event(w));
            }
            *tail = tail.wrapping_add(1);
        }
    }
}

impl Default for Shared {
    fn default() -> Self {
        Shared::new()
    }
}

#[derive(Clone, Copy)]
pub struct CreatureView {
    pub alive: bool,
    pub species: Species,
    pub size: u8,
    pub partner: Species,
    pub x: f32,
    pub y: f32,
    pub glow: f32,
    pub bond: u16,
    pub phase: f32,
    pub len: u8,
}
#[derive(Clone, Copy)]
pub struct PredView {
    pub active: bool,
    pub x: f32,
    pub y: f32,
    pub on: u16,
    pub kind: Kind,
}

#[derive(Clone)]
pub struct View {
    pub c: [CreatureView; SLOTS],
    pub pred: [PredView; 4],
    pub cond: [f32; 2],
    pub cond_on: bool,
    pub tide: f32,
    pub tide_vec: [f32; 2],
    pub current: [f32; 2],
    pub key: u8,
    pub chord_root: i32,
    pub level: u8,
    pub loop_phase: f32,
    pub memory: u32,
    pub laps: u32,
    pub awake: u32,
    pub peak: f32,
    pub scale: usize,
    pub quarter: usize,
    /// Voices are still sounding (a tail), even if no creature is awake.
    pub ringing: bool,
    pub progress: Progress,
    pub head: u32,
}

impl Default for View {
    fn default() -> View {
        let cv = CreatureView { alive: false, species: Species::Pluck, size: 0, partner: Species::Pluck, x: 0.5, y: 0.5, glow: 0.0, bond: 0, phase: 0.0, len: 4 };
        let pv = PredView { active: false, x: 0.5, y: 0.5, on: 0, kind: Kind::Hush };
        View {
            c: [cv; SLOTS],
            pred: [pv; 4],
            cond: [0.5; 2],
            cond_on: false,
            tide: 0.0,
            tide_vec: [0.0; 2],
            current: [0.0; 2],
            key: 0,
            chord_root: 0,
            level: 1,
            loop_phase: 0.0,
            memory: 0,
            laps: 0,
            awake: 0,
            peak: 0.0,
            scale: 0,
            quarter: 0,
            ringing: false,
            progress: Progress::new(),
            head: 0,
        }
    }
}
