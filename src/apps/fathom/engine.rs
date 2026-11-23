//! The audio engine: tape loops on a shared tape clock, then the echo chain and the reverb, with a scene timeline,
//! the weather macro, a seeded drift and the events (hit, breath, rise, wash, hall, void).
//!
//! Everything is allocated in `new`. `run` allocates nothing, takes no lock, does no file IO and cannot panic on
//! the values it is given (every setting is clamped where it is read). Clocks are integer sample counts. A voice is a
//! position in its loop (in tape samples, 32 kHz); the tape clock advances every voice by the tape speed, so all loops
//! move together and keep their phase relationship; a loop is a whole number of tape samples.

use super::horizon::walk;
use super::model::*;
use super::render::Rng;
use super::shared::*;
use super::space::*;
use crate::apps::pedalboard::dsp::{flush, knee, OnePole, Shifter, Svf};
use std::f32::consts::TAU;
use std::sync::atomic::Ordering::*;
use std::sync::Arc;

pub const CHUNK: usize = 512;
const SUB: usize = 32;
/// Tape samples a phrase may be edged by before a bank is switched (the switch happens in the silence around it).
const GUARD: f64 = 0.06 * TAPE_RATE;
pub const FADE_OUT_S: f32 = 90.0;
const AGE_CAP: u32 = 24;

#[inline]
fn pw3(w: f32, a: [f32; 3]) -> f32 {
    let w = w.clamp(0.0, 1.0);
    if w < 0.5 {
        a[0] + (a[1] - a[0]) * w * 2.0
    } else {
        a[1] + (a[2] - a[1]) * (w - 0.5) * 2.0
    }
}

/// What the weather does at calm, haze and squall (the three anchors of every curve).
pub const W_SIZE: [f32; 3] = [0.85, 1.0, 1.45];
pub const W_DECAY: [f32; 3] = [0.8, 1.0, 1.7];
pub const W_TONE: [f32; 3] = [0.7, 1.0, 1.6];
pub const W_BED: [f32; 3] = [0.0, 0.03, 0.14];
pub const W_WOBBLE: [f32; 3] = [0.0, 0.15, 0.55];
pub const W_DENSITY: [f32; 3] = [-0.15, 0.0, 0.25];

/// A scale 0..1 amount applied to a curve's departure from 1 (or from 0 for the bed).
#[inline]
fn amt(m: f32, a: f32) -> f32 {
    1.0 + (m - 1.0) * a
}

struct Voice {
    pos: f64,
    len: f64,
    start: f64,
    used: usize,
    bank: usize,
    have: bool,
    cycle: u64,
    age_n: u32,
    requested: bool,
    lp: f32,
    lp2: f32,
    g: f32,
    gl: f32,
    gr: f32,
    gate: f32,
    wow: f32,
    flut: f32,
    hold_pos: f64,
    cue_seen: u32,
    meter: f32,
    prev_rel: f64,
    // computed each sub-block
    step: f64,
    lp_a: f32,
    g_t: f32,
    gl_t: f32,
    gr_t: f32,
    gate_k: f32,
    wow_d: f32,
    on: bool,
}

impl Voice {
    fn new() -> Voice {
        Voice {
            pos: 0.0,
            len: 1.0e9,
            start: 0.0,
            used: 0,
            bank: 0,
            have: false,
            cycle: 0,
            age_n: 0,
            requested: false,
            lp: 0.0,
            lp2: 0.0,
            g: 0.0,
            gl: 0.0,
            gr: 0.0,
            gate: 1.0,
            wow: 0.0,
            flut: 0.0,
            hold_pos: 0.0,
            cue_seen: 0,
            meter: 0.0,
            prev_rel: -1.0,
            step: 0.0,
            lp_a: 0.5,
            g_t: 0.0,
            gl_t: 0.0,
            gr_t: 0.0,
            gate_k: 1.0,
            wow_d: 0.0,
            on: false,
        }
    }
}

struct Hit {
    t: f32,
    ph: f32,
    lp: f32,
}

struct Rise {
    t: f32,
    dur: f32,
    on: bool,
    ph: f32,
    f: Svf,
    arg_hit: bool,
}

/// BREATH: the reverb send swells, the tail freezes, then it lets go.
struct Breath {
    t: f32,
    on: bool,
}

const BREATH_S: f32 = 24.0;
const WASH_S: f32 = 40.0;
const OVERRIDE_S: f32 = 90.0;

#[derive(Clone, Copy, Default)]
struct Ctl {
    size: f32,
    rt60: f32,
    damp_hz: f32,
    pre: f32,
    shimmer: f32,
    rmix: f32,
    tail: usize,
    freeze: bool,
    send: f32,
    level: f32,
    bed: f32,
    tone: f32,
    wob: f32,
    dens: f32,
    swell: f32,
    emix: f32,
    ecross: f32,
    drift: f32,
    ldrift: f32,
    hl: f32,
    hr: f32,
}

