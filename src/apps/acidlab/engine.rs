//! ACID LAB's shared state and its audio-thread engine.
//!
//! `Shared` holds every control as a normalised atomic, the pattern store, the song and the telemetry the screen
//! reads. `Proc` is the audio side: it follows the transport (its own clock, or the device's in Follow), fires steps
//! at the exact sample they fall on (swing included), plays the two bass voices and the drum kit, mixes them through
//! the strips, the delay and drive buses, the compressor (with the kick as an optional key) and the limiter, and
//! sends every part's notes to the note bus and its gates to the mod bus.
//!
//! Real-time rules: `process` takes no lock and allocates nothing (everything is built in `new`).
#![allow(dead_code)]

use super::drums::*;
use super::dsp::*;
use super::params::*;
use super::pattern::*;
use crate::clock::Transport;
use crate::modbus::ModBus;
use crate::note_bus::NoteOut;
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

pub const NONE: u32 = u32::MAX;
pub const NAME: &str = "Acid Lab";
pub const ID: &str = "acidlab";

pub const N_OUT: usize = 10;
pub const OUT_NAMES: [&str; N_OUT] = [
    "Acid Lab: Step Clock",
    "Acid Lab: Accent",
    "Acid Lab: Bass 1 Gate",
    "Acid Lab: Bass 2 Gate",
    "Acid Lab: Kick Trig",
    "Acid Lab: Snare Trig",
    "Acid Lab: Hat Trig",
    "Acid Lab: Clap Trig",
    "Acid Lab: Bass 1 Pitch",
    "Acid Lab: Bass 2 Pitch",
];
pub const OUT_IS_GATE: [bool; N_OUT] = [true, true, true, true, true, true, true, true, false, false];
pub const MOD_IN_CUT: [&str; 2] = ["Acid Lab: Bass 1 Cutoff", "Acid Lab: Bass 2 Cutoff"];
pub const MOD_IN_RUN: &str = "Acid Lab: Run";
/// the note each drum voice sends on the note bus
pub const DRUM_NOTE: [u8; NV] = [36, 38, 37, 39, 42, 46, 41, 45, 48, 49, 51, 56];

pub struct Shared {
    pub v: Vec<AtomicF32>,
    pub pats: PatStore,
    pub song: SongStore,
    /// the pattern selected for each part (what the screen edits and, in pattern mode, what plays next)
    pub cur: [AtomicU32; 3],
    pub song_mode: AtomicU32,
    /// where the next start begins in song mode
    pub start_sec: AtomicU32,
    pub clock: Arc<Transport>,
    // telemetry, written by the audio thread
    pub play_pat: [AtomicU32; 3],
    pub step: [AtomicU32; 3],
    pub sec: AtomicU32,
    pub rep: AtomicU32,
    pub phase: AtomicF32,
    pub fired: AtomicU32,
    pub meter: [AtomicF32; 3],
    pub out_peak: AtomicF32,
    pub gr_db: AtomicF32,
    pub kick: AtomicF32,
    pub bpm: AtomicF32,
    // mailboxes from the screen
    pub aud_bass: [AtomicU32; 2],
    pub aud_drum: [AtomicU32; NV],
    pub flush: AtomicU32,
    pub mod_cut: [Arc<AtomicF32>; 2],
}

