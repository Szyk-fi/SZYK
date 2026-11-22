//! Encore's engine, on the audio thread: the bar clock, the history of what is played, the catch, the four lanes'
//! loops, their voices (or the instrument a lane plays through the note bus, and that instrument's sound coming back
//! from the audio bus), and the mix: a tone filter, level and pan per lane, the duck under the kick, the echo and
//! reverb sends and the limiter.
//!
//! Nothing here allocates or locks: every buffer is made in `Engine::new`, the settings and commands are atomics.
//!
//! **Time.** The engine counts beats from the moment it is built and never stops counting, so there are always bar
//! lines to cut on, playing or not. While the transport runs the count is locked to it (`offset`); while it is
//! stopped the count runs free at the transport's tempo. PLAY from a stop moves the count to the next bar line and
//! starts every loop from its top there. With the transport stopped, the first note after a bar or more of silence
//! becomes a downbeat (the count jumps to the next bar line), so a take started from nothing is cut where it began.
//!
//! **Events.** Ticks (96 to a beat) are handled at the start of every block of at most 64 frames, so a loop's note
//! is at most 1.3 ms late at 48 kHz. Live notes arrive from the screen thread once per audio callback.

use super::catch::{self, Spec};
use super::fx::{Click, Echo, Flux, Limiter, Reverb};
use super::modes::{remembers_loop, Head, H_FREE, H_REPEAT, H_REVERSE, H_SCRUB, H_STOP, M_AIR, M_FLUX};
use super::model::*;
use super::shared::*;
use super::voices::{Kit, Poly};
use crate::apps::voice_kit::{Coef, Tpt};
use crate::clock::Snap;
use crate::modbus::{CableOut, ModBus};
use crate::note_bus::NoteOut;
use std::sync::atomic::Ordering::Relaxed;

pub const MAXB: usize = 64;
/// Keeps (and clears) that can be undone.
pub const UNDO: usize = 8;
/// Loop notes one lane can hold down at once.
const ACTIVE: usize = 24;
/// The most ticks a scrubbed loop moves in one tick (24 times the tempo), and how long a scrubbed note is held.
pub const SCRUB_MAX: i64 = 24;
pub const SCRUB_LEN: i64 = 18;
/// How far the pitch of a stopped reel falls, in semitones.
pub const FALL_SEMIS: f32 = 24.0;

/// A note the loop holds down: how many ticks it has left, and where the history has it (if it is remembered).
#[derive(Clone, Copy)]
struct Held {
    note: u8,
    left: i32,
    slot: u16,
    on: i64,
}
const NO_HELD: Held = Held { note: 0, left: 0, slot: u16::MAX, on: 0 };

pub fn tick_of(beat: f64) -> i64 {
    (beat * TPB as f64).floor() as i64
}

/// The bar line at or after `beat`.
pub fn ceil_bar(beat: f64) -> f64 {
    ((beat - 1e-9) / 4.0).ceil().max(0.0) * 4.0
}

struct Lane {
    lp: Loop,
    /// A bar line the loop's start sits on, in ticks.
    anchor: i64,
    active: [Held; ACTIVE],
    nactive: usize,
    /// The loop position's gesture (`Head`): its kind and number as last seen, the tick it began on, where the
    /// position is now (ticks from the loop's start), and how far a stop's pitch fall has got (0..1).
    head_seen: u32,
    head_kind: u8,
    head_t0: i64,
    head_pos: i64,
    fall: f32,
    live_prev: [u8; 128],
    live_slot: [u16; 128],
    live_on: [i64; 128],
    kit: Kit,
    synth: Poly,
    internal: bool,
    voice: i32,
    hits: bool,
    filt: Tpt,
    tone: f32,
    space: f32,
    echo: f32,
    level: f32,
    cable: CableOut,
    flux: Flux,
    fxy: [f32; 2],
    buf: [f32; MAXB],
    peak: f32,
}

impl Lane {
    fn new(sr: f32) -> Lane {
        Lane {
            lp: Loop::EMPTY,
            anchor: 0,
            active: [NO_HELD; ACTIVE],
            nactive: 0,
            head_seen: 0,
            head_kind: H_FREE,
            head_t0: 0,
            head_pos: 0,
            fall: 0.0,
            live_prev: [0; 128],
            live_slot: [u16::MAX; 128],
            live_on: [0; 128],
            kit: Kit::new(sr),
            synth: Poly::new(sr),
            internal: true,
            voice: 0,
            hits: false,
            filt: Tpt::default(),
            tone: 1.0,
            space: 0.0,
            echo: 0.0,
            level: 0.0,
            cable: CableOut::default(),
            flux: Flux::new(),
            fxy: [0.5; 2],
            buf: [0.0; MAXB],
            peak: 0.0,
        }
    }
}