pub struct Engine {
    sr: f32,
    tape: Arc<Tape>,
    v: [Voice; NV],
    chain: Chain,
    rev: Reverb,
    lock: [Shifter; 4],
    lock_m: f32,
    scene_n: u64,
    wall_n: u64,
    epoch_seen: u32,
    seek_seen: u32,
    ev_idx: usize,
    lanes: [[(f32, f32); NODES]; LANES],
    ln: [usize; LANES],
    evs: [(f32, u8, u8); EVENTS],
    en: usize,
    pg: f32,
    speed: f32,
    hold_amt: f32,
    hold_was: bool,
    grain: f32,
    bed: [(Rng, f32, f32); 2],
    hit: Hit,
    rise: Rise,
    breath: Breath,
    wash_t: f32,
    tail_ov: Option<(usize, f32)>,
    fire_seen: [u32; 8],
    rng: Rng,
    ctl: Ctl,
    idle_n: u64,
    flushing: Option<usize>,
    panic_seen: u32,
    blocks: u64,
    fade: f32,
    ended: bool,
    echo_wet: [OnePole; 2],
    walk_cache: [[f32; 5]; NV],
}

impl Engine {
    pub fn new(sr: f32, tape: Arc<Tape>) -> Engine {
        let sr = sr.clamp(8000.0, 192_000.0);
        let win = (sr * 0.05) as usize;
        Engine {
            sr,
            tape,
            v: std::array::from_fn(|_| Voice::new()),
            chain: Chain::new(sr),
            rev: Reverb::new(sr),
            lock: std::array::from_fn(|_| Shifter::new(win)),
            lock_m: 0.0,
            scene_n: 0,
            wall_n: 0,
            epoch_seen: 0,
            seek_seen: 0,
            ev_idx: 0,
            lanes: [[(0.0, 0.0); NODES]; LANES],
            ln: [0; LANES],
            evs: [(0.0, 0, 0); EVENTS],
            en: 0,
            pg: 0.0,
            speed: 1.0,
            hold_amt: 0.0,
            hold_was: false,
            grain: 0.0,
            bed: [(Rng::new(11), 0.0, 0.0), (Rng::new(23), 0.0, 0.0)],
            hit: Hit { t: 99.0, ph: 0.0, lp: 0.0 },
            rise: Rise { t: 0.0, dur: 20.0, on: false, ph: 0.0, f: Svf::new(300.0, 2.0, sr), arg_hit: true },
            breath: Breath { t: 0.0, on: false },
            wash_t: 1.0e9,
            tail_ov: None,
            fire_seen: [0; 8],
            rng: Rng::new(5),
            ctl: Ctl::default(),
            idle_n: 0,
            flushing: None,
            panic_seen: 0,
            blocks: 0,
            fade: 1.0,
            ended: false,
            echo_wet: std::array::from_fn(|_| OnePole::lp(9000.0, sr)),
            walk_cache: [[0.0; 5]; NV],
        }
    }

    pub fn set_rate(&mut self, sr: f32) {
        if sr.is_finite() && (sr - self.sr).abs() > 1.0 && sr > 8000.0 {
            // the engine is built for one rate; a device that changes it gets a fresh engine from the processor
        }
    }
    pub fn rate(&self) -> f32 {
        self.sr
    }

    /// Where the scene clock is, seconds.
    pub fn scene_seconds(&self) -> f64 {
        self.scene_n as f64 / self.sr as f64
    }

    fn restart(&mut self, sh: &Shared) {
        self.scene_n = 0;
        self.ev_idx = 0;
        self.fade = 1.0;
        self.ended = false;
        sh.out.ended.store(false, Relaxed);
        self.breath.on = false;
        self.rise.on = false;
        self.wash_t = 1.0e9;
        self.tail_ov = None;
        self.rng = Rng::new(sh.seed.load(Relaxed) ^ 0x1234_5678);
        for v in 0..NV {
            let vs = &mut self.v[v];
            vs.pos = 0.0;
            vs.cycle = 0;
            vs.age_n = 0;
            vs.requested = false;
            vs.gate = 1.0;
            vs.lp = 0.0;
            vs.lp2 = 0.0;
            vs.prev_rel = -1.0;
            vs.cue_seen = sh.cue[v].load(Relaxed);
        }
    }

    fn seek(&mut self, secs: f32) {
        let s = if secs.is_finite() { secs.max(0.0) } else { 0.0 };
        self.scene_n = (s as f64 * self.sr as f64) as u64;
        self.ev_idx = 0;
        let len_s = 1.0;
        let _ = len_s;
    }

    /// One block: the left and right output are written (not added).
    pub fn run(&mut self, sh: &Shared, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        let mut done = 0;
        while done < n {
            let m = (n - done).min(SUB);
            self.sub(sh, &mut l[done..done + m], &mut r[done..done + m]);
            done += m;
        }
        sh.out.blocks.fetch_add(1, Relaxed);
    }

    fn fire(&mut self, sh: &Shared, kind: Ev, arg: u8) {
        sh.out.events.fetch_add(1, Relaxed);
        sh.out.last_event.store(kind as u32, Relaxed);
        match kind {
            Ev::Mode => {
                sh.eff_mode.store(arg.min(15) as i32, Relaxed);
            }
            Ev::Hit => {
                self.hit = Hit { t: 0.0, ph: 0.0, lp: 0.0 };
                sh.out.hits.fetch_add(1, Relaxed);
            }
            Ev::Breath => {
                self.breath = Breath { t: 0.0, on: true };
            }
            Ev::Rise => {
                self.rise = Rise { t: 0.0, dur: 20.0, on: true, ph: 0.0, f: Svf::new(200.0, 2.0, self.sr), arg_hit: true };
            }
            Ev::Wash => {
                self.wash_t = 0.0;
            }
            Ev::Hall => {
                self.tail_ov = Some((2, OVERRIDE_S));
            }
            Ev::Void => {
                self.tail_ov = Some((3, OVERRIDE_S));
            }
        }
    }

