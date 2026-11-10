//! Rhodes: a Mark I style tine electric piano.
//!
//! A real Rhodes is a hammer with a felt tip striking a tine (a thin steel
//! rod) that is clamped into a tone bar; a magnetic pickup sits beside the
//! tine. Nothing here is a sample. Each key is modelled the way the
//! instrument produces its sound:
//!
//! * **Tine + tone bar.** Modal synthesis with four decaying resonators: the
//!   fundamental, a second fundamental a few cents sharp (tine and tone bar
//!   are two coupled resonators, which is where the slow shimmer of a held
//!   Rhodes note comes from), and two overtones at the clamped-free cantilever
//!   ratios 6.267 and 17.55 (Euler-Bernoulli beam, not harmonic). The first of
//!   those is the bell: strong and quick to die on the attack, and much
//!   stronger when the key is struck hard. Bass notes ring for many seconds,
//!   treble ones for a couple.
//! * **Pickup.** The pickup output goes as 1 / (gap - displacement), which is
//!   asymmetric: the tine is closer to the pole piece on one side of its swing.
//!   That asymmetry puts even harmonics and a growl on the note. It is applied
//!   per voice, as on the instrument (one pickup per tine), and because the
//!   displacement scales with how hard the key was hit, the bark is
//!   velocity-dependent and fades away as the tine rings down. The Bark knob
//!   moves the tine closer to the pickup.
//! * **Hammer.** A burst of low-passed noise (felt on steel) whose brightness
//!   follows velocity, plus a short key-bed thump. Neither goes through the
//!   pickup.
//! * **Damper.** Released keys are damped by felt. The dampers are strongest
//!   in the bass, and the top of the keyboard is only lightly damped, as on
//!   the real thing (the exact real damper times were not measured; the curve
//!   is a plausible fit, not a measurement). A sustain pedal row holds them off.
//! * **Amp.** Bass and treble shelving, then the Suitcase style stereo
//!   vibrato: a slow amplitude LFO that is either the same on both channels
//!   (tremolo) or opposite (auto-pan), and a soft clip for the preamp.
//!
//! The pads are a chromatic keyboard (same layout as the other instruments);
//! MIDI and notes from the sequencers arrive on the note bus. Twelve voices;
//! when all are busy a new note takes a free one, else the oldest released
//! one, else the oldest held one.

use super::mi_kit::{pad_note, Keys, NoteQueue};
use crate::{
    app::{App, Input, RowShape, SlintExtra},
    apps::kids_kit as kit,
    audio::AudioProcessor,
    audio_bus::AudioBus,
    display::{FrameBuffer, HEIGHT, WIDTH},
    mixer_bus::MixerBus,
    modbus::ModBus,
    paramlist::ParamList,
    spleen_fonts::{SPLEEN_16X32, SPLEEN_6X12, SPLEEN_8X16},
    util::AtomicF32,
};
use embedded_graphics::{mono_font::MonoTextStyle, pixelcolor::Rgb565, prelude::*, primitives::{Circle, Line, PrimitiveStyle, Rectangle}, text::Text};
use std::f32::consts::TAU;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Arc, Mutex,
};

const APP_NAME: &str = "Rhodes";
const VOICES: usize = 12;

// Control indices. Everything is stored 0..1; stepped controls are
// `idx / (steps - 1)`.
const C_LEVEL: usize = 0;
const C_BARK: usize = 1;
const C_BELL: usize = 2;
const C_HAMMER: usize = 3;
const C_DECAY: usize = 4;
const C_VEL: usize = 5;
const C_BASS: usize = 6;
const C_TREBLE: usize = 7;
const C_DEPTH: usize = 8;
const C_RATE: usize = 9;
const C_MODE: usize = 10;
const C_PEDAL: usize = 11;
const C_OCTAVE: usize = 12;
const C_PATCH: usize = 13;
const N: usize = 14;

struct Ctl {
    name: &'static str,
    default: f32,
    /// 0 = continuous.
    steps: usize,
}

const CTLS: [Ctl; N] = [
    Ctl { name: "Level", default: 0.75, steps: 0 },
    Ctl { name: "Bark", default: 0.45, steps: 0 },
    Ctl { name: "Bell", default: 0.55, steps: 0 },
    Ctl { name: "Hammer", default: 0.4, steps: 0 },
    Ctl { name: "Decay", default: 0.5, steps: 0 },
    Ctl { name: "Velocity", default: 0.65, steps: 0 },
    Ctl { name: "Bass", default: 0.5, steps: 0 },
    Ctl { name: "Treble", default: 0.5, steps: 0 },
    Ctl { name: "Trem Depth", default: 0.3, steps: 0 },
    Ctl { name: "Trem Rate", default: 0.4, steps: 0 },
    Ctl { name: "Trem Mode", default: 1.0, steps: 2 },
    Ctl { name: "Pedal", default: 0.0, steps: 2 },
    Ctl { name: "Octave", default: 0.5, steps: 5 },
    Ctl { name: "Patch", default: 0.0, steps: PATCH_COUNT },
];

/// Controls that have a modulation input, in the order they are registered.
const CV_CTLS: [usize; 7] = [C_BARK, C_BELL, C_DECAY, C_DEPTH, C_RATE, C_BASS, C_TREBLE];
const CV_NAMES: [&str; 7] = ["Bark", "Bell", "Decay", "Trem Depth", "Trem Rate", "Bass", "Treble"];

fn cv_slot(control: usize) -> Option<usize> {
    CV_CTLS.iter().position(|&c| c == control)
}

fn step_norm(idx: usize, steps: usize) -> f32 {
    idx as f32 / (steps - 1).max(1) as f32
}

fn norm_step(v: f32, steps: usize) -> usize {
    ((v * (steps - 1) as f32).round() as usize).min(steps - 1)
}

struct Shared {
    vals: [AtomicF32; N],
    cv: [Arc<AtomicF32>; 7],
    /// V/Oct (a tine is struck at the pitch the CV gives when the note starts), Trig (plays the last key,
    /// middle C if none, while high) and Level (a 0..1 gain on the voice, ahead of the Mixer fader).
    jacks: crate::modbus::ModuleJacks,
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    output: Arc<Mutex<Vec<f32>>>,
    peak: AtomicF32,
    voices: AtomicUsize,
    /// Set by the audio thread while any voice rings (the screen's tine glow).
    ringing: AtomicBool,
}

impl Shared {
    /// A control's value with its modulation input added.
    fn eff(&self, i: usize) -> f32 {
        let mut v = self.vals[i].get();
        if let Some(s) = cv_slot(i) {
            v += self.cv[s].get();
        }
        v.clamp(0.0, 1.0)
    }
}

/// Everything the audio thread reads once per block.
#[derive(Clone, Copy)]
struct Patch {
    level: f32,
    bark: f32,
    bell: f32,
    hammer: f32,
    decay: f32,
    vel: f32,
    bass_db: f32,
    treble_db: f32,
    depth: f32,
    rate_hz: f32,
    autopan: bool,
    pedal: bool,
}

impl Patch {
    fn read(p: &Shared) -> Patch {
        Patch {
            level: p.eff(C_LEVEL),
            bark: p.eff(C_BARK),
            bell: p.eff(C_BELL),
            hammer: p.eff(C_HAMMER),
            decay: p.eff(C_DECAY),
            vel: p.eff(C_VEL),
            bass_db: (p.eff(C_BASS) - 0.5) * 24.0,
            treble_db: (p.eff(C_TREBLE) - 0.5) * 24.0,
            depth: p.eff(C_DEPTH),
            // 0.6 .. 9 Hz, exponential; the Suitcase vibrato runs about 1 to 8 Hz.
            rate_hz: 0.6 * (15.0f32).powf(p.eff(C_RATE)),
            autopan: norm_step(p.eff(C_MODE), 2) == 1,
            pedal: norm_step(p.eff(C_PEDAL), 2) == 1,
        }
    }
}

// ---------------------------------------------------------------- voice

