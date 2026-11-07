//! The board: ten slots in a chain (series, or two parallel lanes), each holding a pedal. The UI thread owns
//! every pedal's construction (they allocate); the audio thread only ever takes a finished pedal out of a
//! `try_lock` mailbox and hands the old one back through another, so it never allocates, frees or waits.
//! Controls live in atomics. Each control can follow a source (an expression input or the slot's own Ramp)
//! between its knob position and a second "toe" position; the mapping is applied per 32-sample block, followed
//! by a ~20 ms smoother, so nothing zippers.

use super::defs::*;
use super::dsp::*;
use super::pluck::Pluck;
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, NO_SOURCE};
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub const SLOTS: usize = 10;
pub const EMPTY: usize = usize::MAX;
pub const NEXP: usize = 4;
/// Index in a slot's control array that holds its Ramp time (a position, 0..1), for every pedal.
pub const RAMP: usize = 15;
pub const BLOCK: usize = 32;
/// Mapping sources: 0 none, 1..=4 expression inputs, 5 the slot's own ramp.
pub const SRC_NAMES: [&str; 6] = ["OFF", "EXP 1", "EXP 2", "EXP 3", "EXP 4", "RAMP"];

pub struct SlotShared {
    pub kind: AtomicUsize,
    pub bypass: AtomicBool,
    pub aux: AtomicBool,
    pub lane: AtomicU8,
    pub v: [AtomicF32; MAXP],
    pub src: [AtomicU8; MAXP],
    pub fall: [AtomicBool; MAXP],
    /// Second position for a mapped control; negative = use the sweep end (max or min).
    pub toe: [AtomicF32; MAXP],
    pub bounce: AtomicBool,
    pub sweep_top: AtomicBool,
    pub tap_ramp: AtomicBool,
    pub level: AtomicF32,
    pub ramp_now: AtomicF32,
}
impl SlotShared {
    fn new() -> SlotShared {
        SlotShared {
            kind: AtomicUsize::new(EMPTY), bypass: AtomicBool::new(true), aux: AtomicBool::new(false), lane: AtomicU8::new(0),
            v: std::array::from_fn(|_| AtomicF32::new(0.5)), src: std::array::from_fn(|_| AtomicU8::new(0)), fall: std::array::from_fn(|_| AtomicBool::new(false)),
            toe: std::array::from_fn(|_| AtomicF32::new(-1.0)), bounce: AtomicBool::new(false), sweep_top: AtomicBool::new(true), tap_ramp: AtomicBool::new(false),
            level: AtomicF32::new(0.0), ramp_now: AtomicF32::new(0.0),
        }
    }
    pub fn pos(&self, i: usize) -> f32 { self.v[i].get() }
    pub fn set_pos(&self, i: usize, x: f32) { self.v[i].set(x.clamp(0.0, 1.0)); }
}

