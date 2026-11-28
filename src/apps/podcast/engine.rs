//! What the screen and the audio thread share (`Shared`) and the audio-thread engine (`Proc`): seven channel strips,
//! the pads, the ducker, the master limiter, the loudness meter and the recorder feed.

use super::clean::{Delay, PreparedRnn};
use super::dsp::*;
use super::pads::{self, Bank, Voices, N_PADS};
use super::params::*;
use super::record::{Ring, TRACKS};
use crate::audio_bus::NO_SOURCE;
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, AtomicUsize, Ordering::*};
use std::sync::{Arc, Mutex};

type Buf = Arc<Mutex<Vec<f32>>>;

/// How far the desk's outputs lag its inputs, in frames at the host rate: the one number the recorder, the monitoring
/// and the docs all use.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PathLatency {
    /// input to a channel's stem, to the mix-minus and to the pads: the cleanup's fixed delay (`Cleaner::latency_at`)
    pub stem: usize,
    /// input to the master and to the "Podcast" output: the stem's plus the limiter's look-ahead, whether or not the
    /// limiter is on (the wire it is replaced by is as long)
    pub master: usize,
}

/// The latency of the strips and the master at `rate`. Everything that has to be aligned asks here.
pub fn path_latency(rate: f32) -> PathLatency {
    let stem = super::clean::Cleaner::latency_at(rate);
    PathLatency { stem, master: stem + Limiter::latency_at(rate) }
}

/// States of the RNNoise state of a channel (`Shared::rnn_stage`).
pub const RNN_NONE: u8 = 0;
pub const RNN_BUILDING: u8 = 1;
pub const RNN_DELIVERED: u8 = 2;
pub const RNN_INSTALLED: u8 = 3;

pub struct Shared {
    p: Vec<AtomicU32>,
    /// the bus source each input channel listens to (`NO_SOURCE` = none)
    pub src: [AtomicUsize; N_SRC],
    pub inputs: [Mutex<Option<Buf>>; N_SRC],
    pub output: Buf,
    pub mm_output: Buf,
    pub mix_level: Arc<AtomicF32>,
    pub ext_mix_level: Arc<AtomicF32>,
    // meters, written by the audio thread
    pub peak: [AtomicF32; N_CH + 1],
    pub gate_red: [AtomicF32; N_CH],
    pub comp_red: [AtomicF32; N_CH],
    pub ess_red: [AtomicF32; N_CH],
    pub duck_red: AtomicF32,
    pub lim_red: AtomicF32,
    pub momentary: AtomicF32,
    pub short_term: AtomicF32,
    pub integrated: AtomicF32,
    pub true_peak: AtomicF32,
    pub loud_reset: AtomicBool,
    pub rate: AtomicU32,
    // pads
    pub bank: Mutex<Arc<Bank>>,
    pub bank_gen: AtomicU32,
    pub pad_trig: [AtomicU8; N_PADS],
    pub pad_mode: [AtomicU8; N_PADS],
    pub pad_on: [AtomicBool; N_PADS],
    pub pad_stop: AtomicBool,
    // recording
    pub rec_ring: Mutex<Option<Arc<Ring>>>,
    pub rec_gen: AtomicU32,
    pub rec_on: AtomicBool,
    pub rec_pause: AtomicBool,
    pub rec_frames: AtomicU64,
    // cleanup
    pub learn: [AtomicBool; N_CH],
    pub forget: [AtomicBool; N_CH],
    pub learn_left: [AtomicF32; N_CH],
    pub learned: [AtomicBool; N_CH],
    pub clean_red: [AtomicF32; N_CH],
    /// the RNNoise state of each channel: where it is (`RNN_*`), the worker's hand-over and what is heard
    pub rnn_stage: [AtomicU8; N_CH],
    pub rnn_inbox: [Mutex<Option<PreparedRnn>>; N_CH],
    pub rnn_heard: [AtomicBool; N_CH],
    /// the latency now, in frames at `rate` (see `path_latency`)
    pub lat_stem: AtomicU32,
    pub lat_master: AtomicU32,
    // names the player gave (the screen's; the recorder names the files by them)
    pub ch_names: Mutex<Vec<String>>,
    pub pad_names: Mutex<Vec<String>>,
}