/// A decaying sinusoid as a rotating phasor: `out = amp * r^n * sin(w n)`.
/// Starting from sin(0) means the strike has no click of its own.
#[derive(Clone, Copy, Default)]
struct Mode {
    re: f32,
    im: f32,
    c: f32,
    s: f32,
    /// Per-sample decay while the key is down.
    r: f32,
}

impl Mode {
    fn new(hz: f32, t60: f32, amp: f32, sr: f32) -> Mode {
        let w = TAU * hz / sr;
        Mode { re: amp, im: 0.0, c: w.cos(), s: w.sin(), r: decay_per_sample(t60, sr) }
    }
    #[inline]
    fn tick(&mut self, rel: f32) -> f32 {
        let r = self.r * rel;
        let out = self.im;
        let re = r * (self.re * self.c - self.im * self.s);
        self.im = r * (self.re * self.s + self.im * self.c);
        self.re = re;
        out
    }
}

/// 60 dB of decay in `t60` seconds.
fn decay_per_sample(t60: f32, sr: f32) -> f32 {
    (-6.9078 / (t60.max(1e-3) * sr)).exp()
}

#[derive(Clone, Copy, Default)]
struct Voice {
    note: u8,
    active: bool,
    gate: bool,
    /// Note-off arrived while the pedal was down; release when it lifts.
    held_by_pedal: bool,
    age: u64,
    modes: [Mode; 5],
    /// Per-sample extra decay once released.
    rel: f32,
    rel_now: f32,
    /// Hammer noise: amplitude, its decay, the one-pole lowpass state and coefficient.
    noise_env: f32,
    noise_dec: f32,
    noise_lp: f32,
    noise_k: f32,
    noise_amp: f32,
    thump: Mode,
    /// Pickup closeness (0 none .. 1.6), set at note-on from the Bark knob.
    pick_k: f32,
    /// Running upper bound on the voice's loudness, to retire it when inaudible.
    env: f32,
    env_r: f32,
}

impl Voice {
    fn start(&mut self, note: u8, vel: u8, p: &Patch, sr: f32, age: u64) {
        let v = (vel as f32 / 127.0).clamp(0.0, 1.0);
        let n = note as f32;
        let f0 = (440.0 * ((n - 69.0) / 12.0).exp2()).min(sr * 0.2);
        // Velocity response: sens 0 is flat, 1 is a full v^1.5 curve; the
        // bell follows v^2, so hard playing is brighter as well as louder.
        let amp = (1.0 - p.vel) * 0.7 + p.vel * v.powf(1.5);
        let bell_v = (1.0 - p.vel) * 0.5 + p.vel * v * v;
        let scale = 0.4 + 1.6 * p.decay;
        let t60 = (8.0 * (f0 / 262.0).powf(-0.6)).clamp(1.2, 14.0) * scale;
        let tb = (0.35 * (262.0 / f0).powf(0.3)).clamp(0.08, 0.6);
        // Tines are tuned by hand, so the bell is never exactly on the ratio.
        let jitter = 1.0 + 0.004 * (((note as u32).wrapping_mul(2654435761) >> 16) as f32 / 65536.0 - 0.5);
        let bell_hz = f0 * 6.267 * jitter;
        let hi_hz = f0 * 17.55 * jitter;
        let nyq = sr * 0.45;
        let a = 0.5 * amp;
        self.modes[0] = Mode::new(f0, t60, a, sr);
        self.modes[1] = Mode::new(f0 * 1.0032, t60 * 0.85, a * 0.22, sr);
        // A struck Rhodes loses a good part of its level in the first
        // few hundred ms and then rings on: the tine's energy is shared with
        // the tone bar and the case. A same-frequency, fast-decaying partner
        // to the fundamental gives that two-stage decay.
        self.modes[4] = Mode::new(f0, 0.7, a * 0.7, sr);
        self.modes[2] = if bell_hz < nyq { Mode::new(bell_hz, tb, 0.34 * p.bell * bell_v * amp.max(0.3), sr) } else { Mode::default() };
        self.modes[3] = if hi_hz < nyq { Mode::new(hi_hz, tb * 0.35, 0.12 * p.bell * bell_v * bell_v.max(0.05), sr) } else { Mode::default() };
        // Damper: strongest in the bass, almost off at the top.
        let t_rel = (0.09 * ((n - 48.0) / 24.0).exp2()).clamp(0.06, 1.2);
        self.rel = decay_per_sample(t_rel, sr);
        self.rel_now = 1.0;
        self.noise_amp = p.hammer * (0.04 + 0.30 * v.powf(1.5));
        self.noise_env = 1.0;
        self.noise_dec = (-1.0 / (sr * 0.006)).exp();
        let fc = 300.0 + 2800.0 * v;
        self.noise_k = 1.0 - (-TAU * fc / sr).exp();
        self.noise_lp = 0.0;
        self.thump = Mode::new(62.0, 0.07, p.hammer * 0.10 * v, sr);
        self.pick_k = 1.6 * p.bark;
        self.note = note;
        self.active = true;
        self.gate = true;
        self.held_by_pedal = false;
        self.age = age;
        self.env = a * 2.0 + 0.5;
        self.env_r = modes_slowest(&self.modes);
    }

    fn release(&mut self) {
        self.gate = false;
        self.rel_now = self.rel;
        self.env_r *= self.rel;
    }

    #[inline]
    fn render(&mut self, noise_state: &mut u32) -> f32 {
        let rel = self.rel_now;
        let mut x = 0.0;
        for m in self.modes.iter_mut() {
            x += m.tick(rel);
        }
        // Pickup: the field the tine cuts rises faster than linearly as it
        // nears the pole piece and falls off on the far side, which an
        // exponential models smoothly (the textbook 1/(gap-x) form blows up
        // at large displacement, which sounds like hard clipping). The
        // compensation keeps the loudness roughly the same as the drive changes.
        let k = self.pick_k;
        let y = if k < 1e-3 { x } else { ((k * x).exp() - 1.0) / k / (1.0 + 0.3 * k) };
        // Hammer felt and key-bed thump, picked up mechanically (not by the pickup).
        *noise_state ^= *noise_state << 13;
        *noise_state ^= *noise_state >> 17;
        *noise_state ^= *noise_state << 5;
        let white = (*noise_state as f32 / u32::MAX as f32) * 2.0 - 1.0;
        self.noise_lp += (white - self.noise_lp) * self.noise_k;
        let click = self.noise_lp * self.noise_env * self.noise_amp;
        self.noise_env *= self.noise_dec;
        let thump = self.thump.tick(1.0);
        self.env *= self.env_r;
        if self.env < 3e-5 && self.noise_env < 1e-3 {
            self.active = false;
        }
        y + click + thump
    }
}

fn modes_slowest(m: &[Mode; 5]) -> f32 {
    m[0].r.max(m[1].r)
}

// ---------------------------------------------------------------- engine

struct Engine {
    voices: [Voice; VOICES],
    clock: u64,
    noise: u32,
    sr: f32,
    pedal: bool,
}

impl Engine {
    fn new() -> Engine {
        Engine { voices: [Voice::default(); VOICES], clock: 0, noise: 0x9E3779B9, sr: 48_000.0, pedal: false }
    }

    fn note_on(&mut self, note: u8, vel: u8, p: &Patch) {
        self.clock += 1;
        // Re-striking a sounding key re-excites its own tine.
        let idx = self
            .voices
            .iter()
            .position(|v| v.active && v.note == note)
            .or_else(|| self.voices.iter().position(|v| !v.active))
            // Oldest released voice, then the oldest of all.
            .or_else(|| self.voices.iter().enumerate().filter(|(_, v)| !v.gate).min_by_key(|(_, v)| v.age).map(|(i, _)| i))
            .unwrap_or_else(|| self.voices.iter().enumerate().min_by_key(|(_, v)| v.age).map(|(i, _)| i).unwrap_or(0));
        let (sr, age) = (self.sr, self.clock);
        self.voices[idx].start(note, vel, p, sr, age);
    }