pub struct Engine {
    sr: f32,
    /// Beats since the engine was built.
    pub beat: f64,
    offset: f64,
    was_running: bool,
    epoch: u64,
    tick_done: i64,
    ctl_done: i64,
    lanes: [Lane; LANES],
    undo: Box<[(u8, i64, Loop)]>,
    undo_n: usize,
    scratch: Loop,
    seen_keep: u32,
    seen_undo: u32,
    seen_clear: u32,
    seen_load: u32,
    seen_panic: u32,
    /// A keep waiting for its bar line: lane, bars, request number.
    pending: Option<(usize, u8, u32)>,
    last_live: i64,
    live_count: usize,
    duck_raw: f32,
    duck_s: f32,
    echo: Echo,
    reverb: Reverb,
    limiter: Limiter,
    click: Click,
    /// FLUX on the band's output, left and right.
    band_flux: [Flux; 2],
}

impl Engine {
    pub fn new(sr: f32) -> Box<Engine> {
        Box::new(Engine {
            sr,
            beat: 0.0,
            offset: 0.0,
            was_running: false,
            epoch: 0,
            tick_done: -1,
            ctl_done: -1,
            lanes: std::array::from_fn(|_| Lane::new(sr)),
            undo: vec![(0u8, 0i64, Loop::EMPTY); UNDO].into_boxed_slice(),
            undo_n: 0,
            scratch: Loop::EMPTY,
            seen_keep: 0,
            seen_undo: 0,
            seen_clear: 0,
            seen_load: 0,
            seen_panic: 0,
            pending: None,
            last_live: i64::MIN / 4,
            live_count: 0,
            duck_raw: 0.0,
            duck_s: 0.0,
            echo: Echo::new(),
            reverb: Reverb::new(),
            limiter: Limiter::new(),
            click: Click::new(),
            band_flux: [Flux::new(), Flux::new()],
        })
    }

    pub fn set_rate(&mut self, sr: f32) {
        if (sr - self.sr).abs() > 0.5 {
            self.sr = sr;
            for l in self.lanes.iter_mut() {
                l.kit.set_rate(sr);
                l.synth.set_rate(sr);
            }
        }
    }

    /// The loop a lane is playing (tests and the offline checks).
    pub fn lane_loop(&self, lane: usize) -> &Loop {
        &self.lanes[lane.min(LANES - 1)].lp
    }
    pub fn now(&self) -> i64 {
        tick_of(self.beat)
    }
    /// The pitch bend of a lane's own synth voice as it is applied now, in semitones (tests).
    pub fn own_bend(&self, lane: usize) -> f32 {
        self.lanes[lane.min(LANES - 1)].synth.bend
    }

    fn note_on(&mut self, l: usize, note: u8, vel: u8, outs: &mut [NoteOut; LANES]) {
        let lane = &mut self.lanes[l];
        if lane.internal {
            if lane.voice == 0 {
                lane.kit.trigger(hit_of(note), vel);
            } else {
                lane.synth.note_on(note, vel);
            }
        } else {
            outs[l].note_on(note, vel.clamp(1, 127));
        }
        // the kick of a HITS lane pulls the ducked lanes down
        if lane.hits && note == KICK_NOTE {
            self.duck_raw = 1.0;
        }
    }

    fn note_off(&mut self, l: usize, note: u8, outs: &mut [NoteOut; LANES]) {
        let lane = &mut self.lanes[l];
        if lane.internal {
            if lane.voice != 0 {
                lane.synth.note_off(note);
            }
        } else {
            outs[l].note_off(note);
        }
    }

    fn release_loop_notes(&mut self, sh: &Shared, l: usize, outs: &mut [NoteOut; LANES]) {
        let now = self.now();
        for i in 0..self.lanes[l].nactive {
            let h = self.lanes[l].active[i];
            self.note_off(l, h.note, outs);
            sh.hist.close(h.slot as usize, h.on, h.note, now);
        }
        self.lanes[l].nactive = 0;
    }