impl Shared {
    pub fn new(output: Buf, mm_output: Buf, mix: (Arc<AtomicF32>, Arc<AtomicF32>)) -> Shared {
        let p = defs().iter().map(|d| AtomicU32::new(d.def.to_bits())).collect();
        Shared {
            p,
            src: std::array::from_fn(|_| AtomicUsize::new(NO_SOURCE)),
            inputs: std::array::from_fn(|_| Mutex::new(None)),
            output,
            mm_output,
            mix_level: mix.0,
            ext_mix_level: mix.1,
            peak: std::array::from_fn(|_| AtomicF32::new(0.0)),
            gate_red: std::array::from_fn(|_| AtomicF32::new(0.0)),
            comp_red: std::array::from_fn(|_| AtomicF32::new(0.0)),
            ess_red: std::array::from_fn(|_| AtomicF32::new(0.0)),
            duck_red: AtomicF32::new(0.0),
            lim_red: AtomicF32::new(0.0),
            momentary: AtomicF32::new(-120.0),
            short_term: AtomicF32::new(-120.0),
            integrated: AtomicF32::new(-120.0),
            true_peak: AtomicF32::new(-120.0),
            loud_reset: AtomicBool::new(false),
            rate: AtomicU32::new(48_000),
            bank: Mutex::new(Arc::new(pads::factory())),
            bank_gen: AtomicU32::new(1),
            pad_trig: std::array::from_fn(|_| AtomicU8::new(0)),
            pad_mode: std::array::from_fn(|i| AtomicU8::new(pads::default_mode(i))),
            pad_on: std::array::from_fn(|_| AtomicBool::new(false)),
            pad_stop: AtomicBool::new(false),
            rec_ring: Mutex::new(None),
            rec_gen: AtomicU32::new(0),
            rec_on: AtomicBool::new(false),
            rec_pause: AtomicBool::new(false),
            rec_frames: AtomicU64::new(0),
            learn: std::array::from_fn(|_| AtomicBool::new(false)),
            forget: std::array::from_fn(|_| AtomicBool::new(false)),
            learn_left: std::array::from_fn(|_| AtomicF32::new(0.0)),
            learned: std::array::from_fn(|_| AtomicBool::new(false)),
            clean_red: std::array::from_fn(|_| AtomicF32::new(0.0)),
            rnn_stage: std::array::from_fn(|_| AtomicU8::new(RNN_NONE)),
            rnn_inbox: std::array::from_fn(|_| Mutex::new(None)),
            rnn_heard: std::array::from_fn(|_| AtomicBool::new(false)),
            lat_stem: AtomicU32::new(path_latency(48_000.0).stem as u32),
            lat_master: AtomicU32::new(path_latency(48_000.0).master as u32),
            ch_names: Mutex::new(CH_NAMES.iter().map(|s| s.to_string()).collect()),
            pad_names: Mutex::new((0..N_PADS).map(|i| pads::pad_name(i).to_string()).collect()),
        }
    }

    /// A setting in real units.
    pub fn p(&self, i: usize) -> f32 {
        let v = f32::from_bits(self.p[i].load(Relaxed));
        if v.is_finite() {
            v
        } else {
            defs()[i].def
        }
    }

    pub fn set(&self, i: usize, v: f32) {
        let d = &defs()[i];
        let v = if v.is_finite() { v.clamp(d.min, d.max) } else { d.def };
        let v = match d.unit {
            Unit::Bool | Unit::Pick(_) => v.round(),
            _ => v,
        };
        self.p[i].store(v.to_bits(), Relaxed);
    }

    pub fn n(&self, i: usize) -> f32 {
        norm(i, self.p(i))
    }

    pub fn set_n(&self, i: usize, n: f32) {
        self.set(i, from_norm(i, n));
    }

    pub fn on(&self, i: usize) -> bool {
        self.p(i) >= 0.5
    }

    pub fn pick(&self, i: usize) -> usize {
        self.p(i).round().max(0.0) as usize
    }

    pub fn reset(&self, i: usize) {
        self.set(i, defs()[i].def);
    }

    /// RECORD QUALITY as the controls say it.
    pub fn rec_format(&self) -> super::record::RecFormat {
        super::record::RecFormat {
            depth: super::record::Depth::from_index(self.pick(G_REC_DEPTH)),
            rate: super::record::FILE_RATES[self.pick(G_REC_RATE).min(2)],
            stems: self.on(G_REC_STEMS),
            stems_stereo: self.on(G_REC_STEREO),
            master_mono: self.on(G_REC_MMONO),
        }
    }

