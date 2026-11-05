//! The arpeggiator engine: pure logic, no audio device, no allocation after construction.
//!
//! It turns a set of held notes into timed note-ons and note-offs. Everything it does is driven from the
//! audio thread one frame at a time (`begin_block`, then `frame` for every sample frame), so a step lands on
//! its exact sample. The UI side only hands it copies of its settings (`Cfg`), the pattern (`Lanes`) and the
//! notes (`NoteSet`), and reads back which step is playing.
//!
//! Two lanes run at independent lengths, which is the polyrhythm: the RHYTHM lane (`rlen` steps: on / rest /
//! skip, tie, velocity, gate, ratchet, probability) and the PITCH lane (`plen` steps: a transposition and an
//! optional fixed chord note). Clock step `n` plays rhythm step `n mod rlen` against pitch step `n mod plen`, so
//! 16 against 5 only comes round again after 80 steps. A SKIP step takes no time: the lane jumps over it.
//!
//! Inspired by the feature set of BlueARP (OMG Instruments): many ordering patterns, up to 64 steps, per-step
//! parameters, chords. No code or art from it is used.
use crate::clock::Snap;

pub const MAX_STEPS: usize = 64;
pub const MAX_NOTES: usize = 16;
const MAX_LIST: usize = MAX_NOTES * 4;
const QUEUE: usize = 1024;

