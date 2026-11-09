//! EMCEE's controls and its audio-thread engine.
//!
//! `Shared` holds every control as a normalised atomic (0..1), so the screen, the preset system, the mod inputs and
//! the audio thread all see the same numbers without a lock. `Proc` is the audio side: it keeps the current flow in
//! a preallocated pattern (rebuilt in place when a control changes, never allocated), follows the project clock (or
//! free-runs at its tempo), speaks each syllable through the voice stack, and publishes the signal outputs.
//!
//! Signal outputs are written once per audio block, like every other source on the mod bus, so a gate shorter than
//! a block is stretched to one block and two onsets in one block read as one pulse.
#![allow(dead_code)]

use super::flow::*;
use super::voice::*;
use crate::clock::Clock;
use crate::modbus::{GateJack, ModBus};
use crate::note_bus::NoteOut;
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};
use std::sync::Arc;

// ---- the controls ----
pub const P_STYLE: usize = 0;
pub const P_DENSITY: usize = 1;
pub const P_SWING: usize = 2;
pub const P_POCKET: usize = 3;
pub const P_ACCENT: usize = 4;
pub const P_VARIATION: usize = 5;
pub const P_SEED: usize = 6;
pub const P_LENGTH: usize = 7;
pub const P_BREATH: usize = 8;
pub const P_ADLIB: usize = 9;
pub const P_VOICE: usize = 10;
pub const P_SIZE: usize = 11;
pub const P_MELODY: usize = 12;
pub const P_KEY: usize = 13;
pub const P_SCALE: usize = 14;
pub const P_GLIDE: usize = 15;
pub const P_GRIT: usize = 16;
pub const P_BRIGHT: usize = 17;
pub const P_STACK: usize = 18;
pub const P_LEVEL: usize = 19;
pub const P_NOTES: usize = 20;
pub const P_SPEAK: usize = 21;
pub const P_SYNC: usize = 22;
pub const N_PARAMS: usize = 23;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Pick(&'static [&'static str]),
    /// 0..100 %
    Amt,
    /// -100..+100 around the style's own setting
    Bi,
    Seed,
    Ms,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Flow,
    Voice,
    Out,
}

pub struct Def {
    pub label: &'static str,
    pub kind: Kind,
    pub def: f32,
    pub group: Group,
}

pub const STYLE_NAMES: [&str; N_STYLES] = {
    let mut a = [""; N_STYLES];
    let mut i = 0;
    while i < N_STYLES {
        a[i] = STYLES[i].name;
        i += 1;
    }
    a
};
pub const LENGTHS: [&str; 3] = ["2 BARS", "4 BARS", "8 BARS"];
pub const KEYS: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
pub const SCALE_NAMES: [&str; 6] = ["MAJ PENT", "MIN PENT", "MINOR", "DORIAN", "BLUES", "CHROMATIC"];
pub const SCALES: [&[i32]; 6] = [&[0, 2, 4, 7, 9], &[0, 3, 5, 7, 10], &[0, 2, 3, 5, 7, 8, 10], &[0, 2, 3, 5, 7, 9, 10], &[0, 3, 5, 6, 7, 10], &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]];
pub const STACKS: [&str; 3] = ["SINGLE", "DOUBLE", "TRIPLE"];
pub const NOTE_MODES: [&str; 3] = ["OFF", "PITCH", "DRUMS"];
pub const SPEAK: [&str; 2] = ["MUTE", "ON"];
pub const SYNC: [&str; 2] = ["CLOCK", "AUTO"];