    /// A RECORD QUALITY preset (0 VOICE SMALL, 1 STANDARD, 2 HIGH) written into the controls.
    pub fn set_rec_format(&self, f: &super::record::RecFormat) {
        self.set(G_REC_DEPTH, f.depth.index() as f32);
        self.set(G_REC_RATE, super::record::FILE_RATES.iter().position(|r| *r == f.rate).unwrap_or(1) as f32);
        self.set(G_REC_STEMS, f.stems as u8 as f32);
        self.set(G_REC_STEREO, f.stems_stereo as u8 as f32);
        self.set(G_REC_MMONO, f.master_mono as u8 as f32);
    }

    /// The processing of channel `ch` as the strip takes it.
    pub fn strip_set(&self, ch: usize) -> StripSet {
        let g = |k: usize| self.p(cp(ch, k));
        StripSet { hpf_hz: g(C_HPF), gate_db: g(C_GATE), comp_thr: g(C_THR), comp_ratio: g(C_RATIO), comp_make: g(C_MAKE), deess: g(C_DEESS), low: g(C_LOW), mid: g(C_MID), high: g(C_HIGH), clean: super::clean::CleanSet { on: g(C_CLEAN) >= 0.5, purify: g(C_PURIFY), derev: g(C_DEREV), deplo: g(C_DEPLO), wet: g(C_WET), ab: g(C_AB) >= 0.5, engine: super::clean::Engine::from_index(g(C_ENGINE).round() as usize) } }
    }

    /// Puts a voice preset into the channel's settings.
    pub fn apply_preset(&self, ch: usize, k: usize) {
        let s = preset(k);
        self.set(cp(ch, C_PRESET), k as f32);
        self.set(cp(ch, C_HPF), s.hpf_hz);
        self.set(cp(ch, C_GATE), s.gate_db);
        self.set(cp(ch, C_THR), s.comp_thr);
        self.set(cp(ch, C_RATIO), s.comp_ratio);
        self.set(cp(ch, C_MAKE), s.comp_make);
        self.set(cp(ch, C_DEESS), s.deess);
        self.set(cp(ch, C_LOW), s.low);
        self.set(cp(ch, C_MID), s.mid);
        self.set(cp(ch, C_HIGH), s.high);
    }

    pub fn pad_press(&self, pad: usize) {
        if pad < N_PADS {
            self.pad_trig[pad].store(1, Relaxed);
        }
    }

    pub fn pad_release(&self, pad: usize) {
        if pad < N_PADS && self.pad_trig[pad].load(Relaxed) == 0 {
            self.pad_trig[pad].store(2, Relaxed);
        }
    }

    pub fn ch_name(&self, ch: usize) -> String {
        self.ch_names.lock().ok().and_then(|n| n.get(ch).cloned()).unwrap_or_else(|| CH_NAMES[ch.min(N_CH - 1)].to_string())
    }

    pub fn pad_name(&self, i: usize) -> String {
        self.pad_names.lock().ok().and_then(|n| n.get(i).cloned()).unwrap_or_else(|| pads::pad_name(i).to_string())
    }

    pub fn recording_secs(&self) -> f64 {
        self.rec_frames.load(Relaxed) as f64 / self.rate.load(Relaxed).max(1) as f64
    }

    pub fn reset_loudness(&self) {
        self.loud_reset.store(true, Relaxed);
    }
}

pub struct Proc {
    sh: Arc<Shared>,
    sr: f32,
    strips: Vec<Strip>,
    voices: Voices,
    ducker: Ducker,
    limiter: Limiter,
    /// the limiter's look-ahead as a plain delay, heard when the limiter is off, so the master's latency never changes
    wire: [Delay; 2],
    loud: Loudness,
    tp: [TruePeak; 2],
    bank: Arc<Bank>,
    bank_gen: u32,
    ring: Option<Arc<Ring>>,
    ring_gen: u32,
    input: Vec<Vec<f32>>,
    gain_prev: [f32; N_CH],
    lvl_s: [f32; N_CH],
    master_s: f32,
    primed: bool,
    /// the audio thread's one-time set-up (`clean::prime_thread`) has run
    thread_primed: bool,
    master_prev: f32,
    mix_prev: f32,
    pad_duck: f32,
    pad_duck_c: f32,
    peaks: [f32; N_CH + 1],
    rel: f32,
}

