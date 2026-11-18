//! The audio thread's side of Chisel: the link to the screen thread (`Shared`, atomics only) and an additive voice whose
//! spectrum is the hand's relief.
//!
//! The sound: 24 harmonics of one pitch, each with its own amplitude (the screen thread sculpts them from the depth data,
//! `model::spectra`), summed from a sine table with Schroeder phases (so the sum has a low crest factor). A spectral filter
//! (the magnitude of a two-pole low-pass) follows the tilt, harmonics above 0.45 of the sample rate are faded out so
//! nothing aliases, the level is matched to a fixed RMS whatever the spectrum, and a slightly detuned partner is added to
//! one side and taken from the other, so the mono sum is exactly the unwidened voice. Pan is constant power with a
//! compensated centre, limited to +-0.7 so the mono level stays within 3 dB. A soft clip is the last stage.
//!
//! Real-time rules: nothing here allocates, locks or blocks after `Engine::new`. A watchdog (`STALE_S`) treats the hand as
//! gone when the screen thread stops publishing, so a stalled UI can never leave a note stuck on.

use super::model::*;
use crate::apps::vantage::dsp::{Echo, Meter, Reverb};
use crate::apps::vantage::model::{quantise, ScaleMask};
use crate::apps::voice_kit::Table;
use crate::util::AtomicF32;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering::Relaxed};

pub const MAXB: usize = 256;
const SUB: usize = 64;
/// The screen thread must publish at least this often; if it does not, the hand counts as gone.
pub const STALE_S: f32 = 0.35;
/// The level every spectrum is matched to (RMS), about -16 dBFS.
pub const TARGET_RMS: f32 = 0.16;
const TAU: f32 = std::f32::consts::TAU;

/// What the audio thread tells the screen.
pub struct Out {
    pub level: AtomicF32,
    pub bands: [AtomicF32; 8],
    /// The MIDI note sounding (-1 = none).
    pub note: AtomicI32,
    pub amp: AtomicF32,
    pub stale: AtomicBool,
}

/// The link between the screen thread and the audio thread.
pub struct Shared {
    pub t: Table<NP>,
    /// Counts the screen thread's ticks: the watchdog's heartbeat.
    pub beat: AtomicU32,
    pub armed: AtomicBool,
    pub present: AtomicBool,
    pub note: AtomicF32,
    pub bright: AtomicF32,
    pub cutoff: AtomicF32,
    pub pan: AtomicF32,
    pub slice: AtomicF32,
    /// Counts accents (a push) and hushes (a pull).
    pub accent: AtomicU32,
    pub hush: AtomicU32,
    /// Octaves of transposition from sweeps (-2..2).
    pub octave: AtomicI32,
    /// The sculpted spectra: `NS` slices of `NH` harmonic amplitudes.
    pub spec: [AtomicF32; NS * NH],
    /// The Space and Brightness modulation inputs (-1..1).
    pub cv: [AtomicF32; 2],
    /// Control outputs the screen thread works out: height, tilt, open, take (0..1).
    pub cv_out: [AtomicF32; 4],
    pub out: Out,
}

fn af(v: f32) -> AtomicF32 {
    AtomicF32::new(v)
}

impl Shared {
    pub fn new() -> Shared {
        Shared {
            t: Table::new(&DEFS),
            beat: AtomicU32::new(0),
            armed: AtomicBool::new(true),
            present: AtomicBool::new(false),
            note: af(60.0),
            bright: af(0.5),
            cutoff: af(0.6),
            pan: af(0.0),
            slice: af(0.0),
            accent: AtomicU32::new(0),
            hush: AtomicU32::new(0),
            octave: AtomicI32::new(0),
            spec: std::array::from_fn(|_| af(0.0)),
            cv: [af(0.0), af(0.0)],
            cv_out: std::array::from_fn(|_| af(0.0)),
            out: Out { level: af(0.0), bands: std::array::from_fn(|_| af(0.0)), note: AtomicI32::new(-1), amp: af(0.0), stale: AtomicBool::new(false) },
        }
    }
    pub fn get(&self, i: usize) -> i32 {
        self.t.get(i)
    }
    pub fn heartbeat(&self) {
        self.beat.fetch_add(1, Relaxed);
    }
    /// What the screen thread decided the hand asks for.
    pub fn publish(&self, p: &Perf) {
        let fin = |v: f32, d: f32| if v.is_finite() { v } else { d };
        self.present.store(p.present, Relaxed);
        self.note.set(fin(p.note, 60.0).clamp(0.0, 127.0));
        self.bright.set(fin(p.bright, 0.5).clamp(0.0, 1.0));
        self.cutoff.set(fin(p.cutoff, 0.6).clamp(0.0, 1.0));
        self.pan.set(fin(p.pan, 0.0).clamp(-1.0, 1.0));
        self.slice.set(fin(p.slice, 0.0).clamp(0.0, (NS - 1) as f32));
    }
    pub fn publish_spectra(&self, s: &[f32; NS * NH]) {
        for (a, v) in self.spec.iter().zip(s.iter()) {
            a.set(if v.is_finite() { v.clamp(0.0, 2.0) } else { 0.0 });
        }
    }
}