pub struct Shared {
    pub slots: [SlotShared; SLOTS],
    pub order: [AtomicUsize; SLOTS],
    pub parallel: AtomicBool,
    pub bal: AtomicF32,
    pub in_norm: AtomicF32,
    pub out_norm: AtomicF32,
    pub bpm: AtomicF32,
    pub tapped: AtomicBool,
    pub mute: AtomicBool,
    pub in_peak: AtomicF32,
    pub out_peak: AtomicF32,
    pub demo: AtomicBool,
    pub source: AtomicUsize,
    pub exp: [Arc<AtomicF32>; NEXP],
    /// The two depth sensors, folded into EXP 1 and EXP 2 (the larger of sensor and mod input wins).
    pub hand: [AtomicF32; 2],
    /// Wet amount of the whole board (1 = all pedals, 0 = the dry input); the `Pedalboard: Mix` mod input adds to it.
    pub wet: AtomicF32,
    pub mix_cv: Arc<AtomicF32>,
    pub rate: AtomicF32,
    pub cpu: AtomicF32,
    pub restart_demo: AtomicBool,
    pub inbox: [Mutex<Option<Box<dyn Pedal>>>; SLOTS],
    pub retired: [Mutex<Option<Box<dyn Pedal>>>; SLOTS],
    pub ring: Mutex<Vec<f32>>,
    pub ring_w: AtomicU32,
}
pub const RING: usize = 8192;
impl Shared {
    pub fn new(exp: [Arc<AtomicF32>; NEXP]) -> Shared { Shared::with_mix(exp, Arc::new(AtomicF32::new(0.0))) }
    pub fn with_mix(exp: [Arc<AtomicF32>; NEXP], mix_cv: Arc<AtomicF32>) -> Shared {
        Shared {
            slots: std::array::from_fn(|_| SlotShared::new()), order: std::array::from_fn(AtomicUsize::new), parallel: AtomicBool::new(false), bal: AtomicF32::new(0.5),
            in_norm: AtomicF32::new(0.5), out_norm: AtomicF32::new(0.7), bpm: AtomicF32::new(100.0), tapped: AtomicBool::new(false), mute: AtomicBool::new(false),
            in_peak: AtomicF32::new(0.0), out_peak: AtomicF32::new(0.0), demo: AtomicBool::new(false), source: AtomicUsize::new(NO_SOURCE), exp, hand: [AtomicF32::new(0.0), AtomicF32::new(0.0)], wet: AtomicF32::new(1.0), mix_cv, rate: AtomicF32::new(48000.0), cpu: AtomicF32::new(0.0),
            restart_demo: AtomicBool::new(false),
            inbox: std::array::from_fn(|_| Mutex::new(None)), retired: std::array::from_fn(|_| Mutex::new(None)), ring: Mutex::new(vec![0.0; RING]), ring_w: AtomicU32::new(0),
        }
    }
    /// UI thread: put pedal type `kind` (or nothing) in `slot`, with its default controls.
    pub fn load(&self, slot: usize, kind: usize, defaults: bool) {
        let s = &self.slots[slot];
        if kind == EMPTY {
            s.kind.store(EMPTY, Ordering::Release);
            if let Ok(mut g) = self.inbox[slot].lock() { *g = None; }
            return;
        }
        let def = all()[kind];
        let sr = self.rate.get().max(8000.0);
        let p = (def.make)(sr);
        if defaults {
            let d = def.defaults();
            for i in 0..MAXP { s.v[i].set(d[i]); s.src[i].store(0, Ordering::Relaxed); s.fall[i].store(false, Ordering::Relaxed); s.toe[i].set(-1.0); }
            s.v[RAMP].set(0.4);
            s.aux.store(false, Ordering::Relaxed);
        }
        if let Ok(mut g) = self.inbox[slot].lock() { *g = Some(p); }
        s.kind.store(kind, Ordering::Release);
    }
    /// UI thread: drop pedals the audio thread has handed back.
    pub fn reap(&self) { for r in self.retired.iter() { if let Ok(mut g) = r.try_lock() { g.take(); } } }
    pub fn rebuild_all(&self) {
        for i in 0..SLOTS {
            let k = self.slots[i].kind.load(Ordering::Acquire);
            if k != EMPTY { self.load(i, k, false); }
        }
    }
    pub fn in_gain_db(&self) -> f32 { lerp(-18.0, 24.0, self.in_norm.get()) }
    pub fn out_gain_db(&self) -> f32 { lerp(-30.0, 9.0, self.out_norm.get()) }
}

struct SlotRun {
    p: Option<Box<dyn Pedal>>,
    kind: usize,
    pending_old: Option<Box<dyn Pedal>>,
    fade: f32,
    sm: [f32; MAXP],
    ramp: f32,
    ramp_up: bool,
    was_bypassed: bool,
    quiet: u32,
    peak: f32,
}

