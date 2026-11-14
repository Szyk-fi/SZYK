//! The audio side of Circuits: `Shared` is what the UI thread and the audio thread both see (controls as atomics, a
//! lock-free note queue, readings), `Engine` plays the compiled block graph (`graph.rs`) that the UI thread hands over.
//!
//! The environment (AGE, TEMP, SERIAL, CHAOS, WARM-UP) is applied here: the thermal nodes of the oscillator pairs and
//! resistors warm up with their own time constants, a change of SERIAL draws every part again in place, SERVICE asks
//! every block to cancel its offset. Nothing here allocates or locks after construction.
use super::blocks::MAXK;
use super::collections;
use super::graph::*;
use super::model::thermal::ThermalNode;
use super::model::Env;
use super::params::*;
use std::sync::atomic::{AtomicU32, Ordering::*};
use std::sync::Arc;

pub const N_EXT: usize = 2;
pub const CV_IN: [&str; N_EXT] = ["Circuits: Age", "Circuits: Temp"];
/// How far a full-scale cable moves TEMP, in kelvin.
pub const TEMP_CV_SPAN: f32 = 27.5;
/// Thermal behaviour of the oscillator: a case warms up in minutes. The two transistors of a pair on one die differ by
/// about one percent in time constant. The tempco resistor is clamped against the pair and follows it a little late.
pub const TAU_PAIR_S: f32 = 240.0;
pub const TAU_PAIR_B_S: f32 = TAU_PAIR_S * 1.01;
pub const RISE_PAIR_K: f32 = 6.0;
pub const TAU_RES_S: f32 = TAU_PAIR_S * 1.05;
pub const RISE_RES_K: f32 = RISE_PAIR_K;
/// The share of one core the engine may use.
pub const CPU_BUDGET: f32 = 0.35;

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

pub const NO_PIN: u32 = u32::MAX;

pub struct Shared {
    pub v: [Af; N_PARAMS],
    pub q: EventQ,
    /// modulation cables in: AGE, TEMP, each -1..1
    pub ext: [Af; N_EXT],
    /// COLD START requested: restart the warm-up clock
    pub cold: AtomicU32,
    /// SERVICE requested: cancel the offset of every block
    pub trim: AtomicU32,
    pub panic: AtomicU32,
    /// DRAMA mode (opt-in, off at start, never saved in a preset): 0 off, 1 on
    pub drama: AtomicU32,
    /// SAFE RESET requested (the screen has already put the failed parts at wear 0)
    pub drama_reset: AtomicU32,
    /// the part each failure is on now (`block << 8 | part slot`, `NO_PIN` when none) and its severity, for the screen
    pub failed: [AtomicU32; 4],
    pub drama_sev: [Af; 4],
    pub peak: Af,
    pub voices: AtomicU32,
    /// readings for the screen: thermal rise of the pair transistors and of the divider resistors, kelvin
    pub rise: [Af; 3],
    /// the AGE and TEMP in force after the cables
    pub age_eff: Af,
    pub temp_eff: Af,
    pub serial_eff: AtomicU32,
    pub service_count: AtomicU32,
    /// V/Oct input in semitones (the audio thread writes it each block)
    pub voct: Af,
    /// the last key struck, what a bare Trig plays
    pub last_note: AtomicU32,
    /// every knob of the patch, block-major: `knob[block * MAXK + k]`
    pub knob: Vec<Af>,
    /// per-part wear overrides, `wear[block * PART_SLOTS + part]` (negative: follow AGE), and the REDRAW counters
    pub wear: Vec<Af>,
    pub redraw: Vec<AtomicU32>,
    /// which block knob each role control moves (`block << 8 | knob`, or `NO_PIN`)
    pub pin: [AtomicU32; N_PINS],
    /// the quality level in force after the overload policy, and the load it measured (1.0 is the whole budget)
    pub q_eff: AtomicU32,
    pub load: Af,
    /// seconds of audio the engine has rendered (the drift scope's time base: audio time, never the wall clock)
    pub time_s: Af,
}