    fn note_off(&mut self, note: u8) {
        let pedal = self.pedal;
        for v in self.voices.iter_mut().filter(|v| v.active && v.gate && v.note == note) {
            if pedal {
                v.held_by_pedal = true;
            } else {
                v.release();
            }
        }
    }

    fn set_pedal(&mut self, down: bool) {
        if self.pedal && !down {
            for v in self.voices.iter_mut().filter(|v| v.active && v.gate && v.held_by_pedal) {
                v.release();
            }
        }
        self.pedal = down;
    }

    fn active(&self) -> usize {
        self.voices.iter().filter(|v| v.active).count()
    }

    fn render(&mut self) -> f32 {
        let mut s = 0.0;
        for v in self.voices.iter_mut().filter(|v| v.active) {
            s += v.render(&mut self.noise);
        }
        s
    }
}

/// Bass / treble shelves and a DC blocker (the asymmetric pickup leaves an
/// offset), all on the mono mix before the vibrato, as in the Suitcase.
struct Tone {
    low: f32,
    high: f32,
    dc_x: f32,
    dc_y: f32,
}

impl Tone {
    fn process(&mut self, x: f32, kl: f32, kh: f32, gb: f32, gt: f32) -> f32 {
        let dc = x - self.dc_x + 0.995 * self.dc_y;
        self.dc_x = x;
        self.dc_y = dc;
        self.low += (dc - self.low) * kl;
        self.high += (dc - self.high) * kh;
        dc + (gb - 1.0) * self.low + (gt - 1.0) * (dc - self.high)
    }
}

/// Linear up to 0.6, then a smooth curve to 1.0: a chord at full level gets
/// squeezed instead of the whole sound being clipped hard.
fn soft_knee(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.6 {
        x
    } else {
        x.signum() * (0.6 + 0.4 * ((a - 0.6) / 0.4).tanh())
    }
}

struct Processor {
    p: Arc<Shared>,
    notes: Arc<NoteQueue>,
    engine: Engine,
    tone: Tone,
    lfo: f32,
    /// The knob-and-Level-jack gain and the Mixer fader gain of the last block (each ramps to the next).
    raw_prev: f32,
    mix_prev: f32,
    env: f32,
    lim: f32,
    jacks: crate::modbus::ModuleJacks,
    trig: crate::modbus::TrigNote,
    nmap: crate::modbus::NoteMap,
}

impl AudioProcessor for Processor {
    fn process(&mut self, out: &mut [f32], channels: usize, rate: f32) {
        out.fill(0.0);
        if channels == 0 || !rate.is_finite() || rate < 1000.0 {
            return;
        }
        self.engine.sr = rate;
        let patch = Patch::read(&self.p);
        self.engine.set_pedal(patch.pedal);
        let fired = self.jacks.poll_trig();
        // V/Oct is read where a note starts: the tine is struck at that pitch and the key that began it ends it.
        let st = self.jacks.semitones();
        while let Some(e) = self.notes.pop() {
            if e.velocity > 0 {
                self.trig.played(e.note);
                let n = self.nmap.on(e.note, st);
                self.engine.note_on(n, e.velocity, &patch);
            } else {
                self.engine.note_off(self.nmap.off(e.note));
            }
        }
        for ev in self.trig.step(&self.jacks, fired, st).into_iter().flatten() {
            match ev {
                crate::modbus::NoteEdge::On(n) => self.engine.note_on(n, 100, &patch),
                crate::modbus::NoteEdge::Off(n) => self.engine.note_off(n),
            }
        }
        let kl = 1.0 - (-TAU * 250.0 / rate).exp();
        let kh = 1.0 - (-TAU * 3000.0 / rate).exp();
        let gb = 10f32.powf(patch.bass_db / 20.0);
        let gt = 10f32.powf(patch.treble_db / 20.0);
        // The audio bus carries the voice at its own level with the Mixer fader at unity (`raw`), so a processor
        // reading it never hears the fader; only the output has the fader.
        let raw = patch.level * 1.1 * self.jacks.level();
        let mix = (self.p.mix_level.get() + self.p.ext_mix_level.get()).clamp(0.0, 2.0);
        let frames = out.len() / channels;
        let (raw_from, mix_from) = (self.raw_prev, self.mix_prev);
        let raw_step = (raw - raw_from) / frames.max(1) as f32;
        let mix_step = (mix - mix_from) / frames.max(1) as f32;
        self.raw_prev = raw;
        self.mix_prev = mix;
        let lfo_inc = patch.rate_hz / rate;
        let atk = 1.0 - (-1.0 / (0.002 * rate)).exp();
        let rel = 1.0 - (-1.0 / (0.25 * rate)).exp();
        let rel_env = (-1.0 / (0.08 * rate)).exp();
        let mut bus = self.p.output.try_lock().ok();
        if let Some(b) = bus.as_mut() {
            b.clear();
        }
        let mut peak = 0.0f32;
        for (n, frame) in out.chunks_mut(channels).enumerate() {
            let dry = self.engine.render();
            let x = self.tone.process(dry, kl, kh, gb, gt);
            // Peak limiter ahead of the soft knee: a big chord at full level
            // is turned down smoothly instead of being clipped.
            let rg = raw_from + raw_step * n as f32;
            let a = x.abs() * rg;
            self.env = a.max(self.env * rel_env);
            let want = if self.env > 0.7 { 0.7 / self.env } else { 1.0 };
            self.lim += (want - self.lim) * if want < self.lim { atk } else { rel };
            let x = x * self.lim;
            self.lfo = (self.lfo + lfo_inc).fract();
            let a = (self.lfo * TAU).sin();
            let b = if patch.autopan { -a } else { a };
            let gl = 1.0 - patch.depth * 0.5 * (1.0 + a);
            let gr = 1.0 - patch.depth * 0.5 * (1.0 + b);
            let gain = rg * (mix_from + mix_step * n as f32);
            let fix = |s: f32, g: f32| {
                let s = soft_knee(s * g);
                if s.is_finite() { s } else { 0.0 }
            };
            let (l, r) = (fix(x * gl, gain), fix(x * gr, gain));
            peak = peak.max(l.abs()).max(r.abs());
            if channels == 1 {
                frame[0] = (l + r) * 0.5;
            } else {
                frame[0] = l;
                frame[1] = r;
            }
            if let Some(b) = bus.as_mut() {
                b.push((fix(x * gl, rg) + fix(x * gr, rg)) * 0.5);
            }
        }
        self.p.peak.set(peak);
        let active = self.engine.active();
        self.p.voices.store(active, Ordering::Relaxed);
        self.p.ringing.store(active > 0, Ordering::Relaxed);
    }
}

// ---------------------------------------------------------------- patches

/// A patch is a setting of the panel, not a recording: the engine below is the
/// same for all of them. Each one is an informed guess at the character of a
/// kind of Rhodes sound (how hard the pickup is driven, how much bell, how
/// long it rings, how much tremolo and which EQ), tuned by ear against the
/// descriptions and the play style of the records it is named for. None of
/// them was measured against a recording, and none claims to match one.
struct PatchDef {
    name: &'static str,
    /// Where it comes from, for the screen and the manual.
    note: &'static str,
    bark: f32,
    bell: f32,
    hammer: f32,
    decay: f32,
    vel: f32,
    bass: f32,
    treble: f32,
    depth: f32,
    rate: f32,
    autopan: bool,
    /// Octave shift in octaves, -2..2.
    octave: i32,
}

const fn pd(name: &'static str, note: &'static str, v: [f32; 9], autopan: bool, octave: i32) -> PatchDef {
    PatchDef { name, note, bark: v[0], bell: v[1], hammer: v[2], decay: v[3], vel: v[4], bass: v[5], treble: v[6], depth: v[7], rate: v[8], autopan, octave }
}

const PATCH_COUNT: usize = 20;