impl Proc {
    pub fn new(sh: Arc<Shared>, sr: f32) -> Proc {
        let bank = sh.bank.lock().map(|b| Arc::clone(&b)).unwrap_or_else(|_| Arc::new(pads::factory()));
        Proc {
            sr,
            strips: (0..N_CH).map(|_| Strip::new_lazy(sr)).collect(),
            voices: Voices::new(sr),
            ducker: Ducker::new(sr, 0.8),
            limiter: Limiter::new(sr),
            wire: [Delay::new(Limiter::latency_at(sr)), Delay::new(Limiter::latency_at(sr))],
            loud: Loudness::new(sr),
            tp: [TruePeak::new(), TruePeak::new()],
            bank,
            bank_gen: sh.bank_gen.load(Relaxed),
            ring: None,
            ring_gen: 0,
            input: (0..N_SRC).map(|_| Vec::with_capacity(8192)).collect(),
            gain_prev: [0.0; N_CH],
            lvl_s: [0.0; N_CH],
            master_s: 0.0,
            primed: false,
            thread_primed: false,
            master_prev: 1.0,
            mix_prev: 1.0,
            pad_duck: 1.0,
            pad_duck_c: coef(sr, 0.04),
            peaks: [0.0; N_CH + 1],
            rel: 0.0,
            sh,
        }
    }

    fn set_rate(&mut self, sr: f32) {
        self.sr = sr;
        for s in self.strips.iter_mut() {
            s.set_rate(sr);
        }
        self.voices.set_rate(sr);
        self.ducker = Ducker::new(sr, 0.8);
        self.limiter = Limiter::new(sr);
        self.wire = [Delay::new(Limiter::latency_at(sr)), Delay::new(Limiter::latency_at(sr))];
        self.loud = Loudness::new(sr);
        self.pad_duck_c = coef(sr, 0.04);
        self.sh.rate.store(sr as u32, Relaxed);
        let lat = path_latency(sr);
        self.sh.lat_stem.store(lat.stem as u32, Relaxed);
        self.sh.lat_master.store(lat.master as u32, Relaxed);
        // the strips were rebuilt without their RNNoise state: the app builds new ones for this rate
        for st in self.sh.rnn_stage.iter() {
            st.store(RNN_NONE, Relaxed);
        }
    }