impl Shared {
    pub fn new() -> Shared {
        let sh = Shared {
            v: std::array::from_fn(|i| Af::new(DEFS[i].def)),
            q: EventQ::new(),
            ext: std::array::from_fn(|_| Af::new(0.0)),
            cold: AtomicU32::new(0),
            trim: AtomicU32::new(0),
            panic: AtomicU32::new(0),
            drama: AtomicU32::new(0),
            drama_reset: AtomicU32::new(0),
            failed: std::array::from_fn(|_| AtomicU32::new(NO_PIN)),
            drama_sev: std::array::from_fn(|_| Af::new(0.0)),
            peak: Af::new(0.0),
            voices: AtomicU32::new(0),
            rise: std::array::from_fn(|_| Af::new(0.0)),
            age_eff: Af::new(0.0),
            temp_eff: Af::new(25.0),
            serial_eff: AtomicU32::new(1),
            service_count: AtomicU32::new(0),
            voct: Af::new(0.0),
            last_note: AtomicU32::new(60),
            knob: (0..MAX_BLOCKS * MAXK).map(|_| Af::new(0.5)).collect(),
            wear: (0..WEAR_SLOTS).map(|_| Af::new(-1.0)).collect(),
            redraw: (0..WEAR_SLOTS).map(|_| AtomicU32::new(0)).collect(),
            pin: std::array::from_fn(|_| AtomicU32::new(NO_PIN)),
            q_eff: AtomicU32::new(DEFAULT_QUALITY as u32),
            load: Af::new(0.0),
            time_s: Af::new(0.0),
        };
        sh.load_patch(&collections::build(0));
        sh
    }
    /// Mirrors a patch's knobs and role pins into the atomics the audio thread reads (UI thread).
    pub fn load_patch(&self, p: &Patch) {
        for a in &self.knob {
            a.set(0.5);
        }
        // a new patch is new parts: the overrides of the old one are gone (the supply's stay, it is the same unit)
        for s in 0..MAX_BLOCKS * PART_SLOTS {
            self.wear[s].set(-1.0);
            self.redraw[s].store(0, Relaxed);
        }
        for (b, n) in p.nodes.iter().enumerate().take(MAX_BLOCKS) {
            for k in 0..MAXK {
                self.knob[b * MAXK + k].set(n.knob[k]);
            }
        }
        for r in 0..N_PINS {
            match p.pins[r] {
                Some((b, k)) if b < p.nodes.len() => {
                    self.pin[r].store((b as u32) << 8 | k as u32, Relaxed);
                    self.set(P_PIN + r, p.nodes[b].knob[k]);
                }
                _ => self.pin[r].store(NO_PIN, Relaxed),
            }
        }
    }
    /// The local wear of part `i` of block `b` (the supply is block `MAX_BLOCKS`), if the player set one.
    pub fn part_wear(&self, b: usize, i: usize) -> Option<f32> {
        let w = self.wear.get(b * PART_SLOTS + i)?.get();
        (w >= 0.0).then_some(w)
    }
    /// `Some(w)`: this part wears `w` whatever AGE says (0 is NEW); `None`: it follows AGE again.
    pub fn set_part_wear(&self, b: usize, i: usize, w: Option<f32>) {
        if let Some(a) = self.wear.get(b * PART_SLOTS + i) {
            a.set(w.map_or(-1.0, |w| if w.is_finite() { w.clamp(0.0, 1.0) } else { 0.0 }));
        }
    }
    /// REDRAW: the part's tolerance is drawn again (another part of the same grade).
    pub fn redraw_part(&self, b: usize, i: usize) {
        if let Some(c) = self.redraw.get(b * PART_SLOTS + i) {
            c.fetch_add(1, Relaxed);
        }
    }
    /// REPLACE: a new part from the bin: wear 0 and a new draw.
    pub fn replace_part(&self, b: usize, i: usize) {
        self.set_part_wear(b, i, Some(0.0));
        self.redraw_part(b, i);
    }
    pub fn set_drama(&self, on: bool) {
        self.drama.store(u32::from(on), Relaxed);
    }
    pub fn drama_on(&self) -> bool {
        self.drama.load(Relaxed) != 0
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
    /// The environment the controls ask for, before cables.
    pub fn env_from_controls(&self) -> Env {
        Env { t_amb: self.val(P_TEMP), age: self.n(P_AGE), chaos: self.n(P_CHAOS), serial: self.val(P_SERIAL) as u32 }
    }
    /// The environment in force on the audio thread (cables applied); the screen reads it for its own model copy.
    pub fn env_now(&self) -> Env {
        Env { t_amb: self.temp_eff.get(), age: self.age_eff.get(), chaos: self.n(P_CHAOS), serial: self.serial_eff.load(Relaxed) }
    }
    pub fn rises(&self) -> super::model::expconv::Rises {
        super::model::expconv::Rises { q1: self.rise[0].get(), q2: self.rise[1].get(), res: self.rise[2].get() }
    }
    /// The block knob `k` of block `b` as the audio thread sees it.
    pub fn knob_n(&self, b: usize, k: usize) -> f32 {
        self.knob[b * MAXK + k].get()
    }
    /// Sets a block knob from the screen; a knob a role control points at moves that control too.
    pub fn set_knob(&self, b: usize, k: usize, n: f32) {
        let n = if n.is_finite() { n.clamp(0.0, 1.0) } else { 0.5 };
        self.knob[b * MAXK + k].set(n);
        for r in 0..N_PINS {
            if self.pin[r].load(Relaxed) == (b as u32) << 8 | k as u32 {
                self.set(P_PIN + r, n);
            }
        }
    }
}

impl Default for Shared {
    fn default() -> Self {
        Self::new()
    }
}

/// The overload policy (7.4): three blocks in a row over the budget step the quality down one level and, at ECO,
/// shed the quietest voice; two seconds under 70 % of the budget step back up toward the player's setting.
pub struct Overload {
    pub q: usize,
    bad: u32,
    good: f32,
}
impl Overload {
    pub fn new(q: usize) -> Overload {
        Overload { q, bad: 0, good: 0.0 }
    }
    /// `load` is the measured cost over the budget (above 1 is overload). Returns true when a voice must be shed.
    pub fn step(&mut self, setting: usize, load: f32, dt: f32) -> bool {
        self.q = self.q.min(setting);
        if load > 1.0 {
            self.good = 0.0;
            self.bad += 1;
            if self.bad >= 3 {
                self.bad = 0;
                if self.q > 0 {
                    self.q -= 1;
                } else {
                    return true;
                }
            }
        } else {
            self.bad = 0;
            if load < 0.7 {
                self.good += dt;
                if self.good >= 2.0 {
                    self.good = 0.0;
                    if self.q < setting {
                        self.q += 1;
                    }
                }
            } else {
                self.good = 0.0;
            }
        }
        false
    }
}

pub struct Engine {
    runner: Runner,
    env: Env,
    pair_a: ThermalNode,
    pair_b: ThermalNode,
    res: ThermalNode,
    ovl: Overload,
    drama: super::drama::Drama,
    /// a load to pretend for the next call (tests of the policy)
    pub fake_load: Option<f32>,
}

impl Engine {
    pub fn new(_sr: f32) -> Engine {
        Engine::with_handover(_sr, Handover::new())
    }
    pub fn with_handover(_sr: f32, ho: Arc<Handover>) -> Engine {
        let g = compile(&collections::build(0), 1, VOICE_BUDGET).expect("the reference patch compiles");
        let mut e = Engine {
            runner: Runner::new(g, ho),
            env: Env::NEW,
            pair_a: ThermalNode::new(TAU_PAIR_S, RISE_PAIR_K),
            pair_b: ThermalNode::new(TAU_PAIR_B_S, RISE_PAIR_K),
            res: ThermalNode::new(TAU_RES_S, RISE_RES_K),
            ovl: Overload::new(DEFAULT_QUALITY),
            drama: super::drama::Drama::new(),
            fake_load: None,
        };
        e.settle();
        e
    }

