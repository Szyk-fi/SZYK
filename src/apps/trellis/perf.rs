//! The audio-thread half of the playing: gestures in, timed notes out.
//!
//! The UI thread turns keys into chords (`chords.rs`) and sends `Cmd`s. This module, running on the audio
//! thread one sample frame at a time, decides *when* each note sounds:
//! - **Pad**: the whole chord at once.
//! - **Strum / Strum 2 oct / Slop**: the notes low to high (or high to low, or alternating) a few milliseconds
//!   apart; Slop scatters them at random. Two octaves doubles the chord an octave up first.
//! - **Arp / Arp 2 oct / Pattern / Harp**: the ARP app's own engine (`apps::arp::engine`), fed the chord, so
//!   the orders, the swing, the gate and the tempo-lock to the shared transport are the same code, not a copy.
//! - **Loop**: records the gestures (not audio) in beats, so the loop follows the tempo, with a count-in,
//!   layers, undo and quantise.
//! - **Bass**: its own notes under the chord, on its own voices, whatever the chord is doing.
//!
//! Notes go to three streams that mirror three MIDI channels: 0 chords, 1 performance (strum, arp...), 2 bass.
//! Each stream has its own note-bus route: its own voices, or any instrument app.
//!
//! Nothing here allocates or locks after construction: the loop and the strum queue are fixed-size, the chord
//! stack is an array.
use super::dsp::{Blk, Fx, Snd, Synth};
use crate::apps::arp::engine::{Cfg, Engine, Kind, Lanes, NoteSet, Out, RStep, ORDERS, ORDER_CHORD};
use crate::clock::{Clock, Snap};
use crate::note_bus::{NoteCv, NoteOut};
use std::sync::Arc;

pub const MODE_NAMES: [&str; 8] = ["Pad", "Strum", "Strum 2 oct", "Slop", "Arp", "Arp 2 oct", "Pattern", "Harp"];
pub const MODE_PAD: usize = 0;
pub const MODE_STRUM: usize = 1;
pub const MODE_STRUM2: usize = 2;
pub const MODE_SLOP: usize = 3;
pub const MODE_ARP: usize = 4;
pub const MODE_ARP2: usize = 5;
pub const MODE_PATTERN: usize = 6;
pub const MODE_HARP: usize = 7;
pub const DIR_NAMES: [&str; 3] = ["Up", "Down", "Alternate"];
pub const RATE_NAMES: [&str; 8] = ["1/2", "1/4", "1/4T", "1/8", "1/8T", "1/16", "1/16T", "1/32"];
pub const QUANT_NAMES: [&str; 7] = ["None", "1/4", "1/8", "1/12", "1/16", "1/24", "1/32"];
/// Grid divisions per beat for each quantise setting (0 = off).
pub const QUANT_DIV: [u32; 7] = [0, 1, 2, 3, 4, 6, 8];
pub const SYNC_NAMES: [&str; 6] = ["Free", "1 bar", "2 bars", "4 bars", "8 bars", "16 bars"];
pub const SYNC_BARS: [u32; 6] = [0, 1, 2, 4, 8, 16];
pub const PATTERN_NAMES: [&str; 8] = ["Four", "Off-beat", "Push", "Gallop", "Stabs", "Sync", "Steady", "Roll"];
/// '.' rest, 'x' hit, 'X' accent, 's' short stab, 'r' ratchet.
const PATTERNS: [&str; 8] = ["x...x...x...x...", "..x...x...x...x.", "X..x..x.X..x..x.", "X.xxX.xxX.xxX.xx", "X..s..s.X..s.s..", "x.x..x.x..x.x..x", "xxxxxxxxxxxxxxxx", "X.rr.X.rX.rr.X.r"];
pub const PPQ: f64 = 960.0;
const LOOP_CAP: usize = 4096;
const STACK: usize = 16;
const PENDING: usize = 64;

/// A gesture from the UI thread.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    On { id: u16, notes: [u8; 8], n: u8, bass: [u8; 2], nb: u8, vel: u8, single: bool },
    /// More notes for a chord that is already held (extensions added after the key).
    Add { id: u16, notes: [u8; 8], n: u8 },
    Off { id: u16 },
    Loop(LoopCmd),
    Panic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopCmd {
    Record,
    Stop,
    Play,
    Pause,
    Overdub,
    Undo,
    Clear,
}

impl Cmd {
    pub fn on(id: u16, notes: &[u8], bass: &[u8], vel: u8, single: bool) -> Cmd {
        let mut n8 = [0u8; 8];
        let mut b2 = [0u8; 2];
        let n = notes.len().min(8);
        n8[..n].copy_from_slice(&notes[..n]);
        let nb = bass.len().min(2);
        b2[..nb].copy_from_slice(&bass[..nb]);
        Cmd::On { id, notes: n8, n: n as u8, bass: b2, nb: nb as u8, vel, single }
    }
    pub fn add(id: u16, notes: &[u8]) -> Cmd {
        let mut n8 = [0u8; 8];
        let n = notes.len().min(8);
        n8[..n].copy_from_slice(&notes[..n]);
        Cmd::Add { id, notes: n8, n: n as u8 }
    }
}

/// What the audio thread reads from the controls once per block.
#[derive(Clone, Copy, Debug)]
pub struct PerfCfg {
    pub mode: usize,
    pub amt: f32,
    pub arp_rate: usize,
    pub arp_gate: f32,
    pub swing: f32,
    pub dir: usize,
    pub bpm: f32,
    pub follow: bool,
    pub quant: usize,
    pub sync: usize,
    pub metro: bool,
    pub bass_on: bool,
}

impl Default for PerfCfg {
    fn default() -> Self {
        PerfCfg { mode: 0, amt: 0.3, arp_rate: 5, arp_gate: 0.5, swing: 0.0, dir: 0, bpm: 110.0, follow: false, quant: 0, sync: 0, metro: false, bass_on: true }
    }
}

/// The strum gap in milliseconds for a performance-dial value: 4 ms to 120 ms, exponential.
pub fn strum_ms(amt: f32) -> f32 {
    4.0 * 30f32.powf(amt.clamp(0.0, 1.0))
}

/// The ARP order the performance dial picks in the arpeggio modes.
pub fn arp_order(amt: f32) -> usize {
    ((amt.clamp(0.0, 1.0) * 12.99) as usize).min(ORDERS.len() - 1)
}

