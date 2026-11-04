//! The audio-thread half of Loom. It follows the shared clock (or a pulse
//! on the Clock input), counts 192 ticks to the quarter note, and on every
//! tick lets each of the 16 tracks play whatever its pattern holds there:
//! run mode and loop points, per-note chance and conditions, ratchets and
//! micro timing, then the track's effect chain, then the note bus and the
//! mod outputs. Nothing here locks, allocates or frees: patterns, settings
//! and effect slots are atomics (`Shared`), pending notes live in fixed
//! arrays, and the event log stays empty unless a test gives it room.

use super::fx::{self, Buf, Ev, FxCtx, Rng};
use super::model::*;
use super::shared::Shared;
use crate::clock::{Clock, Snap};
use crate::modbus::{jack, GateJack, ModBus, ModuleJacks};
use crate::note_bus::{NoteBus, NoteInboxRef, NoteOut, NoteView, NONE};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

pub const NAME: &str = "Loom";
pub const ID: &str = "loom";
const PEND: usize = 192;
/// A held live note lasts until released.
const LIVE_HOLD: i32 = 1 << 28;
/// Trig pulses last at least this long.
const TRIG_SECONDS: f32 = 0.015;

pub fn track_source(t: usize) -> String {
    format!("{NAME} T{}", t + 1)
}
pub fn out_name(t: usize, what: &str) -> String {
    format!("{NAME} T{}: {what}", t + 1)
}
pub const OUT_KINDS: [&str; 6] = ["V/Oct Out", "Gate", "Trig Out", "Vel", "Mod A", "Mod B"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LogEv {
    pub tick: i64,
    pub sample: usize,
    pub track: usize,
    pub on: bool,
    pub key: u8,
    pub vel: u8,
}

#[derive(Clone, Copy, Default)]
struct Pend {
    due: i64,
    on: bool,
    key: u8,
    vel: u8,
    len: i32,
    lock: u8,
    lockv: u8,
    src: u8,
}

struct Ts {
    out: NoteOut,
    origin: i64,
    cycle: i64,
    queued: i32,
    qat: i64,
    rand_step: i64,
    pend: [Pend; PEND],
    npend: usize,
    prev: [bool; CAP],
    gate: i32,
    last_key: u8,
    last_vel: u8,
    trig: f32,
    lock_until: [i64; 2],
    lock_val: [u8; 2],
    pos: i64,
    muted_seen: bool,
    jacks: ModuleJacks,
    mute_in: GateJack,
    pat_cv: crate::modbus::CvJack,
    last_pat: i32,
}

pub struct Mods {
    pub track: Vec<[Option<usize>; 6]>,
    pub step: Option<usize>,
    pub bar: Option<usize>,
    pub section: Option<usize>,
    pub drum: [Option<usize>; DRUM_VOICES],
    pub lfo: [Option<usize>; LFOS],
}

pub struct Wiring {
    pub sh: Arc<Shared>,
    pub clock: Arc<Clock>,
    pub modbus: Arc<ModBus>,
    pub mods: Mods,
    pub outs: Vec<NoteOut>,
    pub inbox: Option<Arc<NoteInboxRef>>,
    pub jacks: Vec<ModuleJacks>,
    pub pat_cv: Vec<crate::modbus::CvJack>,
    pub mutes: Vec<GateJack>,
    pub reset_in: GateJack,
    pub clock_in: GateJack,
    pub fill_in: GateJack,
    pub next_in: GateJack,
}

impl Wiring {
    /// Declares every port on the buses. Run once, off the audio thread.
    pub fn build(sh: Arc<Shared>, clock: Arc<Clock>, notes: Option<&Arc<NoteBus>>, modbus: &Arc<ModBus>) -> Wiring {
        let outs: Vec<NoteOut> = (0..TRACKS)
            .map(|t| match notes {
                Some(n) => {
                    n.declare_source(ID, &track_source(t));
                    n.register_source_routed(&track_source(t), NONE)
                }
                None => NoteOut::detached(),
            })
            .collect();
        let inbox = notes.and_then(|n| n.register_instrument(ID, NAME));
        let decl = |name: String| modbus.declare_source(ID, &name);
        let track = (0..TRACKS).map(|t| std::array::from_fn(|k| decl(out_name(t, OUT_KINDS[k])))).collect();
        let mods = Mods {
            track,
            step: decl(format!("{NAME}: Step Clock")),
            bar: decl(format!("{NAME}: Bar Clock")),
            section: decl(format!("{NAME}: Section Clock")),
            drum: std::array::from_fn(|v| decl(format!("{NAME}: Drum {} Trig", DRUM_NAMES[v]))),
            lfo: std::array::from_fn(|i| decl(format!("{NAME}: LFO {}", i + 1))),
        };
        let jacks = (0..TRACKS).map(|t| ModuleJacks::register(modbus, &track_source(t), jack::ALL)).collect();
        let mutes = (0..TRACKS).map(|t| GateJack::register(modbus, &out_name(t, "Mute"))).collect();
        let pat_cv = (0..TRACKS).map(|t| crate::modbus::CvJack::register(modbus, &out_name(t, "Pattern"))).collect();
        Wiring {
            sh,
            clock,
            modbus: Arc::clone(modbus),
            mods,
            outs,
            inbox,
            jacks,
            pat_cv,
            mutes,
            reset_in: GateJack::register(modbus, &format!("{NAME}: Reset")),
            clock_in: GateJack::register(modbus, &format!("{NAME}: Clock")),
            fill_in: GateJack::register(modbus, &format!("{NAME}: Fill")),
            next_in: GateJack::register(modbus, &format!("{NAME}: Next Section")),
        }
    }
}

pub struct Engine {
    sh: Arc<Shared>,
    modbus: Arc<ModBus>,
    mods: Mods,
    ts: Vec<Ts>,
    inbox: Option<Arc<NoteInboxRef>>,
    view_bus: NoteView,
    view_pad: NoteView,
    prev_bus: [u8; 128],
    prev_pad: [u8; 128],
    strikes_bus: [u8; 128],
    strikes_pad: [u8; 128],
    rec_on: [(i64, i64, u8); 128],
    reset_in: GateJack,
    clock_in: GateJack,
    fill_in: GateJack,
    next_in: GateJack,
    rng: Rng,
    epoch: u64,
    was_running: bool,
    next_tick: i64,
    play_start: i64,
    cur_tick: i64,
    idle_beat: f64,
    free_acc: f64,
    trsp: i32,
    song_i: usize,
    song_end: i64,
    song_started: bool,
    lfo_hold: [f32; LFOS],
    lfo_cycle: [i64; LFOS],
    madd: [[f32; 5]; TRACKS],
    // Pulse clock.
    since_edge: u64,
    ever_edge: bool,
    pulse_e: i64,
    pulse_period: f64,
    pulse_acc: f64,
    // Clock outputs (seconds left).
    step_pulse: f32,
    bar_pulse: f32,
    section_pulse: f32,
    drum_pulse: [f32; DRUM_VOICES],
    drum_track: i32,
    sr: f32,
    block_ev: Buf,
    pub clicks: [(u32, bool); 8],
    pub nclicks: usize,
    pub log: Vec<LogEv>,
}

impl Engine {
    pub fn new(w: Wiring) -> Engine {
        let Wiring { sh, modbus, mods, outs, inbox, jacks, pat_cv, mutes, reset_in, clock_in, fill_in, next_in, .. } = w;
        let ts = outs
            .into_iter()
            .zip(jacks)
            .zip(mutes)
            .zip(pat_cv)
            .map(|(((out, jacks), mute_in), pat_cv)| Ts {
                out,
                origin: 0,
                cycle: 0,
                queued: -1,
                qat: 0,
                rand_step: 0,
                pend: [Pend::default(); PEND],
                npend: 0,
                prev: [false; CAP],
                gate: 0,
                last_key: 60,
                last_vel: 0,
                trig: 0.0,
                lock_until: [0; 2],
                lock_val: [0; 2],
                pos: 0,
                muted_seen: false,
                jacks,
                mute_in,
                pat_cv,
                last_pat: -1,
            })
            .collect();
        let seed = sh.seed.load(Relaxed);
        Engine {
            sh,
            modbus,
            mods,
            ts,
            inbox,
            view_bus: NoteView::default(),
            view_pad: NoteView::default(),
            prev_bus: [0; 128],
            prev_pad: [0; 128],
            strikes_bus: [0; 128],
            strikes_pad: [0; 128],
            rec_on: [(-1, 0, 0); 128],
            reset_in,
            clock_in,
            fill_in,
            next_in,
            rng: Rng(seed),
            epoch: u64::MAX,
            was_running: false,
            next_tick: 0,
            play_start: 0,
            cur_tick: 0,
            idle_beat: 0.0,
            free_acc: 0.0,
            trsp: 0,
            song_i: 0,
            song_end: 0,
            song_started: false,
            lfo_hold: [0.0; LFOS],
            lfo_cycle: [-1; LFOS],
            madd: [[0.0; 5]; TRACKS],
            since_edge: u64::MAX / 2,
            ever_edge: false,
            pulse_e: STEP,
            pulse_period: 24_000.0,
            pulse_acc: 0.0,
            step_pulse: 0.0,
            bar_pulse: 0.0,
            section_pulse: 0.0,
            drum_pulse: [0.0; DRUM_VOICES],
            drum_track: -1,
            sr: 48_000.0,
            block_ev: Buf::new(),
            clicks: [(0, false); 8],
            nclicks: 0,
            log: Vec::new(),
        }
    }

    /// Tests: room for this many log entries (the only allocation, done before the run).
    pub fn enable_log(&mut self, n: usize) {
        self.log = Vec::with_capacity(n);
    }

    pub fn tick_now(&self) -> i64 {
        self.cur_tick
    }

    // ------------------------------------------------------------ the block

    pub fn block(&mut self, snap: &Snap, sr: f32, frames: usize) {
        self.sr = sr;
        self.nclicks = 0;
        let bps = snap.beats_per_sample(sr);
        let dt = frames as f32 / sr;
        self.since_edge = self.since_edge.saturating_add(frames as u64);
        let edge = self.clock_in.poll();
        if edge {
            let period = self.since_edge as f64;
            if self.ever_edge && period > 64.0 && period < sr as f64 * 4.0 {
                self.pulse_period = period;
            }
            self.since_edge = 0;
            self.ever_edge = true;
        }
        let ext = self.ever_edge && (self.since_edge as f32) < sr * 2.0;
        self.fill_in.poll();
        if self.reset_in.poll() || self.sh.reset_req.swap(false, Relaxed) {
            self.reset_positions();
        }
        let beat_now = if snap.running { snap.beat } else { self.idle_beat };
        self.compute_mods(beat_now, snap.bpm, dt);
        for p in [&mut self.step_pulse, &mut self.bar_pulse, &mut self.section_pulse] {
            *p = (*p - dt).max(0.0);
        }
        for p in &mut self.drum_pulse {
            *p = (*p - dt).max(0.0);
        }
        if self.next_in.poll() {
            self.sh.section_req.store(((self.sh.section_now.load(Relaxed) + 1).rem_euclid(SECTIONS as i32)).max(0), Relaxed);
        }
        if snap.running || ext {
            if !self.was_running || snap.epoch != self.epoch {
                self.restart(snap, ext);
            }
            self.was_running = true;
            self.epoch = snap.epoch;
            self.sh.playing.store(true, Relaxed);
            if ext {
                self.poll_live(self.next_tick);
                if edge {
                    while self.pulse_e < STEP {
                        self.pulse_e += 1;
                        let n = self.next_tick;
                        self.tick(n, 0);
                        self.next_tick += 1;
                    }
                    self.pulse_e = 1;
                    let n = self.next_tick;
                    self.tick(n, 0);
                    self.next_tick += 1;
                }
                self.pulse_acc += STEP as f64 / self.pulse_period.max(1.0) * frames as f64;
                let whole = self.pulse_acc.floor();
                self.pulse_acc -= whole;
                let mut left = whole as i64;
                while left > 0 && self.pulse_e < STEP {
                    left -= 1;
                    self.pulse_e += 1;
                    let n = self.next_tick;
                    self.tick(n, 0);
                    self.next_tick += 1;
                }
            } else {
                let end = (snap.beat + frames as f64 * bps) * PPQN as f64;
                self.poll_live(self.next_tick);
                while (self.next_tick as f64) < end {
                    let n = self.next_tick;
                    let at = ((n as f64 / PPQN as f64 - snap.beat) / bps.max(1e-12)).round();
                    self.tick(n, (at.max(0.0) as usize).min(frames.saturating_sub(1)));
                    self.next_tick += 1;
                }
            }
        } else {
            if self.was_running {
                self.halt();
            }
            self.was_running = false;
            self.sh.playing.store(false, Relaxed);
            self.idle_beat += frames as f64 * bps;
            self.free_acc += frames as f64 * bps * PPQN as f64;
            self.poll_live(self.next_tick);
            let whole = self.free_acc.floor();
            self.free_acc -= whole;
            for _ in 0..(whole as i64).min(64) {
                let n = self.next_tick;
                self.cur_tick = n;
                for t in 0..TRACKS {
                    self.fire_pending(t, n, 0);
                }
                self.next_tick += 1;
            }
        }
        self.publish(frames, sr);
    }

    fn restart(&mut self, snap: &Snap, ext: bool) {
        for t in 0..TRACKS {
            self.ts[t].out.all_off();
            self.ts[t].npend = 0;
            self.ts[t].gate = 0;
            self.ts[t].queued = -1;
            self.ts[t].prev = [false; CAP];
        }
        self.next_tick = if ext { 0 } else { (snap.beat * PPQN as f64 - 1e-6).ceil().max(0.0) as i64 };
        let ci = self.sh.count_in.swap(0, Relaxed).clamp(0, 16) as i64;
        self.play_start = self.next_tick + ci * PPQN;
        for t in 0..TRACKS {
            self.ts[t].origin = self.play_start;
            self.ts[t].cycle = 0;
        }
        self.pulse_e = STEP;
        self.pulse_acc = 0.0;
        self.song_started = false;
        self.trsp = 0;
        self.free_acc = 0.0;
        self.rec_on = [(-1, 0, 0); 128];
    }

    fn halt(&mut self) {
        self.song_started = false;
        for t in 0..TRACKS {
            self.ts[t].out.all_off();
            self.ts[t].npend = 0;
            self.ts[t].gate = 0;
        }
        self.rec_on = [(-1, 0, 0); 128];
    }

    fn reset_positions(&mut self) {
        let n = self.next_tick.max(self.play_start);
        for t in 0..TRACKS {
            self.ts[t].origin = n;
            self.ts[t].cycle = 0;
            self.ts[t].out.all_off();
            self.ts[t].npend = 0;
            self.ts[t].gate = 0;
            self.ts[t].prev = [false; CAP];
        }
        self.song_started = false;
    }

    // ------------------------------------------------------------- one tick

    fn tick(&mut self, n: i64, off: usize) {
        self.cur_tick = n;
        self.sh.tick.store(n, Relaxed);
        let rel = n - self.play_start;
        if n % PPQN == 0 {
            let counting = rel < 0;
            if counting || self.sh.metro.load(Relaxed) {
                let bar = (n / PPQN) % 4 == 0 || (counting && n == self.play_start - PPQN);
                if self.nclicks < self.clicks.len() {
                    self.clicks[self.nclicks] = (off as u32, bar);
                    self.nclicks += 1;
                }
            }
        }
        if rel >= 0 {
            if rel % STEP == 0 {
                self.step_pulse = TRIG_SECONDS;
                self.sh.step_total.fetch_add(1, Relaxed);
            }
            if rel % (4 * PPQN) == 0 {
                self.bar_pulse = TRIG_SECONDS;
                self.sh.bar_total.fetch_add(1, Relaxed);
            }
            self.song_tick(n);
            let s = self.sh.section_req.swap(-1, Relaxed);
            if s >= 0 {
                self.apply_section(s as usize, n, false);
            }
        }
        self.drum_track = (0..TRACKS).find(|t| self.sh.kind(*t) == Kind::Drum).map_or(-1, |t| t as i32);
        for t in 0..TRACKS {
            self.track_tick(t, n, off);
        }
    }

    fn song_tick(&mut self, n: i64) {
        let len = self.sh.song_len.load(Relaxed).max(0) as usize;
        if !self.sh.song_on.load(Relaxed) || len == 0 {
            self.song_started = false;
            return;
        }
        if !self.song_started {
            self.song_started = true;
            self.song_i = 0;
            self.start_song_step(n);
        } else if n >= self.song_end {
            self.song_i = (self.song_i + 1) % len;
            self.start_song_step(n);
        }
    }

    fn start_song_step(&mut self, n: i64) {
        let st = self.sh.song_step(self.song_i);
        self.song_end = n + st.bars.max(1) as i64 * 4 * PPQN;
        self.sh.song_pos.store(self.song_i as i32, Relaxed);
        self.apply_section(st.section as usize, n, true);
    }

    /// Queues the section's pattern on every track it names. `now` forces an
    /// immediate switch (the song does); otherwise the launch quantisation rules.
    fn apply_section(&mut self, s: usize, n: i64, now: bool) {
        let s = s.min(SECTIONS - 1);
        self.sh.section_now.store(s as i32, Relaxed);
        self.section_pulse = TRIG_SECONDS;
        let q = if now { 0 } else { self.sh.launch_q.load(Relaxed).clamp(0, Q_END as i32) as u8 };
        let at = self.boundary(q, n);
        for t in 0..TRACKS {
            let p = self.sh.section(s, t);
            if (p as usize) < PATS {
                self.ts[t].queued = p as i32;
                self.ts[t].qat = at;
                self.sh.tr[t].queued.store(p as i32, Relaxed);
            }
        }
    }

    /// First tick at or after `n` on the launch grid (-2 = the track's own pattern end).
    fn boundary(&self, q: u8, n: i64) -> i64 {
        if q >= Q_END {
            return -2;
        }
        let g = Q_TICKS[q as usize];
        if g == 0 {
            return n;
        }
        let rel = (n - self.play_start).max(0);
        self.play_start + (rel + g - 1) / g * g
    }

    fn cycle_len(&self, t: usize, pat: usize) -> i64 {
        let (ls, le) = self.loop_range(t, pat);
        let span = (le - ls) * STEP;
        match self.sh.mode(t) {
            RunMode::PingPong if span > 1 => 2 * span - 2,
            _ => span,
        }
        .max(1)
    }

    fn loop_range(&self, t: usize, pat: usize) -> (i64, i64) {
        let plen = self.sh.plen(t, pat);
        let ls = (self.sh.tr[t].ls.load(Relaxed) as i64).clamp(0, plen - 1);
        let mut le = self.sh.tr[t].le.load(Relaxed) as i64;
        if le <= 0 || le > plen {
            le = plen;
        }
        if le <= ls {
            le = ls + 1;
        }
        (ls, le)
    }

    fn track_tick(&mut self, t: usize, n: i64, off: usize) {
        let sh = Arc::clone(&self.sh);
        let r = sh.tr[t].req.swap(-1, Relaxed);
        if r >= 0 {
            let q = sh.launch_q.load(Relaxed).clamp(0, Q_END as i32) as u8;
            self.ts[t].queued = r.min(PATS as i32 - 1);
            self.ts[t].qat = self.boundary(q, n);
            sh.tr[t].queued.store(self.ts[t].queued, Relaxed);
        }
        // Per-track inputs.
        if n % 16 == 0 {
            self.ts[t].mute_in.poll();
        }
        if self.ts[t].jacks.poll_trig() {
            let cur = sh.tr[t].cur.load(Relaxed).clamp(0, PATS as i32 - 1) as usize;
            let next = (1..=PATS).map(|d| (cur + d) % PATS).find(|p| sh.plen(t, *p) != 16 || sh.phi(t, *p) > 0).unwrap_or((cur + 1) % PATS);
            self.ts[t].queued = next as i32;
            let q = sh.launch_q.load(Relaxed).clamp(0, Q_END as i32) as u8;
            self.ts[t].qat = self.boundary(q, n);
            sh.tr[t].queued.store(next as i32, Relaxed);
        }
        // The Pattern CV: a new value that names another pattern queues it, like a launch.
        match self.ts[t].pat_cv.read().filter(|v| v.is_finite()) {
            Some(v) => {
                let target = match sh.tr[t].patmap.load(Relaxed) {
                    1 => ((v * crate::modbus::VOCT_SEMITONES_PER_UNIT).round() as i32).rem_euclid(PATS as i32),
                    _ => ((v.clamp(0.0, 1.0) * PATS as f32) as i32).min(PATS as i32 - 1),
                };
                if target != self.ts[t].last_pat {
                    self.ts[t].last_pat = target;
                    let cur = sh.tr[t].cur.load(Relaxed);
                    if target != cur || self.ts[t].queued >= 0 {
                        let q = sh.launch_q.load(Relaxed).clamp(0, Q_END as i32) as u8;
                        self.ts[t].queued = target;
                        self.ts[t].qat = self.boundary(q, n);
                        sh.tr[t].queued.store(target, Relaxed);
                    }
                }
            }
            None => self.ts[t].last_pat = -1,
        }
        let muted = sh.tr[t].mute.load(Relaxed) || self.ts[t].mute_in.gate();
        if muted && !self.ts[t].muted_seen {
            self.ts[t].out.all_off();
            self.ts[t].npend = 0;
            self.ts[t].gate = 0;
        }
        self.ts[t].muted_seen = muted;
        if n < self.play_start {
            self.fire_pending(t, n, off);
            return;
        }
        let mut pat = sh.tr[t].cur.load(Relaxed).clamp(0, PATS as i32 - 1) as usize;
        if self.ts[t].queued >= 0 {
            let q = self.ts[t].queued as usize;
            let go = match self.ts[t].qat {
                -2 => {
                    let rel = n - self.ts[t].origin;
                    rel % self.cycle_len(t, pat) == 0
                }
                at => n >= at,
            };
            if go {
                pat = q;
                self.ts[t].queued = -1;
                self.ts[t].origin = n;
                self.ts[t].cycle = 0;
                self.ts[t].prev = [false; CAP];
                sh.tr[t].cur.store(q as i32, Relaxed);
                sh.tr[t].queued.store(-1, Relaxed);
            }
        }
        let (ls, le) = self.loop_range(t, pat);
        let span = (le - ls) * STEP;
        let rel = (n - self.ts[t].origin).max(0);
        let mode = sh.mode(t);
        let (pos, cyc) = match mode {
            RunMode::Forward => (ls * STEP + rel % span, span),
            RunMode::Reverse => (ls * STEP + span - 1 - rel % span, span),
            RunMode::PingPong => {
                if span <= 1 {
                    (ls * STEP, 1)
                } else {
                    let c = 2 * span - 2;
                    let r = rel % c;
                    (ls * STEP + if r < span { r } else { c - r }, c)
                }
            }
            RunMode::Random => {
                if rel % STEP == 0 {
                    self.ts[t].rand_step = ls + self.rng.below((le - ls) as u32) as i64;
                }
                (self.ts[t].rand_step * STEP + rel % STEP, span)
            }
        };
        let cycle = rel / cyc;
        self.ts[t].cycle = cycle;
        self.ts[t].pos = pos;
        sh.tr[t].pos.store((pos / STEP) as i32, Relaxed);
        sh.tr[t].loops.store(cycle as u32, Relaxed);
        // Gather what fires here.
        let plen_ticks = sh.plen(t, pat) * STEP;
        let kind = sh.kind(t);
        let hi = sh.phi(t, pat);
        let fill = sh.fill.load(Relaxed) || self.fill_in.gate();
        let (vel_add, chance_add) = (self.madd[t][2], self.madd[t][3]);
        let trsp_add = self.madd[t][4].round() as i32;
        let mut buf = std::mem::take(&mut self.block_ev);
        buf.clear();
        let mut leader_key: Option<i32> = None;
        for i in 0..hi {
            let Some(note) = sh.note(t, pat, i) else { continue };
            if note.eff_tick(plen_ticks) != pos {
                continue;
            }
            let ok = match cond_of(note.cond) {
                Cond::Always => true,
                Cond::Ratio(a, b) => cycle.rem_euclid(b as i64) + 1 == a as i64,
                Cond::Fill => fill,
                Cond::NotFill => !fill,
                Cond::First => cycle == 0,
                Cond::NotFirst => cycle > 0,
                Cond::Prev => self.ts[t].prev[i],
                Cond::NotPrev => !self.ts[t].prev[i],
            };
            let chance = (note.chance as f32 + chance_add).clamp(0.0, 100.0) as u32;
            let played = ok && self.rng.below(100) < chance;
            self.ts[t].prev[i] = played;
            if !played {
                continue;
            }
            if kind == Kind::Trsp {
                leader_key = Some(note.key as i32);
                continue;
            }
            let vel = (note.vel as f32 + vel_add).clamp(1.0, 127.0) as i32;
            let r = note.ratchet.clamp(1, 8) as i32;
            let len = note.len as i32;
            for h in 0..r {
                let v = match note.roll {
                    1 => vel * (h + 1) / r,
                    2 => vel * (r - h) / r,
                    _ => vel,
                };
                buf.push(Ev { off: h * len / r, key: note.key as i32, vel: v.max(1), len: if r > 1 { (len / r * 9 / 10).max(1) } else { len }, lock: note.lock, lockv: note.lockv, src: 255 });
            }
        }
        if let Some(k) = leader_key {
            self.trsp = k - 60;
        }
        if buf.n > 0 && !muted {
            self.emit(t, n, off, &mut buf, pos / STEP, true, trsp_add);
        } else {
            buf.clear();
        }
        self.block_ev = buf;
        self.fire_pending(t, n, off);
    }

    /// Chord expansion, transposition, the effect chain, then into the pending list.
    #[allow(clippy::too_many_arguments)]
    fn emit(&mut self, t: usize, n: i64, _off: usize, buf: &mut Buf, step: i64, sequenced: bool, trsp_add: i32) {
        let sh = Arc::clone(&self.sh);
        let kind = sh.kind(t);
        if kind == Kind::Chord {
            let ch = CHORDS[(sh.tr[t].chord.load(Relaxed).max(0) as usize).min(CHORDS.len() - 1)].1;
            let n0 = buf.n;
            for i in 0..n0 {
                let e = buf.ev[i];
                for iv in ch.iter().skip(1) {
                    let mut c = e;
                    c.key += iv;
                    c.src = if e.src == 255 { 255 } else { e.src };
                    if !buf.push(c) {
                        break;
                    }
                }
            }
        }
        if kind != Kind::Drum {
            let mut shift = sh.tr[t].transpose.load(Relaxed) + trsp_add;
            shift += (self.ts[t].jacks.semitones()).round() as i32;
            if sh.tr[t].follow.load(Relaxed) && sh.leader.load(Relaxed) >= 0 && sh.leader.load(Relaxed) as usize != t {
                shift += self.trsp;
            }
            if shift != 0 {
                for e in &mut buf.ev[..buf.n] {
                    e.key += shift;
                }
            }
        }
        let lvl = self.ts[t].jacks.level();
        if lvl < 0.999 {
            for e in &mut buf.ev[..buf.n] {
                e.vel = ((e.vel as f32 * lvl) as i32).max(1);
            }
        }
        let slots: [Slot; SLOTS] = std::array::from_fn(|s| sh.fx(t, s));
        let ctx = FxCtx { now: n, step, root: sh.root.load(Relaxed) as u8, scale: sh.scale.load(Relaxed) as u8 };
        fx::run_chain(&slots, buf, &ctx, &mut self.rng);
        let cut = kind == Kind::Mono || fx::cuts_previous(&slots);
        let _ = sequenced;
        for i in 0..buf.n {
            let mut e = buf.ev[i];
            if e.src == 255 && e.len > LIVE_HOLD / 2 {
                e.len = PPQN as i32;
            }
            let ts = &mut self.ts[t];
            if cut && i == 0 {
                // A new note on a mono track ends the old one first.
                for p in ts.pend[..ts.npend].iter_mut() {
                    if !p.on {
                        p.due = p.due.min(n);
                    }
                }
            }
            let item = Pend { due: n + e.off as i64, on: true, key: e.key as u8, vel: e.vel as u8, len: e.len, lock: e.lock, lockv: e.lockv, src: e.src };
            if ts.npend < PEND {
                ts.pend[ts.npend] = item;
                ts.npend += 1;
            } else {
                sh.dropped.fetch_add(1, Relaxed);
            }
        }
        buf.clear();
    }

    fn fire_pending(&mut self, t: usize, n: i64, off: usize) {
        let kind = self.sh.kind(t);
        let sounds = !matches!(kind, Kind::Cv | Kind::Trsp);
        let sr = self.sr;
        // Offs first, so an off and an on of one key on one tick re-strike.
        let mut i = 0;
        while i < self.ts[t].npend {
            let p = self.ts[t].pend[i];
            if !p.on && p.due <= n {
                let ts = &mut self.ts[t];
                if sounds {
                    ts.out.note_off(p.key);
                }
                ts.gate = (ts.gate - 1).max(0);
                ts.npend -= 1;
                ts.pend[i] = ts.pend[ts.npend];
                if self.log.len() < self.log.capacity() {
                    self.log.push(LogEv { tick: n, sample: off, track: t, on: false, key: p.key, vel: 0 });
                }
                continue;
            }
            i += 1;
        }
        let mut i = 0;
        while i < self.ts[t].npend {
            let p = self.ts[t].pend[i];
            if p.on && p.due <= n {
                let ts = &mut self.ts[t];
                ts.npend -= 1;
                ts.pend[i] = ts.pend[ts.npend];
                if sounds {
                    ts.out.note_on(p.key, p.vel);
                }
                ts.gate += 1;
                ts.last_key = p.key;
                ts.last_vel = p.vel;
                ts.trig = TRIG_SECONDS.max(0.0);
                if (1..=2).contains(&p.lock) {
                    ts.lock_until[p.lock as usize - 1] = p.due + p.len as i64;
                    ts.lock_val[p.lock as usize - 1] = p.lockv;
                }
                let len = p.len.max(1) as i64;
                if ts.npend < PEND {
                    ts.pend[ts.npend] = Pend { due: p.due + len, on: false, key: p.key, vel: 0, len: 0, lock: 0, lockv: 0, src: p.src };
                    ts.npend += 1;
                }
                self.sh.tr[t].hits.fetch_add(1, Relaxed);
                if kind == Kind::Drum && self.drum_track == t as i32 {
                    if let Some(v) = DRUM_KEYS.iter().position(|k| *k == p.key) {
                        self.drum_pulse[v] = TRIG_SECONDS;
                    }
                }
                if self.log.len() < self.log.capacity() {
                    self.log.push(LogEv { tick: n, sample: off, track: t, on: true, key: p.key, vel: p.vel });
                }
                let _ = sr;
                continue;
            }
            i += 1;
        }
    }

    // ------------------------------------------------------------ live input

    fn poll_live(&mut self, n: i64) {
        let mut ons: [(u8, u8); 16] = [(0, 0); 16];
        let mut offs: [u8; 16] = [0; 16];
        let (mut no, mut nf) = (0, 0);
        if let Some(inbox) = &self.inbox {
            inbox.poll(&mut self.view_bus);
        }
        self.sh.live.poll(&mut self.view_pad);
        for src in 0..2 {
            let (view, prev, strikes) = if src == 0 { (&self.view_bus, &mut self.prev_bus, &mut self.strikes_bus) } else { (&self.view_pad, &mut self.prev_pad, &mut self.strikes_pad) };
            for k in 0..128 {
                let (v, s) = (view.keys[k], view.strikes[k]);
                let restruck = s != strikes[k];
                if v != 0 && (prev[k] == 0 || restruck) && no < 16 {
                    ons[no] = (k as u8, v);
                    no += 1;
                }
                if v == 0 && prev[k] != 0 && nf < 16 {
                    offs[nf] = k as u8;
                    nf += 1;
                }
                prev[k] = v;
                strikes[k] = s;
            }
        }
        let lt = (self.sh.live_track.load(Relaxed).max(0) as usize).min(TRACKS - 1);
        for &k in &offs[..nf] {
            let np = self.ts[lt].npend;
            for p in self.ts[lt].pend[..np].iter_mut() {
                if !p.on && p.src == k {
                    p.due = p.due.min(n);
                }
            }
            self.finish_rec(lt, k, n);
        }
        for &(k, v) in &ons[..no] {
            self.sh.in_total.fetch_add(1, Relaxed);
            let mut b = Buf::new();
            b.push(Ev { off: 0, key: k as i32, vel: v as i32, len: LIVE_HOLD, lock: 0, lockv: 0, src: k });
            let step = self.ts[lt].pos / STEP;
            if !self.sh.tr[lt].mute.load(Relaxed) {
                self.emit(lt, n, 0, &mut b, step, false, 0);
            }
            if self.sh.rec_track.load(Relaxed) == lt as i32 && self.was_running && n >= self.play_start {
                self.rec_on[k as usize] = (self.ts[lt].pos, n, v);
            }
        }
    }

    fn finish_rec(&mut self, t: usize, key: u8, n: i64) {
        let (pos, start, vel) = self.rec_on[key as usize];
        if start < 0 {
            return;
        }
        self.rec_on[key as usize].0 = -1;
        self.rec_on[key as usize].1 = -1;
        let (pi, po) = (self.sh.punch_in.load(Relaxed) as i64, self.sh.punch_out.load(Relaxed) as i64);
        if po > pi && !(pi * STEP..po * STEP).contains(&pos) {
            return;
        }
        let len = (n - start).clamp(1, 65535) as u32;
        let note = Note::new(pos.clamp(0, 65535) as u32, len, key, vel);
        self.sh.push_rec(t, &note);
    }

    // ------------------------------------------------------------ modulation

    fn compute_mods(&mut self, beat: f64, _bpm: f32, _dt: f32) {
        let mut lv = [0.0f32; LFOS];
        for i in 0..LFOS {
            let l = self.sh.lfo(i);
            let cycles = beat / 4.0 * LFO_RATES[(l.rate as usize).min(7)] as f64;
            let ph = cycles.fract() as f32;
            let v = match l.shape {
                0 => (ph * std::f32::consts::TAU).sin(),
                1 => 1.0 - 4.0 * (ph - 0.5).abs(),
                2 => 2.0 * ph - 1.0,
                3 => {
                    if ph < 0.5 {
                        1.0
                    } else {
                        -1.0
                    }
                }
                _ => {
                    let c = cycles.floor() as i64;
                    if c != self.lfo_cycle[i] {
                        self.lfo_cycle[i] = c;
                        self.lfo_hold[i] = self.rng.below(2001) as f32 / 1000.0 - 1.0;
                    }
                    self.lfo_hold[i]
                }
            };
            lv[i] = v * l.depth as f32 / 127.0;
            self.sh.lfo_val[i].set(lv[i]);
        }
        self.madd = [[0.0; 5]; TRACKS];
        for r in 0..MATRIX {
            let m = self.sh.matrix(r);
            if (m.track as usize) < TRACKS && (m.lfo as usize) < LFOS && (m.dest as usize) < 5 {
                let v = lv[m.lfo as usize] * m.amount as f32 / 100.0;
                let scale = [127.0, 127.0, 40.0, 50.0, 12.0][m.dest as usize];
                self.madd[m.track as usize][m.dest as usize] += v * scale;
            }
        }
    }

    fn publish(&mut self, frames: usize, sr: f32) {
        let dt = frames as f32 / sr;
        let sh = &self.sh;
        let bus = &self.modbus;
        let n = self.cur_tick;
        for t in 0..TRACKS {
            let ts = &mut self.ts[t];
            let pat = sh.tr[t].cur.load(Relaxed).clamp(0, PATS as i32 - 1) as usize;
            let mut lane = |l: usize, base: i32, madd: f32| -> f32 {
                let step = (ts.pos / STEP) as usize;
                let a = sh.auto(t, pat, l, step);
                let mut v = base as f32;
                if a != NONE8 {
                    v = a as f32;
                    let nx = sh.auto(t, pat, l, step + 1);
                    if nx != NONE8 && sh.plen(t, pat) > step as i64 + 1 {
                        let frac = (ts.pos % STEP) as f32 / STEP as f32;
                        v += (nx as f32 - v) * frac;
                    }
                }
                if n < ts.lock_until[l] {
                    v = ts.lock_val[l] as f32;
                }
                ((v + madd) / 127.0).clamp(-1.0, 1.0)
            };
            let ma = lane(0, sh.tr[t].mod_a.load(Relaxed), self.madd[t][0]);
            let mb = lane(1, sh.tr[t].mod_b.load(Relaxed), self.madd[t][1]);
            let vals = [(ts.last_key as f32 - 60.0) / 60.0, if ts.gate > 0 { 1.0 } else { 0.0 }, if ts.trig > 0.0 { 1.0 } else { 0.0 }, ts.last_vel as f32 / 127.0, ma, mb];
            for (k, v) in vals.iter().enumerate() {
                if let Some(i) = self.mods.track[t][k] {
                    bus.set_source(i, *v);
                }
            }
            ts.trig = (ts.trig - dt).max(0.0);
            sh.tr[t].level.set(if ts.gate > 0 { ts.last_vel as f32 / 127.0 } else { sh.tr[t].level.get() * 0.8 });
        }
        let on = |p: f32| if p > 0.0 { 1.0 } else { 0.0 };
        for (idx, v) in [(self.mods.step, on(self.step_pulse)), (self.mods.bar, on(self.bar_pulse)), (self.mods.section, on(self.section_pulse))] {
            if let Some(i) = idx {
                bus.set_source(i, v);
            }
        }
        for v in 0..DRUM_VOICES {
            if let Some(i) = self.mods.drum[v] {
                bus.set_source(i, on(self.drum_pulse[v]));
            }
        }
        for i in 0..LFOS {
            if let Some(s) = self.mods.lfo[i] {
                bus.set_source(s, sh.lfo_val[i].get());
            }
        }
    }
}