// bark, bell, hammer, decay, velocity, bass, treble, trem depth, trem rate (all 0..1; 0.5 is flat EQ)
const PATCHES: [PatchDef; PATCH_COUNT] = [
    pd("Mark I Clean", "The plain stage piano", [0.45, 0.55, 0.40, 0.50, 0.65, 0.50, 0.50, 0.30, 0.40], true, 0),
    pd("Riders on the Storm", "Rainy, slow tremolo, soft bell, long ring", [0.30, 0.45, 0.30, 0.65, 0.60, 0.55, 0.42, 0.35, 0.30], false, 0),
    pd("Storm Bass", "Piano-bass register, dark, no bell", [0.35, 0.15, 0.50, 0.55, 0.60, 0.68, 0.30, 0.00, 0.30], false, -1),
    pd("Way Out Funk", "Dry, bright, biting: instrumental hip-hop funk", [0.70, 0.60, 0.55, 0.35, 0.80, 0.45, 0.60, 0.15, 0.50], false, 0),
    pd("Way Out Dusty", "Dull and short, crate-digger tape feel", [0.50, 0.30, 0.35, 0.30, 0.70, 0.55, 0.25, 0.25, 0.25], false, 0),
    pd("Jazz Mellow", "Round, soft, long sustain", [0.25, 0.45, 0.25, 0.70, 0.75, 0.50, 0.40, 0.20, 0.30], false, 0),
    pd("Jazz Club", "Bright and clear, lots of touch", [0.40, 0.65, 0.35, 0.55, 0.85, 0.45, 0.55, 0.00, 0.40], false, 0),
    pd("Bebop Comping", "Short, articulate, no vibrato", [0.50, 0.60, 0.40, 0.30, 0.85, 0.45, 0.55, 0.00, 0.40], false, 0),
    pd("Funk Stab", "Tight and barking, very short", [0.80, 0.55, 0.60, 0.22, 0.85, 0.45, 0.60, 0.00, 0.40], false, 0),
    pd("Auto-Pan Funk", "Medium growl with the sound swinging side to side", [0.65, 0.50, 0.45, 0.35, 0.70, 0.50, 0.55, 0.55, 0.55], true, 0),
    pd("Soul Ballad", "Warm, singing, gentle tremolo", [0.35, 0.50, 0.25, 0.80, 0.60, 0.55, 0.45, 0.40, 0.30], false, 0),
    pd("Gospel Warm", "Full, round, wide auto-pan", [0.30, 0.35, 0.20, 0.85, 0.55, 0.60, 0.40, 0.30, 0.35], true, 0),
    pd("Neo-Soul", "Thick low end, dark top, slow swirl", [0.55, 0.40, 0.30, 0.60, 0.70, 0.60, 0.35, 0.40, 0.20], true, 0),
    pd("Fusion Bell", "All bell and attack, glassy top", [0.50, 0.95, 0.50, 0.60, 0.90, 0.45, 0.65, 0.00, 0.40], false, 0),
    pd("Rock Stage", "Pushed pickup, hard growl", [0.85, 0.45, 0.50, 0.50, 0.80, 0.55, 0.50, 0.00, 0.40], false, 0),
    pd("Suitcase Vibrato", "The classic deep stereo vibrato", [0.50, 0.55, 0.40, 0.55, 0.65, 0.50, 0.50, 0.80, 0.45], true, 0),
    pd("Bossa Dream", "Soft touch, gentle slow tremolo", [0.20, 0.50, 0.15, 0.70, 0.50, 0.50, 0.45, 0.45, 0.22], false, 0),
    pd("Lounge Late", "Dim light, smooth, slow pan", [0.30, 0.40, 0.20, 0.75, 0.50, 0.55, 0.38, 0.30, 0.25], true, 0),
    pd("Pop Sparkle", "Bright and sweet, light bell", [0.30, 0.85, 0.35, 0.45, 0.70, 0.45, 0.70, 0.10, 0.40], false, 0),
    pd("Dub Chop", "Short, dark, hard pan for echoes", [0.60, 0.30, 0.40, 0.25, 0.70, 0.60, 0.30, 0.60, 0.60], true, 0),
];

// ---------------------------------------------------------------- the app

// The Mark I Stage: black vinyl case, silver-grey top, the red-orange script
// logo and cream key legends.
const BG: Rgb565 = Rgb565::new(2, 4, 3);
const PLATE: Rgb565 = Rgb565::new(5, 10, 6);
const INK: Rgb565 = Rgb565::new(28, 54, 26);
const DIM: Rgb565 = Rgb565::new(14, 28, 14);
const SILVER: Rgb565 = Rgb565::new(20, 40, 21);
const LOGO: Rgb565 = Rgb565::new(31, 18, 5);
const CHIP: Rgb565 = Rgb565::new(8, 14, 7);
const TINE: Rgb565 = Rgb565::new(24, 46, 24);
const FAINT: Rgb565 = Rgb565::new(7, 14, 8);
const KEY: Rgb565 = Rgb565::new(29, 58, 27);
const BLACK_KEY: Rgb565 = Rgb565::new(1, 2, 1);

pub struct RhodesApp {
    p: Arc<Shared>,
    list: ParamList,
    nav: Arc<AtomicF32>,
    sensitivity: Arc<AtomicF32>,
    taken: bool,
    keys: Keys,
    pressed: bool,
    drag: Drag,
    mouse_note: Option<u8>,
}

/// What a mouse or finger that is down is doing.
#[derive(Clone, Copy, PartialEq)]
enum Drag {
    None,
    /// A knob: its control, the pointer y and the value where it was taken hold of.
    Knob(usize, f32, f32),
    Level,
    Key,
}

impl RhodesApp {
    pub fn new(sensitivity: Arc<AtomicF32>, nav: Arc<AtomicF32>, mods: Arc<ModBus>, bus: Arc<AudioBus>, mixer: Arc<MixerBus>) -> Self {
        let output = bus.register(APP_NAME);
        let (mix_level, ext_mix_level) = mixer.register(APP_NAME, &mods);
        let cv: [Arc<AtomicF32>; 7] = std::array::from_fn(|i| mods.register(format!("{APP_NAME}: {}", CV_NAMES[i])));
        let jacks = crate::modbus::ModuleJacks::register(&mods, APP_NAME, crate::modbus::jack::VOCT | crate::modbus::jack::TRIG | crate::modbus::jack::LEVEL);
        Self {
            p: Arc::new(Shared {
                vals: std::array::from_fn(|i| AtomicF32::new(CTLS[i].default)),
                cv,
                jacks,
                mix_level,
                ext_mix_level,
                output,
                peak: AtomicF32::new(0.0),
                voices: AtomicUsize::new(0),
                ringing: AtomicBool::new(false),
            }),
            list: ParamList::new(),
            nav,
            sensitivity,
            taken: false,
            keys: Keys::default(),
            pressed: false,
            drag: Drag::None,
            mouse_note: None,
        }
    }

    /// The note under a point on the on-screen keyboard (black keys sit on top).
    fn key_at(&self, ui: &Ui, x: i32, y: i32) -> Option<u8> {
        if !ui.keys.contains(x, y) {
            return None;
        }
        let base = pad_note(0, self.octave()) as i32;
        let base = base - base % 12;
        for k in 0..WHITE_KEYS - 1 {
            if let Some(r) = black_rect(&ui.keys, k) {
                if r.contains(x, y) {
                    return Some((white_note(base, k) + 1) as u8);
                }
            }
        }
        let k = ((x - ui.keys.x) / (ui.keys.w / WHITE_KEYS)).clamp(0, WHITE_KEYS - 1);
        Some(white_note(base, k) as u8)
    }

    fn patch_index(&self) -> usize {
        self.step_of(C_PATCH)
    }

    /// Sets the panel to patch `idx`. Level and the sustain pedal are the
    /// player's and stay where they are.
    fn select_patch(&mut self, idx: usize) {
        let idx = idx.min(PATCH_COUNT - 1);
        let d = &PATCHES[idx];
        let set = |c: usize, v: f32| self.p.vals[c].set(v);
        set(C_PATCH, step_norm(idx, PATCH_COUNT));
        set(C_BARK, d.bark);
        set(C_BELL, d.bell);
        set(C_HAMMER, d.hammer);
        set(C_DECAY, d.decay);
        set(C_VEL, d.vel);
        set(C_BASS, d.bass);
        set(C_TREBLE, d.treble);
        set(C_DEPTH, d.depth);
        set(C_RATE, d.rate);
        set(C_MODE, if d.autopan { 1.0 } else { 0.0 });
        set(C_OCTAVE, step_norm((d.octave + 2) as usize, 5));
    }