pub fn pattern_index(amt: f32) -> usize {
    ((amt.clamp(0.0, 1.0) * 7.99) as usize).min(7)
}

/// What the performance dial reads as in a mode.
pub fn amt_text(mode: usize, amt: f32) -> String {
    match mode {
        MODE_STRUM | MODE_STRUM2 => format!("{:.0} ms", strum_ms(amt)),
        MODE_SLOP => format!("{:.0}% scatter", amt * 100.0),
        MODE_ARP | MODE_ARP2 => ORDERS[arp_order(amt)].to_string(),
        MODE_PATTERN => PATTERN_NAMES[pattern_index(amt)].to_string(),
        MODE_HARP => RATE_NAMES[5 + harp_rate_step(amt)].to_string(),
        _ => "-".into(),
    }
}

fn harp_rate_step(amt: f32) -> usize {
    ((amt.clamp(0.0, 1.0) * 2.99) as usize).min(2)
}

fn lanes_for(pattern: usize) -> Lanes {
    let mut l = Lanes::init();
    l.rlen = 16;
    l.plen = 1;
    for (i, c) in PATTERNS[pattern % 8].chars().enumerate() {
        let mut s = RStep::default();
        match c {
            '.' => s.kind = Kind::Rest,
            'X' => s.vel = 120,
            'x' => s.vel = 96,
            's' => {
                s.vel = 100;
                s.gate = 25;
            }
            'r' => {
                s.vel = 88;
                s.ratchet = 2;
            }
            _ => {}
        }
        l.r[i] = s;
    }
    l
}

#[derive(Clone, Copy)]
struct Held {
    id: u16,
    notes: [u8; 8],
    n: u8,
    bass: [u8; 2],
    nb: u8,
    vel: u8,
    single: bool,
}

#[derive(Clone, Copy)]
struct Pending {
    due: u64,
    id: u16,
    stream: u8,
    note: u8,
    vel: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LState {
    Empty,
    /// Free sync: waiting for the first note.
    Armed,
    CountIn,
    Rec,
    Play,
    Dub,
    Paused,
}

impl LState {
    pub fn index(self) -> u8 {
        self as u8
    }
    pub fn from_index(i: u8) -> LState {
        [LState::Empty, LState::Armed, LState::CountIn, LState::Rec, LState::Play, LState::Dub, LState::Paused][(i as usize).min(6)]
    }
    pub fn label(self) -> &'static str {
        ["EMPTY", "ARMED", "COUNT-IN", "REC", "PLAY", "OVERDUB", "PAUSED"][self as usize]
    }
}

#[derive(Clone, Copy)]
struct LoopEv {
    pos: u32,
    layer: u8,
    cmd: Cmd,
}

struct Looper {
    state: LState,
    evs: Vec<LoopEv>,
    /// Length in ticks (PPQ per beat); 0 while a Free loop is still being recorded.
    len: f64,
    pos: f64,
    idx: usize,
    layers: u8,
    count_in: f64,
    /// Ids that are down in the recording right now (so the end of the loop can let them go).
    rec_held: [u16; 16],
    n_rec_held: usize,
    /// Replay ids currently sounding.
    play_held: [u16; 16],
    n_play_held: usize,
    next_click: f64,
}

impl Looper {
    fn new() -> Looper {
        Looper { state: LState::Empty, evs: Vec::with_capacity(LOOP_CAP), len: 0.0, pos: 0.0, idx: 0, layers: 0, count_in: 0.0, rec_held: [0; 16], n_rec_held: 0, play_held: [0; 16], n_play_held: 0, next_click: 0.0 }
    }
}

/// The loop's replay id for a recorded id, so a replay never collides with a key being held now.
fn replay_id(id: u16, layer: u8) -> u16 {
    0x4000 | ((layer as u16 & 7) << 11) | (id & 0x7FF)
}

pub struct Core {
    pub synth: Synth,
    pub fx: Fx,
    outs: [NoteOut; 3],
    cv: Option<NoteCv>,
    clock: Arc<Clock>,
    cfg: PerfCfg,
    sr: f32,
    now: u64,
    rng: u32,
    stack: [Held; STACK],
    n_stack: usize,
    /// How many times each note is sounding on each stream (poly voices or external).
    snd: [[u8; 128]; 3],
    pending: [Pending; PENDING],
    n_pending: usize,
    eng: Engine,
    eng_set: NoteSet,
    eng_on: bool,
    cur_mode: usize,
    cur_pattern: usize,
    alt: bool,
    lp: Looper,
    metro_acc: f64,
    metro_beat: u32,
    pub status: Status,
}

/// What the UI wants to know, copied out once a block.
#[derive(Clone, Copy, Default, Debug)]
pub struct Status {
    pub loop_state: u8,
    pub loop_progress: f32,
    pub loop_layers: u8,
    pub loop_events: u32,
    pub beat: u32,
    pub sounding: u32,
    pub dropped: u32,
}

impl Core {
    pub fn new(outs: [NoteOut; 3], cv: Option<NoteCv>, clock: Arc<Clock>) -> Core {
        let blank = Held { id: 0, notes: [0; 8], n: 0, bass: [0; 2], nb: 0, vel: 100, single: false };
        Core {
            synth: Synth::new(),
            fx: Fx::new(),
            outs,
            cv,
            clock,
            cfg: PerfCfg::default(),
            sr: 48_000.0,
            now: 0,
            rng: 0x2545_F491,
            stack: [blank; STACK],
            n_stack: 0,
            snd: [[0; 128]; 3],
            pending: [Pending { due: 0, id: 0, stream: 0, note: 0, vel: 0 }; PENDING],
            n_pending: 0,
            eng: Engine::new(0x51ED),
            eng_set: NoteSet::empty(),
            eng_on: false,
            cur_mode: 0,
            cur_pattern: usize::MAX,
            alt: false,
            lp: Looper::new(),
            metro_acc: 0.0,
            metro_beat: 0,
            status: Status::default(),
        }
    }

    pub fn loop_state(&self) -> LState {
        self.lp.state
    }

    /// Whether any note is sounding or waiting (the app stays awake while it is).
    pub fn busy(&self) -> bool {
        self.n_stack > 0 || self.n_pending > 0 || self.snd.iter().any(|s| s.iter().any(|&c| c > 0)) || self.lp.state == LState::Play || self.lp.state == LState::Dub
    }