    /// Starts the loop notes of lane `l` that the position `pos` (ticks from the loop's start) meets: going forward
    /// the ones that start there, going backward the ones that end there. `cap` > 0 shortens them to that many
    /// ticks. `remember`: the history is told, as if they were played (CHOP, REEL).
    fn fire(&mut self, sh: &Shared, l: usize, pos: i64, forward: bool, cap: i64, remember: bool, tick: i64, outs: &mut [NoteOut; LANES]) {
        let ticks = self.lanes[l].lp.ticks().max(1);
        let moved = self.lanes[l].head_kind != H_FREE;
        for i in 0..self.lanes[l].lp.n as usize {
            let nt = self.lanes[l].lp.notes[i];
            let meets = if forward { nt.at as i64 == pos } else { (nt.at as i64 + nt.len as i64).rem_euclid(ticks) == pos };
            if !meets {
                continue;
            }
            if moved {
                // a note still down from the last pass comes up first, so it is struck again
                if let Some(k) = (0..self.lanes[l].nactive).find(|k| self.lanes[l].active[*k].note == nt.note) {
                    let h = self.lanes[l].active[k];
                    self.note_off(l, h.note, outs);
                    sh.hist.close(h.slot as usize, h.on, h.note, tick);
                    let last = self.lanes[l].nactive - 1;
                    self.lanes[l].active[k] = self.lanes[l].active[last];
                    self.lanes[l].nactive = last;
                }
            }
            if self.lanes[l].nactive < ACTIVE {
                self.note_on(l, nt.note, nt.vel, outs);
                let len = if cap > 0 { (nt.len as i64).min(cap) } else { nt.len as i64 }.max(1);
                let slot = if remember { sh.hist.push(tick, nt.note, nt.vel, l as u8) as u16 } else { u16::MAX };
                let k = self.lanes[l].nactive;
                self.lanes[l].active[k] = Held { note: nt.note, left: len as i32, slot, on: tick };
                self.lanes[l].nactive += 1;
            }
        }
    }

    fn push_undo(&mut self, l: usize) {
        if self.undo_n == UNDO {
            self.undo.rotate_left(1);
            self.undo_n -= 1;
        }
        self.undo[self.undo_n] = (l as u8, self.lanes[l].anchor, self.lanes[l].lp);
        self.undo_n += 1;
    }

    fn do_catch(&mut self, sh: &Shared, l: usize, bars: u8, seq: u32, end: i64, now: i64, outs: &mut [NoteOut; LANES]) {
        let t = &sh.t;
        let hits = t.get(lp(l, L_PADS)) == 1;
        let key = (!hits && t.get(P_SNAP) == 1).then(|| (t.get(P_ROOT), t.get(P_SCALE) as usize));
        let spec = Spec { lane: l as u8, bars, end, now, pull: t.get(P_PULL) as f32 / 100.0, grid: GRIDS[t.get(P_GRID).clamp(0, 4) as usize].1, key };
        let res = catch::catch(&sh.hist, &spec, &mut self.scratch);
        sh.out.waiting.store(0, Relaxed);
        sh.out.keep_end.store(end, Relaxed);
        if res.notes == 0 && res.points == 0 {
            sh.out.keep_result.store(seq << 16, Relaxed);
            return;
        }
        let mut full = res.full;
        // (a lane in CHOP or REEL has its loop in the take already: laying the loop under it would double it)
        if t.get(P_MODE) == 1 && !(remembers_loop(t.get(lp(l, L_MODE))) && !sh.touchless.load(Relaxed)) {
            full |= catch::layer(&mut self.scratch, &self.lanes[l].lp);
        }
        if full {
            sh.out.full.fetch_add(1, Relaxed);
        }
        self.push_undo(l);
        self.release_loop_notes(sh, l, outs);
        self.lanes[l].lp = self.scratch;
        self.lanes[l].anchor = end;
        sh.loops[l].store(&self.scratch);
        sh.mute[l].store(false, Relaxed);
        sh.out.undo_depth.store(self.undo_n as u32, Relaxed);
        sh.out.keep_result.store(seq << 16 | 1 << 15 | (self.scratch.n as u32), Relaxed);
    }