    fn val(&self, i: usize) -> f32 {
        self.p.vals[i].get()
    }

    fn step_of(&self, i: usize) -> usize {
        norm_step(self.val(i), CTLS[i].steps.max(2))
    }

    fn octave(&self) -> i32 {
        self.step_of(C_OCTAVE) as i32 - 2
    }

    fn text(&self, i: usize) -> (String, String) {
        let v = self.val(i);
        let value = match i {
            C_MODE => if self.step_of(i) == 1 { "Auto-pan" } else { "Tremolo" }.to_string(),
            C_PEDAL => if self.step_of(i) == 1 { "Down" } else { "Up" }.to_string(),
            C_OCTAVE => format!("{:+}", self.octave()),
            C_PATCH => format!("{:02} {}", self.patch_index() + 1, PATCHES[self.patch_index()].name),
            C_BASS | C_TREBLE => format!("{:+.0} dB", (v - 0.5) * 24.0),
            C_RATE => format!("{:.1} Hz", 0.6 * 15f32.powf(v)),
            _ => format!("{:.0}%", v * 100.0),
        };
        (CTLS[i].name.to_string(), value)
    }

    fn rows(&self) -> Vec<(String, String, bool)> {
        (0..N).map(|i| {
            let (n, v) = self.text(i);
            (n, v, false)
        }).collect()
    }

    fn edit(&mut self, i: usize, d: i32) {
        if d == 0 {
            return;
        }
        let steps = CTLS[i].steps;
        if steps > 0 {
            let next = (self.step_of(i) as i32 + d.signum()).clamp(0, steps as i32 - 1) as usize;
            if i == C_PATCH {
                self.select_patch(next);
            } else {
                self.p.vals[i].set(step_norm(next, steps));
            }
        } else {
            let step = d as f32 * 0.01 * self.sensitivity.get().max(0.01) * 10.0;
            self.p.vals[i].set((self.val(i) + step).clamp(0.0, 1.0));
        }
    }
}

fn rect(f: &mut FrameBuffer, x: i32, y: i32, w: u32, h: u32, c: Rgb565) {
    Rectangle::new(Point::new(x, y), Size::new(w, h)).into_styled(PrimitiveStyle::with_fill(c)).draw(f).ok();
}

#[derive(Clone, Copy)]
struct R {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl R {
    fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

const WHITE_KEYS: i32 = 15;

struct Ui {
    prev: R,
    next: R,
    name: R,
    chips: [R; PATCH_COUNT],
    knobs: [(usize, R); 9],
    level: R,
    mode: R,
    pedal: R,
    oct_dn: R,
    oct_up: R,
    keys: R,
}

/// Screen layout in the picture's own 640x360 pixels.
fn layout() -> Ui {
    let chip = |i: usize| R { x: 20 + (i % 10) as i32 * 60, y: 90 + (i / 10) as i32 * 20, w: 58, h: 18 };
    let order = [C_BARK, C_BELL, C_HAMMER, C_DECAY, C_VEL, C_BASS, C_TREBLE, C_DEPTH, C_RATE];
    Ui {
        prev: R { x: 14, y: 46, w: 36, h: 38 },
        next: R { x: 590, y: 46, w: 36, h: 38 },
        name: R { x: 56, y: 46, w: 528, h: 38 },
        chips: std::array::from_fn(chip),
        knobs: std::array::from_fn(|i| (order[i], R { x: 20 + i as i32 * 67, y: 134, w: 64, h: 78 })),
        level: R { x: 20, y: 220, w: 190, h: 22 },
        mode: R { x: 224, y: 220, w: 100, h: 22 },
        pedal: R { x: 334, y: 220, w: 90, h: 22 },
        oct_dn: R { x: 440, y: 220, w: 34, h: 22 },
        oct_up: R { x: 584, y: 220, w: 36, h: 22 },
        keys: R { x: 20, y: 252, w: 600, h: 90 },
    }
}

fn outline(f: &mut FrameBuffer, r: R, c: Rgb565) {
    Rectangle::new(Point::new(r.x - 1, r.y - 1), Size::new(r.w as u32 + 2, r.h as u32 + 2)).into_styled(PrimitiveStyle::with_stroke(c, 1)).draw(f).ok();
}

fn button(f: &mut FrameBuffer, r: R, on: bool, label: &str) {
    rect(f, r.x, r.y, r.w as u32, r.h as u32, if on { LOGO } else { CHIP });
    let col = if on { BG } else { INK };
    let tw = label.chars().count() as i32 * 6;
    Text::new(label, Point::new(r.x + (r.w - tw) / 2, r.y + r.h / 2 + 4), MonoTextStyle::new(&SPLEEN_6X12, col)).draw(f).ok();
}

/// Note of white key `k` (0 = the C at `base`).
fn white_note(base: i32, k: i32) -> i32 {
    const STEPS: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
    base + (k / 7) * 12 + STEPS[(k % 7) as usize]
}

fn white_rect(keys: &R, k: i32) -> R {
    let w = keys.w / WHITE_KEYS;
    R { x: keys.x + k * w, y: keys.y, w, h: keys.h }
}

/// The black key between white keys `k` and `k + 1`, if there is one (not after E or B).
fn black_rect(keys: &R, k: i32) -> Option<R> {
    if matches!(k % 7, 2 | 6) {
        return None;
    }
    let w = keys.w / WHITE_KEYS;
    Some(R { x: keys.x + (k + 1) * w - w / 3, y: keys.y, w: w * 2 / 3, h: keys.h * 6 / 10 })
}

impl App for RhodesApp {
    fn controller_settings(&self) -> Option<Vec<crate::app::Setting>> {
        Some(self.instrument_settings())
    }

    fn adjust_setting(&mut self, index: usize, delta: i32) {
        if index < N {
            self.edit(index, delta);
        }
    }

    fn supports_pad_lock(&self) -> bool {
        true
    }

    /// Without this the shell keeps the MIDI keyboard and sequencer notes for itself.
    fn play_surface(&self) -> bool {
        true
    }

    fn tick(&mut self, input: &Input) {
        let oct = self.octave();
        let mut keyed = *input;
        if let Some(n) = self.mouse_note {
            keyed.midi_keys.0[n as usize] = 100;
        }
        self.keys.update(&keyed, true, |p| pad_note(p, oct));
        self.list.navigate_input(input, N, self.nav.get() as i32);
        let sel = self.list.selected.min(N - 1);
        self.edit(sel, input.knob2);
        if input.knob2_press {
            if sel == C_PATCH {
                self.select_patch(0);
            } else {
                let d = CTLS[sel].default;
                self.p.vals[sel].set(d);
            }
        }
    }