    fn rnd(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng >> 8) as f32 / (1u32 << 24) as f32
    }

    // ----------------------------------------------------------------- notes out

    fn on(&mut self, stream: u8, note: u8, vel: u8) {
        let s = stream as usize;
        let n = note.min(127) as usize;
        self.snd[s][n] = self.snd[s][n].saturating_add(1);
        if self.outs[s].internal() {
            self.synth.note_on(stream, note, vel);
            self.outs[s].mirror_on(note, vel);
        } else {
            self.outs[s].note_on(note, vel);
        }
    }

    fn off(&mut self, stream: u8, note: u8) {
        let s = stream as usize;
        let n = note.min(127) as usize;
        if self.snd[s][n] == 0 {
            return;
        }
        self.snd[s][n] -= 1;
        self.synth.note_off(stream, note);
        self.outs[s].note_off(note);
    }

    fn release_stream(&mut self, stream: u8) {
        for n in 0..128u8 {
            while self.snd[stream as usize][n as usize] > 0 {
                self.off(stream, n);
            }
        }
    }

    fn all_off(&mut self) {
        self.n_pending = 0;
        self.n_stack = 0;
        for s in 0..3 {
            self.release_stream(s);
        }
        self.synth.all_off();
        self.set_arp(&[], 0);
        self.release_loop_held();
    }

    // ----------------------------------------------------------------- chords

    fn stream_for(&self, h: &Held) -> u8 {
        if h.single || self.cfg.mode == MODE_PAD {
            0
        } else {
            1
        }
    }

    fn arp_mode(mode: usize) -> bool {
        matches!(mode, MODE_ARP | MODE_ARP2 | MODE_PATTERN | MODE_HARP)
    }

    fn set_arp(&mut self, notes: &[u8], vel: u8) {
        let mut set = NoteSet::empty();
        for (k, &n) in notes.iter().enumerate().take(16) {
            set.notes[k] = n;
            set.vel[k] = vel.max(1);
            set.n += 1;
        }
        set.gen = self.eng_set.gen.wrapping_add(1);
        self.eng_set = set;
        self.eng.set = set;
    }

    fn start(&mut self, h: Held, only_new: Option<&[u8]>) {
        let mode = self.cfg.mode;
        // Fixed arrays, not Vecs: this runs on the audio thread (rt_audit).
        let mut note_buf = [0u8; 16];
        let src: &[u8] = match only_new {
            Some(n) => n,
            None => &h.notes[..h.n as usize],
        };
        let nn = src.len().min(16);
        note_buf[..nn].copy_from_slice(&src[..nn]);
        let notes = &note_buf[..nn];
        if self.cfg.bass_on && only_new.is_none() {
            for k in 0..h.nb as usize {
                self.on(2, h.bass[k], h.vel);
            }
        }
        if h.single || mode == MODE_PAD {
            for &n in notes {
                self.on(0, n, h.vel);
            }
            if only_new.is_none() && Self::arp_mode(mode) {
                self.set_arp(&[], 0);
            }
            return;
        }
        match mode {
            MODE_STRUM | MODE_STRUM2 | MODE_SLOP => {
                let mut list_buf = [0u8; 32];
                let mut len = nn;
                list_buf[..nn].copy_from_slice(notes);
                if mode == MODE_STRUM2 {
                    for k in 0..nn {
                        list_buf[nn + k] = notes[k].saturating_add(12).min(127);
                    }
                    len = nn * 2;
                    list_buf[..len].sort_unstable();
                    // dedup in place
                    let mut w = 0;
                    for r in 0..len {
                        if w == 0 || list_buf[w - 1] != list_buf[r] {
                            list_buf[w] = list_buf[r];
                            w += 1;
                        }
                    }
                    len = w;
                }
                let list = &mut list_buf[..len];
                let down = match self.cfg.dir {
                    1 => true,
                    2 => {
                        self.alt = !self.alt;
                        self.alt
                    }
                    _ => false,
                };
                if down {
                    list.reverse();
                }
                let gap = strum_ms(self.cfg.amt) * 0.001 * self.sr;
                let spread = (0.01 + 0.19 * self.cfg.amt) * self.sr;
                for (k, &n) in list.iter().enumerate() {
                    let delay = if mode == MODE_SLOP { self.rnd() * spread } else { gap * k as f32 };
                    // A strum fades a little as it goes, as a hand does; slop jitters the velocity.
                    let vel = if mode == MODE_SLOP { (h.vel as f32 * (0.85 + 0.3 * self.rnd())) as u8 } else { h.vel.saturating_sub((k as u8).saturating_mul(3).min(25)) };
                    if self.n_pending < PENDING {
                        self.pending[self.n_pending] = Pending { due: self.now + delay as u64, id: h.id, stream: 1, note: n, vel: vel.clamp(1, 127) };
                        self.n_pending += 1;
                    }
                }
            }
            _ => {
                // Arp-type: hand the engine the whole chord (an Add already merged into the held record).
                let all = &h.notes[..h.n as usize];
                self.set_arp(all, h.vel);
            }
        }
    }

    fn stop(&mut self, h: &Held) {
        // Unfired strum notes of this chord are dropped; the ones sounding are released.
        let mut k = 0;
        while k < self.n_pending {
            if self.pending[k].id == h.id {
                self.pending[k] = self.pending[self.n_pending - 1];
                self.n_pending -= 1;
            } else {
                k += 1;
            }
        }
        if h.single || self.cfg.mode == MODE_PAD {
            for k in 0..h.n as usize {
                self.off(0, h.notes[k]);
            }
        } else {
            // Only the newest chord sounds on the performance stream, so everything there is its.
            self.release_stream(1);
        }
        for k in 0..h.nb as usize {
            self.off(2, h.bass[k]);
        }
    }

    fn top(&self) -> Option<Held> {
        (self.n_stack > 0).then(|| self.stack[self.n_stack - 1])
    }

    fn remove(&mut self, id: u16) -> Option<(usize, Held)> {
        let i = self.stack[..self.n_stack].iter().position(|h| h.id == id)?;
        let h = self.stack[i];
        self.stack.copy_within(i + 1..self.n_stack, i);
        self.n_stack -= 1;
        Some((i, h))
    }

    /// Applies one gesture.
    pub fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::On { id, notes, n, bass, nb, vel, single } => {
                // The newest key's chord takes over from whatever sounded (its own older self included).
                if let Some(t) = self.top() {
                    self.stop(&t);
                }
                self.remove(id);
                if self.n_stack >= STACK {
                    self.stack.copy_within(1..STACK, 0);
                    self.n_stack = STACK - 1;
                }
                let h = Held { id, notes, n, bass, nb, vel, single };
                self.stack[self.n_stack] = h;
                self.n_stack += 1;
                self.start(h, None);
            }
            Cmd::Add { id, notes, n } => {
                let Some(i) = self.stack[..self.n_stack].iter().position(|h| h.id == id) else { return };
                let mut fresh = [0u8; 8];
                let mut nf = 0;
                for &x in &notes[..n as usize] {
                    let h = &mut self.stack[i];
                    if !h.notes[..h.n as usize].contains(&x) && (h.n as usize) < 8 {
                        h.notes[h.n as usize] = x;
                        h.n += 1;
                        fresh[nf] = x;
                        nf += 1;
                    }
                }
                if nf > 0 && i == self.n_stack - 1 {
                    let h = self.stack[i];
                    if Self::arp_mode(self.cfg.mode) && !h.single {
                        self.set_arp(&h.notes[..h.n as usize], h.vel);
                    } else {
                        self.start(h, Some(&fresh[..nf]));
                    }
                }
            }
            Cmd::Off { id } => {
                if let Some((i, h)) = self.remove(id) {
                    if i == self.n_stack {
                        self.stop(&h);
                        if Self::arp_mode(self.cfg.mode) || h.single {
                            self.set_arp(&[], 0);
                        }
                        if let Some(t) = self.top() {
                            self.start(t, None);
                        } else if Self::arp_mode(self.cfg.mode) {
                            // Nothing held: the arpeggio stops now (its sounding note was released by `stop`).
                            self.release_stream(1);
                            self.eng.cut(&mut |_| {});
                        }
                    }
                }
            }
            Cmd::Loop(l) => self.loop_cmd(l),
            Cmd::Panic => self.all_off(),
        }
    }

    /// A live gesture: recorded if the loop is recording, then played.
    pub fn live(&mut self, cmd: Cmd) {
        if matches!(cmd, Cmd::On { .. } | Cmd::Add { .. } | Cmd::Off { .. }) {
            self.record(cmd);
        }
        self.handle(cmd);
    }

    // ----------------------------------------------------------------- the loop

    fn spb(&self) -> f64 {
        60.0 / self.cfg.bpm.max(30.0) as f64 * self.sr as f64
    }

    fn quantise(&self, t: f64) -> f64 {
        let d = QUANT_DIV[self.cfg.quant.min(6)];
        if d == 0 {
            return t;
        }
        let g = PPQ / d as f64;
        (t / g).round() * g
    }

    fn record(&mut self, cmd: Cmd) {
        let (id, is_off) = match cmd {
            Cmd::On { id, .. } | Cmd::Add { id, .. } => (id, false),
            Cmd::Off { id } => (id, true),
            _ => return,
        };
        match self.lp.state {
            LState::Armed => {
                if is_off {
                    return;
                }
                self.lp.state = LState::Rec;
                self.lp.pos = 0.0;
            }
            LState::Rec | LState::Dub => {}
            _ => return,
        }
        let mut pos = self.quantise(self.lp.pos);
        if self.lp.len > 0.0 && pos >= self.lp.len {
            pos -= self.lp.len;
        }
        if is_off {
            let Some(k) = self.lp.rec_held[..self.lp.n_rec_held].iter().position(|&x| x == id) else { return };
            self.lp.rec_held.copy_within(k + 1..self.lp.n_rec_held, k);
            self.lp.n_rec_held -= 1;
        } else if matches!(cmd, Cmd::On { .. }) && self.lp.n_rec_held < 16 && !self.lp.rec_held[..self.lp.n_rec_held].contains(&id) {
            self.lp.rec_held[self.lp.n_rec_held] = id;
            self.lp.n_rec_held += 1;
        }
        self.insert_ev(pos as u32, cmd);
    }

    fn insert_ev(&mut self, pos: u32, cmd: Cmd) {
        if self.lp.evs.len() >= LOOP_CAP {
            self.status.dropped += 1;
            return;
        }
        let layer = self.lp.layers.saturating_sub(1);
        let at = self.lp.evs.partition_point(|e| e.pos <= pos);
        self.lp.evs.insert(at, LoopEv { pos, layer, cmd });
        // The live gesture has already sounded: playback must not fire it again.
        if at < self.lp.idx || (at == self.lp.idx && pos as f64 <= self.lp.pos) {
            self.lp.idx += 1;
        }
    }

    fn release_loop_held(&mut self) {
        for k in 0..self.lp.n_play_held {
            let id = self.lp.play_held[k];
            self.handle(Cmd::Off { id });
        }
        self.lp.n_play_held = 0;
    }

    fn finish_recording(&mut self, len: f64) {
        // Whatever is still down is let go at the loop's end.
        let end = (len - 1.0).max(0.0) as u32;
        for k in 0..self.lp.n_rec_held {
            let id = self.lp.rec_held[k];
            self.insert_ev(end, Cmd::Off { id });
        }
        self.lp.n_rec_held = 0;
        self.lp.len = len.max(PPQ / 4.0);
        self.lp.pos = 0.0;
        self.lp.idx = 0;
        // The notes the player still holds belong to the keys, not the loop; replay starts clean at the top.
        self.lp.state = if self.lp.evs.is_empty() { LState::Empty } else { LState::Play };
    }

    pub fn loop_cmd(&mut self, c: LoopCmd) {
        match c {
            LoopCmd::Record => match self.lp.state {
                LState::Empty => {
                    self.lp.evs.clear();
                    self.status.dropped = 0;
                    self.lp.layers = 1;
                    self.lp.pos = 0.0;
                    self.lp.idx = 0;
                    self.lp.n_rec_held = 0;
                    if SYNC_BARS[self.cfg.sync.min(5)] == 0 {
                        self.lp.len = 0.0;
                        self.lp.state = LState::Armed;
                    } else {
                        self.lp.len = SYNC_BARS[self.cfg.sync.min(5)] as f64 * 4.0 * PPQ;
                        self.lp.count_in = 4.0 * self.spb();
                        self.lp.next_click = 0.0;
                        self.lp.state = LState::CountIn;
                    }
                }
                LState::Rec => {
                    let len = if self.lp.len > 0.0 { self.lp.len } else { self.lp.pos };
                    self.finish_recording(len);
                }
                LState::Armed | LState::CountIn => {
                    self.lp.state = LState::Empty;
                    self.lp.layers = 0;
                }
                _ => self.loop_cmd(LoopCmd::Overdub),
            },
            LoopCmd::Stop => match self.lp.state {
                LState::Rec => {
                    let len = if self.lp.len > 0.0 { self.lp.len } else { self.lp.pos };
                    self.finish_recording(len);
                }
                LState::Armed | LState::CountIn => {
                    self.lp.state = LState::Empty;
                    self.lp.layers = 0;
                }
                LState::Play | LState::Dub => self.loop_cmd(LoopCmd::Pause),
                _ => {}
            },
            LoopCmd::Play => {
                if self.lp.state == LState::Paused {
                    self.lp.state = LState::Play;
                } else if self.lp.state == LState::Dub {
                    self.lp.state = LState::Play;
                }
            }
            LoopCmd::Pause => {
                if matches!(self.lp.state, LState::Play | LState::Dub) {
                    self.release_loop_held();
                    self.lp.state = LState::Paused;
                }
            }
            LoopCmd::Overdub => match self.lp.state {
                LState::Play | LState::Paused => {
                    if self.lp.layers < 250 {
                        self.lp.layers += 1;
                    }
                    self.lp.n_rec_held = 0;
                    self.lp.state = LState::Dub;
                }
                LState::Dub => {
                    // Anything still held ends with the loop pass.
                    let end = (self.lp.len - 1.0).max(0.0) as u32;
                    for k in 0..self.lp.n_rec_held {
                        let id = self.lp.rec_held[k];
                        self.insert_ev(end, Cmd::Off { id });
                    }
                    self.lp.n_rec_held = 0;
                    self.lp.state = LState::Play;
                }
                _ => {}
            },
            LoopCmd::Undo => {
                if self.lp.layers <= 1 {
                    return self.loop_cmd(LoopCmd::Clear);
                }
                self.release_loop_held();
                let top = self.lp.layers - 1;
                self.lp.evs.retain(|e| e.layer != top);
                self.lp.layers -= 1;
                self.lp.idx = self.lp.evs.partition_point(|e| (e.pos as f64) < self.lp.pos);
                if self.lp.state == LState::Dub {
                    self.lp.state = LState::Play;
                }
            }
            LoopCmd::Clear => {
                self.release_loop_held();
                self.lp.evs.clear();
                self.status.dropped = 0;
                self.lp.state = LState::Empty;
                self.lp.layers = 0;
                self.lp.len = 0.0;
                self.lp.pos = 0.0;
                self.lp.idx = 0;
                self.lp.n_rec_held = 0;
            }
        }
    }

    fn fire_loop_event(&mut self, e: LoopEv) {
        let mut cmd = e.cmd;
        let rid = match &mut cmd {
            Cmd::On { id, .. } | Cmd::Add { id, .. } | Cmd::Off { id } => {
                *id = replay_id(*id, e.layer);
                *id
            }
            _ => return,
        };
        match cmd {
            Cmd::On { .. } => {
                if self.lp.n_play_held < 16 && !self.lp.play_held[..self.lp.n_play_held].contains(&rid) {
                    self.lp.play_held[self.lp.n_play_held] = rid;
                    self.lp.n_play_held += 1;
                }
            }
            Cmd::Off { .. } => {
                if let Some(k) = self.lp.play_held[..self.lp.n_play_held].iter().position(|&x| x == rid) {
                    self.lp.play_held.copy_within(k + 1..self.lp.n_play_held, k);
                    self.lp.n_play_held -= 1;
                }
            }
            _ => {}
        }
        self.handle(cmd);
    }

    // ----------------------------------------------------------------- the block and the frame

    /// Reads the settings for this block.
    pub fn begin_block(&mut self, cfg: PerfCfg, sr: f32) {
        self.sr = sr;
        self.fx.prepare(sr);
        let mode_changed = cfg.mode != self.cur_mode;
        self.cfg = cfg;
        if mode_changed {
            // A new playing mode restarts the held chord under it, with nothing left hanging from the old one.
            let top = self.top();
            self.n_pending = 0;
            for st in 0..3 {
                self.release_stream(st);
            }
            self.eng.cut(&mut |_| {});
            self.cur_mode = cfg.mode;
            self.set_arp(&[], 0);
            if let Some(t) = top {
                self.start(t, None);
            }
        }
        if Self::arp_mode(cfg.mode) {
            let (octaves, order, rate, gate, lanes_pat) = match cfg.mode {
                MODE_ARP => (1, arp_order(cfg.amt) as u8, cfg.arp_rate as u8, 20.0 + 160.0 * cfg.arp_gate, None),
                MODE_ARP2 => (2, arp_order(cfg.amt) as u8, cfg.arp_rate as u8, 20.0 + 160.0 * cfg.arp_gate, None),
                MODE_PATTERN => (1, ORDER_CHORD, 5u8, 20.0 + 160.0 * cfg.arp_gate, Some(pattern_index(cfg.amt))),
                _ => (3, 2u8, (5 + harp_rate_step(cfg.amt)) as u8, 130.0, None),
            };
            let mut c: Cfg = self.eng.cfg;
            c.on = true;
            c.order = order;
            c.rate = rate.min(7);
            c.octaves = octaves;
            c.oct_shift = 0;
            c.gate = gate as u8;
            c.swing = (50.0 + 25.0 * cfg.swing) as u8;
            c.shared = cfg.follow;
            c.tempo = cfg.bpm;
            c.restart_key = true;
            self.eng.cfg = c;
            if let Some(p) = lanes_pat {
                if p != self.cur_pattern {
                    self.cur_pattern = p;
                    self.eng.lanes = lanes_for(p);
                }
            } else if self.cur_pattern != usize::MAX {
                self.cur_pattern = usize::MAX;
                self.eng.lanes = Lanes::init();
            }
            let snap = if cfg.follow { self.clock.snap() } else { Snap { beat: 0.0, bpm: cfg.bpm, running: false, epoch: 0 } };
            self.eng.begin_block(snap, sr);
            self.eng_on = true;
        } else {
            self.eng_on = false;
        }
    }

    /// One sample frame: the loop, the strum queue, the arpeggio engine, the metronome.
    pub fn frame(&mut self, i: usize) {
        // The loop.
        let tps = self.cfg.bpm.max(30.0) as f64 / 60.0 * PPQ / self.sr as f64;
        match self.lp.state {
            LState::CountIn => {
                let spb = self.spb();
                self.lp.next_click -= 1.0;
                if self.lp.next_click <= 0.0 {
                    self.synth.click(self.lp.count_in > 3.0 * spb - 2.0);
                    self.lp.next_click += spb;
                }
                self.lp.count_in -= 1.0;
                if self.lp.count_in <= 0.0 {
                    self.lp.state = LState::Rec;
                    self.lp.pos = 0.0;
                    self.lp.idx = 0;
                }
            }
            LState::Rec => {
                self.lp.pos += tps;
                if self.lp.len > 0.0 && self.lp.pos >= self.lp.len {
                    let len = self.lp.len;
                    self.finish_recording(len);
                }
            }
            LState::Play | LState::Dub => {
                self.lp.pos += tps;
                if self.lp.pos >= self.lp.len {
                    self.lp.pos -= self.lp.len;
                    self.lp.idx = 0;
                }
                while self.lp.idx < self.lp.evs.len() && (self.lp.evs[self.lp.idx].pos as f64) <= self.lp.pos {
                    let e = self.lp.evs[self.lp.idx];
                    self.lp.idx += 1;
                    self.fire_loop_event(e);
                }
            }
            _ => {}
        }
        // The metronome: a click on every beat, the first of a bar accented.
        if self.cfg.metro {
            self.metro_acc -= 1.0;
            if self.metro_acc <= 0.0 {
                self.metro_acc += self.spb();
                self.synth.click(self.metro_beat % 4 == 0);
                self.metro_beat += 1;
            }
        }
        // Strum queue.
        if self.n_pending > 0 {
            let mut k = 0;
            while k < self.n_pending {
                if self.pending[k].due <= self.now {
                    let p = self.pending[k];
                    self.pending[k] = self.pending[self.n_pending - 1];
                    self.n_pending -= 1;
                    self.on(p.stream, p.note, p.vel);
                } else {
                    k += 1;
                }
            }
        }
        // The arpeggio engine.
        if self.eng_on {
            let mut buf = [Out::Off(0); 24];
            let mut n = 0;
            self.eng.frame(i, &mut |o| {
                if n < buf.len() {
                    buf[n] = o;
                    n += 1;
                }
            });
            for o in buf.iter().take(n) {
                match *o {
                    Out::On(note, vel) => self.on(1, note, vel),
                    Out::Off(note) => self.off(1, note),
                }
            }
        }
        self.now += 1;
    }

    /// Everything the block ends with: tap timers, CV, the status the UI draws.
    pub fn end_block(&mut self, frames: usize, sr: f32) {
        for o in self.outs.iter_mut() {
            o.advance(frames as u32);
        }
        if let Some(cv) = self.cv.as_mut() {
            cv.process(frames, sr);
        }
        self.status.loop_state = self.lp.state.index();
        self.status.loop_layers = self.lp.layers;
        self.status.loop_events = self.lp.evs.len() as u32;
        self.status.loop_progress = match self.lp.state {
            LState::Rec | LState::Play | LState::Dub | LState::Paused if self.lp.len > 0.0 => (self.lp.pos / self.lp.len).clamp(0.0, 1.0) as f32,
            LState::CountIn => (1.0 - self.lp.count_in / (4.0 * self.spb())).clamp(0.0, 1.0) as f32,
            _ => 0.0,
        };
        self.status.sounding = self.snd.iter().flat_map(|s| s.iter()).map(|&c| c as u32).sum();
    }

    /// The tonic of the loop's tempo for the audio side: the settings the synth wants.
    pub fn render(&mut self, snd: &Snd, blk: &Blk, amt: &[f32; 8]) -> (f32, f32) {
        let (l, r) = self.synth.render(snd, blk);
        self.fx.process(l, r, amt, self.cfg.bpm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::note_bus::NoteOut;

    fn core() -> Core {
        let mut c = Core::new([NoteOut::detached(), NoteOut::detached(), NoteOut::detached()], None, Arc::new(Clock::new()));
        c.begin_block(PerfCfg::default(), 48_000.0);
        c
    }

    fn run(c: &mut Core, cfg: PerfCfg, frames: usize) {
        c.begin_block(cfg, 48_000.0);
        for i in 0..frames {
            c.frame(i % 512);
        }
        c.end_block(frames, 48_000.0);
    }

    fn chord(id: u16) -> Cmd {
        Cmd::on(id, &[60, 64, 67], &[36], 100, false)
    }

    #[test]
    fn pad_plays_the_whole_chord_and_the_bass_and_lets_go() {
        let mut c = core();
        c.live(chord(1));
        assert_eq!(c.snd[0][60] + c.snd[0][64] + c.snd[0][67], 3);
        assert_eq!(c.snd[2][36], 1, "the bass sounds under it");
        assert_eq!(c.synth.active(), 4);
        c.live(Cmd::Off { id: 1 });
        assert_eq!(c.snd.iter().flat_map(|s| s.iter()).map(|&x| x as u32).sum::<u32>(), 0);
        assert!(!c.busy());
    }

    #[test]
    fn a_strum_spreads_the_notes_in_time_low_to_high() {
        let mut c = core();
        let cfg = PerfCfg { mode: MODE_STRUM, amt: 0.5, ..PerfCfg::default() };
        run(&mut c, cfg, 1);
        c.live(chord(1));
        let gap = (strum_ms(0.5) * 0.001 * 48_000.0) as usize;
        run(&mut c, cfg, 10);
        assert_eq!(c.snd[1].iter().map(|&x| x as u32).sum::<u32>(), 1, "only the lowest has struck");
        assert_eq!(c.snd[1][60], 1);
        run(&mut c, cfg, gap + 20);
        assert_eq!(c.snd[1][64], 1);
        assert_eq!(c.snd[1][67], 0);
        run(&mut c, cfg, gap + 20);
        assert_eq!(c.snd[1][67], 1);
        c.live(Cmd::Off { id: 1 });
        assert!(!c.busy());
    }

    #[test]
    fn strum_down_starts_at_the_top_and_two_octaves_double_the_chord() {
        let mut c = core();
        let cfg = PerfCfg { mode: MODE_STRUM2, amt: 0.0, dir: 1, ..PerfCfg::default() };
        run(&mut c, cfg, 1);
        c.live(chord(1));
        run(&mut c, cfg, 4_000);
        assert_eq!(c.snd[1].iter().map(|&x| x as u32).sum::<u32>(), 6, "three notes and their octave");
        assert_eq!(c.snd[1][79], 1);
        c.live(Cmd::Off { id: 1 });
    }

    #[test]
    fn slop_scatters_but_plays_every_note() {
        let mut c = core();
        let cfg = PerfCfg { mode: MODE_SLOP, amt: 0.8, ..PerfCfg::default() };
        run(&mut c, cfg, 1);
        c.live(chord(1));
        run(&mut c, cfg, 12_000);
        assert_eq!(c.snd[1].iter().map(|&x| x as u32).sum::<u32>(), 3);
        c.live(Cmd::Off { id: 1 });
        assert_eq!(c.snd[1].iter().map(|&x| x as u32).sum::<u32>(), 0);
    }

    #[test]
    fn the_arp_plays_one_note_a_step_at_the_tempo_with_the_arp_engine() {
        let mut c = core();
        let cfg = PerfCfg { mode: MODE_ARP, amt: 0.0, arp_rate: 3, bpm: 120.0, ..PerfCfg::default() }; // 1/8 at 120 = 0.25 s
        run(&mut c, cfg, 1);
        c.live(chord(1));
        let mut seen = Vec::new();
        for _ in 0..80 {
            run(&mut c, cfg, 512);
            for n in [60usize, 64, 67] {
                if c.snd[1][n] > 0 && seen.last() != Some(&n) {
                    seen.push(n);
                }
            }
        }
        // 80 blocks = 0.85 s = three or four steps through the chord, upwards.
        assert!(seen.len() >= 3, "{seen:?}");
        assert_eq!(&seen[..3], &[60, 64, 67]);
        c.live(Cmd::Off { id: 1 });
        run(&mut c, cfg, 2_000);
        assert_eq!(c.snd[1].iter().map(|&x| x as u32).sum::<u32>(), 0, "released with the key");
    }

    #[test]
    fn pattern_plays_whole_chords_on_its_hits_and_harp_climbs() {
        let mut c = core();
        let cfg = PerfCfg { mode: MODE_PATTERN, amt: 0.0, bpm: 120.0, ..PerfCfg::default() };
        run(&mut c, cfg, 1);
        c.live(chord(1));
        run(&mut c, cfg, 64);
        assert_eq!(c.snd[1][60] + c.snd[1][64] + c.snd[1][67], 3, "all three at the first hit");
        c.live(Cmd::Off { id: 1 });
        let mut h = core();
        let cfg = PerfCfg { mode: MODE_HARP, amt: 1.0, bpm: 120.0, ..PerfCfg::default() };
        run(&mut h, cfg, 1);
        h.live(chord(1));
        let mut highest = 0;
        for _ in 0..120 {
            run(&mut h, cfg, 512);
            for n in 0..128 {
                if h.snd[1][n] > 0 {
                    highest = highest.max(n);
                }
            }
        }
        assert!(highest >= 67 + 12, "the harp reaches into the octaves above: {highest}");
    }

    #[test]
    fn changing_the_mode_with_a_chord_held_leaves_nothing_hanging() {
        let mut c = core();
        let pad = PerfCfg::default();
        run(&mut c, pad, 1);
        c.live(chord(1));
        let strum = PerfCfg { mode: MODE_STRUM, amt: 0.1, ..pad };
        run(&mut c, strum, 6_000);
        assert_eq!(c.snd[0].iter().map(|&x| x as u32).sum::<u32>(), 0, "the pad notes were let go");
        assert_eq!(c.snd[1].iter().map(|&x| x as u32).sum::<u32>(), 3, "and the chord strummed");
        run(&mut c, PerfCfg { mode: MODE_ARP, ..pad }, 100);
        assert!(c.snd[1].iter().map(|&x| x as u32).sum::<u32>() <= 1, "the arp plays one note at a time, not the strummed chord");
        c.live(Cmd::Off { id: 1 });
        run(&mut c, PerfCfg { mode: MODE_ARP, ..pad }, 20_000);
        assert!(c.snd.iter().flat_map(|s| s.iter()).all(|&x| x == 0));
    }

    #[test]
    fn a_newer_chord_takes_over_and_letting_go_returns_to_the_older_one() {
        let mut c = core();
        c.live(Cmd::on(1, &[60, 64, 67], &[], 100, false));
        c.live(Cmd::on(2, &[62, 65, 69], &[], 100, false));
        assert_eq!(c.snd[0][60], 0);
        assert_eq!(c.snd[0][62], 1);
        c.live(Cmd::Off { id: 2 });
        assert_eq!(c.snd[0][62], 0);
        assert_eq!(c.snd[0][60], 1, "the older key is still down, so its chord returns");
        c.live(Cmd::Off { id: 1 });
        assert!(!c.busy());
    }

    #[test]
    fn adding_an_extension_sounds_only_the_new_note_unless_the_chord_is_retriggered() {
        let mut c = core();
        c.live(chord(1));
        c.live(Cmd::add(1, &[60, 64, 67, 71]));
        assert_eq!(c.snd[0][71], 1);
        assert_eq!(c.snd[0][60], 1, "the held notes were not struck again");
        c.live(Cmd::Off { id: 1 });
        assert!(!c.busy());
    }

    #[test]
    fn single_notes_ignore_the_performance_mode() {
        let mut c = core();
        let cfg = PerfCfg { mode: MODE_STRUM, ..PerfCfg::default() };
        run(&mut c, cfg, 1);
        c.live(Cmd::on(70, &[72], &[], 100, true));
        assert_eq!(c.snd[0][72], 1, "straight out on the chord stream");
        c.live(Cmd::Off { id: 70 });
        assert_eq!(c.snd[0][72], 0);
    }

    /// 120 bpm: a beat is 0.5 s = 24 000 samples; a bar 96 000.
    fn bpm_cfg() -> PerfCfg {
        PerfCfg { bpm: 120.0, sync: 1, ..PerfCfg::default() }
    }

    #[test]
    fn a_bpm_loop_counts_in_one_bar_records_one_bar_and_plays_it_back() {
        let mut c = core();
        let cfg = bpm_cfg();
        run(&mut c, cfg, 1);
        c.loop_cmd(LoopCmd::Record);
        assert_eq!(c.loop_state(), LState::CountIn);
        run(&mut c, cfg, 96_000 + 10);
        assert_eq!(c.loop_state(), LState::Rec, "after one bar of clicks");
        run(&mut c, cfg, 24_000);
        c.live(chord(1)); // at beat 1
        run(&mut c, cfg, 12_000);
        c.live(Cmd::Off { id: 1 });
        run(&mut c, cfg, 60_000 + 100);
        assert_eq!(c.loop_state(), LState::Play, "the bar ended and the loop plays");
        assert!(c.status.loop_events >= 2);
        // Run to just before the chord's place in the loop: silent. Then through it: sounding, then silent again.
        let mut max_sounding = 0;
        for _ in 0..200 {
            run(&mut c, cfg, 960);
            max_sounding = max_sounding.max(c.snd[0][60]);
        }
        assert_eq!(max_sounding, 1, "the loop played the chord by itself");
        c.loop_cmd(LoopCmd::Clear);
        run(&mut c, cfg, 100);
        assert_eq!(c.loop_state(), LState::Empty);
        assert!(c.snd[0].iter().all(|&x| x == 0));
    }

    #[test]
    fn a_full_loop_counts_the_notes_it_cannot_take_and_clearing_forgets_them() {
        let mut c = core();
        for i in 0..LOOP_CAP + 5 {
            c.insert_ev(i as u32, Cmd::Off { id: 1 });
        }
        assert_eq!(c.lp.evs.len(), LOOP_CAP);
        assert_eq!(c.status.dropped, 5, "five did not fit");
        c.loop_cmd(LoopCmd::Clear);
        assert_eq!(c.status.dropped, 0, "an empty loop has nothing dropped");
    }

    #[test]
    fn a_free_loop_starts_on_the_first_note_and_ends_when_stopped() {
        let mut c = core();
        let cfg = PerfCfg { bpm: 120.0, sync: 0, ..PerfCfg::default() };
        run(&mut c, cfg, 1);
        c.loop_cmd(LoopCmd::Record);
        assert_eq!(c.loop_state(), LState::Armed);
        run(&mut c, cfg, 30_000);
        assert_eq!(c.loop_state(), LState::Armed, "still waiting for a note");
        c.live(chord(1));
        assert_eq!(c.loop_state(), LState::Rec);
        run(&mut c, cfg, 24_000);
        c.live(Cmd::Off { id: 1 });
        run(&mut c, cfg, 24_000);
        c.loop_cmd(LoopCmd::Stop);
        assert_eq!(c.loop_state(), LState::Play);
        assert!((c.lp.len - 2.0 * PPQ).abs() < 20.0, "two beats long: {}", c.lp.len);
    }

    #[test]
    fn overdub_adds_a_layer_and_undo_takes_the_last_one_away() {
        let mut c = core();
        let cfg = PerfCfg { bpm: 120.0, sync: 0, ..PerfCfg::default() };
        run(&mut c, cfg, 1);
        c.loop_cmd(LoopCmd::Record);
        c.live(Cmd::on(1, &[60, 64, 67], &[], 100, false));
        run(&mut c, cfg, 12_000);
        c.live(Cmd::Off { id: 1 });
        run(&mut c, cfg, 12_000);
        c.loop_cmd(LoopCmd::Stop);
        let base = c.lp.evs.len() as u32;
        c.loop_cmd(LoopCmd::Overdub);
        assert_eq!(c.loop_state(), LState::Dub);
        run(&mut c, cfg, 6_000);
        c.live(Cmd::on(2, &[72], &[], 100, true));
        run(&mut c, cfg, 3_000);
        c.live(Cmd::Off { id: 2 });
        c.loop_cmd(LoopCmd::Play);
        assert_eq!(c.lp.layers, 2);
        assert_eq!(c.lp.evs.len() as u32, base + 2);
        c.loop_cmd(LoopCmd::Undo);
        assert_eq!(c.lp.layers, 1);
        assert_eq!(c.lp.evs.len() as u32, base, "the overdub is gone, the first take is not");
        c.loop_cmd(LoopCmd::Undo);
        assert_eq!(c.loop_state(), LState::Empty, "with only the first take left, undo clears");
    }

    #[test]
    fn quantise_moves_a_late_hit_onto_the_grid() {
        let mut c = core();
        let cfg = PerfCfg { bpm: 120.0, sync: 0, quant: 2, ..PerfCfg::default() }; // 1/8: 480 ticks
        run(&mut c, cfg, 1);
        c.loop_cmd(LoopCmd::Record);
        c.live(Cmd::on(1, &[60], &[], 100, true));
        run(&mut c, cfg, 7_000); // 0.29 beats late of the first? 0.29 beats = 280 ticks
        c.live(Cmd::Off { id: 1 });
        c.live(Cmd::on(2, &[62], &[], 100, true));
        run(&mut c, cfg, 7_000);
        c.live(Cmd::Off { id: 2 });
        for e in c.lp.evs.iter() {
            assert_eq!(e.pos % 480, 0, "{} is on the 1/8 grid", e.pos);
        }
    }

    #[test]
    fn the_loop_follows_the_tempo() {
        let mut c = core();
        let slow = PerfCfg { bpm: 60.0, sync: 1, ..PerfCfg::default() };
        run(&mut c, slow, 1);
        c.loop_cmd(LoopCmd::Record);
        run(&mut c, slow, 4 * 48_000 + 100); // count-in at 60 bpm = 4 s
        assert_eq!(c.loop_state(), LState::Rec);
        c.live(Cmd::on(1, &[60], &[], 100, true));
        run(&mut c, slow, 1_000);
        c.live(Cmd::Off { id: 1 });
        run(&mut c, slow, 4 * 48_000);
        assert_eq!(c.loop_state(), LState::Play);
        // At 120 bpm the same loop is half as long in time: it comes round in two seconds.
        let fast = PerfCfg { bpm: 120.0, sync: 1, ..PerfCfg::default() };
        let mut hits = 0;
        let mut prev = 0;
        for _ in 0..(5 * 48_000 / 480) {
            run(&mut c, fast, 480);
            if c.snd[0][60] > 0 && prev == 0 {
                hits += 1;
            }
            prev = c.snd[0][60];
        }
        assert!(hits >= 2, "five seconds at double tempo: {hits} passes");
    }

    #[test]
    fn panic_silences_everything() {
        let mut c = core();
        c.live(chord(1));
        c.live(Cmd::Panic);
        assert!(c.snd.iter().flat_map(|s| s.iter()).all(|&x| x == 0));
        assert_eq!(c.n_stack, 0);
    }
}