pub struct Board {
    pub sh: Arc<Shared>,
    bus: Arc<AudioBus>,
    reader: crate::apps::voice_kit::SourceReader,
    pub out_bus: Arc<Mutex<Vec<f32>>>,
    mix: Arc<AtomicF32>,
    ext: Arc<AtomicF32>,
    run: Vec<SlotRun>,
    work: Vec<f32>,
    a: [f32; BLOCK],
    b: [f32; BLOCK],
    tmp: [f32; BLOCK],
    pre: Vec<f32>,
    pluck: Pluck,
    beat: f32,
    gain: Sm,
    lim: f32,
    dc: DcBlock,
}
impl Board {
    pub fn new(sh: Arc<Shared>, bus: Arc<AudioBus>, out_bus: Arc<Mutex<Vec<f32>>>, mix: Arc<AtomicF32>, ext: Arc<AtomicF32>) -> Board {
        Board {
            reader: crate::apps::voice_kit::SourceReader::new(bus.clone()), sh, bus, out_bus, mix, ext,
            run: (0..SLOTS).map(|_| SlotRun { p: None, kind: EMPTY, pending_old: None, fade: 0.0, sm: [0.0; MAXP], ramp: 0.0, ramp_up: true, was_bypassed: true, quiet: 0, peak: 0.0 }).collect(),
            work: vec![0.0; 8192], a: [0.0; BLOCK], b: [0.0; BLOCK], tmp: [0.0; BLOCK], pre: vec![0.0; 8192], pluck: Pluck::new(48000.0), beat: 0.0, gain: Sm::new(1.0, 0.02, 48000.0), lim: 1.0, dc: DcBlock::default(),
        }
    }
    fn adopt(&mut self) {
        for i in 0..SLOTS {
            let k = self.sh.slots[i].kind.load(Ordering::Acquire);
            let r = &mut self.run[i];
            if let Some(old) = r.pending_old.take() {
                if let Ok(mut g) = self.sh.retired[i].try_lock() { if g.is_none() { *g = Some(old); } else { r.pending_old = Some(old); } } else { r.pending_old = Some(old); }
            }
            if k == EMPTY {
                if let Some(old) = r.p.take() { if r.pending_old.is_none() { r.pending_old = Some(old); } else { r.p = Some(old); } }
                r.kind = EMPTY;
                continue;
            }
            if let Ok(mut g) = self.sh.inbox[i].try_lock() {
                if let Some(newp) = g.take() {
                    if r.pending_old.is_none() {
                        r.pending_old = r.p.take();
                        r.p = Some(newp);
                        r.kind = k;
                        r.sm = [f32::NAN; MAXP];
                        r.quiet = 0;
                    } else { *g = Some(newp); }
                }
            }
        }
    }

    /// Effective position of control `i` after mapping, 0..1.
    #[inline]
    pub fn eff(ss: &SlotShared, i: usize, exp: &[f32; NEXP], ramp: f32) -> f32 {
        let base = ss.v[i].get();
        let src = ss.src[i].load(Ordering::Relaxed) as usize;
        if src == 0 { return base; }
        let s = if src <= NEXP { exp[src - 1] } else { ramp };
        let toe = { let t = ss.toe[i].get(); if t >= 0.0 { t } else if ss.sweep_top.load(Ordering::Relaxed) { 1.0 } else { 0.0 } };
        if ss.fall[i].load(Ordering::Relaxed) { toe + (base - toe) * s } else { base + (toe - base) * s }
    }