    fn commands(&mut self, sh: &Shared, now: i64, outs: &mut [NoteOut; LANES]) {
        let panic = sh.panic.load(Relaxed);
        if panic != self.seen_panic {
            self.seen_panic = panic;
            for l in 0..LANES {
                self.lanes[l].nactive = 0;
                self.lanes[l].kit.kill();
                self.lanes[l].synth.kill();
                self.lanes[l].filt.clear();
                outs[l].all_off();
            }
            self.echo.clear();
            self.reverb.clear();
            self.duck_raw = 0.0;
        }
        let load = sh.load_rev.load(Relaxed);
        if load != self.seen_load {
            self.seen_load = load;
            for l in 0..LANES {
                self.release_loop_notes(sh, l, outs);
                self.lanes[l].lp = sh.loops[l].load();
            }
            self.undo_n = 0;
            sh.out.undo_depth.store(0, Relaxed);
        }
        let clear = sh.clear.load(Relaxed);
        if clear != self.seen_clear {
            self.seen_clear = clear;
            let l = (clear & 3) as usize;
            if !self.lanes[l].lp.is_empty() {
                self.push_undo(l);
                self.release_loop_notes(sh, l, outs);
                self.lanes[l].lp = Loop::EMPTY;
                sh.loops[l].store(&Loop::EMPTY);
                sh.out.undo_depth.store(self.undo_n as u32, Relaxed);
            }
        }
        let undo = sh.undo.load(Relaxed);
        if undo != self.seen_undo {
            self.seen_undo = undo;
            if self.undo_n > 0 {
                self.undo_n -= 1;
                let (l, anchor, lp) = self.undo[self.undo_n];
                let l = l as usize % LANES;
                self.release_loop_notes(sh, l, outs);
                self.lanes[l].lp = lp;
                self.lanes[l].anchor = anchor;
                sh.loops[l].store(&lp);
                sh.out.undo_depth.store(self.undo_n as u32, Relaxed);
            }
        }
        let keep = sh.keep.load(Relaxed);
        if keep != self.seen_keep {
            self.seen_keep = keep;
            let (seq, l, bars) = (keep >> 16, ((keep >> 8) & 3) as usize, (keep & 0xFF) as u8);
            if KEEP_BARS.contains(&bars) {
                let phase = now.rem_euclid(BAR_TICKS);
                if phase >= BAR_TICKS - TPB {
                    // asked in the last beat of the bar: the player means the bar line that is coming
                    self.pending = Some((l, bars, seq));
                    sh.out.waiting.store(bars as u32, Relaxed);
                    sh.out.keep_end.store(now - phase + BAR_TICKS, Relaxed);
                } else {
                    self.pending = None;
                    self.do_catch(sh, l, bars, seq, now - phase, now, outs);
                }
            }
        }
    }

    fn live_keys(&mut self, sh: &Shared, running: bool, outs: &mut [NoteOut; LANES]) {
        for l in 0..LANES {
            for n in 0..128usize {
                let v = sh.keys[l][n].load(Relaxed);
                let prev = self.lanes[l].live_prev[n];
                if v > 0 && prev == 0 {
                    // a first note out of silence, with nothing playing, is a downbeat
                    // (not when a play mode is playing from the count itself: a drawn bar must not restart its bar)
                    if !running && self.live_count == 0 && self.pending.is_none() && self.now() - self.last_live >= BAR_TICKS && !sh.clocked.load(Relaxed) {
                        self.beat = ceil_bar(self.beat);
                        self.tick_done = self.now() - 1;
                    }
                    let now = self.now();
                    self.live_count += 1;
                    self.last_live = now;
                    self.lanes[l].live_slot[n] = sh.hist.push(now, n as u8, v, l as u8) as u16;
                    self.lanes[l].live_on[n] = now;
                    self.note_on(l, n as u8, v, outs);
                } else if v == 0 && prev > 0 {
                    let now = self.now();
                    sh.hist.close(self.lanes[l].live_slot[n] as usize, self.lanes[l].live_on[n], n as u8, now);
                    self.live_count = self.live_count.saturating_sub(1);
                    self.last_live = now;
                    self.note_off(l, n as u8, outs);
                }
                self.lanes[l].live_prev[n] = v;
            }
        }
    }

