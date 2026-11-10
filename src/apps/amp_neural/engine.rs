//! The real-time engine of the amp rig.
//!
//! Signal path (mono until the effects): source -> input trim -> DC block -> noise gate -> boost (tight high-pass and
//! gain) -> pre-EQ -> amp (a built-in physical model or a neural capture, with the tone stack inside the amp, before
//! it or after it) -> post-EQ -> cabinet (partitioned FFT convolution of two blended mic IRs, low and high cut) ->
//! delay -> reverb -> output level -> limiter -> bypass and tuner mute.
//!
//! Real-time rules: no allocation and no blocking lock on the audio thread. Everything is sized when the processor is
//! built. A model or a pair of IRs is built and prewarmed on a loader thread and handed over through a `try_lock`ed
//! slot; the old one goes to a `retired` list that the UI thread empties, so memory is never freed here either.
//!
//! Swapping a capture while the neural amp is sounding is a crossfade, not a cut: the new model first runs beside the
//! old one on the live input for its receptive field (`WARM`, its output thrown away) so that its state is the state
//! of a model that has been playing, then the two are crossfaded over 20 ms with a raised cosine. If both together
//! would not fit the real-time budget (`OVERLAP_MAX`), or the neural amp is not the one sounding, the old fallback is
//! used: the amp output is faded out, the swap happens, the fade comes back in.
//!
//! The work runs in sub-blocks of `SUB` samples. Smoothed parameters are moved once per sub-block (a 20 ms one-pole on
//! the normalised value, plus the ModBus CV, which adds to the normalised value); coefficients are recomputed once
//! per sub-block, gains are ramped across it.

use super::amps::{presence_coef, tone_coefs, Knobs, TubeAmp};
use super::cab::{CabSet, Convolver, Cuts};
use super::dsp::{db_to_lin, Biquad, Gate};
use super::fx::{Delay, Reverb, MAX_RATE};
use super::neural::{Loaded, Resampler};
use super::params::*;
use super::testsig::TestGuitar;
use crate::apps::voice_kit::{publish, SourceReader, Table};
use crate::audio::AudioProcessor;
use crate::audio_bus::{AudioBus, BUS_FRAMES};
use crate::modbus::GateJack;
use crate::util::AtomicF32;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

/// The "input" value for the built-in test guitar (any other value is a bus source index).
pub const TEST_INPUT: usize = usize::MAX - 1;
pub const SUB: usize = 64;
pub const TUNER_RING: usize = 8192;
/// Most things the UI thread has not yet freed.
const RETIRED_CAP: usize = 8;
/// Length of the crossfade between two captures, in seconds.
const XFADE_S: f32 = 0.020;
/// Two models may run at once (warm-up and crossfade) only if their estimated shares of the device's budget add up to
/// no more than this.
pub const OVERLAP_MAX: f32 = 0.95;

/// Something the audio thread is done with; the UI thread drops it.
pub enum Retired {
    Model(Box<Loaded>),
    Cab(Box<CabSet>),
}

pub struct Shared {
    pub t: Table<NP>,
    pub input: AtomicUsize,
    pub in_level: AtomicF32,
    pub out_level: AtomicF32,
    /// Gate gain (1 open, 0 shut), for the meter.
    pub gate_gain: AtomicF32,
    /// Share of the real-time budget the whole rig uses, and the share the neural model alone uses.
    pub cpu: AtomicF32,
    pub model_cpu: AtomicF32,
    pub rate: AtomicF32,
    /// Seconds the input clipped last (counts down in the UI).
    pub clip: AtomicF32,
    pub tuner: Vec<AtomicF32>,
    pub tuner_pos: AtomicUsize,
    pub pending_model: Mutex<Option<Box<Loaded>>>,
    /// Estimated share of the device's budget of the model waiting in `pending_model` (0 for an unload).
    pub pending_share: AtomicF32,
    pub pending_cab: Mutex<Option<Box<CabSet>>>,
    pub retired: Mutex<Vec<Retired>>,
    pub model_waiting: AtomicBool,
    pub cab_waiting: AtomicBool,
    /// Bumped each time the audio thread takes a model / a pair of IRs into use.
    pub model_epoch: AtomicU32,
    pub cab_epoch: AtomicU32,
    pub model_active: AtomicBool,
    pub unload: AtomicBool,
}