pub const DEFS: [Def; N_PARAMS] = [
    Def { label: "Style", kind: Kind::Pick(&STYLE_NAMES), def: 0.0, group: Group::Flow },
    Def { label: "Density", kind: Kind::Amt, def: 0.5, group: Group::Flow },
    Def { label: "Swing", kind: Kind::Bi, def: 0.5, group: Group::Flow },
    Def { label: "Pocket", kind: Kind::Bi, def: 0.5, group: Group::Flow },
    Def { label: "Accent", kind: Kind::Amt, def: 0.6, group: Group::Flow },
    Def { label: "Variation", kind: Kind::Amt, def: 0.3, group: Group::Flow },
    Def { label: "Seed", kind: Kind::Seed, def: 7.0 / 1023.0, group: Group::Flow },
    Def { label: "Length", kind: Kind::Pick(&LENGTHS), def: 0.5, group: Group::Flow },
    Def { label: "Breath", kind: Kind::Amt, def: 0.5, group: Group::Flow },
    Def { label: "Ad-libs", kind: Kind::Amt, def: 0.5, group: Group::Flow },
    Def { label: "Voice", kind: Kind::Pick(&VOICE_NAMES), def: 1.0 / 3.0, group: Group::Voice },
    Def { label: "Size", kind: Kind::Amt, def: 0.5, group: Group::Voice },
    Def { label: "Melody", kind: Kind::Amt, def: 0.0, group: Group::Voice },
    Def { label: "Key", kind: Kind::Pick(&KEYS), def: 0.0, group: Group::Voice },
    Def { label: "Scale", kind: Kind::Pick(&SCALE_NAMES), def: 0.2, group: Group::Voice },
    Def { label: "Glide", kind: Kind::Ms, def: 0.35, group: Group::Voice },
    Def { label: "Grit", kind: Kind::Amt, def: 0.1, group: Group::Voice },
    Def { label: "Bright", kind: Kind::Amt, def: 0.5, group: Group::Voice },
    Def { label: "Stack", kind: Kind::Pick(&STACKS), def: 0.0, group: Group::Voice },
    Def { label: "Level", kind: Kind::Amt, def: 0.7, group: Group::Out },
    Def { label: "Notes out", kind: Kind::Pick(&NOTE_MODES), def: 0.0, group: Group::Out },
    Def { label: "Voice on", kind: Kind::Pick(&SPEAK), def: 1.0, group: Group::Out },
    Def { label: "Sync", kind: Kind::Pick(&SYNC), def: 1.0, group: Group::Out },
];

/// Items in a pick control's list, or 0 for a continuous control.
pub fn steps(i: usize) -> usize {
    match DEFS[i].kind {
        Kind::Pick(l) => l.len(),
        Kind::Seed => 1024,
        _ => 0,
    }
}

pub fn show(i: usize, norm: f32) -> String {
    let n = norm.clamp(0.0, 1.0);
    match DEFS[i].kind {
        Kind::Pick(l) => l[((n * (l.len() - 1) as f32).round() as usize).min(l.len() - 1)].to_string(),
        Kind::Amt => format!("{:.0}%", n * 100.0),
        Kind::Bi => format!("{:+.0}", (n - 0.5) * 200.0),
        Kind::Seed => format!("{:04}", (n * 1023.0).round() as u32),
        Kind::Ms => format!("{:.0} ms", glide_ms(n)),
    }
}

pub fn glide_ms(norm: f32) -> f32 {
    2.0 * 40f32.powf(norm.clamp(0.0, 1.0))
}

pub const N_OUT: usize = 10;
pub const OUT_NAMES: [&str; N_OUT] = [
    "Emcee: Trig",
    "Emcee: Accent",
    "Emcee: Gate",
    "Emcee: Breath",
    "Emcee: Phrase",
    "Emcee: Phrase End",
    "Emcee: Bar",
    "Emcee: Env",
    "Emcee: Pitch",
    "Emcee: Ad-lib",
];
/// Outputs that are gates or triggers; the other two (Env, Pitch) are CVs.
pub const OUT_IS_GATE: [bool; N_OUT] = [true, true, true, true, true, true, true, false, false, true];
pub const OUT_ABOUT: [&str; N_OUT] = [
    "a short pulse on every syllable",
    "high on stressed syllables",
    "high for the length of each syllable",
    "a pulse just before each breath",
    "a pulse as each phrase begins",
    "a pulse as each phrase ends",
    "a pulse on every bar line",
    "intensity of the syllable now sounding",
    "the pitch contour, 0.33 = centre",
    "a pulse on each ad-lib shout",
];
pub const MOD_IN: [&str; 4] = ["Emcee: Density", "Emcee: Grit", "Emcee: Transpose", "Emcee: Reseed"];