    fn do_tick(&mut self, sh: &Shared, tick: i64, running: bool, outs: &mut [NoteOut; LANES]) {
        if let Some((l, bars, seq)) = self.pending {
            if tick.rem_euclid(BAR_TICKS) == 0 {
                self.pending = None;
                self.do_catch(sh, l, bars, seq, tick, tick, outs);
            }
        }
        if sh.t.get(P_CLICK) == 1 && tick.rem_euclid(TPB) == 0 {
            self.click.strike(tick.rem_euclid(BAR_TICKS) == 0);
        }
        if !running {
            return;
        }
        for l in 0..LANES {
            let empty = self.lanes[l].lp.is_empty();
            let muted = sh.mute[l].load(Relaxed);
            // what the play mode asks of the loop's position (nothing, on an empty or a muted lane)
            let (kind, seq, a, b) = Head::unpack(sh.head[l].load(Relaxed));
            let (kind, seq) = if empty || muted || kind > H_REVERSE { (H_FREE, 0) } else { (kind, seq) };
            let key = kind as u32 | seq << 8;
            if key != self.lanes[l].head_seen {
                self.lanes[l].head_seen = key;
                // a new gesture: what the loop holds comes up, except into a stop, where it stays down and falls
                if kind != H_STOP {
                    self.release_loop_notes(sh, l, outs);
                }
                self.lanes[l].head_kind = kind;
                self.lanes[l].head_t0 = tick;
            }
            // notes that have run their length come up first, so a note may end on the tick it starts again
            // (a stopped loop's notes do not run: they are let go when the fall is over)
            let mut i = 0;
            while kind != H_STOP && i < self.lanes[l].nactive {
                self.lanes[l].active[i].left -= 1;
                if self.lanes[l].active[i].left <= 0 {
                    let h = self.lanes[l].active[i];
                    self.note_off(l, h.note, outs);
                    sh.hist.close(h.slot as usize, h.on, h.note, tick);
                    let last = self.lanes[l].nactive - 1;
                    self.lanes[l].active[i] = self.lanes[l].active[last];
                    self.lanes[l].nactive = last;
                } else {
                    i += 1;
                }
            }
            if empty {
                continue;
            }
            if muted {
                if self.lanes[l].nactive > 0 {
                    self.release_loop_notes(sh, l, outs);
                }
                continue;
            }
            let ticks = self.lanes[l].lp.ticks();
            let local = (tick - self.lanes[l].anchor).rem_euclid(ticks);
            let remember = remembers_loop(sh.t.get(lp(l, L_MODE))) && !sh.touchless.load(Relaxed);
            self.lanes[l].head_pos = self.lanes[l].head_pos.rem_euclid(ticks);
            match kind {
                H_REPEAT => {
                    // the same `len` ticks from `a`, again and again from the tick the gesture began on
                    let len = b.clamp(6, ticks);
                    let k = (tick - self.lanes[l].head_t0).rem_euclid(len);
                    if k == 0 && tick != self.lanes[l].head_t0 {
                        self.release_loop_notes(sh, l, outs);
                    }
                    let p = (a + k).rem_euclid(ticks);
                    self.lanes[l].head_pos = p;
                    self.fire(sh, l, p, true, len - k, remember, tick, outs);
                }
                H_STOP => {
                    if self.lanes[l].fall >= 1.0 && self.lanes[l].nactive > 0 {
                        self.release_loop_notes(sh, l, outs);
                    }
                }
                H_SCRUB => {
                    // toward where the hand has put it, the shorter way round, playing every tick it passes
                    let mut d = (a.rem_euclid(ticks) - self.lanes[l].head_pos).rem_euclid(ticks);
                    if d > ticks / 2 {
                        d -= ticks;
                    }
                    let n = d.clamp(-SCRUB_MAX, SCRUB_MAX);
                    for _ in 0..n.abs() {
                        let p = (self.lanes[l].head_pos + n.signum()).rem_euclid(ticks);
                        self.lanes[l].head_pos = p;
                        self.fire(sh, l, p, true, SCRUB_LEN, remember, tick, outs);
                    }
                }
                H_REVERSE => {
                    let p = (self.lanes[l].head_pos - 1).rem_euclid(ticks);
                    self.lanes[l].head_pos = p;
                    self.fire(sh, l, p, false, 0, remember, tick, outs);
                }
                _ => {
                    self.lanes[l].head_pos = local;
                    self.fire(sh, l, local, true, 0, remember, tick, outs);
                }
            }
        }
    }