/// The settings as one block of plain numbers.
#[derive(Clone, Copy)]
struct Cfg {
    scale: i32,
    root: i32,
    glide_s: f32,
    width: f32,
    echo: f32,
    space: f32,
}
impl Cfg {
    fn read(sh: &Shared) -> Cfg {
        let g = |i: usize| sh.t.get(i);
        Cfg {
            scale: g(P_SCALE),
            root: g(P_ROOT),
            glide_s: [0.0, 0.005, 0.01, 0.02, 0.04, 0.08, 0.15, 0.25, 0.4, 0.7][g(P_GLIDE).clamp(0, 9) as usize],
            width: g(P_WIDTH) as f32 / 10.0,
            echo: g(P_ECHO) as f32 / 10.0,
            space: g(P_SPACE) as f32 / 10.0,
        }
    }
}

pub struct Engine {
    sr: f32,
    tab: Box<[f32; 1026]>,
    ph: f32,
    ph2: f32,
    phase_off: [f32; NH],
    /// The amplitude each harmonic is at now and where it is going this sub-block.
    amp: [f32; NH],
    mask: ScaleMask,
    mask_key: (i32, i32),
    held: Option<i32>,
    pitch: f32,
    env: f32,
    was_present: bool,
    gain: f32,
    bright: f32,
    cutoff: f32,
    pan: f32,
    slice: f32,
    accent: f32,
    hush: f32,
    last_accent: u32,
    last_hush: u32,
    last_beat: u32,
    stale_s: f32,
    echo: Echo,
    rev: Reverb,
    meter: Meter,
    // for the processor
    sounding: Option<(u8, u8)>,
    pub gate_cv: bool,
    pub voct_cv: f32,
}

impl Engine {
    pub fn new(sr: f32) -> Box<Engine> {
        let mut tab = Box::new([0.0f32; 1026]);
        for (i, v) in tab.iter_mut().enumerate() {
            *v = (i as f32 / 1024.0 * TAU).sin();
        }
        let phase_off = std::array::from_fn(|k| {
            let n = (k + 1) as f32;
            (0.5 * n * n / NH as f32).fract()
        });
        Box::new(Engine {
            sr,
            tab,
            ph: 0.0,
            ph2: 0.0,
            phase_off,
            amp: [0.0; NH],
            mask: ScaleMask::new(7, 0),
            mask_key: (-1, -1),
            held: None,
            pitch: 60.0,
            env: 0.0,
            was_present: false,
            gain: 1.0,
            bright: 0.5,
            cutoff: 0.6,
            pan: 0.0,
            slice: 0.0,
            accent: 0.0,
            hush: 0.0,
            last_accent: 0,
            last_hush: 0,
            last_beat: 0,
            stale_s: 0.0,
            echo: Echo::new(),
            rev: Reverb::new(sr),
            meter: Meter::new(sr),
            sounding: None,
            gate_cv: false,
            voct_cv: 0.0,
        })
    }

    pub fn set_rate(&mut self, sr: f32) {
        if (sr - self.sr).abs() < 1.0 || !(8000.0..=200_000.0).contains(&sr) {
            return;
        }
        self.sr = sr;
        self.rev.set_rate(sr);
        self.meter.set_rate(sr);
        self.echo.clear();
    }

    /// Everything off, at once and quietly (STOP, PANIC, leaving the app).
    pub fn silence(&mut self) {
        self.env = 0.0;
        self.amp = [0.0; NH];
        self.held = None;
        self.echo.clear();
        self.rev.clear();
        self.sounding = None;
    }

    pub fn sounding(&self) -> Option<(u8, u8)> {
        self.sounding
    }
    pub fn sample_rate(&self) -> f32 {
        self.sr
    }