/// Controls and telemetry shared by the screen, the presets and the audio thread.
pub struct Shared {
    pub v: [AtomicF32; N_PARAMS],
    pub mutate: AtomicU32,
    pub mod_density: Arc<AtomicF32>,
    pub mod_grit: Arc<AtomicF32>,
    pub mod_transpose: Arc<AtomicF32>,
    // telemetry, written by the audio thread
    pub head: AtomicF32,
    pub f1: AtomicF32,
    pub f2: AtomicF32,
    pub voicing: AtomicF32,
    pub out_peak: AtomicF32,
    pub fired: AtomicU32,
    /// 0 stopped (waiting for the clock), 1 following the clock, 2 free-running
    pub state: AtomicU8,
    pub bpm: AtomicF32,
}

impl Shared {
    pub fn new(modbus: &ModBus) -> Shared {
        Shared {
            v: std::array::from_fn(|i| AtomicF32::new(DEFS[i].def)),
            mutate: AtomicU32::new(0),
            mod_density: modbus.register(MOD_IN[0]),
            mod_grit: modbus.register(MOD_IN[1]),
            mod_transpose: modbus.register(MOD_IN[2]),
            head: AtomicF32::new(0.0),
            f1: AtomicF32::new(500.0),
            f2: AtomicF32::new(1500.0),
            voicing: AtomicF32::new(0.0),
            out_peak: AtomicF32::new(0.0),
            fired: AtomicU32::new(0),
            state: AtomicU8::new(0),
            bpm: AtomicF32::new(120.0),
        }
    }
    pub fn n(&self, i: usize) -> f32 {
        self.v[i].get().clamp(0.0, 1.0)
    }
    pub fn set(&self, i: usize, norm: f32) {
        if norm.is_finite() {
            self.v[i].set(norm.clamp(0.0, 1.0));
        }
    }
    /// Index of a pick control (rounded).
    pub fn pick(&self, i: usize) -> usize {
        let k = steps(i).max(1);
        ((self.n(i) * (k - 1) as f32).round() as usize).min(k - 1)
    }
    pub fn style(&self) -> usize {
        self.pick(P_STYLE)
    }
    pub fn bars(&self) -> usize {
        [2, 4, 8][self.pick(P_LENGTH).min(2)]
    }
    pub fn seed(&self) -> u32 {
        (self.n(P_SEED) * 1023.0).round() as u32
    }
    pub fn gen_params(&self) -> GenParams {
        GenParams {
            style: self.style(),
            density: (self.n(P_DENSITY) + self.mod_density.get() * 0.5).clamp(0.0, 1.0),
            swing: self.n(P_SWING),
            pocket: self.n(P_POCKET),
            accent: self.n(P_ACCENT),
            variation: self.n(P_VARIATION),
            breath: self.n(P_BREATH),
            adlib: self.n(P_ADLIB),
            seed: self.seed(),
            bars: self.bars(),
            mutate: self.mutate.load(Ordering::Relaxed),
        }
    }
    pub fn voice_params(&self) -> VoiceParams {
        VoiceParams {
            vtype: self.pick(P_VOICE) as u8,
            size: self.n(P_SIZE),
            grit: (self.n(P_GRIT) + self.mod_grit.get() * 0.5).clamp(0.0, 1.0),
            bright: self.n(P_BRIGHT),
            glide_ms: glide_ms(self.n(P_GLIDE)),
            breathy: 0.0,
        }
    }
    pub fn melody(&self) -> f32 {
        self.n(P_MELODY)
    }
    pub fn key(&self) -> i32 {
        self.pick(P_KEY) as i32
    }
    pub fn scale(&self) -> &'static [i32] {
        SCALES[self.pick(P_SCALE).min(SCALES.len() - 1)]
    }
    pub fn transpose(&self) -> f32 {
        (self.mod_transpose.get() * 12.0).clamp(-12.0, 12.0)
    }
}

/// `m` (a MIDI note, fractional) moved to the nearest note of `scale` in `key`.
pub fn snap(m: f32, key: i32, scale: &[i32]) -> f32 {
    let r = m.round() as i32;
    for d in 0..=6 {
        for s in [d, -d] {
            let c = r + s;
            if scale.contains(&(c - key).rem_euclid(12)) {
                return c as f32;
            }
        }
    }
    m
}