    /// Renders `l.len()` frames. `ext[lane]` is the sound of the instrument that lane plays or listens to (this
    /// callback's block of its AudioBus source), or empty.
    pub fn run(&mut self, sh: &Shared, snap: &Snap, outs: &mut [NoteOut; LANES], modbus: Option<&ModBus>, ext: [&[f32]; LANES], l: &mut [f32], r: &mut [f32]) {
        let frames = l.len().min(r.len());
        let sr = self.sr.max(1000.0);
        let t = &sh.t;
        let running = snap.running;
        if running && (!self.was_running || snap.epoch != self.epoch) {
            if !sh.keep_start.swap(false, Relaxed) {
                // PLAY: every loop from its top, on the next bar line of the count
                self.beat = ceil_bar(self.beat);
                let top = tick_of(self.beat);
                for i in 0..LANES {
                    self.release_loop_notes(sh, i, outs);
                    self.lanes[i].anchor = top;
                }
            }
            self.offset = self.beat - snap.beat;
            self.epoch = snap.epoch;
            self.tick_done = tick_of(self.beat) - 1;
        }
        if !running && self.was_running {
            for i in 0..LANES {
                self.release_loop_notes(sh, i, outs);
            }
        }
        self.was_running = running;
        if running {
            self.beat = snap.beat + self.offset;
        }
        let bps = snap.bpm.clamp(20.0, 400.0) as f64 / 60.0 / sr as f64;

        // the lanes' voices and routes
        for i in 0..LANES {
            let internal = outs[i].internal();
            let voice = t.get(lp(i, L_VOICE));
            let lane = &mut self.lanes[i];
            if internal != lane.internal || voice != lane.voice {
                lane.synth.all_off();
            }
            lane.internal = internal;
            lane.voice = voice;
            lane.hits = t.get(lp(i, L_PADS)) == 1;
            lane.synth.timbre = (voice - 1).clamp(0, 3) as usize;
            lane.synth.legato = sh.glide[i].get().clamp(0.0, 2.0);
            outs[i].advance(frames as u32);
        }
        self.commands(sh, self.now(), outs);
        self.live_keys(sh, running, outs);

        // the hands go into the history, one point every `CTL_TICKS`
        let hl = sh.hand_lane.load(Relaxed);
        let hand: [Option<f32>; HANDS] = std::array::from_fn(|h| (hl >= 0 && sh.hand_on[h].load(Relaxed)).then(|| sh.hand[h].get().clamp(0.0, 1.0)));
        let idx = self.now().div_euclid(CTL_TICKS);
        if idx > self.ctl_done {
            let pts: [u8; HANDS] = std::array::from_fn(|h| hand[h].map_or(CTL_NONE, |v| (v * 254.0).round() as u8));
            let tag = if hl >= 0 { hl as u8 } else { 255 };
            let from = (self.ctl_done + 1).max(idx - HCTL as i64 + 1);
            for i in from..=idx {
                // a jump of the count (a downbeat, PLAY) leaves a gap: nothing was played in it
                let gap = idx - i > 3;
                sh.hist.write_ctl(i, if gap { 255 } else { tag }, if gap { [CTL_NONE; HANDS] } else { pts });
            }
            self.ctl_done = idx;
        }

        let master = (t.get(P_MASTER) as f32 / 100.0).powi(2) * 1.4;
        let ceiling = 10f32.powf(t.get(P_CEIL) as f32 / 20.0);
        let rev_lvl = t.get(P_REVLVL) as f32 / 100.0;
        let echo_lvl = t.get(P_ECHOLVL) as f32 / 100.0;
        let echo_fb = t.get(P_ECHOFB) as f32 / 100.0;
        let echo_delay = ECHO_TIMES[t.get(P_ECHOTIME).clamp(0, 3) as usize].1 * 60.0 / snap.bpm.clamp(20.0, 400.0) * sr;
        self.echo.prepare(sr);
        self.reverb.prepare(t.get(P_REVSIZE) as f32 / 100.0, sr);
        self.limiter.prepare(sr);
        let duck_rel = (-1.0 / (t.get(P_DUCKREL).max(10) as f32 * 0.001 * sr)).exp();
        let duck_att = 1.0 - (-1.0 / (0.003 * sr)).exp();
        let bend = sh.bend.get().clamp(-1.0, 1.0) * 2.0;
        let throw = sh.throw.get().clamp(0.0, 1.0);
        let pair = t.get(P_FLUX).clamp(0, 3) as usize;
        let fall_secs = (t.get(P_FALL) as f32 / 1000.0).clamp(0.05, 2.0);
        let beat_samples = 60.0 / snap.bpm.clamp(20.0, 400.0) * sr;
        let band_on = sh.band_flux.load(Relaxed);
        for f in self.band_flux.iter_mut() {
            f.prepare(band_on, pair, sh.band_xy[0].get(), sh.band_xy[1].get(), sr, beat_samples);
        }
        let mut limit_min = 1.0f32;
        let mut peak = 0.0f32;

        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(MAXB);
            if running {
                self.beat = snap.beat_at(done, sr) + self.offset;
            }
            let now = self.now();
            if now - self.tick_done > 2 * TPB {
                self.tick_done = now - 1;
            }
            let mut tk = self.tick_done + 1;
            while tk <= now {
                self.do_tick(sh, tk, running, outs);
                tk += 1;
            }
            self.tick_done = now;

            let mut denv = [0.0f32; MAXB];
            for d in denv.iter_mut().take(n) {
                self.duck_raw *= duck_rel;
                self.duck_s += (self.duck_raw - self.duck_s) * duck_att;
                *d = self.duck_s;
            }
            let (mut ml, mut mr, mut rin, mut ein) = ([0.0f32; MAXB], [0.0f32; MAXB], [0.0f32; MAXB], [0.0f32; MAXB]);
            let slew = 1.0 - (-(n as f32) / (0.02 * sr)).exp();
            for i in 0..LANES {
                let lane = &mut self.lanes[i];
                let muted = sh.mute[i].load(Relaxed);
                // the two controls: a hand over the sensor, else the loop's kept line, else at rest
                let mut val: [Option<f32>; HANDS] = [None; HANDS];
                for h in 0..HANDS {
                    if hl == i as i32 && hand[h].is_some() {
                        val[h] = hand[h];
                    } else if running && !muted && !lane.lp.is_empty() {
                        let local = (now - lane.anchor).rem_euclid(lane.lp.ticks());
                        let c = lane.lp.ctl[h][((local / CTL_TICKS) as usize).min(CTLN - 1)];
                        if c != CTL_NONE {
                            val[h] = Some(c as f32 / 254.0);
                        }
                    }
                    sh.out.ctl[i][h].set(val[h].unwrap_or(-1.0));
                }
                let mut tone = t.get(lp(i, L_TONE)) as f32 / 100.0;
                let mut space = t.get(lp(i, L_SPACE)) as f32 / 100.0;
                let mut echo = t.get(lp(i, L_ECHO)) as f32 / 100.0;
                let mut level = t.get(lp(i, L_LEVEL)) as f32 / 100.0;
                let mut app: Option<f32> = None;
                let mut wants_app = false;
                // a lane in FLUX mode: its two controls are the effect pad's X and Y, live or kept
                let mode = t.get(lp(i, L_MODE));
                let flux_mode = mode == M_FLUX;
                let air_mode = mode == M_AIR;
                if flux_mode {
                    for h in 0..HANDS {
                        if let Some(v) = val[h] {
                            lane.fxy[h] = v;
                        }
                    }
                }
                lane.flux.prepare(flux_mode && (val[0].is_some() || val[1].is_some()), pair, lane.fxy[0], lane.fxy[1], sr, beat_samples);
                for h in 0..if flux_mode { 0 } else { HANDS } {
                    if air_mode {
                        // a lane in AIR: the right hand is the loudness (live or kept); the left is the pitch, in notes
                        if let (1, Some(v)) = (h, val[h]) {
                            level *= v;
                        }
                        continue;
                    }
                    let target = t.get(lp(i, if h == 0 { L_HANDL } else { L_HANDR }));
                    wants_app |= target == T_APP;
                    let Some(v) = val[h] else { continue };
                    match target {
                        T_TONE => tone = v,
                        T_SPACE => space = v,
                        T_ECHO => echo = v,
                        T_LEVEL => level *= v,
                        _ => app = Some(app.map_or(v, |a: f32| a.max(v))),
                    }
                }
                // a reel stopped by hand: the pitch of the lane's own voice falls, and comes back in 20 ms
                if running && lane.head_kind == H_STOP {
                    lane.fall = (lane.fall + n as f32 / (fall_secs * sr)).min(1.0);
                } else {
                    lane.fall = (lane.fall - n as f32 / (0.02 * sr)).max(0.0);
                }
                let mode_bend = sh.lane_bend[i].get().clamp(-2.0, 2.0) - FALL_SEMIS * lane.fall * lane.fall;
                if hl == i as i32 {
                    echo = (echo + throw).min(1.0);
                    lane.synth.bend = bend + mode_bend;
                } else {
                    lane.synth.bend = mode_bend;
                }
                if let Some(mb) = modbus {
                    let target = sh.appin[i].load(Relaxed);
                    if wants_app && target > 0 {
                        lane.cable.write(mb, target, app.unwrap_or(0.0));
                    } else {
                        lane.cable.release();
                    }
                }
                lane.tone += (tone - lane.tone) * slew;
                lane.space += (space - lane.space) * slew;
                lane.echo += (echo - lane.echo) * slew;
                lane.level += (level - lane.level) * slew;

                lane.buf[..n].fill(0.0);
                lane.kit.render(&mut lane.buf[..n]);
                lane.synth.render(&mut lane.buf[..n]);
                let x = ext[i];
                for k in 0..n {
                    if let Some(s) = x.get(done + k) {
                        lane.buf[k] += *s;
                    }
                }
                let coef = Coef::new((80.0 * 2f32.powf(lane.tone.clamp(0.0, 1.0) * 7.9)).min(sr * 0.45), 0.707, sr);
                let duck = t.get(lp(i, L_DUCK)) as f32 / 100.0;
                let pan = (t.get(lp(i, L_PAN)) as f32 / 50.0).clamp(-1.0, 1.0);
                let ang = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
                let (gl, gr) = (ang.cos() * std::f32::consts::SQRT_2, ang.sin() * std::f32::consts::SQRT_2);
                let g = lane.level * lane.level * 1.25;
                let mut pk = lane.peak * 0.97;
                for k in 0..n {
                    let mut s = lane.filt.run(lane.buf[k], &coef).0 * g * (1.0 - duck * denv[k]);
                    if flux_mode || !lane.flux.idle() {
                        s = lane.flux.run(s);
                    }
                    pk = pk.max(s.abs());
                    ml[k] += s * gl;
                    mr[k] += s * gr;
                    rin[k] += s * lane.space;
                    ein[k] += s * lane.echo;
                }
                lane.peak = if pk.is_finite() { pk } else { 0.0 };
                if !lane.peak.is_finite() || lane.peak > 1e6 {
                    lane.filt.clear();
                }
            }
            for k in 0..n {
                let (el, er) = self.echo.run(ein[k], echo_delay, echo_fb);
                let (rl, rr) = self.reverb.run(rin[k]);
                let c = self.click.run(sr);
                let mut a = self.band_flux[0].run((ml[k] + el * echo_lvl + rl * rev_lvl * 0.5 + c) * master);
                let mut b = self.band_flux[1].run((mr[k] + er * echo_lvl + rr * rev_lvl * 0.5 + c) * master);
                let g = self.limiter.run(&mut a, &mut b, ceiling);
                limit_min = limit_min.min(g);
                peak = peak.max(a.abs()).max(b.abs());
                l[done + k] = a;
                r[done + k] = b;
            }
            if !running {
                self.beat += n as f64 * bps;
            }
            done += n;
        }
        if running {
            self.beat = snap.beat_at(frames, sr) + self.offset;
        }

        let now = self.now();
        sh.out.tick.store(now, Relaxed);
        sh.out.running.store(running, Relaxed);
        for i in 0..LANES {
            let lane = &self.lanes[i];
            // where the loop is: its own time, or where a play mode has put it
            let pos = if !running || lane.lp.is_empty() {
                -1.0
            } else if lane.head_kind == H_FREE {
                (now - lane.anchor).rem_euclid(lane.lp.ticks()) as f32 / lane.lp.ticks() as f32
            } else {
                lane.head_pos.rem_euclid(lane.lp.ticks()) as f32 / lane.lp.ticks() as f32
            };
            sh.out.pos[i].set(pos);
            sh.out.level[i].set(lane.peak);
        }
        sh.out.limit.set(limit_min);
        sh.out.duck.set(self.duck_s);
        sh.out.peak.set(peak);
    }
}