    fn draw(&mut self, f: &mut FrameBuffer) {
        let (w, h) = (WIDTH as i32, HEIGHT as i32);
        let ui = layout();
        rect(f, 0, 0, w as u32, h as u32, BG);
        rect(f, 0, 0, w as u32, 38, PLATE);
        rect(f, 0, 38, w as u32, 2, SILVER);
        Text::new("Rhodes", Point::new(14, 30), MonoTextStyle::new(&SPLEEN_16X32, LOGO)).draw(f).ok();
        let small = MonoTextStyle::new(&SPLEEN_6X12, DIM);
        let ink = MonoTextStyle::new(&SPLEEN_6X12, INK);
        Text::new("MARK I  STAGE PIANO", Point::new(w - 150, 16), small).draw(f).ok();
        let voices = self.p.voices.load(Ordering::Relaxed);
        Text::new(&format!("{voices}/{VOICES} voices"), Point::new(w - 150, 31), small).draw(f).ok();
        let sel = self.list.selected.min(N - 1);

        // Patch strip: arrows either side of the name, 20 numbered chips below.
        let idx = self.patch_index();
        for (r, label) in [(ui.prev, "<"), (ui.next, ">")] {
            button(f, r, false, label);
        }
        rect(f, ui.name.x, ui.name.y, ui.name.w as u32, ui.name.h as u32, CHIP);
        if sel == C_PATCH {
            outline(f, ui.name, LOGO);
        }
        Text::new(&PATCHES[idx].name.to_uppercase(), Point::new(ui.name.x + 10, ui.name.y + 14), MonoTextStyle::new(&SPLEEN_8X16, INK)).draw(f).ok();
        Text::new(PATCHES[idx].note, Point::new(ui.name.x + 10, ui.name.y + 27), small).draw(f).ok();
        for (i, r) in ui.chips.iter().enumerate() {
            button(f, *r, i == idx, &format!("{}", i + 1));
        }

        // Knobs.
        for (c, r) in ui.knobs.iter() {
            let v = self.val(*c);
            let (cx, cy) = (r.x + r.w / 2, r.y + 22);
            let on = sel == *c;
            let a0 = -2.35f32;
            let sweep = 4.7f32;
            let steps = 28;
            for k in 0..steps {
                let t0 = k as f32 / steps as f32;
                let t1 = (k + 1) as f32 / steps as f32;
                let pt = |t: f32, rad: f32| Point::new(cx + ((a0 + sweep * t).sin() * rad) as i32, cy - ((a0 + sweep * t).cos() * rad) as i32);
                let col = if t1 <= v + 0.001 { LOGO } else { FAINT };
                Line::new(pt(t0, 21.0), pt(t1, 21.0)).into_styled(PrimitiveStyle::with_stroke(col, 3)).draw(f).ok();
            }
            Circle::with_center(Point::new(cx, cy), 28).into_styled(PrimitiveStyle::with_fill(PLATE)).draw(f).ok();
            let ang = a0 + sweep * v;
            Line::new(Point::new(cx, cy), Point::new(cx + (ang.sin() * 12.0) as i32, cy - (ang.cos() * 12.0) as i32)).into_styled(PrimitiveStyle::with_stroke(INK, 2)).draw(f).ok();
            if on {
                outline(f, *r, LOGO);
            }
            let (name, value) = self.text(*c);
            let name = name.replace("Trem ", "");
            Text::new(&name, Point::new(r.x + (r.w - name.len() as i32 * 6) / 2, r.y + 58), ink).draw(f).ok();
            Text::new(&value, Point::new(r.x + (r.w - value.len() as i32 * 6) / 2, r.y + 71), small).draw(f).ok();
        }

        // Level slider, tremolo mode, sustain pedal, octave.
        rect(f, ui.level.x, ui.level.y, ui.level.w as u32, ui.level.h as u32, CHIP);
        rect(f, ui.level.x, ui.level.y, (ui.level.w as f32 * self.val(C_LEVEL)) as u32, ui.level.h as u32, if sel == C_LEVEL { LOGO } else { SILVER });
        Text::new(&format!("LEVEL {:.0}%", self.val(C_LEVEL) * 100.0), Point::new(ui.level.x + 6, ui.level.y + 16), MonoTextStyle::new(&SPLEEN_6X12, BG)).draw(f).ok();
        let (_, mode) = self.text(C_MODE);
        button(f, ui.mode, sel == C_MODE, &mode.to_uppercase());
        button(f, ui.pedal, self.step_of(C_PEDAL) == 1, "SUSTAIN");
        button(f, ui.oct_dn, false, "-");
        button(f, ui.oct_up, false, "+");
        Text::new(&format!("OCT {:+}", self.octave()), Point::new(ui.oct_dn.x + 44, ui.oct_dn.y + 16), if sel == C_OCTAVE { MonoTextStyle::new(&SPLEEN_6X12, LOGO) } else { ink }).draw(f).ok();

        // Keyboard: two octaves and a C, drawn from the note the pads start on.
        let base = pad_note(0, self.octave()) as i32 - (pad_note(0, self.octave()) as i32 % 12);
        let held = self.keys.held();
        for k in 0..WHITE_KEYS {
            let n = white_note(base, k);
            let r = white_rect(&ui.keys, k);
            let down = held.contains(&(n as u8));
            rect(f, r.x, r.y, r.w as u32 - 1, r.h as u32, if down { LOGO } else { KEY });
        }
        for k in 0..WHITE_KEYS - 1 {
            if let Some(r) = black_rect(&ui.keys, k) {
                let n = white_note(base, k) + 1;
                rect(f, r.x, r.y, r.w as u32, r.h as u32, if held.contains(&(n as u8)) { LOGO } else { BLACK_KEY });
            }
        }
        Text::new("Knob1: pick  Knob2: change  Pads: keys  Drag knobs  Tap keys", Point::new(14, h - 3), small).draw(f).ok();
    }

    fn wants_fullscreen(&self) -> bool {
        true
    }

    fn slint_extra(&mut self) -> SlintExtra {
        let mut fb = FrameBuffer::new();
        self.draw(&mut fb);
        kit::screen_extra(&fb)
    }

    /// The mouse or a touch on the picture: a press with its position, drags
    /// with their positions, and a negative position when it lifts.
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        if !x.is_finite() || !y.is_finite() || x < 0.0 || y < 0.0 {
            self.pressed = false;
            self.drag = Drag::None;
            self.mouse_note = None;
            return;
        }
        let ui = layout();
        if self.pressed {
            match self.drag {
                Drag::Knob(c, y0, v0) => {
                    // A hundred pixels is the whole range.
                    let v = (v0 + (y0 - y) / 100.0).clamp(0.0, 1.0);
                    self.p.vals[c].set(v);
                }
                Drag::Level => self.p.vals[C_LEVEL].set(((x - ui.level.x as f32) / ui.level.w as f32).clamp(0.0, 1.0)),
                Drag::Key => self.mouse_note = self.key_at(&ui, x as i32, y as i32),
                Drag::None => {}
            }
            return;
        }
        self.pressed = true;
        let (xi, yi) = (x as i32, y as i32);
        let idx = self.patch_index();
        if ui.prev.contains(xi, yi) {
            self.select_patch((idx + PATCH_COUNT - 1) % PATCH_COUNT);
        } else if ui.next.contains(xi, yi) {
            self.select_patch((idx + 1) % PATCH_COUNT);
        } else if let Some(i) = ui.chips.iter().position(|c| c.contains(xi, yi)) {
            self.select_patch(i);
        } else if let Some((c, _)) = ui.knobs.iter().find(|(_, r)| r.contains(xi, yi)) {
            self.list.selected = *c;
            self.drag = Drag::Knob(*c, y, self.val(*c));
        } else if ui.level.contains(xi, yi) {
            self.list.selected = C_LEVEL;
            self.drag = Drag::Level;
            self.p.vals[C_LEVEL].set(((x - ui.level.x as f32) / ui.level.w as f32).clamp(0.0, 1.0));
        } else if ui.mode.contains(xi, yi) {
            self.list.selected = C_MODE;
            self.edit(C_MODE, if self.step_of(C_MODE) == 1 { -1 } else { 1 });
        } else if ui.pedal.contains(xi, yi) {
            self.edit(C_PEDAL, if self.step_of(C_PEDAL) == 1 { -1 } else { 1 });
        } else if ui.oct_dn.contains(xi, yi) {
            self.edit(C_OCTAVE, -1);
        } else if ui.oct_up.contains(xi, yi) {
            self.edit(C_OCTAVE, 1);
        } else if let Some(n) = self.key_at(&ui, xi, yi) {
            self.drag = Drag::Key;
            self.mouse_note = Some(n);
        }
    }

    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.rows()
    }

    fn slint_selected(&self) -> usize {
        self.list.selected
    }