    #[inline]
    fn sin_t(&self, turns: f32) -> f32 {
        let t = turns - turns.floor();
        let x = t * 1024.0;
        let i = x as usize;
        let f = x - i as f32;
        self.tab[i] + (self.tab[i + 1] - self.tab[i]) * f
    }

    /// One control tick of `dt` seconds: the screen thread's numbers in, this sub-block's targets out. Returns the
    /// harmonic amplitudes to reach by the end of the sub-block and the partner's share.
    fn control(&mut self, sh: &Shared, cfg: &Cfg, dt: f32, target: &mut [f32; NH]) -> (f32, f32) {
        // the watchdog: a screen thread that stopped publishing means no hand
        let beat = sh.beat.load(Relaxed);
        if beat != self.last_beat {
            self.last_beat = beat;
            self.stale_s = 0.0;
        } else {
            self.stale_s = (self.stale_s + dt).min(60.0);
        }
        let stale = self.stale_s > STALE_S;
        sh.out.stale.store(stale, Relaxed);
        let present = sh.present.load(Relaxed) && sh.armed.load(Relaxed) && !stale;
        let k = |tau: f32| 1.0 - (-dt / tau).exp();
        self.env += ((present as u32 as f32) - self.env) * if present { k(0.025) } else if stale { k(0.05) } else { k(0.22) };
        if self.mask_key != (cfg.scale, cfg.root) {
            self.mask = ScaleMask::new(cfg.scale, cfg.root);
            self.mask_key = (cfg.scale, cfg.root);
            self.held = None;
        }
        // pitch: where the hand is, on the scale, with a glide; a hand that has just arrived starts on its note
        let octave = sh.octave.load(Relaxed).clamp(-2, 2);
        let want = (sh.note.get() + 12.0 * octave as f32).clamp(0.0, 127.0);
        let want = if want.is_finite() { want } else { 60.0 };
        let target_note = if cfg.scale > 0 {
            let q = quantise(&self.mask, want, self.held);
            self.held = Some(q);
            q as f32
        } else {
            want
        };
        if present && !self.was_present {
            self.pitch = target_note;
        } else if cfg.glide_s < 0.002 {
            self.pitch = target_note;
        } else {
            self.pitch += (target_note - self.pitch) * k(cfg.glide_s);
        }
        self.was_present = present;
        self.bright += (sh.bright.get() + sh.cv[1].get() * 0.4 - self.bright) * k(0.05);
        self.cutoff += (sh.cutoff.get() - self.cutoff) * k(0.05);
        self.pan += (sh.pan.get() - self.pan) * k(0.05);
        self.slice += (sh.slice.get() - self.slice) * k(0.08);
        let (ac, hu) = (sh.accent.load(Relaxed), sh.hush.load(Relaxed));
        if ac != self.last_accent {
            self.last_accent = ac;
            self.accent = 1.0;
        }
        if hu != self.last_hush {
            self.last_hush = hu;
            self.hush = 1.0;
        }
        self.accent *= (-dt / 0.18).exp();
        self.hush *= (-dt / 0.35).exp();
        // the spectrum at this slice position
        let pos = self.slice.clamp(0.0, (NS - 1) as f32);
        let (i0, fr) = ((pos.floor() as usize).min(NS - 1), pos - pos.floor());
        let i1 = (i0 + 1).min(NS - 1);
        let f0 = 440.0 * 2f32.powf((self.pitch - 69.0) / 12.0);
        let cut = (self.cutoff + 0.3 * self.accent).clamp(0.0, 1.0);
        let fc = 300.0 * 2f32.powf(cut * 6.0);
        let mut p2 = 0.0f32;
        for h in 0..NH {
            let raw = sh.spec[i0 * NH + h].get() * (1.0 - fr) + sh.spec[i1 * NH + h].get() * fr;
            let fk = (h + 1) as f32 * f0;
            let bl = if fk > 0.45 * self.sr { 0.0 } else if fk > 0.35 * self.sr { (0.45 * self.sr - fk) / (0.10 * self.sr) } else { 1.0 };
            let x = fk / fc;
            let w = 1.0 / (1.0 + x * x * x * x).sqrt();
            let a = if raw.is_finite() { raw.clamp(0.0, 2.0) } else { 0.0 } * w * bl;
            target[h] = a;
            p2 += a * a * 0.5;
        }
        let want_gain = (TARGET_RMS / (p2.sqrt() + 1e-4)).clamp(0.05, 6.0);
        self.gain += (want_gain - self.gain) * k(0.04);
        let level = self.env * (1.0 + 0.4 * self.accent) * (1.0 - 0.85 * self.hush);
        for a in target.iter_mut() {
            *a *= self.gain * level;
        }
        // the partner takes its share of the width setting (it is added to one side and taken from the other)
        (f0, cfg.width * 0.5)
    }