    pub fn process(&mut self, out: &mut [f32], channels: usize, rate: f32) {
        out.fill(0.0);
        if channels == 0 || !rate.is_finite() || rate < 1000.0 {
            return;
        }
        if !self.thread_primed {
            self.thread_primed = true;
            super::clean::prime_thread();
        }
        if (rate - self.sr).abs() > 0.5 {
            self.set_rate(rate);
        }
        let sh = Arc::clone(&self.sh);
        let frames = out.len() / channels;
        if frames == 0 {
            return;
        }
        // ---- once per block: the pads' sounds, the recorder, the controls
        let g = sh.bank_gen.load(Relaxed);
        if g != self.bank_gen {
            if let Ok(b) = sh.bank.try_lock() {
                self.bank = Arc::clone(&b);
                self.bank_gen = g;
            }
        }
        let g = sh.rec_gen.load(Relaxed);
        if g != self.ring_gen {
            if let Ok(r) = sh.rec_ring.try_lock() {
                self.ring = r.as_ref().map(Arc::clone);
                self.ring_gen = g;
            }
        }
        if sh.loud_reset.swap(false, Relaxed) {
            self.loud.reset();
            self.tp[0].reset();
            self.tp[1].reset();
        }
        if sh.pad_stop.swap(false, Relaxed) {
            self.voices.stop_all();
        }
        for i in 0..N_PADS {
            match sh.pad_trig[i].swap(0, Relaxed) {
                1 => self.voices.press(i, sh.pad_mode[i].load(Relaxed)),
                2 => self.voices.release(i, sh.pad_mode[i].load(Relaxed)),
                _ => {}
            }
        }
        for ch in 0..N_CH {
            // an RNNoise state a worker built: only a box moves here (a state of another rate stays where it is)
            if sh.rnn_stage[ch].load(Relaxed) == RNN_DELIVERED {
                if let Ok(mut slot) = sh.rnn_inbox[ch].try_lock() {
                    let fits = slot.as_ref().map(|p| self.strips[ch].clean.accepts_rnn(p));
                    match fits {
                        Some(true) => {
                            if let Some(p) = slot.take() {
                                self.strips[ch].clean.install_rnn(p);
                                sh.rnn_stage[ch].store(RNN_INSTALLED, Relaxed);
                            }
                        }
                        Some(false) => sh.rnn_stage[ch].store(RNN_NONE, Relaxed),
                        None => sh.rnn_stage[ch].store(RNN_NONE, Relaxed),
                    }
                }
            }
            if sh.learn[ch].swap(false, Relaxed) {
                self.strips[ch].clean.learn(4.0);
            }
            if sh.forget[ch].swap(false, Relaxed) {
                self.strips[ch].clean.forget();
            }
        }
        // levels move smoothly: a 30 ms glide in dB, and never faster than 60 dB a second, so a jump of the fader or a
        // touch that slips cannot click or lurch
        let block_s = frames as f32 / self.sr;
        let glide = 1.0 - (-block_s / 0.03).exp();
        let max_step = 60.0 * block_s;
        let mut gain_to = [0.0f32; N_CH];
        let mut pan = [(1.0f32, 1.0f32); N_CH];
        for ch in 0..N_CH {
            let s = sh.strip_set(ch);
            self.strips[ch].apply(&s);
            let lvl = sh.p(cp(ch, C_LEVEL));
            if !self.primed {
                self.lvl_s[ch] = lvl;
            }
            self.lvl_s[ch] += ((lvl - self.lvl_s[ch]) * glide).clamp(-max_step, max_step);
            gain_to[ch] = if sh.on(cp(ch, C_ON)) && !sh.on(cp(ch, C_MUTE)) && self.lvl_s[ch] > -59.5 && lvl > -59.5 { db_to_lin(self.lvl_s[ch]) } else { 0.0 };
            let p = sh.p(cp(ch, C_PAN));
            pan[ch] = ((1.0 - p).min(1.0), (1.0 + p).min(1.0));
        }
        let duck_on = sh.on(G_DUCK_ON);
        self.ducker.amount_db = sh.p(G_DUCK_AMT);
        self.ducker.set_release(self.sr, sh.p(G_DUCK_REL));
        let pad_gain = db_to_lin(sh.p(G_PAD_LEVEL));
        let pad_duck_on = sh.on(G_PAD_DUCK);
        let limit_on = sh.on(G_LIMIT);
        self.limiter.set_ceiling_db(sh.p(G_CEIL));
        let mdb = sh.p(G_MASTER);
        if !self.primed {
            self.master_s = mdb;
        }
        self.master_s += ((mdb - self.master_s) * glide).clamp(-max_step, max_step);
        self.primed = true;
        let master_to = if sh.on(G_MMUTE) { 0.0 } else { db_to_lin(self.master_s) };
        let mix_to = (sh.mix_level.get() + sh.ext_mix_level.get()).clamp(0.0, 2.0);
        let (m_from, x_from, g_from) = (self.master_prev, self.mix_prev, self.gain_prev);
        self.master_prev = master_to;
        self.mix_prev = mix_to;
        self.gain_prev = gain_to;
        // ---- the inputs
        for k in 0..N_SRC {
            let buf = &mut self.input[k];
            buf.clear();
            if let Ok(slot) = sh.inputs[k].try_lock() {
                if let Some(b) = slot.as_ref() {
                    if let Ok(b) = b.try_lock() {
                        buf.extend(b.iter().take(frames));
                    }
                }
            }
            buf.resize(frames, 0.0);
        }
        let rec_live = sh.rec_on.load(Relaxed) && !sh.rec_pause.load(Relaxed);
        let ring = if rec_live { self.ring.clone() } else { None };
        let mut bus = sh.output.try_lock().ok();
        let mut mm = sh.mm_output.try_lock().ok();
        if let Some(b) = bus.as_mut() {
            b.clear();
        }
        if let Some(b) = mm.as_mut() {
            b.clear();
        }
        let mut stems = [0.0f32; N_CH];
        let mut frame = [0.0f32; TRACKS];
        let any_effect = self.voices.any_effect();
        for i in 0..frames {
            let t = (i + 1) as f32 / frames as f32;
            // the channel strips
            for ch in 0..N_SRC {
                stems[ch] = self.strips[ch].process(self.input[ch][i]);
            }
            let pads_in = self.voices.render(&self.bank) * pad_gain;
            stems[CH_PADS] = self.strips[CH_PADS].process(pads_in);
            // the faders and the voices' level (what the music ducks to)
            let mut outs = [0.0f32; N_CH];
            let mut voice = 0.0f32;
            for ch in 0..N_CH {
                let gn = g_from[ch] + (gain_to[ch] - g_from[ch]) * t;
                outs[ch] = stems[ch] * gn;
                if CH_MIC[ch] || ch == CH_CALL {
                    voice = voice.max(outs[ch].abs());
                }
            }
            let dg = if duck_on { self.ducker.process(voice) } else { 1.0 };
            let pad_target = if pad_duck_on && any_effect { db_to_lin(-10.0) } else { 1.0 };
            self.pad_duck = pad_target + (self.pad_duck - pad_target) * self.pad_duck_c;
            outs[CH_MUSIC] *= dg * self.pad_duck;
            // the mix
            let (mut l, mut r, mut cl, mut cr) = (0.0, 0.0, 0.0, 0.0);
            for ch in 0..N_CH {
                let (a, b) = (outs[ch] * pan[ch].0, outs[ch] * pan[ch].1);
                l += a;
                r += b;
                if ch == CH_CALL {
                    cl = a;
                    cr = b;
                }
                let pk = outs[ch].abs();
                if pk > self.peaks[ch] {
                    self.peaks[ch] = pk;
                }
            }
            let gm = m_from + (master_to - m_from) * t;
            let (ml, mr) = ((l - cl) * gm, (r - cr) * gm);
            let (l, r) = (l * gm, r * gm);
            let (wl, wr) = (self.wire[0].process(l), self.wire[1].process(r));
            let (l, r) = if limit_on { self.limiter.process(l, r) } else { (fin(wl), fin(wr)) };
            let pk = l.abs().max(r.abs());
            if pk > self.peaks[N_CH] {
                self.peaks[N_CH] = pk;
            }
            self.loud.push(l, r);
            self.tp[0].push(l);
            self.tp[1].push(r);
            if let Some(rg) = ring.as_ref() {
                frame[0] = l;
                frame[1] = r;
                frame[2..2 + N_CH].copy_from_slice(&stems);
                rg.push(&frame);
            }
            let mg = x_from + (mix_to - x_from) * t;
            let f = &mut out[i * channels..(i + 1) * channels];
            if channels == 1 {
                f[0] = (l + r) * 0.5 * mg;
            } else {
                f[0] = l * mg;
                f[1] = r * mg;
            }
            if let Some(b) = bus.as_mut() {
                b.push((l + r) * 0.5);
            }
            if let Some(b) = mm.as_mut() {
                b.push(fin(ml + mr) * 0.5);
            }
        }
        if ring.is_some() {
            sh.rec_frames.fetch_add(frames as u64, Relaxed);
        }
        // ---- once per block: the meters
        let fall = (-(frames as f32) / self.sr / 0.3).exp();
        for k in 0..=N_CH {
            sh.peak[k].set(self.peaks[k]);
            self.peaks[k] *= fall;
        }
        for ch in 0..N_CH {
            sh.gate_red[ch].set(self.strips[ch].gate.reduction_db());
            sh.comp_red[ch].set(self.strips[ch].comp.reduction_db());
            sh.ess_red[ch].set(self.strips[ch].deess.reduction_db());
            sh.learn_left[ch].set(self.strips[ch].clean.learning_left_secs());
            sh.learned[ch].store(self.strips[ch].clean.learned, Relaxed);
            sh.clean_red[ch].set(self.strips[ch].clean.removed_db);
            sh.rnn_heard[ch].store(self.strips[ch].clean.heard() == super::clean::Engine::Rnn, Relaxed);
        }
        sh.duck_red.set(self.ducker.reduction_db());
        sh.lim_red.set(if limit_on { self.limiter.reduction_db } else { 0.0 });
        sh.momentary.set(self.loud.momentary);
        sh.short_term.set(self.loud.short_term);
        sh.integrated.set(self.loud.integrated());
        sh.true_peak.set(lin_to_db(self.tp[0].max.max(self.tp[1].max)));
        self.voices.refresh();
        for i in 0..N_PADS {
            sh.pad_on[i].store(self.voices.playing[i], Relaxed);
        }
        self.rel = 0.0;
    }
}

fn fin(x: f32) -> f32 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

pub struct Processor {
    pub p: Proc,
}

impl crate::audio::AudioProcessor for Processor {
    fn process(&mut self, buffer: &mut [f32], channels: usize, sample_rate: f32) {
        self.p.process(buffer, channels, sample_rate);
    }
}