impl Shared {
    pub fn new(modbus: &ModBus, clock: Arc<Transport>) -> Shared {
        Shared {
            v: defs().iter().map(|d| AtomicF32::new(d.def)).collect(),
            pats: PatStore::new(),
            song: SongStore::new(),
            cur: [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)],
            song_mode: AtomicU32::new(0),
            start_sec: AtomicU32::new(0),
            clock,
            play_pat: [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)],
            step: [AtomicU32::new(NONE), AtomicU32::new(NONE), AtomicU32::new(NONE)],
            sec: AtomicU32::new(NONE),
            rep: AtomicU32::new(0),
            phase: AtomicF32::new(0.0),
            fired: AtomicU32::new(0),
            meter: [AtomicF32::new(0.0), AtomicF32::new(0.0), AtomicF32::new(0.0)],
            out_peak: AtomicF32::new(0.0),
            gr_db: AtomicF32::new(0.0),
            kick: AtomicF32::new(0.0),
            bpm: AtomicF32::new(120.0),
            aud_bass: [AtomicU32::new(0), AtomicU32::new(0)],
            aud_drum: std::array::from_fn(|_| AtomicU32::new(0)),
            flush: AtomicU32::new(0),
            mod_cut: [modbus.register(MOD_IN_CUT[0]), modbus.register(MOD_IN_CUT[1])],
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
    pub fn on(&self, i: usize) -> bool {
        self.pick(i) == 1
    }
    pub fn val(&self, i: usize) -> f32 {
        value(i, self.n(i))
    }
    pub fn kit(&self) -> usize {
        self.pick(G_KIT)
    }
    pub fn cur_pat(&self, part: usize) -> usize {
        (self.cur[part.min(2)].load(Relaxed) as usize) % N_PAT
    }
    pub fn is_song(&self) -> bool {
        self.song_mode.load(Relaxed) != 0
    }
    pub fn tempo(&self) -> f32 {
        self.clock.bpm()
    }
    pub fn set_tempo(&self, bpm: f32) {
        self.clock.set_bpm(bpm.clamp(40.0, 300.0));
    }
    /// Plays one bass note now, through the voice (a key pressed on the screen).
    pub fn audition_bass(&self, b: usize, note: u8, accent: bool) {
        let seq = (self.aud_bass[b & 1].load(Relaxed) >> 16).wrapping_add(1) & 0xFFFF;
        self.aud_bass[b & 1].store(seq << 16 | (accent as u32) << 8 | note as u32, Relaxed);
    }
    pub fn audition_drum(&self, v: usize, accent: bool) {
        if v < NV {
            let c = (self.aud_drum[v].load(Relaxed) >> 1).wrapping_add(1) & 0x7FFF_FFFF;
            self.aud_drum[v].store(c << 1 | accent as u32, Relaxed);
        }
    }
}

// ---------------------------------------------------------------- values read once per block

#[derive(Clone, Copy)]
struct Live {
    swing: f32,
    master: f32,
    dacc: f32,
    gate: f32,
    kit: usize,
    bass: [BassParams; 2],
    /// gain, pan left, pan right
    strip: [[f32; 3]; 3],
    send1: [f32; 3],
    send2: [f32; 3],
    audible: [bool; 3],
    vtune: [f32; NV],
    vdecay: [f32; NV],
    vlevel: [f32; NV],
    dly_time: [f32; 2],
    dly_fb: f32,
    dly_tone: f32,
    dly_ret: f32,
    drv_gain: f32,
    drv_tone: f32,
    drv_ret: f32,
    cmp_thr: f32,
    cmp_ratio: f32,
    cmp_sc: f32,
    cmp_makeup: f32,
    ceil: f32,
}

fn pan_gains(p: f32) -> (f32, f32) {
    let a = (p.clamp(-1.0, 1.0) + 1.0) * std::f32::consts::FRAC_PI_4;
    (a.cos() * std::f32::consts::SQRT_2, a.sin() * std::f32::consts::SQRT_2)
}