    fn sub(&mut self, sh: &Shared, ol: &mut [f32], or: &mut [f32]) {
        let n = ol.len();
        let sr = self.sr;
        let dt = n as f32 / sr;
        let playing = sh.playing.load(Relaxed);
        // ---- commands from the screen
        let ep = sh.epoch.load(Relaxed);
        if ep != self.epoch_seen {
            self.epoch_seen = ep;
            self.restart(sh);
        }
        let sg = sh.seek_gen.load(Relaxed);
        if sg != self.seek_seen {
            self.seek_seen = sg;
            let s = sh.seek.get();
            self.seek(s);
            let len_s = (sh.get(G_LEN) as f32 * 60.0).max(1.0);
            let t = self.scene_n as f32 / sr / len_s;
            self.ev_idx = (0..self.en).take_while(|k| self.evs[*k].0 < t).count();
        }
        let pn = sh.panic.load(Relaxed);
        if pn != self.panic_seen {
            self.panic_seen = pn;
            self.flushing = Some(0);
            sh.playing.store(false, Relaxed);
            self.breath.on = false;
            self.rise.on = false;
            self.hit.t = 99.0;
            self.wash_t = 1.0e9;
            self.tail_ov = None;
            for v in self.v.iter_mut() {
                v.g = 0.0;
            }
        }
        if let Some(from) = self.flushing {
            // muted while the long lines are wiped, a slice a block
            self.rev.clear();
            let next = self.chain.clear_part(from, 12_000);
            self.flushing = next;
            ol.fill(0.0);
            or.fill(0.0);
            self.pg = 0.0;
            self.idle_n = 0;
            return;
        }
        let mut lanes_ok = true;
        {
            let mut lanes = self.lanes;
            let mut ln = self.ln;
            let mut evs = self.evs;
            let mut en = self.en;
            if sh.scene.get(&mut lanes, &mut ln, &mut evs, &mut en) {
                self.lanes = lanes;
                self.ln = ln;
                self.evs = evs;
                self.en = en;
            } else {
                lanes_ok = false;
            }
        }
        let _ = lanes_ok;
        // ---- idle: stopped and the tail is gone
        if !playing && self.pg < 0.001 && self.idle_n as f32 > sr * 1.5 && !self.breath.on && !self.rise.on && self.hit.t > 20.0 {
            ol.fill(0.0);
            or.fill(0.0);
            sh.out.peak.set(0.0);
            return;
        }
        // ---- scene clock and events
        let len_s = (sh.get(G_LEN) as f32 * 60.0).max(60.0);
        let runs = sh.get(G_RUNS) != 0;
        if playing {
            self.scene_n += n as u64;
            self.wall_n += n as u64;
        }
        let mut scene_t = self.scene_n as f32 / sr;
        if runs && playing {
            if scene_t >= len_s {
                match sh.get(G_END) {
                    2 => {
                        self.scene_n %= (len_s * sr) as u64;
                        scene_t = self.scene_n as f32 / sr;
                        self.ev_idx = 0;
                    }
                    0 => {
                        let over = scene_t - len_s;
                        self.fade = (1.0 - over / FADE_OUT_S).clamp(0.0, 1.0);
                        if self.fade <= 0.0 && !self.ended {
                            self.ended = true;
                            sh.out.ended.store(true, Relaxed);
                            sh.playing.store(false, Relaxed);
                        }
                    }
                    _ => {}
                }
            } else {
                self.fade = 1.0;
            }
            while self.ev_idx < self.en && self.evs[self.ev_idx].0 * len_s <= scene_t {
                let (_, k, a) = self.evs[self.ev_idx];
                self.ev_idx += 1;
                self.fire(sh, Ev::from_u8(k), a);
            }
        } else if !playing {
            // stopped: the fade state of a finished scene stays until restart
        }
        for k in 0..8 {
            let c = sh.fire[k].load(Relaxed);
            let mut seen = self.fire_seen[k];
            let mut guard = 0;
            while seen != c && guard < 4 {
                seen = seen.wrapping_add(1);
                guard += 1;
                self.fire(sh, Ev::from_u8(k as u8), 0);
            }
            self.fire_seen[k] = c;
        }
        let frac = (scene_t / len_s).clamp(0.0, 1.0);
        sh.out.scene_t.set(scene_t);
        sh.out.scene_frac.set(frac);
        sh.out.clock_s.set((self.wall_n as f64 / sr as f64) as f32);

        // ---- the macros
        let lane = |s: &Self, l: usize| lane_value(&s.lanes[l][..s.ln[l].max(1)], frac);
        let (w0, dp0, li0, dn0) = if runs { (lane(self, 0), lane(self, 1), lane(self, 2), lane(self, 3)) } else { (sh.get(G_WEATHER) as f32 / 100.0, 0.5, 0.5, 1.0) };
        let nud = |k: usize| sh.nudge[k].get();
        let w = (w0 + if runs { nud(0) } else { 0.0 } + sh.weather_in.get()).clamp(0.0, 1.0);
        let dp = (dp0 + nud(1)).clamp(0.0, 1.0);
        let light_in = sh.light.get().clamp(0.0, 1.0);
        let lamt = sh.get(G_LAMT) as f32 / 100.0;
        let li = (li0 + nud(2)).clamp(0.0, 1.0);
        let dn = (dn0 + nud(3) + amt(pw3(w, W_DENSITY) + 1.0, sh.get(G_WDENS) as f32 / 100.0) - 1.0).clamp(0.0, 1.0);
        sh.out.weather.set(w);
        sh.out.depth.set(dp);
        sh.out.light.set(li);
        sh.out.density.set(dn);
        sh.density.set(dn);
        let hl = sh.hands[0].get().clamp(0.0, 1.0) * sh.get(G_LHAND) as f32 / 100.0;
        let hr = sh.hands[1].get().clamp(0.0, 1.0) * sh.get(G_RHAND) as f32 / 100.0;

        // events in flight
        let mut send = 1.0f32;
        let mut freeze_ov = false;
        if self.breath.on {
            self.breath.t += dt;
            let t = self.breath.t;
            if t < 6.0 {
                send = 1.0 + 1.4 * (t / 6.0);
            } else if t < 16.0 {
                send = 2.4;
                freeze_ov = true;
            } else if t < BREATH_S {
                send = 2.4 - 1.4 * ((t - 16.0) / 8.0);
            } else {
                self.breath.on = false;
            }
        }
        let mut wash = 0.0;
        if self.wash_t < WASH_S {
            self.wash_t += dt;
            let t = self.wash_t;
            wash = if t < 8.0 { t / 8.0 } else if t < 28.0 { 1.0 } else { (1.0 - (t - 28.0) / 12.0).max(0.0) };
        }
        let mut tail = sh.get(G_TAIL) as usize;
        if let Some((t, left)) = self.tail_ov {
            tail = t;
            let left = left - dt;
            self.tail_ov = if left > 0.0 { Some((t, left)) } else { None };
        }
        sh.out.tail.store(tail as u32, Relaxed);

        let wsz = sh.get(G_WSIZE) as f32 / 100.0;
        let wdc = sh.get(G_WDECAY) as f32 / 100.0;
        let wtn = sh.get(G_WTONE) as f32 / 100.0;
        let wbd = sh.get(G_WBED) as f32 / 100.0;
        let wwb = sh.get(G_WWOB) as f32 / 100.0;
        let size = sh.get(G_SIZE) as f32 / 100.0 * amt(pw3(w, W_SIZE), wsz) * 2f32.powf((dp - 0.5) * 0.6) * (1.0 + 0.35 * hl) * (1.0 + 0.3 * wash);
        let rt60 = (sh.get(G_DECAY) as f32 * amt(pw3(w, W_DECAY), wdc) * 2f32.powf((dp - 0.5) * 2.0) * (1.0 + hl) * (1.0 + 0.6 * wash)).clamp(1.0, 200.0);
        let tone = amt(pw3(w, W_TONE), wtn) * 2f32.powf((li - 0.5) * 2.0) * (1.0 + hr) * (1.0 + 0.6 * light_in * lamt);
        let damp0 = sh.get(G_DAMP) as f32 / 100.0;
        let damp_hz = (14_000.0 * (1200.0f32 / 14_000.0).powf(damp0) * tone.powf(0.8)).clamp(400.0, 16_000.0);
        let swell_k = (1.0 - 0.4 * ((w - 0.5) * 2.0).max(0.0)).max(0.2);
        let c = Ctl {
            size,
            rt60,
            damp_hz,
            pre: sh.get(G_PRE) as f32 / 1000.0,
            shimmer: (sh.get(G_SHIMMER) as f32 / 100.0 + 0.4 * hr + (li - 0.5) * 0.3).clamp(0.0, 1.0),
            rmix: (sh.get(G_RMIX) as f32 / 100.0 + 0.25 * hl + (dp - 0.5) * 0.3 + 0.15 * wash).clamp(0.0, 1.0),
            tail,
            freeze: sh.get(G_FREEZE) != 0 || freeze_ov,
            send,
            level: sh.get(G_LEVEL) as f32 / 100.0,
            bed: pw3(w, W_BED) * wbd,
            tone,
            wob: pw3(w, W_WOBBLE) * wwb,
            dens: dn,
            swell: sh.get(G_SWELL) as f32 * TAIL_SWELL[tail.min(3)] * swell_k,
            emix: sh.get(G_EMIX) as f32 / 100.0,
            ecross: sh.get(G_ECROSS) as f32 / 100.0,
            drift: sh.get(G_DRIFT) as f32 / 100.0,
            ldrift: sh.get(G_LDRIFT) as f32 * 0.0001,
            hl,
            hr,
        };
        self.ctl = c;
        sh.out.freeze.store(c.freeze, Relaxed);
        self.rev.set(&RevP { size: c.size, rt60: c.rt60, damp_hz: c.damp_hz, pre: c.pre, shimmer: c.shimmer, freeze: c.freeze, tail: c.tail });
        // the squall's hits
        if w > 0.8 && playing {
            let rate = (w - 0.8) / 0.2 * (1.0 / 30.0) * (sh.get(G_WDENS) as f32 / 100.0);
            if self.rng.uni() < rate * dt {
                self.fire(sh, Ev::Hit, 0);
            }
        }

        // ---- tape speed and the transport
        let target = if sh.hold.load(Relaxed) { 0.0 } else { sh.speed.get().clamp(-2.0, 2.0) };
        let ks = 1.0 - (-dt / 0.08).exp();
        self.speed += (target - self.speed) * ks;
        sh.out.speed.set(self.speed);
        let pgt = if playing { 1.0 } else { 0.0 };
        self.pg += (pgt - self.pg) * (1.0 - (-dt / 0.2).exp());
        if !playing && self.pg < 0.001 {
            self.pg = 0.0;
        }
        let hold_t = if sh.hold.load(Relaxed) { 1.0 } else { 0.0 };
        self.hold_amt += (hold_t - self.hold_amt) * (1.0 - (-dt / 0.25).exp());
        let holding = self.hold_amt > 0.004;
        let hold_new = holding && !self.hold_was;
        self.hold_was = holding;

        // ---- voices: set up
        let nv = sh.get(G_VOICES) as usize;
        let seed = sh.seed.load(Relaxed);
        let t_wall = self.wall_n as f64 / sr as f64;
        let recompute_walk = self.blocks % 8 == 0;
        self.blocks += 1;
        let wavg = c.drift;
        let mut count_active = 0usize;
        for v in 0..NV {
            let active = sh.active(v);
            if active {
                count_active += 1;
            }
            let order = count_active.saturating_sub(1);
            let vs = &mut self.v[v];
            vs.on = active;
            // a length change takes hold at the next wrap
            let lens = sh.len_samples(v) as f64;
            if vs.len != lens && (vs.pos >= lens || !vs.have || vs.len > 1.0e8) {
                vs.len = lens;
                if vs.pos >= lens {
                    vs.pos = 0.0;
                }
            }
            if vs.len > 1.0e8 {
                vs.len = lens;
            }
            // cue: the phrase starts now
            let cue = sh.cue[v].load(Relaxed);
            if cue != vs.cue_seen {
                vs.cue_seen = cue;
                vs.pos = (vs.start - 0.02 * TAPE_RATE).max(0.0);
                vs.age_n = 0;
                vs.gate = 0.0;
            }
            // the bank: taken only in the silence around the phrase
            let link = &sh.link[v];
            let silent = !vs.have || vs.pos < vs.start - GUARD || vs.pos > vs.start + vs.used as f64 + GUARD;
            if silent {
                let done = link.done.load(Acquire);
                if done != link.consumed.load(Relaxed) && done != 0 {
                    let b = (link.ready_bank.load(Relaxed) & 1) as usize;
                    vs.bank = b;
                    vs.used = (link.len[b].load(Relaxed) as usize).min(MAX_PHRASE);
                    vs.have = vs.used > 0;
                    vs.age_n = 0;
                    vs.requested = false;
                    link.serving.store(b as u8, Release);
                    link.consumed.store(done, Release);
                }
            }
            // where the phrase sits in the loop
            let free = (vs.len - vs.used as f64 - MIN_GAP_S as f64 * TAPE_RATE).max(0.0);
            vs.start = sh.vget(v, V_OFFSET) as f64 / 100.0 * free;
            // re-roll: once the phrase has gone by, ask for the next
            if vs.have && !vs.requested && sh.vget(v, V_PASS) == 1 && vs.pos > vs.start + vs.used as f64 && link.req.load(Relaxed) == link.done.load(Relaxed) {
                link.pass.fetch_add(1, Relaxed);
                link.req.fetch_add(1, AcqRel);
                vs.requested = true;
            }
            // drift
            if recompute_walk {
                let ch = (v * 5) as u32;
                self.walk_cache[v] = [walk(seed, ch, t_wall), walk(seed, ch + 1, t_wall), walk(seed, ch + 2, t_wall), walk(seed, ch + 3, t_wall), walk(seed, ch + 4, t_wall)];
            }
            let wk = self.walk_cache[v];
            let age_s = sh.vget(v, V_AGE) as f32 / 100.0;
            let a = (age_s * (1.0 - (-(vs.age_n as f32) / 6.0).exp()) + 0.25 * c.wob).clamp(0.0, 1.0);
            // the speed: tape speed, the length drift and the pitch drift (a loop that is a little long is a little slow)
            let cents = wk[1] * 14.0 * wavg;
            let rate_m = (1.0 + wk[0] as f64 * c.ldrift as f64) * 2f64.powf(cents as f64 / 1200.0);
            vs.step = self.speed as f64 * (TAPE_RATE / sr as f64) * rate_m;
            vs.wow_d = 0.004 * a + 0.003 * c.wob;
            // the age: each pass is darker
            let cut = (14_000.0 * (900.0f32 / 14_000.0).powf(a.powf(0.8)) * c.tone.powf(0.9) * 2f32.powf(wk[4] * 0.5 * wavg)).clamp(250.0, 17_000.0);
            vs.lp_a = 1.0 - (-TAU * cut / sr).exp();
            // gain, pan
            let pres = {
                // the density lane lets voices in and out one at a time
                let x = dn * (nv.max(2) - 1) as f32 + 1.0 - order as f32;
                (x.clamp(0.0, 1.0)).powi(2) * (3.0 - 2.0 * x.clamp(0.0, 1.0)) / (x.clamp(0.0, 1.0).max(1e-6))
            };
            let pres = if nv <= 1 { 1.0 } else { pres.min(1.0) };
            let lvl = sh.vget(v, V_LEVEL) as f32 / 100.0 * 2f32.powf(wk[2] * 0.25 * wavg) * (1.0 - 0.45 * a);
            let muted = sh.mute[v].load(Relaxed);
            vs.g_t = if active && !muted { lvl * pres * self.pg * 0.5 } else { 0.0 };
            let pan = (sh.vget(v, V_PAN) as f32 / 100.0 + wk[3] * 0.25 * wavg + 0.25 * a * (TAU * (t_wall as f32 * 0.043 + v as f32 * 0.37)).sin()).clamp(-1.0, 1.0);
            let ang = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
            vs.gl_t = ang.cos();
            vs.gr_t = ang.sin();
            vs.gate_k = if c.swell > 0.05 { 1.0 / (c.swell * sr) } else { 1.0 };
        }
        // the voices, one after the other over the sub-block
        let mut dl = [0.0f32; SUB];
        let mut dr = [0.0f32; SUB];
        let mut sl = [0.0f32; SUB];
        let mut sr_ = [0.0f32; SUB];
        let tape = Arc::clone(&self.tape);
        let gk = 1.0 - (-1.0 / (0.05 * sr)).exp();
        let grain_inc = 1.0 / (0.28 * sr);
        for v in 0..NV {
            let vs = &mut self.v[v];
            if hold_new {
                vs.hold_pos = vs.pos;
            }
            let mut ph_g = self.grain;
            if !vs.on || !vs.have && vs.g < 1e-5 && vs.g_t < 1e-5 {
                vs.g += (vs.g_t - vs.g) * 0.0;
                if !vs.on {
                    continue;
                }
            }
            let moving = self.pg > 0.002;
            for i in 0..n {
                if moving {
                    vs.wow += TAU * 0.55 / sr;
                    vs.flut += TAU * 6.3 / sr;
                    if vs.wow > TAU {
                        vs.wow -= TAU;
                    }
                    if vs.flut > TAU {
                        vs.flut -= TAU;
                    }
                    let m = 1.0 + vs.wow_d as f64 * (vs.wow.sin() + 0.4 * vs.flut.sin()) as f64;
                    vs.pos += vs.step * m;
                    if vs.pos >= vs.len {
                        vs.pos -= vs.len;
                        vs.cycle += 1;
                        vs.age_n = (vs.age_n + 1).min(AGE_CAP);
                        vs.requested = false;
                    } else if vs.pos < 0.0 {
                        vs.pos += vs.len;
                        vs.cycle += 1;
                    }
                }
                vs.g += (vs.g_t - vs.g) * gk;
                vs.gl += (vs.gl_t - vs.gl) * gk;
                vs.gr += (vs.gr_t - vs.gr) * gk;
                let mut x = 0.0f32;
                if vs.have {
                    let rel = vs.pos - vs.start;
                    if vs.prev_rel < 0.0 && rel >= 0.0 && vs.prev_rel > -(vs.len * 0.5) {
                        vs.gate = if vs.gate_k < 1.0 { 0.0 } else { 1.0 };
                    }
                    vs.prev_rel = rel;
                    if rel >= 0.0 && rel < vs.used as f64 {
                        x = read(&tape, v, vs.bank, vs.used, rel);
                    }
                    if self.hold_amt > 0.004 {
                        ph_g += grain_inc;
                        if ph_g >= 1.0 {
                            ph_g -= 1.0;
                        }
                        let hp = vs.hold_pos - vs.start;
                        let a_pos = hp - 0.14 * TAPE_RATE + ph_g as f64 * 0.28 * TAPE_RATE;
                        let pb = (ph_g + 0.5).fract();
                        let b_pos = hp - 0.14 * TAPE_RATE + pb as f64 * 0.28 * TAPE_RATE;
                        let wa = (std::f32::consts::PI * ph_g).sin().powi(2);
                        let wb = (std::f32::consts::PI * pb).sin().powi(2);
                        let ga = if a_pos >= 0.0 && a_pos < vs.used as f64 { read(&tape, v, vs.bank, vs.used, a_pos) } else { 0.0 };
                        let gb = if b_pos >= 0.0 && b_pos < vs.used as f64 { read(&tape, v, vs.bank, vs.used, b_pos) } else { 0.0 };
                        x = x * (1.0 - self.hold_amt) + (ga * wa + gb * wb) * self.hold_amt;
                    }
                }
                if x != 0.0 || vs.lp.abs() > 1e-9 || vs.lp2.abs() > 1e-9 {
                    vs.lp = flush(vs.lp + vs.lp_a * (x - vs.lp));
                    vs.lp2 = flush(vs.lp2 + vs.lp_a * (vs.lp - vs.lp2));
                    let y = vs.lp2 * vs.g;
                    vs.meter += (y.abs() - vs.meter) * 0.0005;
                    vs.gate = (vs.gate + vs.gate_k).min(1.0);
                    dl[i] += y * vs.gl;
                    dr[i] += y * vs.gr;
                    sl[i] += y * vs.gl * vs.gate;
                    sr_[i] += y * vs.gr * vs.gate;
                }
            }
            if v == 0 {
                self.grain = ph_g;
            }
            let _ = ph_g;
            // what the screen shows
            sh.out.pos[v].set((vs.pos / vs.len.max(1.0)) as f32);
            sh.out.phrase_a[v].set((vs.start / vs.len.max(1.0)) as f32);
            sh.out.phrase_b[v].set(((vs.start + vs.used as f64) / vs.len.max(1.0)) as f32);
            sh.out.cycles[v].store(vs.cycle.min(u32::MAX as u64) as u32, Relaxed);
            sh.out.level[v].set(vs.meter);
            sh.out.age[v].set(vs.age_n as f32 / AGE_CAP as f32);
            let note = {
                let link = &sh.link[v];
                let t_ds = ((vs.pos - vs.start) / TAPE_RATE * 10.0) as i32;
                let nn = link.nn[vs.bank & 1].load(Relaxed) as usize;
                let mut found = 0;
                if vs.have {
                    for k in 0..nn.min(super::render::MAX_NOTES) {
                        let w = link.notes[vs.bank & 1][k].load(Relaxed);
                        let (m, s, d) = ((w >> 16) as i32, ((w >> 8) & 255) as i32, (w & 255) as i32);
                        if t_ds >= s && t_ds < s + d {
                            found = m;
                        }
                    }
                }
                found
            };
            sh.out.note[v].store(note, Relaxed);
        }
        // ---- the stretch lock: pitch kept as the tape speed changes
        let lock_on = sh.get(G_PITCH) == 1;
        let ratio = (1.0 / self.speed.abs().max(0.25)).clamp(0.5, 4.0);
        let lock_t = if lock_on && (self.speed - 1.0).abs() > 0.01 && self.speed.abs() > 0.05 { 1.0 } else { 0.0 };
        // ---- the rest, a frame at a time
        let ep = EchoP { time: 0.0, fb: 0.0 };
        let _ = ep;
        let cp = ChainP {
            echo: [
                EchoP { time: sh.get(G_E1T) as f32 / 1000.0, fb: sh.get(G_E1F) as f32 / 100.0 },
                EchoP { time: sh.get(G_E2T) as f32 / 1000.0, fb: sh.get(G_E2F) as f32 / 100.0 },
                EchoP { time: sh.get(G_E3T) as f32 / 1000.0, fb: sh.get(G_E3F) as f32 / 100.0 },
            ],
            mix: c.emix,
            cross: c.ecross,
        };
        let rec_kinds = sh.rec.kinds.load(Relaxed);
        let gain = c.level * self.fade;
        let mut pk = 0.0f32;
        let mut energy = 0.0f32;
        let tail_gain = 2.0;
        let pg_now = self.pg;
        for i in 0..n {
            self.lock_m += (lock_t - self.lock_m) * 0.0005;
            let (mut d, mut s) = ([dl[i], dr[i]], [sl[i], sr_[i]]);
            if lock_on {
                let a0 = self.lock[0].run(d[0], ratio);
                let a1 = self.lock[1].run(d[1], ratio);
                let b0 = self.lock[2].run(s[0], ratio);
                let b1 = self.lock[3].run(s[1], ratio);
                let m = self.lock_m;
                d = [d[0] * (1.0 - m) + a0 * m, d[1] * (1.0 - m) + a1 * m];
                s = [s[0] * (1.0 - m) + b0 * m, s[1] * (1.0 - m) + b1 * m];
            }
            // the events' own sounds
            let mut ev = [0.0f32; 2];
            if self.hit.t < 8.0 {
                let t = self.hit.t;
                let f = 38.0 + 30.0 * (-t / 0.35).exp();
                self.hit.ph += f / sr;
                if self.hit.ph > 1.0 {
                    self.hit.ph -= 1.0;
                }
                let mut x = (TAU * self.hit.ph).sin() * (-t / 2.0).exp() * 0.7;
                self.hit.lp += 0.05 * (self.rng.bi() - self.hit.lp);
                x += self.hit.lp * (-t / 0.18).exp() * 1.4;
                ev = [x, x];
                self.hit.t += 1.0 / sr;
            }
            if self.rise.on {
                if i == 0 {
                    let u = (self.rise.t / self.rise.dur).clamp(0.0, 1.0);
                    self.rise.f.set(150.0 * 40f32.powf(u), 3.0, sr);
                }
                let u = (self.rise.t / self.rise.dur).clamp(0.0, 1.0);
                let nz = self.rng.bi();
                let bp = self.rise.f.run(nz).bp;
                self.rise.ph += 55.0 * 2f32.powf(2.0 * u) / sr;
                if self.rise.ph > 1.0 {
                    self.rise.ph -= 1.0;
                }
                let saw = (self.rise.ph * 2.0 - 1.0) * 0.5;
                let x = (bp * 0.9 + saw * 0.25) * u * u * 0.4;
                ev[0] += x;
                ev[1] += x * 0.9;
                self.rise.t += 1.0 / sr;
                if self.rise.t >= self.rise.dur {
                    self.rise.on = false;
                    if self.rise.arg_hit {
                        self.fire(sh, Ev::Hit, 0);
                    }
                }
            }
            // the weather's bed: wind, two noises, a gust swaying the level
            let mut bed = [0.0f32; 2];
            let self_pg = pg_now;
            if c.bed > 0.0005 {
                let gust = 0.65 + 0.35 * ((self.wall_n as f32 / sr) * 0.071).sin() * ((self.wall_n as f32 / sr) * 0.037 + 1.0).sin();
                for k in 0..2 {
                    let (rng, a, b) = &mut self.bed[k];
                    let nz = rng.bi();
                    *a += 0.04 * (nz - *a);
                    *b += 0.006 * (nz - *b);
                    bed[k] = (*a * 0.8 + *b * 2.0) * c.bed * self_pg * gust * 2.0;
                }
            }
            let (wet, rep) = self.chain.run([s[0] + ev[0] * 0.8, s[1] + ev[1] * 0.8], &cp);
            let rin = [wet[0] * c.send + bed[0], wet[1] * c.send + bed[1]];
            let rv = self.rev.run(rin, c.pre, c.shimmer, c.freeze);
            let dry_k = 1.0 - 0.3 * c.rmix;
            let e0 = self.echo_wet[0].lowpass(rep[0]);
            let e1 = self.echo_wet[1].lowpass(rep[1]);
            let mut o = [
                d[0] * dry_k + e0 + rv[0] * c.rmix * tail_gain + ev[0] * 0.3 + bed[0] * 0.5,
                d[1] * dry_k + e1 + rv[1] * c.rmix * tail_gain + ev[1] * 0.3 + bed[1] * 0.5,
            ];
            for k in 0..2 {
                o[k] = knee(o[k] * gain, 0.95);
                if !o[k].is_finite() {
                    o[k] = 0.0;
                }
            }
            ol[i] = o[0];
            or[i] = o[1];
            pk = pk.max(o[0].abs()).max(o[1].abs());
            energy += o[0] * o[0] + o[1] * o[1];
            if rec_kinds != 0 {
                if rec_kinds & 1 != 0 {
                    sh.rec.master.push(o[0], o[1]);
                }
                if rec_kinds & 2 != 0 {
                    sh.rec.dry.push(knee(d[0] * gain, 0.95), knee(d[1] * gain, 0.95));
                }
            }
        }
        sh.out.peak.set(pk.max(sh.out.peak.get() * 0.97));
        if (energy / n as f32) < 1e-11 {
            self.idle_n += n as u64;
        } else {
            self.idle_n = 0;
        }
        sh.out.fade.set(self.fade);
        sh.out.rec_dropped.store(sh.rec.master.dropped.load(Relaxed) + sh.rec.dry.dropped.load(Relaxed), Relaxed);
    }
}