impl Shared {
    pub fn new() -> Shared {
        Shared {
            t: Table::new(&DEFS),
            input: AtomicUsize::new(TEST_INPUT),
            in_level: AtomicF32::new(0.0),
            out_level: AtomicF32::new(0.0),
            gate_gain: AtomicF32::new(1.0),
            cpu: AtomicF32::new(0.0),
            model_cpu: AtomicF32::new(0.0),
            rate: AtomicF32::new(48_000.0),
            clip: AtomicF32::new(0.0),
            tuner: (0..TUNER_RING).map(|_| AtomicF32::new(0.0)).collect(),
            tuner_pos: AtomicUsize::new(0),
            pending_model: Mutex::new(None),
            pending_share: AtomicF32::new(0.0),
            pending_cab: Mutex::new(None),
            retired: Mutex::new(Vec::with_capacity(RETIRED_CAP)),
            model_waiting: AtomicBool::new(false),
            cab_waiting: AtomicBool::new(false),
            model_epoch: AtomicU32::new(0),
            cab_epoch: AtomicU32::new(0),
            model_active: AtomicBool::new(false),
            unload: AtomicBool::new(false),
        }
    }

    /// UI thread: hand a model to the audio thread (a newer one replaces one that has not been taken yet).
    pub fn offer_model(&self, m: Box<Loaded>) {
        self.pending_share.set(m.share());
        let old = self.pending_model.lock().unwrap().replace(m);
        self.model_waiting.store(true, Ordering::Release);
        drop(old);
    }

    pub fn offer_cab(&self, c: Box<CabSet>) {
        let old = self.pending_cab.lock().unwrap().replace(c);
        self.cab_waiting.store(true, Ordering::Release);
        drop(old);
    }

    /// UI thread: free what the audio thread retired.
    pub fn empty_retired(&self) {
        let old: Vec<Retired> = match self.retired.lock() {
            Ok(mut r) => r.drain(..).collect(),
            Err(_) => return,
        };
        drop(old);
    }

    /// The newest `n` input samples (oldest first), for the tuner.
    pub fn tuner_window(&self, out: &mut Vec<f32>, n: usize) {
        out.clear();
        let pos = self.tuner_pos.load(Ordering::Acquire);
        let n = n.min(TUNER_RING);
        for k in 0..n {
            out.push(self.tuner[(pos + TUNER_RING - n + k) % TUNER_RING].get());
        }
    }
}

/// Bass, mid, treble and presence as five biquads, voiced for a guitar amp.
struct Eq {
    b: [Biquad; 5],
}