    /// Every control is stored 0..1, so a continuous row's bar is its value; a stepped one is a pick from its steps.
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        (0..N).map(|i| match CTLS[i].steps {
            0 => RowShape::slider(self.val(i), 0.0, 1.0),
            s => RowShape::choice(self.step_of(i), s),
        }).collect()
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        if self.taken {
            return None;
        }
        self.taken = true;
        Some(Box::new(Processor {
            p: Arc::clone(&self.p),
            notes: Arc::clone(&self.keys.queue),
            engine: Engine::new(),
            tone: Tone { low: 0.0, high: 0.0, dc_x: 0.0, dc_y: 0.0 },
            lfo: 0.0,
            raw_prev: 0.0,
            mix_prev: 0.0,
            env: 0.0,
            lim: 1.0,
            jacks: self.p.jacks.clone(),
            trig: crate::modbus::TrigNote::new(),
            nmap: crate::modbus::NoteMap::new(),
        }))
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    Box::new(RhodesApp::new(ctx.named("sensitivity"), ctx.named("nav_speed"), ctx.get(), ctx.get(), ctx.get()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn app() -> RhodesApp {
        RhodesApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(3.0)), Arc::new(ModBus::new()), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()))
    }

    fn set(a: &RhodesApp, i: usize, v: f32) {
        a.p.vals[i].set(v);
    }

    /// Mono-mixed samples from `blocks` blocks of 512 stereo frames.
    fn render(p: &mut Box<dyn AudioProcessor>, blocks: usize) -> Vec<f32> {
        let mut m = Vec::new();
        for _ in 0..blocks {
            let mut buf = vec![0.0f32; 512 * 2];
            p.process(&mut buf, 2, SR);
            assert!(buf.iter().all(|v| v.is_finite() && v.abs() <= 1.0), "output stays finite and inside full scale");
            m.extend(buf.chunks(2).map(|f| (f[0] + f[1]) * 0.5));
        }
        m
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    fn brightness(x: &[f32]) -> f32 {
        let d: f32 = x.windows(2).map(|w| (w[1] - w[0]).powi(2)).sum();
        d / x.iter().map(|v| v * v).sum::<f32>().max(1e-12)
    }

    /// Power at one frequency (Goertzel).
    fn power_at(x: &[f32], hz: f32) -> f32 {
        let w = TAU * hz / SR;
        let (mut re, mut im) = (0.0f32, 0.0f32);
        for (n, v) in x.iter().enumerate() {
            re += v * (w * n as f32).cos();
            im += v * (w * n as f32).sin();
        }
        (re * re + im * im) / (x.len().max(1) as f32).powi(2)
    }

    fn key(a: &mut RhodesApp, note: u8, vel: u8) {
        let mut input = Input::default();
        input.midi_keys.0[note as usize] = vel;
        a.tick(&input);
    }

    /// A processor, with the controls set the way a test needs, playing one note.
    fn play(note: u8, vel: u8, f: impl Fn(&RhodesApp)) -> (RhodesApp, Box<dyn AudioProcessor>) {
        let mut a = app();
        set(&a, C_DEPTH, 0.0);
        f(&a);
        let mut p = a.audio_processor().unwrap();
        render(&mut p, 2);
        key(&mut a, note, vel);
        (a, p)
    }

    #[test]
    fn a_held_pad_sounds_and_releasing_it_decays_to_silence() {
        let mut a = app();
        let mut p = a.audio_processor().unwrap();
        assert!(rms(&render(&mut p, 4)) < 1e-6, "silent before a note");
        a.tick(&Input { grid: std::array::from_fn(|i| i == 5), ..Default::default() });
        render(&mut p, 2);
        let held = render(&mut p, 20);
        assert!(rms(&held) > 0.02, "a held pad sounds ({})", rms(&held));
        a.tick(&Input::default());
        render(&mut p, 200);
        assert!(rms(&render(&mut p, 10)) < 0.002, "the damper brings the note to silence");
    }

    #[test]
    fn the_fundamental_is_at_the_notes_pitch() {
        let (_a, mut p) = play(60, 100, |a| {
            set(a, C_BARK, 0.0);
            set(a, C_BELL, 0.0);
        });
        let x = render(&mut p, 60);
        let tail = &x[SR as usize / 3..];
        let f0 = 261.63;
        let on = power_at(tail, f0);
        for off in [f0 * 0.89, f0 * 1.12, f0 * 1.5] {
            assert!(on > power_at(tail, off) * 20.0, "energy is at C4, not {off} Hz");
        }
    }

    #[test]
    fn harder_playing_is_louder_and_brighter() {
        let grab = |vel| {
            let (_a, mut p) = play(60, vel, |_| {});
            render(&mut p, 12)
        };
        let (soft, hard) = (grab(25), grab(120));
        assert!(rms(&hard) > rms(&soft) * 1.8, "louder: {} vs {}", rms(&hard), rms(&soft));
        assert!(brightness(&hard) > brightness(&soft) * 1.3, "brighter: {} vs {}", brightness(&hard), brightness(&soft));
    }

    #[test]
    fn the_bell_partial_is_strong_on_the_attack_and_gone_soon_after() {
        let bell = 261.63 * 6.267;
        let measure = |bell_knob: f32| {
            let (_a, mut p) = play(60, 110, |a| {
                set(a, C_BARK, 0.0);
                set(a, C_BELL, bell_knob);
                set(a, C_HAMMER, 0.0);
            });
            let x = render(&mut p, 120);
            let sr = SR as usize;
            (power_at(&x[sr / 50..sr / 50 + sr / 10], bell), power_at(&x[sr..sr + sr / 5], bell))
        };
        let (attack, late) = measure(1.0);
        let (attack_off, _) = measure(0.0);
        assert!(attack > attack_off * 30.0, "the bell knob brings the 6.267x partial: {attack} vs {attack_off}");
        assert!(attack > late * 100.0, "and it dies away within a second: {attack} vs {late}");
    }

    #[test]
    fn the_pickup_adds_even_harmonics_that_grow_with_velocity() {
        let h2 = |bark: f32, vel: u8| {
            let (_a, mut p) = play(48, vel, |a| {
                set(a, C_BARK, bark);
                set(a, C_BELL, 0.0);
                set(a, C_HAMMER, 0.0);
            });
            let x = render(&mut p, 50);
            let tail = &x[SR as usize / 10..SR as usize / 2];
            let f0 = 130.81;
            power_at(tail, f0 * 2.0) / power_at(tail, f0).max(1e-12)
        };
        assert!(h2(0.9, 110) > h2(0.0, 110) * 8.0, "bark makes a second harmonic");
        assert!(h2(0.9, 120) > h2(0.9, 30) * 2.0, "and more of it when played hard");
    }

    #[test]
    fn bass_rings_longer_than_treble_and_the_pedal_holds_the_damper_off() {
        let level_after = |note, pedal: bool| {
            let (mut a, mut p) = play(note, 100, |a| set(a, C_PEDAL, if pedal { 1.0 } else { 0.0 }));
            render(&mut p, 10);
            key(&mut a, note, 0);
            render(&mut p, 20);
            rms(&render(&mut p, 10))
        };
        assert!(level_after(60, true) > level_after(60, false) * 20.0, "pedal down keeps ringing after release");
        assert!(level_after(60, false) < 0.003, "pedal up damps");
        let long = |note| {
            let (_a, mut p) = play(note, 100, |_| {});
            render(&mut p, 120);
            rms(&render(&mut p, 10))
        };
        assert!(long(36) > long(84), "a low note outlasts a high one");
    }

    #[test]
    fn auto_pan_moves_the_sound_between_channels_and_tremolo_does_not() {
        let spread = |mode: f32| {
            let (_a, mut p) = play(60, 100, |a| {
                set(a, C_DEPTH, 0.9);
                set(a, C_MODE, mode);
                set(a, C_RATE, 0.5);
            });
            let mut diff = 0.0f32;
            let mut sum = 0.0f32;
            for _ in 0..60 {
                let mut buf = vec![0.0f32; 1024];
                p.process(&mut buf, 2, SR);
                for f in buf.chunks(2) {
                    diff += (f[0].abs() - f[1].abs()).abs();
                    sum += f[0].abs() + f[1].abs();
                }
            }
            diff / sum.max(1e-9)
        };
        assert!(spread(1.0) > 0.2, "auto-pan swings left and right");
        assert!(spread(0.0) < 0.02, "tremolo is the same on both sides");
    }

    #[test]
    fn more_notes_than_voices_steal_without_running_away() {
        let (mut a, mut p) = play(40, 100, |_| {});
        for n in 41..70 {
            key(&mut a, n, 100);
            render(&mut p, 1);
        }
        let x = render(&mut p, 4);
        assert!(rms(&x) > 0.01);
        assert!(a.p.voices.load(Ordering::Relaxed) <= VOICES);
    }

    #[test]
    fn a_big_chord_at_full_level_is_limited_smoothly_not_clipped() {
        let (mut a, mut p) = play(48, 120, |a| set(a, C_LEVEL, 1.0));
        for n in [52u8, 55, 60, 64, 67] {
            key(&mut a, n, 120);
        }
        let x = render(&mut p, 60);
        let settled = &x[2400..];
        let peak = settled.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak < 0.92, "the limiter holds the chord under full scale ({peak})");
        assert!(rms(settled) > 0.1, "and it is still loud ({})", rms(settled));
        // Hard clipping would leave runs of identical samples at the ceiling.
        assert!(settled.windows(2).filter(|w| (w[0] - w[1]).abs() < 1e-6 && w[0].abs() > 0.9).count() == 0);
    }

    #[test]
    fn a_single_note_at_the_default_level_is_clearly_audible() {
        let (_a, mut p) = play(60, 100, |_| {});
        let x = render(&mut p, 40);
        assert!(rms(&x[..9600]) > 0.15, "about -16 dBFS or louder over the first 200 ms ({})", rms(&x[..9600]));
    }

    #[test]
    fn it_has_menu_rows_and_modulation_inputs() {
        let mods = Arc::new(ModBus::new());
        let a = RhodesApp::new(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(3.0)), Arc::clone(&mods), Arc::new(AudioBus::new()), Arc::new(MixerBus::new()));
        assert_eq!(a.slint_rows().len(), N);
        assert!(mods.index_of("Rhodes: Bark").is_some());
        let mut a = a;
        let mut fb = FrameBuffer::new();
        a.draw(&mut fb);
    }

    #[test]
    fn the_patch_bank_has_twenty_distinct_named_patches_with_every_value_in_range() {
        let mut names = std::collections::HashSet::new();
        for (i, d) in PATCHES.iter().enumerate() {
            assert!(names.insert(d.name), "duplicate name {}", d.name);
            for v in [d.bark, d.bell, d.hammer, d.decay, d.vel, d.bass, d.treble, d.depth, d.rate] {
                assert!((0.0..=1.0).contains(&v), "patch {i} {} has {v}", d.name);
            }
            assert!((-2..=2).contains(&d.octave));
        }
        assert_eq!(PATCHES.len(), 20);
        assert!(PATCHES.iter().any(|d| d.name.contains("Riders")) && PATCHES.iter().any(|d| d.name.contains("Way Out")));
        assert!(PATCHES.iter().any(|d| d.name.contains("Jazz")) && PATCHES.iter().any(|d| d.name.contains("Funk")));
    }

    #[test]
    fn selecting_a_patch_sets_the_panel_but_leaves_level_and_pedal_alone() {
        let mut a = app();
        set(&a, C_LEVEL, 0.33);
        set(&a, C_PEDAL, 1.0);
        a.select_patch(2);
        assert_eq!(a.patch_index(), 2);
        assert_eq!(a.val(C_BARK), PATCHES[2].bark);
        assert_eq!(a.octave(), -1, "the bass patch drops an octave");
        assert_eq!((a.val(C_LEVEL), a.val(C_PEDAL)), (0.33, 1.0));
        a.edit(C_PATCH, 1);
        assert_eq!(a.patch_index(), 3);
        assert_eq!(a.val(C_BARK), PATCHES[3].bark);
        let mut input = Input::default();
        input.knob2_press = true;
        a.list.selected = C_PATCH;
        a.tick(&input);
        assert_eq!(a.patch_index(), 0);
    }

    #[test]
    fn patches_really_sound_different() {
        let note = |patch: usize| {
            let mut a = app();
            a.select_patch(patch);
            set(&a, C_DEPTH, 0.0);
            let mut p = a.audio_processor().unwrap();
            render(&mut p, 2);
            key(&mut a, 60, 100);
            render(&mut p, 160)
        };
        let by_name = |n: &str| PATCHES.iter().position(|d| d.name == n).unwrap();
        let (stab, ballad) = (note(by_name("Funk Stab")), note(by_name("Soul Ballad")));
        let late = |x: &[f32]| rms(&x[SR as usize..SR as usize + 9600]);
        assert!(late(&ballad) > late(&stab) * 2.5, "the ballad rings on, the stab does not: {} vs {}", late(&ballad), late(&stab));
        let (bell, warm) = (note(by_name("Fusion Bell")), note(by_name("Gospel Warm")));
        assert!(brightness(&bell[..9600]) > brightness(&warm[..9600]) * 1.5, "the fusion patch is brighter");
    }

    #[test]
    fn touching_the_screen_picks_patches_turns_knobs_and_plays_keys() {
        let mut a = app();
        let mut p = a.audio_processor().unwrap();
        let ui = layout();
        let centre = |r: R| ((r.x + r.w / 2) as f32, (r.y + r.h / 2) as f32);
        let (x, y) = centre(ui.chips[5]);
        a.slint_pointer_pick(x, y);
        a.slint_pointer_pick(-1.0, -1.0);
        assert_eq!(a.patch_index(), 5);
        let (x, y) = centre(ui.next);
        a.slint_pointer_pick(x, y);
        a.slint_pointer_pick(-1.0, -1.0);
        assert_eq!(a.patch_index(), 6);
        // Dragging a knob up by fifty pixels moves it half its range.
        let (c, r) = ui.knobs[0];
        let before = a.val(c);
        let (x, y) = centre(r);
        a.slint_pointer_pick(x, y);
        a.slint_pointer_pick(x, y - 50.0);
        a.slint_pointer_pick(-1.0, -1.0);
        assert!((a.val(c) - (before + 0.5).min(1.0)).abs() < 1e-3, "{} from {}", a.val(c), before);
        // A tap on a key sounds; letting go damps it.
        let (x, y) = centre(R { x: ui.keys.x, y: ui.keys.y + ui.keys.h - 10, w: 1, h: 1 });
        a.slint_pointer_pick(x + 3.0, y);
        a.tick(&Input::default());
        assert!(rms(&render(&mut p, 12)) > 0.02, "the touched key sounds");
        a.slint_pointer_pick(-1.0, -1.0);
        a.tick(&Input::default());
        render(&mut p, 300);
        assert!(rms(&render(&mut p, 8)) < 0.002);
        // The screen is a full-screen picture the GUI can show.
        assert!(a.wants_fullscreen());
        assert!(matches!(a.slint_extra(), SlintExtra::Screen(_)));
    }

    /// Writes the screens as PNGs for a look: `PORTAMAX_DUMP=dir cargo test dump_screens -- --ignored`.
    #[test]
    #[ignore]
    fn dump_screens() {
        let Some(dir) = std::env::var_os("PORTAMAX_DUMP") else { return };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let save = |name: &str, fb: &FrameBuffer| {
            let mut rgb = Vec::new();
            for &p in fb.buffer() {
                rgb.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
            }
            let mut enc = png::Encoder::new(std::fs::File::create(dir.join(name)).unwrap(), WIDTH as u32, HEIGHT as u32);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&rgb).unwrap();
        };
        let mut fb = FrameBuffer::new();
        let mut a = app();
        a.select_patch(1);
        let mut input = Input::default();
        input.midi_keys.0[60] = 100;
        input.midi_keys.0[64] = 100;
        a.tick(&input);
        a.draw(&mut fb);
        save("rhodes.png", &fb);
    }
}