/// A cubic (Hermite) read of the phrase in bank `bank` of voice `v` at `x` samples from its start.
#[inline]
fn read(tape: &Tape, v: usize, bank: usize, used: usize, x: f64) -> f32 {
    let i = x as usize;
    let fr = (x - i as f64) as f32;
    let last = used.saturating_sub(1);
    let p0 = tape.at(v, bank, i.saturating_sub(1).min(last));
    let p1 = tape.at(v, bank, i.min(last));
    let p2 = tape.at(v, bank, (i + 1).min(last));
    let p3 = tape.at(v, bank, (i + 2).min(last));
    let c1 = 0.5 * (p2 - p0);
    let c2 = p0 - 2.5 * p1 + 2.0 * p2 - 0.5 * p3;
    let c3 = 0.5 * (p3 - p0) + 1.5 * (p1 - p2);
    ((c3 * fr + c2) * fr + c1) * fr + p1
}

#[cfg(test)]
pub(crate) mod rig {
    use super::*;
    use super::super::render::{self, Spec};
    use std::sync::atomic::Ordering::Relaxed;

    /// The pieces of an offline test: the shared link, a tape, the engine and a renderer that runs on this thread.
    pub struct Rig {
        pub sh: Arc<Shared>,
        pub tape: Arc<Tape>,
        pub eng: Engine,
        pub scratch: Vec<f32>,
        pub l: Vec<f32>,
        pub r: Vec<f32>,
    }