impl Eq {
    fn new() -> Eq {
        Eq { b: [Biquad::default(); 5] }
    }
    fn set(&mut self, k: &Knobs, sr: f32) {
        let c = tone_coefs(1, k, sr);
        for i in 0..4 {
            self.b[i].c = c[i];
        }
        self.b[4].c = presence_coef(1, k.presence, sr);
    }
    #[inline]
    fn run(&mut self, x: f32) -> f32 {
        let mut y = x;
        for b in self.b.iter_mut() {
            y = b.run(y);
        }
        y
    }
    fn clear(&mut self) {
        for b in self.b.iter_mut() {
            b.clear();
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Applied {
    amp: i32,
    eq_pos: i32,
    os: i32,
}

/// Rate adapter for a model trained at a rate other than the device's.
struct Rate {
    down: Resampler,
    up: Resampler,
    fifo: VecDeque<f32>,
}

/// One model on the audio thread with everything that belongs to it: its rate adapter and its gain ramps.
struct Chan {
    m: Option<Box<Loaded>>,
    ra: Rate,
    g_in: f32,
    g_out: f32,
    primed: bool,
}

impl Chan {
    fn new() -> Chan {
        Chan { m: None, ra: Rate { down: Resampler::new(1.0), up: Resampler::new(1.0), fifo: VecDeque::with_capacity(1024) }, g_in: 1.0, g_out: 1.0, primed: false }
    }

    /// Put a model in (no allocation: the rate adapter is reused); returns the one it replaces.
    fn set(&mut self, m: Box<Loaded>) -> Option<Box<Loaded>> {
        self.ra.fifo.clear();
        self.ra.fifo.extend(std::iter::repeat(0.0).take(SUB));
        self.ra.down = Resampler::new(1.0);
        self.ra.up = Resampler::new(1.0);
        self.primed = false;
        self.m.replace(m)
    }

    /// One sub-block through the model: `x` is the guitar after the boost and EQ, `in_lin` and `out_lin` the amp's drive
    /// and output gains. With level match on, the capture's own calibration (input level, loudness) is added. Returns
    /// false (and leaves `y` alone) when there is no model.
    fn run(&mut self, x: &[f32], y: &mut [f32], sr: f32, in_lin: f32, out_lin: f32, level_match: bool) -> bool {
        let n = x.len();
        let Some(m) = self.m.as_mut() else { return false };
        let (cal, lm) = if level_match { (db_to_lin(m.input_gain_db()), m.level_match_gain()) } else { (1.0, 1.0) };
        let (tin, tout) = (in_lin * cal, out_lin * lm);
        if !self.primed {
            self.g_in = tin;
            self.g_out = tout;
            self.primed = true;
        }
        let mut xs = [0.0f32; SUB];
        let (s, inc) = ramp(&mut self.g_in, tin, n);
        for i in 0..n {
            xs[i] = x[i] * (s + inc * i as f32);
        }
        let mr = m.info.rate.filter(|r| r.is_finite() && *r > 4000.0).unwrap_or(sr);
        let ratio = (mr / sr).clamp(0.25, 4.0);
        if (ratio - 1.0).abs() < 0.002 {
            m.process(&xs[..n], &mut y[..n]);
        } else {
            let ra = &mut self.ra;
            ra.down.set_step(1.0 / ratio as f64);
            ra.up.set_step(ratio as f64);
            let mut a = [0.0f32; 288];
            let mut b = [0.0f32; 288];
            let mut c = [0.0f32; 320];
            let k = ra.down.process(&xs[..n], &mut a);
            m.process(&a[..k], &mut b[..k]);
            let j = ra.up.process(&b[..k], &mut c);
            for v in &c[..j] {
                if ra.fifo.len() < ra.fifo.capacity() {
                    ra.fifo.push_back(*v);
                }
            }
            for v in y[..n].iter_mut() {
                *v = ra.fifo.pop_front().unwrap_or(0.0);
            }
        }
        let (s, inc) = ramp(&mut self.g_out, tout, n);
        for i in 0..n {
            y[i] *= s + inc * i as f32;
        }
        true
    }
}

pub struct Proc {
    sh: Arc<Shared>,
    reader: SourceReader,
    inbuf: Vec<f32>,
    pre: Vec<f32>,
    gain: (Arc<AtomicF32>, Arc<AtomicF32>),
    cv: Vec<Arc<AtomicF32>>,
    gates: Vec<GateJack>,
    gate_prev: [bool; 6],
    bus_out: Arc<Mutex<Vec<f32>>>,
    guitar: TestGuitar,
    // parameters
    sm: [f32; NP],
    primed: bool,
    applied: Applied,
    fade: f32,
    fade_target: f32,
    // stages
    dc: (f32, f32),
    gate: Gate,
    gate_min: f32,
    boost_hp: Biquad,
    boost_sm: f32,
    pre_eq: Eq,
    post_eq: Eq,
    amps: Vec<TubeAmp>,
    /// The capture that sounds, the one warming up beside it, and the one fading out. `xf` is the crossfade progress
    /// (0..1) while `out` fades out (an empty `out` is the dry guitar); `warm_left` counts the samples `next` still
    /// has to hear before the crossfade may start.
    cur: Chan,
    next: Chan,
    out: Chan,
    xf: Option<f32>,
    warm_left: usize,
    gains: [f32; 6],
    conv: Convolver,
    cuts: Cuts,
    cab_sm: f32,
    cab_was: bool,
    delay: Delay,
    reverb: Reverb,
    rev_phase: f32,
    dly_tail: f32,
    rev_tail: f32,
    dly_sm: f32,
    rev_sm: f32,
    byp_sm: f32,
    mute_sm: f32,
    out_g: f32,
    limbo: Vec<Retired>,
    in_peak: f32,
    out_peak: f32,
    cpu: f32,
    model_cpu: f32,
    tuner_on: bool,
}

// Indices into `gains` (smoothed linear gains).
const G_IN: usize = 0;
const G_AMP_IN: usize = 1;
const G_AMP_OUT: usize = 2;
const G_CAB: usize = 3;
const G_OUT: usize = 4;
const G_BOOST: usize = 5;

impl Proc {
    pub fn new(sh: Arc<Shared>, bus: Arc<AudioBus>, mixer_gain: (Arc<AtomicF32>, Arc<AtomicF32>), cv: Vec<Arc<AtomicF32>>, gates: Vec<GateJack>, bus_out: Arc<Mutex<Vec<f32>>>) -> Proc {
        Proc {
            sh,
            reader: SourceReader::new(bus),
            inbuf: Vec::with_capacity(BUS_FRAMES),
            pre: vec![0.0; BUS_FRAMES],
            gain: mixer_gain,
            cv,
            gates,
            gate_prev: [false; 6],
            bus_out,
            guitar: TestGuitar::new(),
            sm: [0.0; NP],
            primed: false,
            applied: Applied { amp: -1, eq_pos: -1, os: -1 },
            fade: 0.0,
            fade_target: 1.0,
            dc: (0.0, 0.0),
            gate: Gate::new(),
            gate_min: 1.0,
            boost_hp: Biquad::default(),
            boost_sm: 0.0,
            pre_eq: Eq::new(),
            post_eq: Eq::new(),
            amps: (0..4).map(TubeAmp::new).collect(),
            cur: Chan::new(),
            next: Chan::new(),
            out: Chan::new(),
            xf: None,
            warm_left: 0,
            gains: [1.0; 6],
            conv: Convolver::new(),
            cuts: Cuts::new(),
            cab_sm: 1.0,
            cab_was: false,
            delay: Delay::new(),
            reverb: Reverb::new(),
            rev_phase: 0.0,
            dly_tail: 0.0,
            rev_tail: 0.0,
            dly_sm: 0.0,
            rev_sm: 0.0,
            byp_sm: 0.0,
            mute_sm: 1.0,
            out_g: 1.0,
            limbo: Vec::with_capacity(RETIRED_CAP),
            in_peak: 0.0,
            out_peak: 0.0,
            cpu: 0.0,
            model_cpu: 0.0,
            tuner_on: false,
        }
    }

    fn retire(&mut self, r: Retired) {
        if self.limbo.len() < self.limbo.capacity() {
            self.limbo.push(r);
        } else {
            // Never free on the audio thread: leaking one box in a pathological burst is the lesser evil.
            std::mem::forget(r);
        }
    }

    fn flush_limbo(&mut self) {
        if self.limbo.is_empty() {
            return;
        }
        if let Ok(mut r) = self.sh.retired.try_lock() {
            while let Some(x) = self.limbo.pop() {
                if r.len() < r.capacity() {
                    r.push(x);
                } else {
                    std::mem::forget(x);
                }
            }
        }
    }

    /// Discrete settings that change the structure of the signal path and must not click.
    fn wanted(&self) -> Applied {
        let t = &self.sh.t;
        Applied { amp: t.get(P_AMP), eq_pos: t.get(P_EQPOS), os: t.get(P_OS) }
    }

    /// Smoothed, CV-modulated normalised value of setting `i`.
    #[inline]
    fn n(&self, i: usize) -> f32 {
        self.sm[i]
    }

    /// The setting's value in its own unit (dB, ms, percent ...), from the smoothed normalised value.
    #[inline]
    fn v(&self, i: usize) -> f32 {
        let d = self.sh.t.def(i);
        d.min as f32 + self.sm[i] * (d.max - d.min) as f32
    }

    fn smooth_params(&mut self, sub_seconds: f32) {
        let k = 1.0 - (-sub_seconds / 0.02).exp();
        for i in 0..NP {
            let mut target = self.sh.t.norm(i);
            if let Some(slot) = CV_PARAMS.iter().position(|p| *p == i) {
                let c = self.cv[slot].get();
                if c.is_finite() {
                    target = (target + c.clamp(-1.0, 1.0)).clamp(0.0, 1.0);
                }
            }
            if !self.primed {
                self.sm[i] = target;
            } else {
                self.sm[i] += (target - self.sm[i]) * k;
            }
        }
        self.primed = true;
    }

    fn knobs(&self) -> Knobs {
        Knobs { gain: self.n(P_GAIN), bass: self.n(P_BASS), mid: self.n(P_MID), treble: self.n(P_TREBLE), presence: self.n(P_PRES), master: self.n(P_MASTER), sag: self.n(P_SAG) }
    }

    /// Swap in a waiting model / IR pair, change the amp. Called when the output is silent.
    fn commit(&mut self, want: Applied) {
        if want.amp != self.applied.amp {
            if (0..4).contains(&want.amp) {
                self.amps[want.amp as usize].clear();
            }
        }
        let sh = Arc::clone(&self.sh);
        self.applied = want;
        self.pre_eq.clear();
        self.post_eq.clear();
        self.settle();
        self.take_model(false);
        if sh.cab_waiting.load(Ordering::Acquire) {
            if let Ok(mut g) = sh.pending_cab.try_lock() {
                if let Some(c) = g.take() {
                    sh.cab_waiting.store(false, Ordering::Release);
                    let old = self.conv.swap(c);
                    self.conv.clear();
                    self.retire(Retired::Cab(old));
                    sh.cab_epoch.fetch_add(1, Ordering::Release);
                }
            }
        }
    }

    /// Finish a warm-up or a crossfade at once (called when the output is silent anyway).
    fn settle(&mut self) {
        if self.next.m.is_some() {
            std::mem::swap(&mut self.cur, &mut self.next);
            if let Some(old) = self.next.m.take() {
                self.retire(Retired::Model(old));
            }
            self.sh.model_epoch.fetch_add(1, Ordering::Release);
        }
        if let Some(old) = self.out.m.take() {
            self.retire(Retired::Model(old));
        }
        self.xf = None;
        self.warm_left = 0;
    }

    /// Take the waiting model (or the request to unload) into use. With `overlap` and a model already sounding, the
    /// new one is put beside it to warm up and the swap becomes a crossfade; without, it replaces the old one at once.
    fn take_model(&mut self, overlap: bool) {
        let sh = Arc::clone(&self.sh);
        if !sh.model_waiting.load(Ordering::Acquire) {
            return;
        }
        let Ok(mut g) = sh.pending_model.try_lock() else { return };
        sh.model_waiting.store(false, Ordering::Release);
        match g.take() {
            Some(m) => {
                if overlap {
                    // beside the old model (or the dry guitar, when nothing sounds yet) to warm up
                    self.warm_left = m.warm_samples();
                    self.next.set(m);
                } else {
                    if let Some(old) = self.cur.set(m) {
                        self.retire(Retired::Model(old));
                    }
                    sh.model_active.store(true, Ordering::Release);
                    sh.model_epoch.fetch_add(1, Ordering::Release);
                }
            }
            None => {
                if sh.unload.swap(false, Ordering::AcqRel) {
                    if overlap && self.cur.m.is_some() {
                        std::mem::swap(&mut self.cur, &mut self.out);
                        self.xf = Some(0.0);
                    } else if let Some(old) = self.cur.m.take() {
                        self.retire(Retired::Model(old));
                    }
                    sh.model_active.store(false, Ordering::Release);
                    sh.model_epoch.fetch_add(1, Ordering::Release);
                }
            }
        }
    }

    fn edge_gates(&mut self) {
        for (k, jack) in self.gates.iter_mut().enumerate() {
            jack.poll();
            let high = jack.gate();
            if high && !self.gate_prev[k] {
                let p = GATE_PARAMS[k].0;
                let cur = self.sh.t.get(p);
                self.sh.t.set(p, 1 - cur);
            }
            self.gate_prev[k] = high;
        }
    }
}

/// Start value and per-sample step of a linear ramp to `target` across `n` samples.
#[inline]
fn ramp(cur: &mut f32, target: f32, n: usize) -> (f32, f32) {
    let s = *cur;
    *cur = target;
    (s, (target - s) / n.max(1) as f32)
}

/// Transparent below 0.9, a smooth shoulder above it.
#[inline]
fn soft_limit(x: f32) -> f32 {
    let a = x.abs();
    if a < 0.9 {
        x
    } else {
        x.signum() * (0.9 + 0.1 * super::nam::fast_tanh((a - 0.9) * 10.0))
    }
}

impl Proc {
    /// One sub-block of at most `SUB` samples.
    fn block(&mut self, input: &[f32], out_l: &mut [f32], out_r: &mut [f32], sr: f32) {
        let n = input.len().min(SUB);
        let sub_s = n as f32 / sr;
        self.smooth_params(sub_s);
        let sh = Arc::clone(&self.sh);
        let t = &sh.t;

        // Structure changes happen with the amp faded out.
        let want = self.wanted();
        // A capture swap while the neural amp sounds is a crossfade when both models fit the budget at once; if they
        // do not, it is done at a silent moment like an amp change. With another amp sounding it is done at once.
        let mw = sh.model_waiting.load(Ordering::Relaxed);
        let busy = self.xf.is_some() || self.next.m.is_some();
        let audible = self.applied.amp == 4 && self.fade_target > 0.5;
        let fits = self.cur.m.as_ref().map(|m| m.share()).unwrap_or(0.0) + sh.pending_share.get() <= OVERLAP_MAX;
        let overlap = mw && !busy && audible && fits;
        let legacy = mw && !busy && audible && !fits;
        if want != self.applied || sh.cab_waiting.load(Ordering::Relaxed) || legacy {
            self.fade_target = 0.0;
        }
        if self.fade_target == 0.0 && self.fade <= 0.0001 {
            self.commit(want);
            self.fade_target = 1.0;
        } else if overlap {
            self.take_model(true);
        } else if mw && !busy && !audible && self.fade_target > 0.5 {
            self.take_model(false);
        }
        let fade_step = n as f32 / (0.012 * sr);
        let fade_next = if self.fade_target > self.fade { (self.fade + fade_step).min(1.0) } else { (self.fade - fade_step).max(0.0) };
        let fade_now = self.fade;
        self.fade = fade_next;

        let tuner_on = t.get(P_TUNER) == 1;
        let bypass = t.get(P_BYPASS) == 1;
        let mute = tuner_on && t.get(P_TUNER_MUTE) == 1;

        // Input: trim, DC block, peak meter, tuner feed.
        let mut x = [0.0f32; SUB];
        let mut raw = [0.0f32; SUB];
        let tg = db_to_lin(self.v(P_IN_TRIM));
        let (s, inc) = ramp(&mut self.gains[G_IN], tg, n);
        let ring_pos = sh.tuner_pos.load(Ordering::Relaxed);
        for i in 0..n {
            let a = if input[i].is_finite() { input[i] } else { 0.0 };
            self.in_peak = self.in_peak.max(a.abs());
            let y = a * (s + inc * i as f32);
            let o = y - self.dc.0 + 0.995 * self.dc.1;
            self.dc = (y, o);
            x[i] = o;
            raw[i] = o;
            if tuner_on {
                sh.tuner[(ring_pos + i) % TUNER_RING].set(o);
            }
        }
        if tuner_on {
            sh.tuner_pos.store((ring_pos + n) % (TUNER_RING * 1024), Ordering::Release);
        }
        if self.in_peak >= 0.98 {
            sh.clip.set(2.0);
        }

        // Gate.
        let thr_db = self.v(P_GATE);
        let enabled = thr_db > -89.5;
        let thr = db_to_lin(thr_db);
        let rel = self.v(P_GATE_REL) / 1000.0;
        let mut gmin = 1.0f32;
        for i in 0..n {
            let g = self.gate.run(x[i], thr, rel, sr, enabled);
            x[i] *= g;
            gmin = gmin.min(g);
        }
        self.gate_min = gmin;

        // Boost: a tightening high-pass and gain, cross-faded in so that the switch does not click.
        let boost_t = if t.get(P_BOOST_ON) == 1 { 1.0 } else { 0.0 };
        if boost_t > 0.0 || self.boost_sm > 0.0005 {
            self.boost_hp.c = super::dsp::Coef::highpass(boost_hp_hz(self.v(P_BOOST_TIGHT).round() as i32), 0.7071, sr);
            let bg = db_to_lin(self.v(P_BOOST_LVL) * 0.24);
            for i in 0..n {
                self.boost_sm += (boost_t - self.boost_sm) * 0.01;
                let b = self.boost_hp.run(x[i]) * bg;
                x[i] += (b - x[i]) * self.boost_sm;
            }
        }

        // Pre-EQ.
        let knobs = self.knobs();
        let eq_pos = self.applied.eq_pos;
        if eq_pos == 1 {
            self.pre_eq.set(&knobs, sr);
            for v in x[..n].iter_mut() {
                *v = self.pre_eq.run(*v);
            }
        }

        // Amp.
        let kind = self.applied.amp;
        let mut y = [0.0f32; SUB];
        let amp_in_db = self.v(P_AMP_IN);
        let amp_out_db = self.v(P_AMP_OUT);
        if (0..4).contains(&kind) {
            let factor = [1usize, 2, 4][self.applied.os.clamp(0, 2) as usize];
            let (s, inc) = ramp(&mut self.gains[G_AMP_IN], db_to_lin(amp_in_db), n);
            let amp = &mut self.amps[kind as usize];
            amp.set(knobs, sr, factor, eq_pos == 0);
            for i in 0..n {
                y[i] = amp.run(x[i] * (s + inc * i as f32));
            }
            let (s, inc) = ramp(&mut self.gains[G_AMP_OUT], db_to_lin(amp_out_db), n);
            for i in 0..n {
                y[i] *= s + inc * i as f32;
            }
            if y[..n].iter().any(|v| !v.is_finite()) {
                y = [0.0; SUB];
                self.amps[kind as usize].clear();
            }
            self.sh.model_active.store(self.cur.m.is_some(), Ordering::Relaxed);
        } else {
            let pre_db = (knobs.gain - 0.5) * 24.0 + amp_in_db;
            let post_db = (knobs.master - 0.5) * 18.0 + amp_out_db;
            let (in_lin, out_lin) = (db_to_lin(pre_db), db_to_lin(post_db));
            let level_match = t.get(P_LEVEL_MATCH) == 1;
            // The warmed-up model takes over: the old one (or the dry guitar) fades out.
            if self.next.m.is_some() && self.warm_left == 0 && self.xf.is_none() {
                std::mem::swap(&mut self.cur, &mut self.out);
                std::mem::swap(&mut self.cur, &mut self.next);
                self.xf = Some(0.0);
                sh.model_active.store(true, Ordering::Release);
                sh.model_epoch.fetch_add(1, Ordering::Release);
            }
            // The dry (EQ'd) guitar: what sounds with no model loaded, so the rig is never silent by surprise.
            let mut dry = [0.0f32; SUB];
            let (s, inc) = ramp(&mut self.gains[G_AMP_IN], in_lin, n);
            for i in 0..n {
                dry[i] = x[i] * (s + inc * i as f32);
            }
            let (s, inc) = ramp(&mut self.gains[G_AMP_OUT], out_lin, n);
            for i in 0..n {
                dry[i] *= s + inc * i as f32;
            }
            let t0 = Instant::now();
            let mut yc = [0.0f32; SUB];
            if !self.cur.run(&x[..n], &mut yc[..n], sr, in_lin, out_lin, level_match) {
                yc[..n].copy_from_slice(&dry[..n]);
            }
            if let Some(mut p) = self.xf {
                let mut yo = [0.0f32; SUB];
                if !self.out.run(&x[..n], &mut yo[..n], sr, in_lin, out_lin, level_match) {
                    yo[..n].copy_from_slice(&dry[..n]);
                }
                let step = 1.0 / (XFADE_S * sr);
                for i in 0..n {
                    let w = 0.5 - 0.5 * (std::f32::consts::PI * p.min(1.0)).cos();
                    y[i] = yo[i] + (yc[i] - yo[i]) * w;
                    p += step;
                }
                if p >= 1.0 {
                    self.xf = None;
                    if let Some(old) = self.out.m.take() {
                        self.retire(Retired::Model(old));
                    }
                } else {
                    self.xf = Some(p);
                }
            } else {
                y[..n].copy_from_slice(&yc[..n]);
            }
            if self.next.m.is_some() {
                // warming up: hears the live input, its output is thrown away
                let mut sink = [0.0f32; SUB];
                self.next.run(&x[..n], &mut sink[..n], sr, in_lin, out_lin, level_match);
                self.warm_left = self.warm_left.saturating_sub(n);
            }
            let busy = t0.elapsed().as_secs_f32() / sub_s;
            self.model_cpu += (busy - self.model_cpu) * 0.1;
            self.sh.model_active.store(self.cur.m.is_some(), Ordering::Relaxed);
        }
        if eq_pos == 2 || (kind == 4 && eq_pos == 0) {
            self.post_eq.set(&knobs, sr);
            for v in y[..n].iter_mut() {
                *v = self.post_eq.run(*v);
            }
        }
        // Fade for discrete changes.
        for i in 0..n {
            y[i] *= fade_now + (fade_next - fade_now) * (i as f32 / n as f32);
        }

        // Cabinet.
        let cab_t = if t.get(P_CAB_ON) == 1 { 1.0 } else { 0.0 };
        if cab_t > 0.0 || self.cab_sm > 0.0005 {
            if !self.cab_was {
                self.conv.clear();
                self.cuts.clear();
                self.cab_was = true;
            }
            self.conv.blend(self.n(P_MIC));
            self.cuts.set(low_cut_hz(self.v(P_LOW_CUT).round() as i32), high_cut_hz(self.v(P_HIGH_CUT).round() as i32), sr);
            let tg = db_to_lin(self.v(P_CAB_LEVEL));
            let (s, inc) = ramp(&mut self.gains[G_CAB], tg, n);
            for i in 0..n {
                self.cab_sm += (cab_t - self.cab_sm) * 0.004;
                let c = self.cuts.run(self.conv.run(y[i])) * (s + inc * i as f32);
                y[i] += (c - y[i]) * self.cab_sm;
            }
        } else {
            self.cab_was = false;
        }

        // Delay and reverb. Both keep ringing after they are switched off, then stop being computed.
        let dly_on = t.get(P_DLY_ON) == 1;
        let rev_on = t.get(P_REV_ON) == 1;
        if dly_on {
            self.dly_tail = sr * 10.0;
        } else if self.dly_tail > 0.0 {
            self.dly_tail -= n as f32;
            if self.dly_tail <= 0.0 {
                self.delay.clear();
            }
        }
        let rev_t60 = reverb_t60(self.v(P_REV_DECAY).round() as i32);
        if rev_on {
            self.rev_tail = sr * (rev_t60 + 1.0);
        } else if self.rev_tail > 0.0 {
            self.rev_tail -= n as f32;
            if self.rev_tail <= 0.0 {
                self.reverb.clear();
            }
        }
        let (dly_run, rev_run) = (self.dly_tail > 0.0, self.rev_tail > 0.0);
        let (dtime, dfb, dtone, dmix) = (self.v(P_DLY_TIME) * 0.001 * sr, (self.v(P_DLY_FB) / 100.0).min(0.95), delay_tone_hz(self.v(P_DLY_TONE).round() as i32), self.v(P_DLY_MIX) / 100.0);
        let (rdamp, rpre, rmix) = (reverb_damp_hz(self.v(P_REV_DAMP).round() as i32), (self.v(P_REV_PRE) * 0.001 * sr) as usize, self.v(P_REV_MIX) / 100.0);
        if rev_run {
            self.reverb.tune(sr, rev_t60);
        }
        let tg = db_to_lin(self.v(P_OUT));
        let (so, io) = ramp(&mut self.gains[G_OUT], tg, n);
        let mute_t = if mute { 0.0 } else { 1.0 };
        let byp_t = if bypass { 1.0 } else { 0.0 };
        for i in 0..n {
            let x0 = y[i];
            self.dly_sm += ((if dly_on { 1.0 } else { 0.0 }) - self.dly_sm) * 0.004;
            self.rev_sm += ((if rev_on { 1.0 } else { 0.0 }) - self.rev_sm) * 0.004;
            let (mut l, mut r) = (x0, x0);
            if dly_run {
                let (dl, dr) = self.delay.run(x0 * self.dly_sm, dtime, dfb, dtone, sr);
                l += dl * dmix;
                r += dr * dmix;
            }
            if rev_run {
                let (rl, rr) = self.reverb.run((l + r) * 0.5 * self.rev_sm, rpre, rdamp, &mut self.rev_phase);
                l += rl * rmix;
                r += rr * rmix;
            }
            let og = so + io * i as f32;
            self.mute_sm += (mute_t - self.mute_sm) * 0.003;
            self.byp_sm += (byp_t - self.byp_sm) * 0.003;
            let (d, m) = (raw[i], self.mute_sm);
            let (lo, ro) = (soft_limit(l * og), soft_limit(r * og));
            let lo = (lo + (d - lo) * self.byp_sm) * m;
            let ro = (ro + (d - ro) * self.byp_sm) * m;
            out_l[i] = if lo.is_finite() { lo } else { 0.0 };
            out_r[i] = if ro.is_finite() { ro } else { 0.0 };
            self.out_peak = self.out_peak.max(out_l[i].abs()).max(out_r[i].abs());
        }
        sh.gate_gain.set(self.gate_min);
    }
}

impl AudioProcessor for Proc {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sr: f32) {
        buffer.fill(0.0);
        let channels = channels.max(1);
        let frames = (buffer.len() / channels).min(BUS_FRAMES);
        if frames == 0 || !sr.is_finite() || !(8000.0..=MAX_RATE).contains(&sr) {
            return;
        }
        let t0 = Instant::now();
        self.sh.rate.set(sr);
        self.edge_gates();
        let src = self.sh.input.load(Ordering::Relaxed);
        let mut inb = std::mem::take(&mut self.inbuf);
        inb.clear();
        if src == TEST_INPUT {
            for _ in 0..frames {
                inb.push(self.guitar.next(sr) * 0.35);
            }
        } else {
            inb.extend_from_slice(self.reader.read(src));
            inb.truncate(frames);
            inb.resize(frames, 0.0);
        }
        let out_gain = (self.gain.0.get() + self.gain.1.get()).clamp(0.0, 1.0);
        let mut pos = 0;
        while pos < frames {
            let n = (frames - pos).min(SUB);
            let (mut l, mut r) = ([0.0f32; SUB], [0.0f32; SUB]);
            self.block(&inb[pos..pos + n], &mut l[..n], &mut r[..n], sr);
            for i in 0..n {
                self.pre[pos + i] = (l[i] + r[i]) * 0.5;
                let frame = &mut buffer[(pos + i) * channels..(pos + i + 1) * channels];
                if channels == 1 {
                    frame[0] = self.pre[pos + i] * out_gain;
                } else {
                    frame[0] = l[i] * out_gain;
                    frame[1] = r[i] * out_gain;
                }
            }
            pos += n;
        }
        publish(&self.bus_out, &self.pre[..frames]);
        self.inbuf = inb;
        let dt = frames as f32 / sr;
        let sh = &self.sh;
        sh.in_level.set(self.in_peak.min(1.5).max(sh.in_level.get() * 0.8));
        sh.out_level.set(self.out_peak.min(1.5).max(sh.out_level.get() * 0.8));
        self.in_peak = 0.0;
        self.out_peak = 0.0;
        let c = sh.clip.get();
        if c > 0.0 {
            sh.clip.set((c - dt).max(0.0));
        }
        let busy = t0.elapsed().as_secs_f32() / dt;
        self.cpu += (busy - self.cpu) * 0.1;
        sh.cpu.set(self.cpu);
        sh.model_cpu.set(self.model_cpu);
        self.tuner_on = sh.t.get(P_TUNER) == 1;
        self.flush_limbo();
    }
}