    pub fn run_block(&mut self, sh: &Shared, l: &mut [f32], r: &mut [f32]) {
        let n = l.len().min(r.len());
        l[..n].fill(0.0);
        r[..n].fill(0.0);
        let cfg = Cfg::read(sh);
        let sr = self.sr;
        let mut done = 0;
        let delay = (0.36 * sr) as usize;
        let echo_mix = cfg.echo * 0.6;
        let rev_mix = (cfg.space + sh.cv[0].get() * 0.4).clamp(0.0, 1.0);
        let lpk = (1.0 - (-TAU * 3200.0 / sr).exp()).clamp(0.001, 0.9);
        let mut target = [0.0f32; NH];
        while done < n {
            let m = (n - done).min(SUB);
            let (f0, partner) = self.control(sh, &cfg, m as f32 / sr, &mut target);
            let mut step = [0.0f32; NH];
            for h in 0..NH {
                step[h] = (target[h] - self.amp[h]) / m as f32;
            }
            let (inc, inc2) = (f0 / sr, f0 * 1.0035 / sr);
            // constant power pan with the centre at unity (the mono sum then stays within 3 dB)
            let th = (self.pan.clamp(-0.7, 0.7) + 1.0) * std::f32::consts::FRAC_PI_4;
            let (gl, gr) = (th.cos() * std::f32::consts::SQRT_2, th.sin() * std::f32::consts::SQRT_2);
            for i in 0..m {
                let (mut x, mut p) = (0.0f32, 0.0f32);
                for h in 0..NH {
                    self.amp[h] += step[h];
                    let a = self.amp[h];
                    if a > 1e-5 {
                        let kf = (h + 1) as f32;
                        x += a * self.sin_t(kf * self.ph + self.phase_off[h]);
                        if h < 10 {
                            p += a * self.sin_t(kf * self.ph2 + self.phase_off[h]);
                        }
                    }
                }
                self.ph += inc;
                self.ph -= self.ph.floor();
                self.ph2 += inc2;
                self.ph2 -= self.ph2.floor();
                // the partner is in the left and out of the right: the mono sum is x
                let (dl, dr) = ((x + p * partner) * gl, (x - p * partner) * gr);
                let (el, er) = if echo_mix > 0.001 { self.echo.run(dl * 0.7, dr * 0.7, delay, 0.42, lpk) } else { self.echo.run(0.0, 0.0, delay, 0.0, lpk) };
                let (rl, rr) = if rev_mix > 0.002 { self.rev.run((dl + dr) * 0.5) } else { (0.0, 0.0) };
                let ol = soft(dl + el * echo_mix + rl * rev_mix * 2.2);
                let or = soft(dr + er * echo_mix + rr * rev_mix * 2.2);
                l[done + i] = ol;
                r[done + i] = or;
                self.meter.run((ol + or) * 0.5);
            }
            done += m;
        }
        let live = self.env > 0.04;
        let note = self.pitch.round().clamp(0.0, 127.0);
        sh.out.note.store(if live { note as i32 } else { -1 }, Relaxed);
        sh.out.amp.set(self.env);
        self.sounding = if live { Some((note as u8, (40.0 + 87.0 * self.env.min(1.0)) as u8)) } else { None };
        for i in 0..8 {
            sh.out.bands[i].set(self.meter.band[i]);
        }
        sh.out.level.set(self.meter.level);
        self.gate_cv = live;
        if live {
            self.voct_cv = ((self.pitch - 60.0) / crate::modbus::VOCT_SEMITONES_PER_UNIT).clamp(-1.0, 1.0);
        }
    }
}

/// A soft clip that is the identity near zero and holds the output under 1.
#[inline]
fn soft(x: f32) -> f32 {
    if !x.is_finite() {
        return 0.0;
    }
    if x.abs() < 0.6 {
        x
    } else {
        let s = x.signum();
        s * (0.6 + 0.4 * ((x.abs() - 0.6) / 0.4).tanh())
    }
}