    impl Rig {
        pub fn new() -> Rig {
            let sh = Arc::new(Shared::new());
            let tape = Arc::new(Tape::new());
            let eng = Engine::new(48_000.0, Arc::clone(&tape));
            Rig { sh, tape, eng, scratch: vec![0.0; MAX_PHRASE], l: Vec::new(), r: Vec::new() }
        }
        /// Renders every requested phrase now (what the worker does) and returns how many were made.
        pub fn service(&mut self) -> usize {
            super::super::service::pump(&self.sh, &self.tape, &mut self.scratch, None)
        }
        pub fn start(&mut self, scene: usize) {
            self.sh.t.set(G_SCENE, scene as i32);
            let sc = factory_scenes().remove(scene.min(7));
            self.sh.scene.put(&sc);
            self.sh.seed.store(42, Relaxed);
            for v in 0..NV {
                self.sh.request(v);
            }
            self.service();
            self.sh.epoch.fetch_add(1, Relaxed);
            self.sh.playing.store(true, Relaxed);
        }
        /// Runs `secs` of audio in blocks of `block` frames, collecting the output.
        pub fn run(&mut self, secs: f32, block: usize) {
            let total = (secs * 48_000.0) as usize;
            let mut done = 0;
            let mut l = vec![0.0f32; block];
            let mut r = vec![0.0f32; block];
            while done < total {
                let n = block.min(total - done);
                self.eng.run(&self.sh, &mut l[..n], &mut r[..n]);
                self.l.extend_from_slice(&l[..n]);
                self.r.extend_from_slice(&r[..n]);
                done += n;
                if self.sh.link.iter().any(|k| k.req.load(Relaxed) != k.done.load(Relaxed)) && done % 4800 < block {
                    self.service();
                }
            }
        }
        pub fn peak(&self) -> f32 {
            self.l.iter().chain(self.r.iter()).fold(0.0f32, |m, v| m.max(v.abs()))
        }
        pub fn spec_for(&self, v: usize) -> Spec {
            super::super::service::spec_of(&self.sh, v, &[0; 12])
        }
        pub fn render_direct(&self, v: usize) -> usize {
            let mut out = vec![0.0f32; MAX_PHRASE];
            render::render(&self.spec_for(v), None, &mut out).0
        }
    }
}