    fn slot_block(&mut self, i: usize, buf: &mut [f32], exp: &[f32; NEXP], rate: f32, bpm: f32, tapped: bool) {
        let ss = &self.sh.slots[i];
        let kind = self.run[i].kind;
        if kind == EMPTY || self.run[i].p.is_none() { return; }
        let def = all()[kind];
        let r = &mut self.run[i];
        let bypass = ss.bypass.load(Ordering::Relaxed);
        let n = buf.len();
        // ramp: restarts whenever the pedal is engaged
        if r.was_bypassed && !bypass { r.ramp = 0.0; r.ramp_up = true; }
        r.was_bypassed = bypass;
        let secs = if ss.tap_ramp.load(Ordering::Relaxed) && tapped { 60.0 / bpm.max(20.0) * 8.0 } else { expmap(ss.v[RAMP].get(), 0.3, 120.0) };
        let dr = n as f32 / rate / secs;
        let bounce = ss.bounce.load(Ordering::Relaxed);
        if bounce { if r.ramp_up { r.ramp += dr; if r.ramp >= 1.0 { r.ramp = 1.0; r.ramp_up = false; } } else { r.ramp -= dr; if r.ramp <= 0.0 { r.ramp = 0.0; r.ramp_up = true; } } } else { r.ramp = (r.ramp + dr).min(1.0); }
        let rp = if bounce { r.ramp } else { r.ramp };
        ss.ramp_now.set(rp);
        // fade toward engaged
        let target = if bypass { 0.0 } else { 1.0 };
        let df = n as f32 / rate / 0.006;
        r.fade = if target > r.fade { (r.fade + df).min(1.0) } else { (r.fade - df).max(0.0) };
        let live = r.fade > 0.0 || (def.trails && r.quiet < (rate * 0.6) as u32 / n as u32);
        if !live { return; }
        // controls: mapped, smoothed, then converted to real units
        let coef = 1.0 - (-(n as f32) / rate / 0.02).exp();
        let mut real = [0.0f32; MAXP];
        for (j, c) in def.ctls.iter().enumerate() {
            let e = Self::eff(ss, j, exp, rp).clamp(0.0, 1.0);
            let e = if c.is_switch() { c.snap(e) } else { e };
            if r.sm[j].is_nan() || c.is_switch() { r.sm[j] = e; } else { r.sm[j] += (e - r.sm[j]) * coef; }
            real[j] = c.real(r.sm[j]);
        }
        let ctx = Ctx { sr: rate, bpm, tapped, aux: ss.aux.load(Ordering::Relaxed), beat: self.beat, n };
        let f = r.fade;
        let t = &mut self.tmp[..n];
        for (o, x) in t.iter_mut().zip(buf.iter()) { *o = *x * f; }
        if let Some(p) = r.p.as_mut() { p.process(t, &real, &ctx); }
        let mut tail = 0.0f32;
        for (o, x) in buf.iter_mut().zip(t.iter()) {
            let y = if x.is_finite() { x.clamp(-8.0, 8.0) } else { 0.0 };
            tail = tail.max((y - *o * f).abs());
            *o = y + *o * (1.0 - f);
        }
        if f == 0.0 { if tail < 2e-5 { r.quiet = r.quiet.saturating_add(1); } else { r.quiet = 0; } } else { r.quiet = 0; }
        let pk = buf.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        r.peak = r.peak.max(pk);
    }
}