/// Steps per beat for each rate, so 1/16 is 4 and 1/8T is 3.
pub const RATES: [(&str, f64); 8] = [("1/2", 0.5), ("1/4", 1.0), ("1/4T", 1.5), ("1/8", 2.0), ("1/8T", 3.0), ("1/16", 4.0), ("1/16T", 6.0), ("1/32", 8.0)];
pub const ORDERS: [&str; 13] = ["Up", "Down", "Up/Down", "Down/Up", "Ping-pong", "Random", "As played", "Chord", "Converge", "Diverge", "Thumb", "Pinky", "Walk"];
pub const ORDER_ASPLAYED: u8 = 6;
pub const ORDER_CHORD: u8 = 7;
pub const VEL_MODES: [&str; 3] = ["Step", "Played", "Mix"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    On,
    /// Silent, but it takes its time.
    Rest,
    /// Takes no time at all: the lane jumps to the next step.
    Skip,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct RStep {
    pub kind: Kind,
    /// Holds the note into the next step (legato). Ignored when the step also ratchets.
    pub tie: bool,
    pub vel: u8,
    /// Percent of the global gate length, 5..=100.
    pub gate: u8,
    /// Repeats inside the step, 1..=8.
    pub ratchet: u8,
    /// Chance the step plays, 0..=100.
    pub prob: u8,
}

impl Default for RStep {
    fn default() -> Self {
        RStep { kind: Kind::On, tie: false, vel: 100, gate: 100, ratchet: 1, prob: 100 }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct PStep {
    /// 0 = whatever the order gives next; 1.. = the nth note of the held chord (low to high), wrapping.
    pub pick: u8,
    /// Semitones, or scale degrees while the scale is locked.
    pub semi: i8,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Lanes {
    pub rlen: u8,
    pub plen: u8,
    pub r: [RStep; MAX_STEPS],
    pub p: [PStep; MAX_STEPS],
}

impl Lanes {
    pub fn init() -> Lanes {
        let mut l = Lanes { rlen: 16, plen: 16, r: [RStep::default(); MAX_STEPS], p: [PStep::default(); MAX_STEPS] };
        for i in (0..MAX_STEPS).step_by(4) {
            l.r[i].vel = 115;
        }
        l
    }

    /// Puts every value in its range (a loaded file may hold anything).
    pub fn sanitize(&mut self) {
        self.rlen = self.rlen.clamp(1, MAX_STEPS as u8);
        self.plen = self.plen.clamp(1, MAX_STEPS as u8);
        for s in self.r.iter_mut() {
            s.vel = s.vel.clamp(1, 127);
            s.gate = s.gate.clamp(5, 100);
            s.ratchet = s.ratchet.clamp(1, 8);
            s.prob = s.prob.min(100);
        }
        for s in self.p.iter_mut() {
            s.pick = s.pick.min(16);
            s.semi = s.semi.clamp(-24, 24);
        }
    }
}

/// Settings the audio thread needs, copied once a block.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cfg {
    /// False: the notes go straight through.
    pub on: bool,
    pub order: u8,
    pub rate: u8,
    pub octaves: u8,
    pub oct_shift: i8,
    /// Percent of a step, 5..=200.
    pub gate: u8,
    /// MPC style, 50 (straight) to 75.
    pub swing: u8,
    pub human: u8,
    pub vel_mode: u8,
    /// 0 = off, else 1 + an index into `music_scales::SCALE_TYPES`.
    pub scale: u8,
    pub root: u8,
    /// Follow the shared transport (and its tempo); false = this app's own tempo.
    pub shared: bool,
    pub tempo: f32,
    /// The pattern starts from its first step when a chord is first played.
    pub restart_key: bool,
}

impl Default for Cfg {
    fn default() -> Self {
        Cfg { on: true, order: 0, rate: 5, octaves: 1, oct_shift: 0, gate: 60, swing: 50, human: 0, vel_mode: 0, scale: 0, root: 0, shared: true, tempo: 120.0, restart_key: true }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct NoteSet {
    pub n: u8,
    pub notes: [u8; MAX_NOTES],
    pub vel: [u8; MAX_NOTES],
    /// Bumped by the UI on every change.
    pub gen: u32,
}

impl NoteSet {
    pub fn empty() -> NoteSet {
        NoteSet { n: 0, notes: [0; MAX_NOTES], vel: [0; MAX_NOTES], gen: 0 }
    }
    pub fn from_slice(list: &[(u8, u8)]) -> NoteSet {
        let mut s = NoteSet::empty();
        for (n, v) in list.iter().take(MAX_NOTES) {
            s.notes[s.n as usize] = *n;
            s.vel[s.n as usize] = (*v).max(1);
            s.n += 1;
        }
        s
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Out {
    On(u8, u8),
    Off(u8),
}

#[derive(Clone, Copy)]
struct Evt {
    due: u64,
    on: bool,
    note: u8,
    vel: u8,
}

/// The index into a list of `n` notes that `order` plays at count `k`. `cur` is the walker's place.
pub fn order_index(order: u8, k: u64, n: usize, rnd: u32, cur: &mut usize) -> usize {
    if n <= 1 {
        return 0;
    }
    let nn = n as u64;
    let updown = |k: u64| {
        let period = 2 * nn - 2;
        let j = k % period;
        (if j < nn { j } else { period - j }) as usize
    };
    let converge = |j: u64| (if j % 2 == 0 { j / 2 } else { nn - 1 - j / 2 }) as usize;
    match order {
        0 => (k % nn) as usize,
        1 => (nn - 1 - k % nn) as usize,
        2 => updown(k),
        3 => n - 1 - updown(k),
        4 => {
            let j = k % (2 * nn);
            (if j < nn { j } else { 2 * nn - 1 - j }) as usize
        }
        5 => rnd as usize % n,
        6 => (k % nn) as usize,
        8 => converge(k % nn),
        9 => converge(nn - 1 - k % nn),
        10 => {
            let j = k % (2 * (nn - 1));
            if j % 2 == 0 { 0 } else { (1 + j / 2) as usize }
        }
        11 => {
            let j = k % (2 * (nn - 1));
            if j % 2 == 0 { (j / 2) as usize } else { n - 1 }
        }
        12 => {
            if k > 0 {
                let up = rnd & 1 == 1;
                *cur = if up { (*cur + 1).min(n - 1) } else { cur.saturating_sub(1) };
            }
            *cur = (*cur).min(n - 1);
            *cur
        }
        _ => (k % nn) as usize,
    }
}

fn ladder(i: i32, iv: &[i32], root: i32) -> i32 {
    let len = iv.len() as i32;
    root + i.div_euclid(len) * 12 + iv[i.rem_euclid(len) as usize]
}

/// The place of the scale note nearest `note` on the scale's ladder (a tie goes down).
fn nearest_index(note: i32, iv: &[i32], root: i32) -> i32 {
    let len = iv.len() as i32;
    let base = (note - root).div_euclid(12) * len;
    let mut best = (i32::MAX, base);
    for idx in base - 1..=base + len {
        let d = (ladder(idx, iv, root) - note).abs();
        if d < best.0 {
            best = (d, idx);
        }
    }
    best.1
}

/// `note` moved by `semi`: semitones, or scale degrees (landing on the scale) when a scale is locked.
pub fn lift(note: i32, semi: i32, scale: Option<(&[i32], i32)>) -> i32 {
    match scale {
        None => note + semi,
        Some((iv, root)) => ladder(nearest_index(note, iv, root) + semi, iv, root),
    }
}

fn swing_delay(cfg: &Cfg) -> f64 {
    ((cfg.swing as f64 / 100.0) - 0.5).clamp(0.0, 0.25) * 2.0
}

/// The step a position (in steps) is in; odd steps start `sw` of a step late.
fn step_index(pos: f64, sw: f64) -> u64 {
    let pos = pos.max(0.0);
    let pair = (pos / 2.0).floor();
    let frac = pos / 2.0 - pair;
    pair as u64 * 2 + u64::from(frac >= (1.0 + sw) / 2.0)
}

fn step_start(s: u64, sw: f64) -> f64 {
    if s % 2 == 0 { s as f64 } else { (s - 1) as f64 + 1.0 + sw }
}

pub struct Engine {
    pub cfg: Cfg,
    pub lanes: Lanes,
    pub set: NoteSet,
    // the notes
    base: [i32; MAX_NOTES],
    base_vel: [u8; MAX_NOTES],
    base_n: usize,
    list: [i32; MAX_LIST],
    list_vel: [u8; MAX_LIST],
    list_n: usize,
    list_key: (u32, u8, i8, bool),
    // time
    snap: Snap,
    sr: f32,
    now: u64,
    queue: Vec<Evt>,
    min_due: u64,
    // the clock
    primed: bool,
    next: u64,
    locked: bool,
    epoch: u64,
    free_pos: f64,
    last_pos: f64,
    align: bool,
    had: bool,
    was_on: bool,
    // the pattern
    ridx: u64,
    pidx: u64,
    walk: u64,
    walk_cur: usize,
    tied: [u8; MAX_NOTES],
    tied_n: usize,
    snd: [u8; 128],
    thru_prev: [u8; 128],
    thru_gen: u32,
    rng: u32,
    sel_note: [i32; MAX_NOTES],
    sel_vel: [u8; MAX_NOTES],
    /// Where the lanes are, for the screen.
    pub last_r: usize,
    pub last_p: usize,
    pub last_note: u8,
    /// Events dropped because the queue was full (never expected).
    pub dropped: u32,
}

impl Engine {
    pub fn new(seed: u32) -> Engine {
        Engine {
            cfg: Cfg::default(),
            lanes: Lanes::init(),
            set: NoteSet::empty(),
            base: [0; MAX_NOTES],
            base_vel: [0; MAX_NOTES],
            base_n: 0,
            list: [0; MAX_LIST],
            list_vel: [0; MAX_LIST],
            list_n: 0,
            list_key: (u32::MAX, 0, 0, false),
            snap: Snap { beat: 0.0, bpm: 120.0, running: false, epoch: 0 },
            sr: 48_000.0,
            now: 0,
            queue: Vec::with_capacity(QUEUE),
            min_due: u64::MAX,
            primed: false,
            next: 0,
            locked: false,
            epoch: 0,
            free_pos: 0.0,
            last_pos: 0.0,
            align: true,
            had: false,
            was_on: true,
            ridx: 0,
            pidx: 0,
            walk: 0,
            walk_cur: 0,
            tied: [0; MAX_NOTES],
            tied_n: 0,
            snd: [0; 128],
            thru_prev: [0; 128],
            thru_gen: u32::MAX,
            rng: seed | 1,
            sel_note: [0; MAX_NOTES],
            sel_vel: [0; MAX_NOTES],
            last_r: 0,
            last_p: 0,
            last_note: 0,
            dropped: 0,
        }
    }

    pub fn begin_block(&mut self, snap: Snap, sr: f32) {
        self.snap = snap;
        self.sr = sr.max(1.0);
    }

    /// Something is sounding or waiting to (keeps the app awake).
    pub fn busy(&self) -> bool {
        !self.queue.is_empty() || self.tied_n > 0 || self.snd.iter().any(|c| *c > 0)
    }

    fn rnd(&mut self) -> u32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        self.rng
    }

    fn rnd01(&mut self) -> f64 {
        (self.rnd() >> 8) as f64 / (1u32 << 24) as f64
    }

    fn sched(&mut self, due: u64, on: bool, note: u8, vel: u8) {
        if self.queue.len() >= QUEUE {
            self.dropped += 1;
            return;
        }
        self.queue.push(Evt { due, on, note, vel });
        self.min_due = self.min_due.min(due);
    }

    fn emit_on<F: FnMut(Out)>(&mut self, emit: &mut F, n: u8, v: u8) {
        self.snd[n as usize & 127] = self.snd[n as usize & 127].saturating_add(1);
        self.last_note = n;
        emit(Out::On(n, v));
    }

    fn emit_off<F: FnMut(Out)>(&mut self, emit: &mut F, n: u8) {
        let c = &mut self.snd[n as usize & 127];
        if *c > 0 {
            *c -= 1;
            emit(Out::Off(n));
        }
    }

    /// Releases everything and forgets what was waiting.
    pub fn cut<F: FnMut(Out)>(&mut self, emit: &mut F) {
        self.queue.clear();
        self.min_due = u64::MAX;
        self.tied_n = 0;
        for n in 0..128usize {
            while self.snd[n] > 0 {
                self.snd[n] -= 1;
                emit(Out::Off(n as u8));
            }
        }
        self.thru_prev = [0; 128];
    }

    /// Events due now: offs first, so a retriggered note is released before it strikes again.
    fn drain<F: FnMut(Out)>(&mut self, emit: &mut F) {
        if self.now < self.min_due {
            return;
        }
        for pass in [false, true] {
            let mut k = 0;
            while k < self.queue.len() {
                let e = self.queue[k];
                if e.due <= self.now && e.on == pass {
                    self.queue.swap_remove(k);
                    if pass { self.emit_on(emit, e.note, e.vel) } else { self.emit_off(emit, e.note) }
                } else {
                    k += 1;
                }
            }
        }
        self.min_due = self.queue.iter().map(|e| e.due).min().unwrap_or(u64::MAX);
    }

    fn thru<F: FnMut(Out)>(&mut self, emit: &mut F) {
        if self.set.gen == self.thru_gen {
            return;
        }
        self.thru_gen = self.set.gen;
        let mut cur = [0u8; 128];
        for k in 0..self.set.n as usize {
            cur[self.set.notes[k] as usize & 127] = self.set.vel[k].max(1);
        }
        for n in 0..128 {
            if self.thru_prev[n] > 0 && cur[n] == 0 {
                self.emit_off(emit, n as u8);
            }
        }
        for n in 0..128 {
            if cur[n] > 0 && self.thru_prev[n] == 0 {
                self.emit_on(emit, n as u8, cur[n]);
            }
        }
        self.thru_prev = cur;
    }

    fn rebuild_list(&mut self) {
        let c = self.cfg;
        let key = (self.set.gen, c.octaves, c.oct_shift, c.order == ORDER_ASPLAYED);
        if key == self.list_key {
            return;
        }
        self.list_key = key;
        // fixed arrays only: collect, sort and dedupe by hand
        let mut n = 0;
        for k in 0..self.set.n as usize {
            self.base[n] = self.set.notes[k] as i32;
            self.base_vel[n] = self.set.vel[k].max(1);
            n += 1;
        }
        if c.order != ORDER_ASPLAYED {
            for i in 1..n {
                let mut j = i;
                while j > 0 && self.base[j - 1] > self.base[j] {
                    self.base.swap(j - 1, j);
                    self.base_vel.swap(j - 1, j);
                    j -= 1;
                }
            }
            let mut w = 0;
            for r in 0..n {
                if w > 0 && self.base[w - 1] == self.base[r] {
                    self.base_vel[w - 1] = self.base_vel[w - 1].max(self.base_vel[r]);
                } else {
                    self.base[w] = self.base[r];
                    self.base_vel[w] = self.base_vel[r];
                    w += 1;
                }
            }
            n = w;
        }
        self.base_n = n;
        let mut m = 0;
        for o in 0..c.octaves.clamp(1, 4) as i32 {
            for k in 0..n {
                let note = self.base[k] + 12 * (o + c.oct_shift as i32);
                if (0..=127).contains(&note) && m < MAX_LIST {
                    self.list[m] = note;
                    self.list_vel[m] = self.base_vel[k];
                    m += 1;
                }
            }
        }
        self.list_n = m;
    }

    fn scale(&self) -> Option<(&'static [i32], i32)> {
        (self.cfg.scale > 0).then(|| (crate::app::music_scales::intervals(self.cfg.scale as usize - 1), self.cfg.root as i32 % 12))
    }

    /// Chooses this step's notes into `sel_*`; returns how many.
    fn pick_notes(&mut self, p: PStep) -> usize {
        let n = self.list_n;
        if n == 0 {
            return 0;
        }
        let scale = self.scale();
        let rnd = self.rnd();
        let mut count = 0;
        let semi = p.semi as i32;
        let mut put = |notes: &mut [i32; MAX_NOTES], vels: &mut [u8; MAX_NOTES], count: &mut usize, note: i32, vel: u8| {
            if *count < MAX_NOTES {
                notes[*count] = lift(note, semi, scale).clamp(0, 127);
                vels[*count] = vel;
                *count += 1;
            }
        };
        if p.pick > 0 {
            let i = (p.pick as usize - 1) % self.base_n.max(1);
            let note = self.base[i] + 12 * self.cfg.oct_shift as i32;
            put(&mut self.sel_note, &mut self.sel_vel, &mut count, note, self.base_vel[i]);
        } else if self.cfg.order == ORDER_CHORD {
            let o = (self.walk % self.cfg.octaves.clamp(1, 4) as u64) as i32;
            for k in 0..self.base_n {
                let note = self.base[k] + 12 * (o + self.cfg.oct_shift as i32);
                put(&mut self.sel_note, &mut self.sel_vel, &mut count, note, self.base_vel[k]);
            }
            self.walk += 1;
        } else {
            let i = order_index(self.cfg.order, self.walk, n, rnd, &mut self.walk_cur);
            self.walk += 1;
            put(&mut self.sel_note, &mut self.sel_vel, &mut count, self.list[i], self.list_vel[i]);
        }
        count
    }

    fn fire(&mut self, s: u64, steplen: f64) {
        let cfg = self.cfg;
        let l = self.lanes;
        if self.align {
            self.align = false;
            let c = if cfg.restart_key { 0 } else { s };
            self.ridx = c;
            self.pidx = c;
            self.walk = 0;
            self.walk_cur = 0;
        }
        let rlen = l.rlen.max(1) as u64;
        let plen = l.plen.max(1) as u64;
        let mut r = l.r[(self.ridx % rlen) as usize];
        let mut ri = (self.ridx % rlen) as usize;
        self.ridx += 1;
        let mut tries = 1;
        while r.kind == Kind::Skip && tries < rlen {
            ri = (self.ridx % rlen) as usize;
            r = l.r[ri];
            self.ridx += 1;
            tries += 1;
        }
        let pi = (self.pidx % plen) as usize;
        self.pidx += 1;
        let p = l.p[pi];
        self.last_r = ri;
        self.last_p = pi;
        let now = self.now;
        let tied = self.tied;
        let tied_n = self.tied_n;
        self.tied_n = 0;
        let chance = r.prob >= 100 || (self.rnd() % 100) < r.prob as u32;
        let count = if r.kind == Kind::On && chance { self.pick_notes(p) } else { 0 };
        if count == 0 {
            // A rest ends a tie: the held notes let go now.
            for k in 0..tied_n {
                self.sched(now, false, tied[k], 0);
            }
            return;
        }
        let h = cfg.human as f64 / 100.0;
        let delay = if h > 0.0 { (self.rnd01() * h * 0.2 * steplen).min(0.02 * self.sr as f64) } else { 0.0 };
        let ratchet = r.ratchet.clamp(1, 8) as usize;
        let sub = steplen / ratchet as f64;
        let jitter = if h > 0.0 { (self.rnd01() * 2.0 - 1.0) * h * 0.25 } else { 0.0 };
        let len = (sub * cfg.gate as f64 / 100.0 * r.gate as f64 / 100.0 * (1.0 + jitter)).max(8.0);
        let sel = self.sel_note;
        let sel_vel = self.sel_vel;
        // Tied notes the new step does not carry on are let go as it strikes.
        for k in 0..tied_n {
            if !sel[..count].contains(&(tied[k] as i32)) {
                self.sched(now + delay as u64, false, tied[k], 0);
            }
        }
        for j in 0..ratchet {
            let t = now + (delay + j as f64 * sub) as u64;
            for m in 0..count {
                let note = sel[m] as u8;
                let step_vel = r.vel as i32;
                let played = sel_vel[m] as i32;
                let mut v = match cfg.vel_mode {
                    1 => played,
                    2 => step_vel * played / 127,
                    _ => step_vel,
                };
                if h > 0.0 {
                    v += ((self.rnd01() * 2.0 - 1.0) * h * 18.0) as i32;
                }
                let v = v.clamp(1, 127) as u8;
                let reuse = j == 0 && tied[..tied_n].contains(&note);
                if !reuse {
                    self.sched(t, true, note, v);
                }
                if r.tie && ratchet == 1 {
                    if self.tied_n < MAX_NOTES && !self.tied[..self.tied_n].contains(&note) {
                        self.tied[self.tied_n] = note;
                        self.tied_n += 1;
                    }
                } else {
                    self.sched(t + len as u64, false, note, 0);
                }
            }
        }
    }

    /// One sample frame (`i` is its place in the block). Calls `emit` for every note change due on it.
    pub fn frame<F: FnMut(Out)>(&mut self, i: usize, emit: &mut F) {
        let cfg = self.cfg;
        if cfg.on != self.was_on {
            self.cut(emit);
            self.was_on = cfg.on;
            self.thru_gen = u32::MAX;
            self.had = false;
            self.primed = false;
        }
        if !cfg.on {
            self.thru(emit);
            self.now += 1;
            return;
        }
        let has = self.set.n > 0;
        if has != self.had {
            self.had = has;
            if has {
                self.align = true;
                self.primed = false;
                self.free_pos = 0.0;
                self.walk = 0;
            } else {
                // The chord let go: what waits to strike is dropped, what sounds is released.
                self.queue.retain(|e| !e.on);
                for k in 0..self.tied_n {
                    let n = self.tied[k];
                    self.sched(self.now, false, n, 0);
                }
                self.tied_n = 0;
            }
        }
        if has {
            self.rebuild_list();
            let spb = RATES[cfg.rate as usize % RATES.len()].1;
            let sw = swing_delay(&cfg);
            let locked = cfg.shared && self.snap.running;
            let bpm = if cfg.shared { self.snap.bpm as f64 } else { cfg.tempo as f64 }.max(1.0);
            if locked != self.locked || (locked && self.snap.epoch != self.epoch) {
                if !locked {
                    self.free_pos = self.last_pos;
                }
                self.locked = locked;
                self.epoch = self.snap.epoch;
                self.primed = false;
                self.align = true;
            }
            let pos = if locked {
                self.snap.beat_at(i, self.sr) * spb
            } else {
                let p = self.free_pos;
                self.free_pos += bpm / 60.0 / self.sr as f64 * spb;
                p
            };
            // A hair of slack so float rounding never pushes an exact step boundary one sample late.
            let pos = pos + 1e-6;
            self.last_pos = pos;
            if !self.primed {
                let s = step_index(pos, sw);
                self.next = if pos - step_start(s, sw) < 3e-6 { s } else { s + 1 };
                self.primed = true;
            }
            let s = step_index(pos, sw);
            if s >= self.next {
                self.next = s + 1;
                let steplen = self.sr as f64 * 60.0 / bpm / spb;
                self.fire(s, steplen);
            }
        }
        self.drain(emit);
        self.now += 1;
    }
}