pub fn hz_to_midi(hz: f32) -> f32 {
    69.0 + 12.0 * (hz.max(1.0) / 440.0).log2()
}
pub fn midi_to_hz(m: f32) -> f32 {
    440.0 * 2f32.powf((m - 69.0) / 12.0)
}

/// The pitch a syllable is spoken or sung at, MIDI-fractional: contour (widened by MELODY), transpose, and the
/// scale pull of MELODY (autotune-like; the Glide control sets how fast the voice slides to it).
pub fn syllable_midi(s: &Syl, vp: &VoiceParams, melody: f32, key: i32, scale: &[i32], transpose: f32) -> f32 {
    let centre = hz_to_midi(vp.centre_hz());
    let raw = centre + s.pitch as f32 * (1.0 + 1.5 * melody) + transpose;
    let pull = (melody * 2.0).clamp(0.0, 1.0);
    raw + (snap(raw, key, scale) - raw) * pull
}

/// The note sent to another app for a syllable (`mode` 1 = pitch, 2 = drums).
pub fn note_for(s: &Syl, mode: usize, melody: f32, key: i32, scale: &[i32], transpose: f32) -> (u8, u8) {
    let vel = s.vel.clamp(1, 127);
    if mode == 2 {
        let n = if s.has(F_ADLIB) {
            39
        } else if s.has(F_END) {
            46
        } else if s.accent && s.tick % 48 == 0 {
            36
        } else if s.accent {
            38
        } else if s.has(F_WORD) {
            42
        } else {
            37
        };
        return (n, vel);
    }
    let raw = 60.0 + key as f32 + s.pitch as f32 * (1.0 + 1.5 * melody) + transpose;
    let q = snap(raw, key, scale);
    (q.round().clamp(24.0, 108.0) as u8, vel)
}

const NONE: usize = usize::MAX;

/// The audio side.
pub struct Proc {
    pub sh: Arc<Shared>,
    clock: Arc<Clock>,
    modbus: Arc<ModBus>,
    src: [usize; N_OUT],
    reseed: GateJack,
    notes: NoteOut,
    pat: Box<Pattern>,
    gp: GenParams,
    have: bool,
    stack: Box<Stack>,
    sr: f32,
    free_beat: f64,
    epoch: u64,
    was_active: bool,
    need_seek: bool,
    expect: f64,
    abs: f64,
    next: usize,
    breath_idx: usize,
    gate_end: f64,
    end_pending: bool,
    end_at: f64,
    cur_vel: f32,
    cur_accent: bool,
    last_state: u8,
    env: f32,
    pitch_cv: f32,
    fired: u32,
}

#[derive(Default, Clone, Copy)]
struct Flags {
    trig: bool,
    acc: bool,
    breath: bool,
    phrase: bool,
    end: bool,
    bar: bool,
    adlib: bool,
}

impl Proc {
    pub fn new(sh: Arc<Shared>, clock: Arc<Clock>, modbus: Arc<ModBus>, src: [usize; N_OUT], notes: NoteOut, sr: f32) -> Proc {
        let reseed = GateJack::register(&modbus, MOD_IN[3]);
        Proc {
            sh,
            clock,
            modbus,
            src,
            reseed,
            notes,
            pat: Box::new(Pattern::new()),
            gp: GenParams::default_for(0),
            have: false,
            stack: Box::new(Stack::new(sr)),
            sr,
            free_beat: 0.0,
            epoch: u64::MAX,
            was_active: false,
            need_seek: true,
            expect: 0.0,
            abs: 0.0,
            next: 0,
            breath_idx: NONE,
            gate_end: -1.0,
            end_pending: false,
            end_at: 0.0,
            cur_vel: 0.0,
            cur_accent: false,
            last_state: 0,
            env: 0.0,
            pitch_cv: 0.33,
            fired: 0,
        }
    }

    pub fn pattern(&self) -> &Pattern {
        &self.pat
    }