impl Live {
    fn read(sh: &Shared, bpm: f32, sr: f32, cap: usize) -> Live {
        let mut bass = [BassParams { square: false, tune: 0.0, cutoff: 300.0, reso: 2.0, envmod: 2.0, decay: 0.3, accent: 0.5, dist: 0.0, slide: 0.04 }; 2];
        let mut strip = [[0.0; 3]; 3];
        let mut send1 = [0.0; 3];
        let mut send2 = [0.0; 3];
        let mut muted = [false; 3];
        let mut solo = [false; 3];
        for b in 0..2 {
            let cvn = sh.mod_cut[b].get();
            let cut_n = (sh.n(bass_p(b, B_CUT)) + if cvn.is_finite() { cvn * 0.5 } else { 0.0 }).clamp(0.0, 1.0);
            bass[b] = BassParams {
                square: sh.pick(bass_p(b, B_WAVE)) == 1,
                tune: sh.val(bass_p(b, B_TUNE)),
                cutoff: value(bass_p(b, B_CUT), cut_n),
                reso: sh.n(bass_p(b, B_RES)) * 3.9,
                envmod: sh.n(bass_p(b, B_ENV)) * 4.5,
                decay: sh.val(bass_p(b, B_DEC)),
                accent: sh.n(bass_p(b, B_ACC)),
                dist: sh.n(bass_p(b, B_DIST)),
                slide: sh.val(bass_p(b, B_SLIDE)),
            };
            let (l, r) = pan_gains(sh.val(bass_p(b, B_PAN)));
            strip[b] = [sh.n(bass_p(b, B_LEVEL)) * 1.1, l, r];
            send1[b] = sh.n(bass_p(b, B_SEND1));
            send2[b] = sh.n(bass_p(b, B_SEND2));
            muted[b] = sh.on(bass_p(b, B_MUTE));
            solo[b] = sh.on(bass_p(b, B_SOLO));
        }
        strip[2] = [sh.n(D_LEVEL) * 1.1, 1.0, 1.0];
        send1[2] = sh.n(D_SEND1);
        send2[2] = sh.n(D_SEND2);
        muted[2] = sh.on(D_MUTE);
        solo[2] = sh.on(D_SOLO);
        let any_solo = solo.iter().any(|s| *s);
        let audible = [0, 1, 2].map(|p| !muted[p] && (!any_solo || solo[p]));
        let mut vtune = [0.0; NV];
        let mut vdecay = [1.0; NV];
        let mut vlevel = [1.0; NV];
        for v in 0..NV {
            vtune[v] = sh.val(voice_p(v, V_TUNE));
            vdecay[v] = sh.val(voice_p(v, V_DECAY));
            vlevel[v] = sh.n(voice_p(v, V_LEVEL)) * 1.25;
        }
        let beats = DLY_BEATS[sh.pick(F_DLY_TIME).min(7)];
        let t = (beats * 60.0 / bpm.max(1.0) * sr).min(cap as f32 / 1.55);
        let width = sh.n(F_DLY_WIDTH);
        let hz = |i: usize| sh.val(i);
        Live {
            swing: sh.n(G_SWING) * 0.5,
            master: sh.n(G_MASTER) * 0.75,
            dacc: sh.n(G_DACC),
            gate: sh.val(G_GATE) / 100.0,
            kit: sh.kit(),
            bass,
            strip,
            send1,
            send2,
            audible,
            vtune,
            vdecay,
            vlevel,
            dly_time: [t, t * (1.0 + 0.5 * width)],
            dly_fb: sh.n(F_DLY_FB) * 0.88,
            dly_tone: 1.0 - (-std::f32::consts::TAU * hz(F_DLY_TONE) / sr).exp(),
            dly_ret: sh.n(F_DLY_RET),
            drv_gain: 1.0 + 12.0 * sh.n(F_DRV_AMT),
            drv_tone: 1.0 - (-std::f32::consts::TAU * hz(F_DRV_TONE) / sr).exp(),
            drv_ret: sh.n(F_DRV_RET),
            cmp_thr: hz(F_CMP_THR),
            cmp_ratio: hz(F_CMP_RATIO),
            cmp_sc: sh.n(F_CMP_SC),
            cmp_makeup: 10f32.powf(hz(F_CMP_MAKEUP) / 20.0),
            ceil: 10f32.powf(hz(F_LIM_CEIL) / 20.0),
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Pend {
    left: i32,
    voice: u8,
    vel: f32,
    on: bool,
}

#[derive(Default, Clone, Copy)]
struct Flags {
    out: [bool; N_OUT],
}

pub struct Wiring {
    pub modbus: Arc<ModBus>,
    pub src: [usize; N_OUT],
}

/// The audio side.
pub struct Proc {
    pub sh: Arc<Shared>,
    w: Wiring,
    notes: [NoteOut; 3],
    bass: [Bass; 2],
    drums: Drums,
    delay: Delay,
    drive: DriveBus,
    comp: Comp,
    lim: Limiter,
    live: Live,
    sr: f32,
    // transport
    epoch: u64,
    primed: bool,
    next_step: i64,
    was_running: bool,
    ended: bool,
    last_follow: bool,
    mode_seen: bool,
    // positions
    pos: [usize; 3],
    pat: [usize; 3],
    sec_idx: usize,
    sec_step: usize,
    sec_total: usize,
    in_song: bool,
    step_len: f32,
    // bass gates
    gate_left: [i64; 2],
    out_note: [Option<u8>; 2],
    pitch_cv: [f32; 2],
    pend: [Pend; 24],
    seen_bass: [u32; 2],
    seen_drum: [u32; NV],
    kick_env: f32,
    flags: Flags,
    holds: [u32; N_OUT],
    peaks: [f32; 3],
    out_peak: f32,
    block_acc: bool,
}

const GATE_HELD: i64 = i64::MAX;

impl Proc {
    pub fn new(sh: Arc<Shared>, w: Wiring, notes: [NoteOut; 3], sr: f32) -> Proc {
        let cap = (sr.max(48_000.0) * 10.0) as usize;
        let live = Live::read(&sh, 120.0, sr, cap);
        Proc {
            sh,
            w,
            notes,
            bass: [Bass::new(sr), Bass::new(sr)],
            drums: Drums::new(sr),
            delay: Delay::new(cap),
            drive: DriveBus::new(),
            comp: Comp::new(),
            lim: Limiter::new(),
            live,
            sr,
            epoch: u64::MAX,
            primed: false,
            next_step: 0,
            was_running: false,
            ended: false,
            last_follow: false,
            mode_seen: false,
            pos: [0; 3],
            pat: [0; 3],
            sec_idx: 0,
            sec_step: 0,
            sec_total: 0,
            in_song: false,
            step_len: sr * 60.0 / (120.0 * 4.0),
            gate_left: [0; 2],
            out_note: [None; 2],
            pitch_cv: [0.0; 2],
            pend: [Pend::default(); 24],
            seen_bass: [0; 2],
            seen_drum: [0; NV],
            kick_env: 0.0,
            flags: Flags::default(),
            holds: [0; N_OUT],
            peaks: [0.0; 3],
            out_peak: 0.0,
            block_acc: false,
        }
    }

    fn set_sr(&mut self, sr: f32) {
        self.sr = sr;
        self.bass[0].set_sr(sr);
        self.bass[1].set_sr(sr);
        self.drums.set_sr(sr);
    }

    /// Beat (quarter notes) at which global step `s` falls: odd sixteenths are delayed by the swing.
    fn step_beat(&self, s: i64) -> f64 {
        (s as f64 + if s.rem_euclid(2) == 1 { self.live.swing as f64 } else { 0.0 }) / 4.0
    }

    fn silence_parts(&mut self) {
        for b in 0..2 {
            self.bass[b].gate_off();
            self.gate_left[b] = 0;
            self.out_note[b] = None;
        }
        for n in self.notes.iter_mut() {
            n.all_off();
        }
        for p in self.pend.iter_mut() {
            p.on = false;
        }
    }

    /// Begins at the top: the song at its start section, or every part at step 0 of its selected pattern.
    fn begin(&mut self, beat: f64) {
        self.primed = true;
        self.ended = false;
        self.pos = [0; 3];
        self.sec_step = 0;
        self.sec_total = 0;
        let (n, mode) = (self.sh.song.len(), self.sh.is_song());
        self.in_song = mode && n > 0;
        if self.in_song {
            let at = (self.sh.start_sec.load(Relaxed) as usize).min(n - 1);
            self.enter_section(at);
        } else {
            for p in 0..3 {
                self.pat[p] = self.sh.cur_pat(p);
            }
            self.sh.sec.store(NONE, Relaxed);
        }
        // the first step at or after this beat
        let mut s = (beat * 4.0).floor() as i64 - 1;
        while self.step_beat(s) < beat - 1e-7 {
            s += 1;
        }
        self.next_step = s;
        for b in 0..2 {
            self.gate_left[b] = 0;
        }
    }

    fn enter_section(&mut self, i: usize) {
        let s = self.sh.song.get(i);
        self.sec_idx = i;
        self.sec_step = 0;
        self.sec_total = self.sh.song.section_steps(&self.sh.pats, i);
        for p in 0..3 {
            self.pat[p] = s.pats[p] as usize;
            self.pos[p] = 0;
        }
        self.sh.sec.store(i as u32, Relaxed);
        if s.tempo >= 40 {
            self.sh.clock.set_bpm((s.tempo as f32).clamp(40.0, 300.0));
        }
    }

    /// The section after the one playing, honouring the loop. None when the song is over.
    fn following_section(&self) -> Option<usize> {
        let n = self.sh.song.len();
        let song = &self.sh.song;
        if song.looping() {
            let (a, b) = song.loop_range();
            if self.sec_idx >= a && self.sec_idx >= b {
                return Some(a);
            }
        }
        let next = self.sec_idx + 1;
        (next < n).then_some(next)
    }

    fn drum_trigger(&mut self, v: usize, vel: f32) {
        let l = &self.live;
        if self.notes[2].internal() && l.audible[2] {
            self.drums.trigger(v, l.kit, vel, l.vtune[v], l.vdecay[v], l.vlevel[v], );
        }
    }

    fn on_step(&mut self) {
        let sh = Arc::clone(&self.sh);
        let sr = self.sr;
        let mut fl = Flags::default();
        fl.out[0] = true;
        if self.in_song {
            if self.sec_step >= self.sec_total {
                match self.following_section() {
                    Some(n) => self.enter_section(n),
                    None => {
                        // the song is over: stop the transport after this block
                        self.ended = true;
                        self.sh.clock.stop();
                        self.silence_parts();
                        return;
                    }
                }
            }
        } else {
            // pattern mode: a part takes its newly selected pattern when it comes round to step 0
            for p in 0..3 {
                if self.pos[p] >= sh.pats.len(p, self.pat[p]) {
                    self.pos[p] = 0;
                }
                if self.pos[p] == 0 {
                    self.pat[p] = sh.cur_pat(p);
                }
            }
        }
        for p in 0..3 {
            if self.pos[p] >= sh.pats.len(p, self.pat[p]) {
                self.pos[p] = 0;
            }
        }
        // bass parts
        for b in 0..2 {
            let (pat, pos) = (self.pat[b], self.pos[b]);
            let len = sh.pats.len(b, pat);
            let s = sh.pats.bass(b, pat, pos);
            let nx = sh.pats.bass(b, pat, (pos + 1) % len);
            let holds_on = nx.kind == Kind::Tie || (nx.kind == Kind::Note && nx.slide);
            let hold_len = if holds_on { GATE_HELD } else { (self.step_len * self.live.gate) as i64 };
            match s.kind {
                Kind::Note => {
                    let note = (s.note as i32 + sh.pats.xpose(b, pat)).clamp(0, 127) as u8;
                    let vel = if s.accent { 120 } else { 84 };
                    if self.live.audible[b] {
                        let legato = s.slide && self.out_note[b].is_some();
                        if legato {
                            self.notes[b].note_on(note, vel);
                            if let Some(old) = self.out_note[b].filter(|o| *o != note) {
                                self.notes[b].note_off(old);
                            }
                        } else {
                            if let Some(old) = self.out_note[b] {
                                self.notes[b].note_off(old);
                            }
                            self.notes[b].note_on(note, vel);
                        }
                        self.out_note[b] = Some(note);
                        if self.notes[b].internal() {
                            self.bass[b].note_on(note as f32, s.accent, s.slide);
                        }
                    }
                    self.gate_left[b] = hold_len;
                    self.pitch_cv[b] = (note as f32 - 60.0) / crate::modbus::VOCT_SEMITONES_PER_UNIT;
                    fl.out[2 + b] = true;
                    fl.out[1] |= s.accent;
                }
                Kind::Tie => {
                    if self.out_note[b].is_some() {
                        self.gate_left[b] = hold_len;
                    }
                }
                Kind::Rest => {
                    if self.gate_left[b] == GATE_HELD {
                        self.end_gate(b);
                    }
                }
            }
            self.pos[b] += 1;
            sh.step[b].store(pos as u32, Relaxed);
            sh.play_pat[b].store(pat as u32, Relaxed);
        }
        // drums
        {
            let (pat, pos) = (self.pat[2], self.pos[2]);
            let w = sh.pats.drums_word(pat, pos);
            if w != 0 {
                for v in 0..NV {
                    let h = hit_of(w, v);
                    if !h.on {
                        continue;
                    }
                    let vel = 0.75 + if h.accent { 0.45 * self.live.dacc + 0.05 } else { 0.0 };
                    if h.flam {
                        self.drum_trigger(v, vel * 0.5);
                        let at = (0.014 * sr) as i32;
                        if let Some(p) = self.pend.iter_mut().find(|p| !p.on) {
                            *p = Pend { left: at, voice: v as u8, vel, on: true };
                        }
                    } else {
                        self.drum_trigger(v, vel);
                    }
                    if self.live.audible[2] {
                        self.notes[2].trigger(DRUM_NOTE[v], if h.accent { 118 } else { 82 }, (0.06 * sr) as u32);
                    }
                    match v {
                        0 => fl.out[4] = true,
                        1 | 2 => fl.out[5] = true,
                        3 => fl.out[7] = true,
                        4 | 5 => fl.out[6] = true,
                        _ => {}
                    }
                    fl.out[1] |= h.accent && v < 2;
                }
            }
            self.pos[2] += 1;
            sh.step[2].store(pos as u32, Relaxed);
            sh.play_pat[2].store(pat as u32, Relaxed);
        }
        if self.in_song {
            self.sec_step += 1;
            let reps_len = (self.sec_total / sh.song.get(self.sec_idx).reps.max(1) as usize).max(1);
            sh.rep.store((self.sec_step.saturating_sub(1) / reps_len) as u32, Relaxed);
        }
        sh.fired.fetch_add(1, Relaxed);
        for i in 0..N_OUT {
            self.flags.out[i] |= fl.out[i];
        }
    }

    fn end_gate(&mut self, b: usize) {
        self.bass[b].gate_off();
        self.gate_left[b] = 0;
        if let Some(old) = self.out_note[b].take() {
            self.notes[b].note_off(old);
        }
    }

    /// One audio sample of everything.
    #[inline]
    fn sample(&mut self) -> (f32, f32) {
        let l = self.live;
        // flams waiting
        for i in 0..self.pend.len() {
            if self.pend[i].on {
                self.pend[i].left -= 1;
                if self.pend[i].left <= 0 {
                    let (v, vel) = (self.pend[i].voice as usize, self.pend[i].vel);
                    self.pend[i].on = false;
                    self.drum_trigger(v, vel);
                }
            }
        }
        for b in 0..2 {
            let g = self.gate_left[b];
            if g > 0 && g != GATE_HELD {
                self.gate_left[b] = g - 1;
                if g == 1 {
                    self.end_gate(b);
                }
            }
        }
        let b1 = self.bass[0].render(&l.bass[0]);
        let b2 = self.bass[1].render(&l.bass[1]);
        let (dl, dr, kick) = self.drums.render();
        let a = |p: usize| if l.audible[p] { l.strip[p][0] } else { 0.0 };
        let (m1, m2) = (b1 * a(0), b2 * a(1));
        let (dgain, kgain) = (a(2), a(2));
        let (d_l, d_r, k) = (dl * dgain, dr * dgain, kick * kgain);
        self.peaks[0] = self.peaks[0].max(m1.abs());
        self.peaks[1] = self.peaks[1].max(m2.abs());
        self.peaks[2] = self.peaks[2].max(d_l.abs().max(d_r.abs()));
        let (l1, r1) = (m1 * l.strip[0][1], m1 * l.strip[0][2]);
        let (l2, r2) = (m2 * l.strip[1][1], m2 * l.strip[1][2]);
        let dry_l = l1 + l2 + d_l;
        let dry_r = r1 + r2 + d_r;
        // aux buses
        let s1l = l1 * l.send1[0] + l2 * l.send1[1] + d_l * l.send1[2];
        let s1r = r1 * l.send1[0] + r2 * l.send1[1] + d_r * l.send1[2];
        let s2l = l1 * l.send2[0] + l2 * l.send2[1] + d_l * l.send2[2];
        let s2r = r1 * l.send2[0] + r2 * l.send2[1] + d_r * l.send2[2];
        let (el, er) = self.delay.process(s1l, s1r, l.dly_time, l.dly_fb, l.dly_tone);
        let (vl, vr) = if l.drv_ret > 0.001 || s2l != 0.0 || s2r != 0.0 { self.drive.process(s2l, s2r, l.drv_gain, l.drv_tone) } else { (0.0, 0.0) };
        let pre_l = dry_l + el * l.dly_ret + vl * l.drv_ret * 1.5;
        let pre_r = dry_r + er * l.dly_ret + vr * l.drv_ret * 1.5;
        // compressor: its own level, or the kick's, and with the kick as the key the kick itself is left alone
        let own = pre_l.abs().max(pre_r.abs());
        let att = tau_coef(0.003, self.sr);
        let rel = tau_coef(0.12, self.sr);
        self.kick_env = self.kick_env.max(k.abs());
        let (cl, cr) = if l.cmp_sc > 0.001 {
            let det = own * (1.0 - l.cmp_sc) + k.abs() * 3.0 * l.cmp_sc;
            let g = self.comp.gain(det, l.cmp_thr, l.cmp_ratio, att, rel);
            ((pre_l - k) * g + k, (pre_r - k) * g + k)
        } else {
            let g = self.comp.gain(own, l.cmp_thr, l.cmp_ratio, att, rel);
            (pre_l * g, pre_r * g)
        };
        let (ol, or) = self.lim.process(cl * l.cmp_makeup * l.master, cr * l.cmp_makeup * l.master, l.ceil, tau_coef(0.08, self.sr));
        self.out_peak = self.out_peak.max(ol.abs()).max(or.abs());
        (ol, or)
    }

    pub fn process(&mut self, buffer: &mut [f32], channels: usize, sr: f32) {
        let ch = channels.max(1);
        let frames = buffer.len() / ch;
        if frames == 0 {
            return;
        }
        if (sr - self.sr).abs() > 1.0 {
            self.set_sr(sr);
        }
        let sh = Arc::clone(&self.sh);
        let follow = sh.clock.follows();
        if follow != self.last_follow {
            self.last_follow = follow;
            self.primed = false;
            self.epoch = u64::MAX;
        }
        let snap = sh.clock.snap();
        let bpm = if snap.bpm.is_finite() { snap.bpm.clamp(30.0, 300.0) } else { 120.0 };
        sh.bpm.set(bpm);
        self.step_len = sr * 60.0 / (bpm * 4.0);
        let cap = self.delay.capacity();
        self.live = Live::read(&sh, bpm, sr, cap);
        // the screen's one-shot mailboxes
        if sh.flush.swap(0, Relaxed) != 0 {
            self.silence_parts();
            self.delay.clear();
            for b in self.bass.iter_mut() {
                b.kill();
            }
            self.drums.kill_all();
        }
        for b in 0..2 {
            let w = sh.aud_bass[b].load(Relaxed);
            if w != self.seen_bass[b] {
                self.seen_bass[b] = w;
                if w != 0 && self.live.audible[b] && self.notes[b].internal() {
                    self.bass[b].note_on((w & 127) as f32, w & 256 != 0, false);
                    self.gate_left[b] = (sr * 0.18) as i64;
                }
            }
        }
        for v in 0..NV {
            let w = sh.aud_drum[v].load(Relaxed);
            if w != self.seen_drum[v] {
                self.seen_drum[v] = w;
                if w != 0 {
                    let vel = 0.75 + if w & 1 != 0 { 0.45 * self.live.dacc + 0.05 } else { 0.0 };
                    self.drum_trigger(v, vel);
                }
            }
        }
        // transport
        let running = snap.running;
        if sh.is_song() != self.mode_seen {
            // switching between pattern and song mode restarts the sequencer's position at the next step
            self.mode_seen = sh.is_song();
            if self.primed {
                self.silence_parts();
                self.begin(snap.beat);
            }
        }
        if !running {
            if self.was_running {
                self.silence_parts();
                for s in sh.step.iter() {
                    s.store(NONE, Relaxed);
                }
            }
            self.primed = false;
        } else if !self.primed || snap.epoch != self.epoch {
            self.epoch = snap.epoch;
            if self.was_running {
                self.silence_parts();
            }
            self.begin(snap.beat);
        }
        self.was_running = running;
        let bps = bpm as f64 / 60.0 / sr as f64;
        let mut done = 0usize;
        let mut o = 0usize;
        self.flags = Flags::default();
        self.peaks = [0.0; 3];
        self.out_peak = 0.0;
        self.kick_env = 0.0;
        while done < frames {
            let mut until = frames;
            if running && self.primed && !self.ended {
                let dt = self.step_beat(self.next_step) - snap.beat;
                let f = (dt / bps - 1e-6).ceil();
                let f = if f < 0.0 { 0 } else { f as usize };
                until = f.min(frames);
            }
            while done < until {
                let (l, r) = self.sample();
                if ch == 1 {
                    buffer[o] = (l + r) * 0.5;
                } else {
                    buffer[o] = l;
                    buffer[o + 1] = r;
                    for e in 2..ch {
                        buffer[o + e] = 0.0;
                    }
                }
                o += ch;
                done += 1;
            }
            if done < frames && running && self.primed && !self.ended {
                self.on_step();
                self.next_step += 1;
            }
        }
        // fractional position inside the current step at the end of the block
        if running && self.primed {
            let beat_end = snap.beat + frames as f64 * bps;
            sh.phase.set(((beat_end * 4.0).fract()) as f32);
        }
        // telemetry and outputs
        for p in 0..3 {
            let old = sh.meter[p].get();
            sh.meter[p].set(if self.peaks[p] > old { self.peaks[p] } else { old * 0.88 });
        }
        sh.out_peak.set(self.out_peak);
        sh.gr_db.set(self.comp.gr_db);
        sh.kick.set(self.kick_env.min(1.0));
        let blocks_hold = ((0.012 * sr) / frames as f32).ceil().max(1.0) as u32;
        for i in 0..N_OUT {
            let val = if OUT_IS_GATE[i] {
                if self.flags.out[i] {
                    self.holds[i] = blocks_hold;
                }
                let gate_now = (i == 2 && self.gate_left[0] != 0) || (i == 3 && self.gate_left[1] != 0);
                let high = self.holds[i] > 0 || gate_now;
                self.holds[i] = self.holds[i].saturating_sub(1);
                if high { 1.0 } else { 0.0 }
            } else {
                self.pitch_cv[i - 8]
            };
            self.w.modbus.set_source(self.w.src[i], val);
        }
        for n in self.notes.iter_mut() {
            n.advance(frames as u32);
        }
        sh.clock.end_block(frames, sr);
    }
}