impl AudioProcessor for Board {
    fn process(&mut self, out: &mut [f32], channels: usize, rate: f32) {
        out.fill(0.0);
        if channels == 0 || !rate.is_finite() || rate < 8000.0 { return; }
        let t0 = Instant::now();
        let frames = (out.len() / channels).min(self.work.len());
        if (self.sh.rate.get() - rate).abs() > 1.0 { self.sh.rate.set(rate); }
        self.pluck.set_rate(rate);
        self.adopt();
        if self.sh.restart_demo.swap(false, Ordering::Relaxed) { self.pluck.restart(); }
        // input
        let demo = self.sh.demo.load(Ordering::Relaxed);
        if demo {
            self.pluck.render(&mut self.work[..frames]);
        } else {
            let src = self.sh.source.load(Ordering::Relaxed);
            let blk = self.reader.read(src);
            let n = blk.len().min(frames);
            self.work[..n].copy_from_slice(&blk[..n]);
            self.work[n..frames].fill(0.0);
        }
        let ig = db(self.sh.in_gain_db());
        let og = db(self.sh.out_gain_db());
        let mut in_pk = 0.0f32;
        for x in self.work[..frames].iter_mut() { *x = x.clamp(-4.0, 4.0) * ig; in_pk = in_pk.max(x.abs()); }
        // tuner feed
        if let Ok(mut ring) = self.sh.ring.try_lock() {
            let mut w = self.sh.ring_w.load(Ordering::Relaxed) as usize;
            for x in self.work[..frames].iter() { ring[w & (RING - 1)] = *x; w = w.wrapping_add(1); }
            self.sh.ring_w.store(w as u32, Ordering::Release);
        }
        let exp: [f32; NEXP] = std::array::from_fn(|k| self.sh.exp[k].get().max(if k < 2 { self.sh.hand[k].get() } else { 0.0 }).clamp(0.0, 1.0));
        let bpm = self.sh.bpm.get().clamp(30.0, 300.0);
        let tapped = self.sh.tapped.load(Ordering::Relaxed);
        let parallel = self.sh.parallel.load(Ordering::Relaxed);
        let bal = self.sh.bal.get().clamp(0.0, 1.0);
        let muted = self.sh.mute.load(Ordering::Relaxed);
        let wet = (self.sh.wet.get() + self.sh.mix_cv.get()).clamp(0.0, 1.0);
        let mixg = (self.mix.get() + self.ext.get()).clamp(0.0, 1.0);
        let order: [usize; SLOTS] = std::array::from_fn(|k| self.sh.order[k].load(Ordering::Relaxed).min(SLOTS - 1));
        let mut out_pk = 0.0f32;
        let mut pos = 0;
        while pos < frames {
            let n = BLOCK.min(frames - pos);
            self.beat = (self.beat + n as f32 * bpm / 60.0 / rate).fract();
            let mut a = self.a; let mut b = self.b;
            a[..n].copy_from_slice(&self.work[pos..pos + n]);
            if parallel { b[..n].copy_from_slice(&a[..n]); }
            for &s in order.iter() {
                if parallel && self.sh.slots[s].lane.load(Ordering::Relaxed) == 1 { self.slot_block(s, &mut b[..n], &exp, rate, bpm, tapped); } else { self.slot_block(s, &mut a[..n], &exp, rate, bpm, tapped); }
            }
            let (ga, gb) = { let th = bal * std::f32::consts::FRAC_PI_2; (th.cos(), th.sin()) };
            for k in 0..n {
                let y = if parallel { (a[k] * ga + b[k] * gb) * 1.414 } else { a[k] };
                let dry = self.work[pos + k];
                let y = dry + (y - dry) * wet;
                let g = self.gain.next(if muted { 0.0 } else { og });
                // a soft ceiling so a stack of boosts can not leave the converter's range
                let y = self.dc.run(y) * g;
                let y = if y.abs() > 0.9 { knee(y, 1.2) } else { y };
                self.pre[pos + k] = y;
                out_pk = out_pk.max(y.abs());
                for ch in 0..channels { out[(pos + k) * channels + ch] = y * mixg; }
            }
            pos += n;
        }
        if let Ok(mut b) = self.out_bus.try_lock() { b.clear(); b.extend_from_slice(&self.pre[..frames]); }
        let decay = 0.85;
        self.sh.in_peak.set((self.sh.in_peak.get() * decay).max(in_pk));
        self.sh.out_peak.set((self.sh.out_peak.get() * decay).max(out_pk));
        for i in 0..SLOTS { let r = &mut self.run[i]; let ss = &self.sh.slots[i]; ss.level.set((ss.level.get() * decay).max(r.peak)); r.peak = 0.0; }
        let load = t0.elapsed().as_secs_f32() / (frames as f32 / rate);
        self.sh.cpu.set(self.sh.cpu.get() * 0.9 + load * 0.1);
        let _ = self.lim; let _ = &self.bus;
    }
}