    fn fire(&mut self, idx: usize, delta: f64, fl: &mut Flags, vp: &VoiceParams, sr: f32, bpm: f32) {
        let s = self.pat.syl[idx];
        if self.breath_idx == idx {
            self.breath_idx = NONE;
        }
        let spt = sr * 60.0 / (bpm.max(1.0) * TPB as f32);
        let dur = ((s.len as f32 * spt) as u32).max(1);
        let sh = &self.sh;
        let melody = sh.melody();
        let (key, scale, tr) = (sh.key(), sh.scale(), sh.transpose());
        let m = syllable_midi(&s, vp, melody, key, scale, tr);
        if sh.pick(P_SPEAK) == 1 {
            let e = Evt { dur, f0: midi_to_hz(m), v1: s.vowel, v2: s.vowel2, onset: s.onset, coda: s.coda, vel: s.vel as f32 / 127.0, accent: s.accent, adlib: s.has(F_ADLIB) };
            self.stack.trigger(&e, vp, 1 + sh.pick(P_STACK), sr);
        }
        let mode = sh.pick(P_NOTES);
        if mode > 0 {
            let (n, v) = note_for(&s, mode, melody, key, scale, tr);
            self.notes.trigger(n, v, dur.max(spt as u32 * 2));
        }
        fl.trig = true;
        fl.acc |= s.accent;
        fl.phrase |= s.has(F_PHRASE);
        fl.adlib |= s.has(F_ADLIB);
        self.gate_end = self.abs + delta + s.len as f64;
        self.cur_vel = s.vel as f32 / 127.0;
        self.cur_accent = s.accent;
        if s.has(F_END) {
            self.end_pending = true;
            self.end_at = self.gate_end;
        }
        self.pitch_cv = ((m - hz_to_midi(vp.centre_hz()) + 12.0) / 36.0).clamp(0.0, 1.0);
        self.fired = self.fired.wrapping_add(1);
    }