    fn settle(&mut self) {
        self.pair_a.settle();
        self.pair_b.settle();
        self.res.settle();
    }

    pub fn play(&mut self, note: u8, vel: u8, on: bool) {
        if on {
            self.runner.graph_mut().note_on(note, vel as f32 / 127.0);
        } else {
            self.runner.graph_mut().note_off(note);
        }
    }

    pub fn process(&mut self, sh: &Shared, buf: &mut [f32], channels: usize, rate: f32) {
        if !rate.is_finite() || rate < 1000.0 || channels == 0 {
            return;
        }
        let started = std::time::Instant::now();
        let frames = buf.len() / channels;
        let setting = sh.pick(P_QUALITY).min(QUALITY_CTRL_HZ.len() - 1);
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
        sh.age_eff.set(self.env.age);
        sh.temp_eff.set(self.env.t_amb);
        sh.serial_eff.store(serial, Relaxed);
        if sh.pick(P_WARM) != 1 {
            self.settle();
        } else {
            let dt = frames as f32 / rate;
            self.pair_a.step(dt);
            self.pair_b.step(dt);
            self.res.step(dt);
        }
        if sh.cold.swap(0, Relaxed) != 0 {
            self.pair_a.cold();
            self.pair_b.cold();
            self.res.cold();
        }
        sh.rise[0].set(self.pair_a.rise());
        sh.rise[1].set(self.pair_b.rise());
        sh.rise[2].set(self.res.rise());
        if sh.trim.swap(0, Relaxed) != 0 {
            self.runner.graph_mut().service();
            sh.service_count.fetch_add(1, Relaxed);
        }
        if sh.panic.swap(0, Relaxed) != 0 {
            self.runner.graph_mut().all_off();
        }
        while let Some((kind, note, vel)) = sh.q.pop() {
            self.play(note, vel, kind == EV_ON);
        }
        // knobs and role pins the screen set
        {
            let g = self.runner.graph_mut();
            if g.serial != serial {
                g.reseed(serial);
            }
            for b in 0..g.blocks() {
                for k in 0..MAXK {
                    g.set_knob(b, k, sh.knob[b * MAXK + k].get());
                }
            }
            for r in 0..N_PINS {
                let m = sh.pin[r].load(Relaxed);
                if m != NO_PIN {
                    let (b, k) = ((m >> 8) as usize, (m & 255) as usize);
                    if b < g.blocks() && k < MAXK {
                        let n = sh.n(P_PIN + r);
                        g.set_knob(b, k, n);
                        sh.knob[b * MAXK + k].set(n);
                    }
                }
            }
        }
        {
            let (mut w, mut rd) = ([0.0f32; WEAR_SLOTS], [0u32; WEAR_SLOTS]);
            for s in 0..WEAR_SLOTS {
                w[s] = sh.wear[s].get();
                rd[s] = sh.redraw[s].load(Relaxed);
            }
            self.runner.graph_mut().apply_parts(&w, &rd);
        }
        let drama_on = sh.drama_on();
        if drama_on {
            if sh.drama_reset.swap(0, Relaxed) != 0 {
                self.drama.begin_reset();
            }
        } else {
            sh.drama_reset.store(0, Relaxed);
            if self.drama.sev != [0.0; 4] || self.drama.resetting() || self.drama.cents != 0.0 {
                self.drama.clear();
                for k in 0..4 {
                    sh.failed[k].store(NO_PIN, Relaxed);
                    sh.drama_sev[k].set(0.0);
                }
            }
        }
        let vo = sh.voct.get() + if drama_on { self.drama.cents / 100.0 } else { 0.0 };
        let q_eff = self.ovl.q;
        let level = sh.n(P_LEVEL);
        let th = super::model::expconv::Rises { q1: self.pair_a.rise(), q2: self.pair_b.rise(), res: self.res.rise() };
        let (mut l, mut r) = ([0.0f32; 512], [0.0f32; 512]);
        let mut peak = 0.0f32;
        let mut done = 0;
        while done < frames {
            let n = (frames - done).min(512);
            let p = Render {
                env: &self.env,
                th: &th,
                sr: rate,
                level,
                voct: if vo.is_finite() { vo.clamp(-120.0, 120.0) } else { 0.0 },
                rail: 1.0,
                ctrl_hz: QUALITY_CTRL_HZ[q_eff],
                quality: q_eff,
            };
            self.runner.render(&p, &mut l[..n], &mut r[..n]);
            if drama_on {
                let scan = self.runner.graph().drama_scan(&self.env);
                let st = self.drama.process(&scan, serial, self.env.t_amb, rate, &mut l[..n], &mut r[..n]);
                if st.cleared {
                    self.runner.graph_mut().all_off();
                }
            }
            for k in 0..n {
                let (a, b) = (if l[k].is_finite() { l[k] } else { 0.0 }, if r[k].is_finite() { r[k] } else { 0.0 });
                let frame = &mut buf[(done + k) * channels..(done + k + 1) * channels];
                if channels == 1 {
                    frame[0] = 0.5 * (a + b);
                } else {
                    frame[0] = a;
                    frame[1] = b;
                    for x in frame.iter_mut().skip(2) {
                        *x = 0.5 * (a + b);
                    }
                }
                peak = peak.max(a.abs().max(b.abs()));
            }
            done += n;
        }
        if drama_on {
            for k in 0..4 {
                sh.failed[k].store(self.drama.failed[k].map_or(NO_PIN, |(b, p)| (b as u32) << 8 | p as u32), Relaxed);
                sh.drama_sev[k].set(self.drama.sev[k]);
            }
        }
        sh.peak.set(peak);
        sh.voices.store(self.runner.graph().active_voices() as u32, Relaxed);
        // overload: measured cost over the slice of the core Circuits may use
        let load = self.fake_load.unwrap_or_else(|| started.elapsed().as_secs_f32() / (frames as f32 / rate) / CPU_BUDGET);
        if self.ovl.step(setting, load, frames as f32 / rate) {
            self.runner.graph_mut().shed_voice();
        }
        sh.q_eff.store(self.ovl.q as u32, Relaxed);
        sh.load.set(load);
        sh.time_s.set(sh.time_s.get() + frames as f32 / rate);
    }

    /// The pitch error in cents of the first oscillator in voice `v` now (tests and the screen).
    pub fn pitch_error_cents(&self, v: usize) -> f32 {
        let g = self.runner.graph();
        (0..g.blocks()).find_map(|b| g.unit(v, b).and_then(|u| u.pitch_error_cents())).unwrap_or(0.0)
    }
}