    pub fn process(&mut self, buffer: &mut [f32], channels: usize, sr: f32) {
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        if frames == 0 {
            return;
        }
        if (sr - self.sr).abs() > 1.0 {
            self.stack.set_sr(sr);
            self.sr = sr;
        }
        let sh = Arc::clone(&self.sh);
        // controls -> pattern
        if self.reseed.poll() {
            sh.mutate.fetch_add(1, Ordering::Relaxed);
        }
        let gp = sh.gen_params();
        if !self.have || gp != self.gp {
            generate(&gp, &mut self.pat);
            self.gp = gp;
            self.have = true;
            self.need_seek = true;
        }
        let vp = sh.voice_params();
        let snap_c = self.clock.snap();
        let running = snap_c.running;
        let auto = sh.pick(P_SYNC) == 1;
        let active = running || auto;
        let bpm = if running { snap_c.bpm } else { self.clock.bpm() };
        let bpm = if bpm.is_finite() && bpm > 1.0 { bpm.min(400.0) } else { 120.0 };
        sh.bpm.set(bpm);
        let state = if !active { 0 } else if running { 1 } else { 2 };
        if state != self.last_state || (running && snap_c.epoch != self.epoch) || (active && !self.was_active) {
            self.need_seek = true;
            self.epoch = snap_c.epoch;
            if state == 0 {
                self.notes.all_off();
            }
        }
        self.last_state = state;
        self.was_active = active;
        sh.state.store(state, Ordering::Relaxed);

        let tps = bpm as f64 / 60.0 * TPB as f64 / sr as f64; // ticks per sample
        let loop_t = self.pat.loop_ticks() as f64;
        let beat0 = if running { snap_c.beat } else { self.free_beat };
        let mut fl = Flags::default();
        let gain = sh.n(P_LEVEL) * 1.6;
        let n_voices = 1 + sh.pick(P_STACK);
        let speak = sh.pick(P_SPEAK) == 1;
        let mut done = 0usize;
        let mut peak = 0.0f32;
        while done < frames {
            let nc = (frames - done).min(16);
            let dt = nc as f64 * tps;
            if active {
                let pos0 = (beat0 * TPB as f64 + done as f64 * tps).rem_euclid(loop_t);
                let diff = (pos0 - self.expect + loop_t * 0.5).rem_euclid(loop_t) - loop_t * 0.5;
                if self.need_seek || diff.abs() > 3.0 {
                    self.next = self.pat.list().iter().position(|s| s.start() as f64 >= pos0).unwrap_or(self.pat.n);
                    self.need_seek = false;
                    self.breath_idx = NONE;
                    if !running {
                        self.end_pending = false;
                    }
                }
                let t_end = pos0 + dt;
                let n = self.pat.n;
                while self.next < n && (self.pat.syl[self.next].start() as f64) < t_end {
                    let d = (self.pat.syl[self.next].start() as f64 - pos0).max(0.0);
                    let i = self.next;
                    self.fire(i, d, &mut fl, &vp, sr, bpm);
                    self.next += 1;
                }
                if t_end >= loop_t && self.next >= n {
                    self.next = 0;
                    while self.next < n && (self.pat.syl[self.next].start() as f64 + loop_t) < t_end {
                        let d = (self.pat.syl[self.next].start() as f64 + loop_t - pos0).max(0.0);
                        let i = self.next;
                        self.fire(i, d, &mut fl, &vp, sr, bpm);
                        self.next += 1;
                    }
                }
                // a breath is taken just before the syllable that wants one
                let (cand, extra) = if self.next < n { (self.next, 0.0) } else { (0, loop_t) };
                if n > 0 && self.pat.syl[cand].has(F_BREATH) && self.breath_idx != cand {
                    let until = self.pat.syl[cand].start() as f64 + extra - t_end;
                    if until < 9.0 && until > -1.0 {
                        self.breath_idx = cand;
                        if sh.pick(P_SPEAK) == 1 {
                            self.stack.breath(0.35 + 0.5 * sh.n(P_BREATH), 130.0);
                        }
                        fl.breath = true;
                    }
                }
                if (pos0 / BAR as f64).floor() != (t_end / BAR as f64).floor() {
                    fl.bar = true;
                }
                self.expect = t_end.rem_euclid(loop_t);
                self.abs += dt;
                if self.end_pending && self.abs >= self.end_at {
                    self.end_pending = false;
                    fl.end = true;
                }
            }
            // envelope follower for the intensity CV
            let gate_high = active && self.abs < self.gate_end;
            let target = if gate_high { self.cur_vel * 0.7 + if self.cur_accent { 0.2 } else { 0.0 } } else { 0.0 };
            if target > self.env {
                self.env += (target - self.env) * 0.6;
            } else {
                self.env *= (-(nc as f32) / (sr * 0.07)).exp();
            }
            // the voice
            for k in 0..nc {
                let (mut l, mut r) = if speak || self.stack.busy() { self.stack.next(&vp, n_voices) } else { (0.0, 0.0) };
                l = (l * gain).clamp(-1.0, 1.0);
                r = (r * gain).clamp(-1.0, 1.0);
                peak = peak.max(l.abs()).max(r.abs());
                let o = (done + k) * ch;
                if ch == 1 {
                    buffer[o] = (l + r) * 0.5;
                } else {
                    buffer[o] = l;
                    buffer[o + 1] = r;
                    for e in 2..ch {
                        buffer[o + e] = 0.0;
                    }
                }
            }
            done += nc;
        }
        if !running && auto {
            self.free_beat += frames as f64 * bpm as f64 / 60.0 / sr as f64;
        }
        self.notes.advance(frames as u32);
        // publish
        let gate_now = active && self.abs < self.gate_end;
        let g = |b: bool| if b { 1.0 } else { 0.0 };
        let outs = [
            g(fl.trig),
            g(fl.acc || (gate_now && self.cur_accent)),
            g(gate_now || fl.trig),
            g(fl.breath),
            g(fl.phrase),
            g(fl.end),
            g(fl.bar),
            self.env.clamp(0.0, 1.0),
            self.pitch_cv,
            g(fl.adlib),
        ];
        for (i, v) in outs.iter().enumerate() {
            self.modbus.set_source(self.src[i], *v);
        }
        sh.head.set(if active { self.expect as f32 } else { 0.0 });
        let (f1, f2) = self.stack.formants();
        sh.f1.set(f1);
        sh.f2.set(f2);
        sh.voicing.set(self.stack.voicing());
        sh.out_peak.set(peak);
        sh.fired.store(self.fired, Ordering::Relaxed);
    }
}
