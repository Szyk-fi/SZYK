//! Sampler: turns any sound into a playable instrument.
//!
//! A *zone* maps one sound onto a range of keys (and optionally a velocity
//! range). Each zone has a root note (the key at which the sound plays back at
//! its recorded pitch), a tune in cents, a level, a pan, a play mode, loop
//! points and a short attack/release. Press a key anywhere in a zone's range
//! and the sound is replayed pitch-shifted by the distance from the root, so
//! one recording spreads over the whole keyboard; give several zones
//! different ranges and each key (or group of keys) plays its own sound.
//! Zones that overlap layer.
//!
//! The pitch shift is a real resampler, not a nearest-sample step: every
//! output sample is a windowed-sinc interpolation (Blackman-Harris window, 8
//! zero crossings each side, a 512-phase table read with linear
//! interpolation). Playing a sound *up* also scales the kernel so its cutoff
//! drops to the new Nyquist (`1/ratio`), otherwise content above it would
//! fold back as aliasing; the kernel is normalised by its own weight sum so
//! the gain stays exactly unity at every fractional position. The scale is
//! capped at 8x (three octaves up); beyond that the sound still plays but
//! the extreme top of the spectrum may alias. The sample's own rate is
//! folded into the same step, so a 44.1 kHz file plays at the right pitch on
//! a 48 kHz engine with no separate conversion.
//!
//! Play modes: **One-shot** plays the whole sound and ignores the key
//! release (drums); **Gate** plays on and fades out when the key is released;
//! **Loop** is a sustain loop: while the key is held the region between the
//! loop points repeats (the loop wraps *inside* the interpolation kernel, so
//! the join is seamless rather than a click), and on release the voice leaves
//! the loop, plays the sound's tail and fades with the release time. This is
//! the behaviour of SFZ's `loop_sustain`.
//!
//! Sounds come from user-supplied files (`samples/`, any WAV, plus FLAC / MP3
//! / OGG / AIFF through the shared decoder) or are *captured* live from any
//! app on the audio bus: pick a Rec Source, press Record, press again to stop.
//! The capture is written to `saves/sampler/captures/` and becomes a new
//! zone over the whole keyboard. Real sample content is never committed.
//!
//! The zone map persists in `saves/sampler/zones.toml`, human-editable.
//!
//! Voices: 16 notes of polyphony. A new note beyond that steals the quietest
//! releasing voice, else the oldest, and the victim gets a 5 ms fade-out in a
//! spare slot instead of a hard cut, so stealing is click-free.

use super::mi_kit::{pad_note, Keys, NoteQueue};
use crate::{
    app::{App, Input},
    audio::AudioProcessor,
    audio_bus::{cycle_source, AudioBus, NO_SOURCE},
    display::{FrameBuffer, HEIGHT, WIDTH},
    mixer_bus::MixerBus,
    modbus::ModBus,
    paramlist::ParamList,
    spleen_fonts::{SPLEEN_6X12, SPLEEN_8X16},
    util::{note_name, AtomicF32},
};
use embedded_graphics::{
    mono_font::MonoTextStyle,
    pixelcolor::Rgb565,
    prelude::*,
    primitives::{Line, PrimitiveStyle, Rectangle},
    text::Text,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::f64::consts::PI;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    mpsc, Arc, Mutex,
};

const APP_NAME: &str = "Sampler";
/// Notes sounding at once; the voice table has spare slots so a stolen voice
/// can fade out while its replacement starts.
const POLYPHONY: usize = 16;
const VOICES: usize = 24;
/// Zero crossings of the sinc each side of the interpolation point.
const KZ: i32 = 8;
/// Kernel table phases per source sample.
const KRES: usize = 512;
/// Widest low-pass scaling (= highest pitch ratio that is still band-limited).
const MAX_SCALE: f64 = 8.0;
const CHUNK: usize = 256;
/// Capture buffer: 30 s at 48 kHz (shorter at higher device rates).
const REC_MAX: usize = 30 * 48_000;
const STEAL_SECONDS: f32 = 0.005;
const PEAKS: usize = 320;
const SAVE_VERSION: u32 = 1;

// ------------------------------------------------------------------ zones

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    OneShot,
    Gate,
    Loop,
}

impl Mode {
    const ALL: [Mode; 3] = [Mode::OneShot, Mode::Gate, Mode::Loop];
    fn label(self) -> &'static str {
        match self {
            Mode::OneShot => "One-shot",
            Mode::Gate => "Gate",
            Mode::Loop => "Sustain loop",
        }
    }
}

/// One sound placed on the keyboard. Loop points are fractions of the sound's
/// length so they survive swapping in a different file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Zone {
    /// Path relative to the project root (or absolute) of the sound file.
    pub sound: String,
    pub lo: u8,
    pub hi: u8,
    pub root: u8,
    pub vel_lo: u8,
    pub vel_hi: u8,
    /// Fine tune in cents.
    pub tune: f32,
    pub level: f32,
    /// -1 (left) .. +1 (right).
    pub pan: f32,
    pub mode: Mode,
    pub loop_start: f32,
    pub loop_end: f32,
    pub attack: f32,
    pub release: f32,
}

impl Zone {
    fn new(sound: &str) -> Zone {
        Zone {
            sound: sound.into(),
            lo: 0,
            hi: 127,
            root: 60,
            vel_lo: 1,
            vel_hi: 127,
            tune: 0.0,
            level: 1.0,
            pan: 0.0,
            mode: Mode::Gate,
            loop_start: 0.0,
            loop_end: 1.0,
            attack: 0.002,
            release: 0.15,
        }
    }

    fn sanitize(&mut self) {
        self.lo = self.lo.min(127);
        self.hi = self.hi.clamp(self.lo, 127);
        self.root = self.root.min(127);
        self.vel_lo = self.vel_lo.clamp(1, 127);
        self.vel_hi = self.vel_hi.clamp(self.vel_lo, 127);
        self.tune = self.tune.clamp(-1200.0, 1200.0);
        self.level = self.level.clamp(0.0, 2.0);
        self.pan = self.pan.clamp(-1.0, 1.0);
        self.loop_start = self.loop_start.clamp(0.0, 1.0);
        self.loop_end = self.loop_end.clamp(self.loop_start, 1.0);
        self.attack = self.attack.clamp(0.001, 10.0);
        self.release = self.release.clamp(0.005, 10.0);
    }
}

/// The persisted state: the zone map and the global settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ZoneMap {
    pub version: u32,
    pub level: f32,
    /// Global tune in semitones.
    pub tune: f32,
    /// How much velocity scales the level, 0..1.
    pub velocity: f32,
    pub octave: i32,
    #[serde(default)]
    pub zones: Vec<Zone>,
}

impl Default for ZoneMap {
    fn default() -> Self {
        ZoneMap { version: SAVE_VERSION, level: 0.8, tune: 0.0, velocity: 0.6, octave: 0, zones: Vec::new() }
    }
}

impl ZoneMap {
    pub fn to_toml(&self) -> Result<String, String> {
        toml::to_string_pretty(self).map_err(|e| e.to_string())
    }

    pub fn from_toml(text: &str) -> Result<ZoneMap, String> {
        let mut map: ZoneMap = toml::from_str(text).map_err(|e| e.to_string())?;
        if map.version > SAVE_VERSION {
            return Err(format!("zone map version {} is newer than this app understands", map.version));
        }
        map.level = map.level.clamp(0.0, 1.0);
        map.tune = map.tune.clamp(-24.0, 24.0);
        map.velocity = map.velocity.clamp(0.0, 1.0);
        map.octave = map.octave.clamp(-3, 3);
        for z in &mut map.zones {
            z.sanitize();
        }
        Ok(map)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        // Write-then-rename so a crash mid-save can't leave half a file.
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, self.to_toml()?).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }

    pub fn load(path: &Path) -> Result<ZoneMap, String> {
        ZoneMap::from_toml(&std::fs::read_to_string(path).map_err(|e| e.to_string())?)
    }
}

// ------------------------------------------------------------------ sounds

/// A decoded sound. `r` is empty for a mono sound.
pub struct Sound {
    l: Vec<f32>,
    r: Vec<f32>,
    rate: f32,
}

impl Sound {
    pub fn mono(data: Vec<f32>, rate: f32) -> Sound {
        Sound { l: data, r: Vec::new(), rate }
    }

    pub fn stereo(l: Vec<f32>, r: Vec<f32>, rate: f32) -> Sound {
        debug_assert_eq!(l.len(), r.len());
        if l == r {
            return Sound::mono(l, rate);
        }
        Sound { l, r, rate }
    }

    pub fn frames(&self) -> usize {
        self.l.len()
    }

    fn peaks(&self) -> Vec<(f32, f32)> {
        let n = self.l.len().max(1);
        (0..PEAKS)
            .map(|i| {
                let (a, b) = (i * n / PEAKS, ((i + 1) * n / PEAKS).max(i * n / PEAKS + 1).min(n));
                self.l.get(a..b).map_or((0.0, 0.0), |s| s.iter().fold((0.0f32, 0.0f32), |(lo, hi), &x| (lo.min(x), hi.max(x))))
            })
            .collect()
    }
}

/// Loads a sound at its native rate. WAV goes through `hound` (full 16/24/32
/// bit and float precision); other formats use the shared decoder.
pub fn load_sound(path: &Path) -> Result<Sound, String> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    if ext == "wav" || ext == "wave" {
        let mut r = hound::WavReader::open(path).map_err(|e| e.to_string())?;
        let spec = r.spec();
        let ch = spec.channels as usize;
        if ch == 0 || ch > 2 || spec.sample_rate == 0 {
            return Err("Use a mono or stereo WAV".into());
        }
        let raw: Vec<f32> = if spec.sample_format == hound::SampleFormat::Float {
            r.samples::<f32>().filter_map(Result::ok).collect()
        } else {
            let div = 2f32.powi(spec.bits_per_sample as i32 - 1);
            r.samples::<i32>().filter_map(Result::ok).map(|x| x as f32 / div).collect()
        };
        let clean = |x: f32| if x.is_finite() { x } else { 0.0 };
        let l: Vec<f32> = raw.chunks_exact(ch).map(|f| clean(f[0])).collect();
        let rr: Vec<f32> = if ch == 2 { raw.chunks_exact(2).map(|f| clean(f[1])).collect() } else { Vec::new() };
        if l.is_empty() {
            return Err("WAV contains no samples".into());
        }
        return Ok(if ch == 2 { Sound::stereo(l, rr, spec.sample_rate as f32) } else { Sound::mono(l, spec.sample_rate as f32) });
    }
    let clip = crate::apps::collection::decode::load(path)?;
    let n = clip.samples.len();
    let (l, r): (Vec<f32>, Vec<f32>) = (0..n).map(|i| {
        let p = clip.samples.at(i);
        (p[0], p[1])
    }).unzip();
    Ok(Sound::stereo(l, r, clip.rate))
}

fn write_capture(path: &Path, data: &[f32], rate: f32) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let spec = hound::WavSpec { channels: 1, sample_rate: rate.round().max(1.0) as u32, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
    let mut w = hound::WavWriter::create(path, spec).map_err(|e| e.to_string())?;
    for &s in data {
        w.write_sample(s).map_err(|e| e.to_string())?;
    }
    w.finalize().map_err(|e| e.to_string())
}

// ------------------------------------------------------------------ resampler

/// Windowed-sinc table. `at(x)` is `sinc(x) * blackman_harris(x / KZ)` for
/// |x| < KZ, interpolated linearly between table phases.
struct Kernel {
    t: Vec<f32>,
}

impl Kernel {
    fn new() -> Kernel {
        let n = 2 * KZ as usize * KRES + 1;
        let t = (0..n)
            .map(|i| {
                let x = i as f64 / KRES as f64 - KZ as f64;
                let sinc = if x == 0.0 { 1.0 } else { (PI * x).sin() / (PI * x) };
                let u = PI * x / KZ as f64;
                let win = 0.35875 + 0.48829 * u.cos() + 0.14128 * (2.0 * u).cos() + 0.01168 * (3.0 * u).cos();
                (sinc * win) as f32
            })
            .collect();
        Kernel { t }
    }

    #[inline]
    fn at(&self, x: f64) -> f32 {
        if x.abs() >= KZ as f64 {
            return 0.0;
        }
        let u = (x + KZ as f64) * KRES as f64;
        let i = u as usize;
        let f = (u - i as f64) as f32;
        self.t[i] + (self.t[i + 1] - self.t[i]) * f
    }
}

/// One output sample of `sound` at fractional source position `p`.
/// `scale` >= 1 widens the kernel (and lowers its cutoff to 1/scale) when the
/// sound is played faster than recorded. `lp` wraps indices inside the sustain
/// loop `[start, end)`, so reads across the loop point see the repeated audio.
#[inline]
fn interp(sound: &Sound, p: f64, scale: f64, lp: Option<(i64, i64)>, k: &Kernel) -> (f32, f32) {
    let len = sound.l.len() as i64;
    let half = KZ as f64 * scale;
    let first = (p - half).ceil() as i64;
    let last = (p + half).floor() as i64;
    let inv = 1.0 / scale;
    let stereo = !sound.r.is_empty();
    let (mut al, mut ar, mut wsum) = (0.0f32, 0.0f32, 0.0f32);
    for i in first..=last {
        let w = k.at((i as f64 - p) * inv);
        let mut j = i;
        if let Some((ls, le)) = lp {
            if j >= le {
                j = ls + (j - ls) % (le - ls);
            }
        }
        wsum += w;
        if j >= 0 && j < len {
            al += w * sound.l[j as usize];
            if stereo {
                ar += w * sound.r[j as usize];
            }
        }
    }
    if wsum.abs() < 1e-3 {
        return (0.0, 0.0);
    }
    let (l, r) = (al / wsum, ar / wsum);
    (l, if stereo { r } else { l })
}

// ------------------------------------------------------------------ audio side

/// A zone as the audio thread uses it: the sound resolved, the numbers
/// precomputed. Built on the UI thread and swapped in whole.
struct BankZone {
    lo: u8,
    hi: u8,
    root: u8,
    vel_lo: u8,
    vel_hi: u8,
    mode: Mode,
    sound: Arc<Sound>,
    /// Sustain loop in source frames, if this zone loops.
    lp: Option<(i64, i64)>,
    /// The sound's rate times the zone's tune ratio: source frames per second at
    /// the root key. The audio thread divides by the device rate.
    base: f64,
    gl: f32,
    gr: f32,
    attack: f32,
    release: f32,
}

#[derive(Default)]
struct Bank {
    zones: Vec<BankZone>,
}

#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Idle,
    Attack,
    Hold,
    Release,
}

struct Voice {
    bank: Option<Arc<Bank>>,
    zone: usize,
    note: u8,
    age: u64,
    stage: Stage,
    held: bool,
    /// Leaving the sustain loop on release; false for non-looping zones.
    looping: bool,
    /// A stolen voice, fading fast; not counted against polyphony.
    stolen: bool,
    pos: f64,
    inc_base: f64,
    env: f32,
    atk_step: f32,
    rel_mul: f32,
    gl: f32,
    gr: f32,
}

impl Voice {
    fn idle() -> Voice {
        Voice { bank: None, zone: 0, note: 0, age: 0, stage: Stage::Idle, held: false, looping: false, stolen: false, pos: 0.0, inc_base: 1.0, env: 0.0, atk_step: 1.0, rel_mul: 0.0, gl: 0.0, gr: 0.0 }
    }

    fn kill(&mut self) {
        self.stage = Stage::Idle;
        self.bank = None;
        self.stolen = false;
        self.env = 0.0;
    }

    fn release(&mut self, seconds: f32, rate: f32) {
        if self.stage == Stage::Idle || self.stage == Stage::Release {
            return;
        }
        self.stage = Stage::Release;
        self.looping = false;
        // -60 dB over `seconds`.
        self.rel_mul = (-6.907_755 / (seconds.max(0.0005) * rate)).exp();
    }
}

enum RecCmd {
    Start { store: Vec<f32>, source: Arc<Mutex<Vec<f32>>> },
}

/// Everything shared between the UI and the audio thread.
struct Shared {
    mix_level: Arc<AtomicF32>,
    ext_mix_level: Arc<AtomicF32>,
    cv_level: Arc<AtomicF32>,
    cv_tune: Arc<AtomicF32>,
    level: AtomicF32,
    /// Global tune, semitones.
    tune: AtomicF32,
    velocity: AtomicF32,
    output: Arc<Mutex<Vec<f32>>>,
    peak: AtomicF32,
    voices: AtomicUsize,
    /// The next bank, parked for the audio thread to take.
    pending: Mutex<Option<Arc<Bank>>>,
    rec_cmd: Mutex<Option<RecCmd>>,
    rec_stop: AtomicBool,
    rec_active: AtomicBool,
    rec_len: AtomicUsize,
    /// A finished capture: samples and the rate they were taken at.
    rec_done: Mutex<Option<(Vec<f32>, f32)>>,
}

struct Recording {
    store: Vec<f32>,
    source: Arc<Mutex<Vec<f32>>>,
}

struct Processor {
    sh: Arc<Shared>,
    notes: Arc<NoteQueue>,
    bank: Arc<Bank>,
    voices: Vec<Voice>,
    kernel: Kernel,
    clock: u64,
    gain: f32,
    rec: Option<Recording>,
    rate: f32,
}

impl Processor {
    fn new(sh: Arc<Shared>, notes: Arc<NoteQueue>) -> Processor {
        Processor { sh, notes, bank: Arc::new(Bank::default()), voices: (0..VOICES).map(|_| Voice::idle()).collect(), kernel: Kernel::new(), clock: 0, gain: 0.0, rec: None, rate: 48_000.0 }
    }

    fn alloc(&mut self) -> usize {
        let live = self.voices.iter().filter(|v| v.stage != Stage::Idle && !v.stolen).count();
        if live >= POLYPHONY {
            let rate = self.rate;
            let victim = self
                .voices
                .iter()
                .enumerate()
                .filter(|(_, v)| v.stage != Stage::Idle && !v.stolen)
                .min_by(|(_, a), (_, b)| {
                    // Releasing voices first (quietest), then the oldest.
                    let key = |v: &Voice| if v.stage == Stage::Release { (0, v.env) } else { (1, v.age as f32) };
                    let (ka, kb) = (key(a), key(b));
                    ka.0.cmp(&kb.0).then(ka.1.total_cmp(&kb.1))
                })
                .map(|(i, _)| i);
            if let Some(i) = victim {
                let v = &mut self.voices[i];
                v.stolen = true;
                v.held = false;
                v.stage = Stage::Hold;
                v.release(STEAL_SECONDS, rate);
            }
        }
        if let Some(i) = self.voices.iter().position(|v| v.stage == Stage::Idle) {
            return i;
        }
        // Every slot busy: take the quietest one outright.
        (0..self.voices.len()).min_by(|&a, &b| self.voices[a].env.total_cmp(&self.voices[b].env)).unwrap_or(0)
    }

    fn note_on(&mut self, note: u8, vel: u8) {
        let bank = Arc::clone(&self.bank);
        let vs = self.sh.velocity.get().clamp(0.0, 1.0);
        let vgain = (1.0 - vs) + vs * (vel as f32 / 127.0);
        let rate = self.rate;
        for (zi, z) in bank.zones.iter().enumerate() {
            if note < z.lo || note > z.hi || vel < z.vel_lo || vel > z.vel_hi {
                continue;
            }
            let slot = self.alloc();
            self.clock += 1;
            let age = self.clock;
            let v = &mut self.voices[slot];
            v.bank = Some(Arc::clone(&bank));
            v.zone = zi;
            v.note = note;
            v.age = age;
            v.stage = Stage::Attack;
            v.held = true;
            v.stolen = false;
            v.looping = z.mode == Mode::Loop && z.lp.is_some();
            v.pos = 0.0;
            v.inc_base = z.base * 2f64.powf((note as f64 - z.root as f64) / 12.0);
            v.env = 0.0;
            v.atk_step = 1.0 / (z.attack.max(0.001) * rate);
            v.rel_mul = 0.0;
            v.gl = z.gl * vgain;
            v.gr = z.gr * vgain;
        }
    }

    fn note_off(&mut self, note: u8) {
        let rate = self.rate;
        for v in self.voices.iter_mut() {
            if v.stage == Stage::Idle || !v.held || v.note != note {
                continue;
            }
            v.held = false;
            let Some(bank) = v.bank.as_ref() else { continue };
            let z = &bank.zones[v.zone];
            if z.mode != Mode::OneShot {
                let secs = z.release;
                v.release(secs, rate);
            }
        }
    }

    fn record(&mut self, frames: usize) {
        if self.rec.is_none() {
            if let Ok(mut cmd) = self.sh.rec_cmd.try_lock() {
                if let Some(RecCmd::Start { store, source }) = cmd.take() {
                    self.rec = Some(Recording { store, source });
                    self.sh.rec_stop.store(false, Ordering::Relaxed);
                    self.sh.rec_len.store(0, Ordering::Relaxed);
                    self.sh.rec_active.store(true, Ordering::Relaxed);
                }
            }
        }
        let Some(rec) = self.rec.as_mut() else { return };
        let room = rec.store.capacity() - rec.store.len();
        let n = frames.min(room);
        let have = match rec.source.try_lock() {
            Ok(b) => {
                let k = b.len().min(n);
                rec.store.extend_from_slice(&b[..k]);
                k
            }
            Err(_) => 0,
        };
        // Keep the capture on the clock even if the source had nothing this block.
        rec.store.resize(rec.store.len() + (n - have), 0.0);
        self.sh.rec_len.store(rec.store.len(), Ordering::Relaxed);
        if room == n || self.sh.rec_stop.load(Ordering::Relaxed) {
            if let Ok(mut done) = self.sh.rec_done.try_lock() {
                if let Some(r) = self.rec.take() {
                    *done = Some((r.store, self.rate));
                    self.sh.rec_active.store(false, Ordering::Relaxed);
                }
            }
            // If the hand-off lock was busy, the next block retries.
        }
    }
}

fn soft_limit(x: f32) -> f32 {
    let a = x.abs();
    if a <= 0.8 {
        x
    } else {
        // Smooth shoulder from 0.8 asymptotically to 1.0.
        x.signum() * (0.8 + 0.2 * ((a - 0.8) / 0.2).tanh())
    }
}

impl AudioProcessor for Processor {
    fn process(&mut self, out: &mut [f32], channels: usize, rate: f32) {
        out.fill(0.0);
        if channels == 0 || !rate.is_finite() || rate < 1000.0 {
            return;
        }
        self.rate = rate;
        if let Ok(mut p) = self.sh.pending.try_lock() {
            if let Some(b) = p.take() {
                self.bank = b;
            }
        }
        while let Some(e) = self.notes.pop() {
            if e.velocity > 0 {
                self.note_on(e.note, e.velocity);
            } else {
                self.note_off(e.note);
            }
        }
        let frames = out.len() / channels;
        self.record(frames);

        let tune_st = (self.sh.tune.get() + self.sh.cv_tune.get() * 12.0).clamp(-48.0, 48.0) as f64;
        let tune_mul = 2f64.powf(tune_st / 12.0) / rate as f64;
        let master = (self.sh.mix_level.get() + self.sh.ext_mix_level.get()).clamp(0.0, 2.0) * (self.sh.level.get() + self.sh.cv_level.get()).clamp(0.0, 1.0);
        let step = (master - self.gain) / frames.max(1) as f32;
        let mut gain = self.gain;
        self.gain = master;

        let mut bus = self.sh.output.try_lock().ok();
        if let Some(b) = bus.as_mut() {
            b.clear();
        }
        let mut peak = 0.0f32;
        let mut done = 0;
        let mut al = [0.0f32; CHUNK];
        let mut ar = [0.0f32; CHUNK];
        while done < frames {
            let n = (frames - done).min(CHUNK);
            al[..n].fill(0.0);
            ar[..n].fill(0.0);
            for v in self.voices.iter_mut() {
                if v.stage == Stage::Idle {
                    continue;
                }
                let Some(bank) = v.bank.clone() else {
                    v.kill();
                    continue;
                };
                let z = &bank.zones[v.zone];
                let sound: &Sound = &z.sound;
                let len = sound.l.len() as f64;
                let inc = (v.inc_base * tune_mul).max(1e-6);
                let scale = inc.clamp(1.0, MAX_SCALE);
                for i in 0..n {
                    match v.stage {
                        Stage::Attack => {
                            v.env += v.atk_step;
                            if v.env >= 1.0 {
                                v.env = 1.0;
                                v.stage = Stage::Hold;
                            }
                        }
                        Stage::Release => {
                            v.env *= v.rel_mul;
                            if v.env < 1e-4 {
                                v.kill();
                                break;
                            }
                        }
                        _ => {}
                    }
                    let lp = if v.looping { z.lp } else { None };
                    let (sl, sr) = interp(sound, v.pos, scale, lp, &self.kernel);
                    al[i] += sl * v.env * v.gl;
                    ar[i] += sr * v.env * v.gr;
                    v.pos += inc;
                    if let Some((ls, le)) = lp {
                        let (ls, le) = (ls as f64, le as f64);
                        while v.pos >= le {
                            v.pos -= le - ls;
                        }
                    } else if v.pos >= len {
                        v.kill();
                        break;
                    }
                }
            }
            for i in 0..n {
                gain += step;
                let (l, r) = (soft_limit(al[i] * gain), soft_limit(ar[i] * gain));
                let (l, r) = (if l.is_finite() { l } else { 0.0 }, if r.is_finite() { r } else { 0.0 });
                peak = peak.max(l.abs()).max(r.abs());
                let frame = &mut out[(done + i) * channels..(done + i + 1) * channels];
                if channels == 1 {
                    frame[0] = (l + r) * 0.5;
                } else {
                    frame[0] = l;
                    frame[1] = r;
                }
                if let Some(b) = bus.as_mut() {
                    b.push((l + r) * 0.5);
                }
            }
            done += n;
        }
        self.sh.peak.set(peak);
        self.sh.voices.store(self.voices.iter().filter(|v| v.stage != Stage::Idle).count(), Ordering::Relaxed);
    }
}

// ------------------------------------------------------------------ the app

// Warm sampler-rack look: near-black brown plate, amber display, zone colours.
const BG: Rgb565 = Rgb565::new(2, 3, 2);
const PLATE: Rgb565 = Rgb565::new(4, 7, 4);
const INK: Rgb565 = Rgb565::new(31, 50, 22);
const AMBER: Rgb565 = Rgb565::new(31, 38, 3);
const DIM: Rgb565 = Rgb565::new(15, 24, 12);
const FAINT: Rgb565 = Rgb565::new(8, 13, 7);
const HELD: Rgb565 = Rgb565::new(31, 14, 8);
const ZONE_COLORS: [Rgb565; 6] = [
    Rgb565::new(31, 36, 4),
    Rgb565::new(8, 46, 22),
    Rgb565::new(14, 30, 31),
    Rgb565::new(27, 22, 30),
    Rgb565::new(31, 20, 10),
    Rgb565::new(20, 50, 8),
];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Learn {
    Off,
    Lo,
    Hi,
    Root,
    Key,
    Range,
}

impl Learn {
    const ALL: [Learn; 6] = [Learn::Off, Learn::Lo, Learn::Hi, Learn::Root, Learn::Key, Learn::Range];
    fn label(self) -> &'static str {
        match self {
            Learn::Off => "Off",
            Learn::Lo => "Next key -> Lo",
            Learn::Hi => "Next key -> Hi",
            Learn::Root => "Next key -> Root",
            Learn::Key => "Next key -> one key",
            Learn::Range => "Two keys -> range",
        }
    }
}

enum Slot {
    Loading,
    Ready { sound: Arc<Sound>, peaks: Vec<(f32, f32)> },
    Failed(String),
}

// Menu rows.
const R_ZONE: usize = 0;
const R_SOUND: usize = 1;
const R_LO: usize = 2;
const R_HI: usize = 3;
const R_ROOT: usize = 4;
const R_LEARN: usize = 5;
const R_VEL_LO: usize = 6;
const R_VEL_HI: usize = 7;
const R_MODE: usize = 8;
const R_TUNE: usize = 9;
const R_LEVEL: usize = 10;
const R_PAN: usize = 11;
const R_LOOP_START: usize = 12;
const R_LOOP_END: usize = 13;
const R_ATTACK: usize = 14;
const R_RELEASE: usize = 15;
const R_DELETE: usize = 16;
const R_SOURCE: usize = 17;
const R_RECORD: usize = 18;
const R_OCTAVE: usize = 19;
const R_MASTER: usize = 20;
const R_MASTER_TUNE: usize = 21;
const R_VELOCITY: usize = 22;
const ROWS: usize = 23;

pub struct SamplerApp {
    sh: Arc<Shared>,
    keys: Keys,
    list: ParamList,
    nav: Arc<AtomicF32>,
    sensitivity: Arc<AtomicF32>,
    audio_bus: Arc<AudioBus>,
    zones: Vec<Zone>,
    sel: usize,
    octave: i32,
    learn: Learn,
    last_note: Option<u8>,
    prev_held: Vec<u8>,
    lib: HashMap<String, Slot>,
    /// Sound files found on disk, as project-relative keys.
    files: Vec<String>,
    load_tx: mpsc::Sender<(String, Result<Sound, String>)>,
    load_rx: mpsc::Receiver<(String, Result<Sound, String>)>,
    /// Every bank handed to the audio thread that may still be in use there.
    /// The audio thread must never be the one to free a bank.
    published: Vec<Arc<Bank>>,
    root: PathBuf,
    save_path: Option<PathBuf>,
    capture_dir: PathBuf,
    dirty: u32,
    source: usize,
    recording: bool,
    status: String,
    taken: bool,
}

impl SamplerApp {
    pub fn new(sensitivity: Arc<AtomicF32>, nav: Arc<AtomicF32>, mods: Arc<ModBus>, audio_bus: Arc<AudioBus>, mixer: Arc<MixerBus>) -> Self {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let save = (!cfg!(test)).then(|| root.join("saves/sampler/zones.toml"));
        Self::with_paths(sensitivity, nav, mods, audio_bus, mixer, root, save)
    }

    /// `root` anchors the relative sound paths in zones; `save_path` is where
    /// the zone map lives (`None` keeps it in memory only).
    pub fn with_paths(sensitivity: Arc<AtomicF32>, nav: Arc<AtomicF32>, mods: Arc<ModBus>, audio_bus: Arc<AudioBus>, mixer: Arc<MixerBus>, root: PathBuf, save_path: Option<PathBuf>) -> Self {
        let output = audio_bus.register(APP_NAME);
        let (mix_level, ext_mix_level) = mixer.register(APP_NAME, &mods);
        let sh = Arc::new(Shared {
            mix_level,
            ext_mix_level,
            cv_level: mods.register(format!("{APP_NAME}: Level")),
            cv_tune: mods.register(format!("{APP_NAME}: Tune")),
            level: AtomicF32::new(0.8),
            tune: AtomicF32::new(0.0),
            velocity: AtomicF32::new(0.6),
            output,
            peak: AtomicF32::new(0.0),
            voices: AtomicUsize::new(0),
            pending: Mutex::new(None),
            rec_cmd: Mutex::new(None),
            rec_stop: AtomicBool::new(false),
            rec_active: AtomicBool::new(false),
            rec_len: AtomicUsize::new(0),
            rec_done: Mutex::new(None),
        });
        let (load_tx, load_rx) = mpsc::channel();
        let capture_dir = root.join("saves/sampler/captures");
        let mut app = SamplerApp {
            sh,
            keys: Keys::default(),
            list: ParamList::new(),
            nav,
            sensitivity,
            audio_bus,
            zones: Vec::new(),
            sel: 0,
            octave: 0,
            learn: Learn::Off,
            last_note: None,
            prev_held: Vec::new(),
            lib: HashMap::new(),
            files: Vec::new(),
            load_tx,
            load_rx,
            published: Vec::new(),
            root,
            save_path,
            capture_dir,
            dirty: 0,
            source: NO_SOURCE,
            recording: false,
            status: String::new(),
            taken: false,
        };
        if let Some(p) = app.save_path.clone() {
            if p.exists() {
                match ZoneMap::load(&p) {
                    Ok(m) => app.apply_map(m),
                    Err(e) => app.status = format!("Zone map unreadable: {e}"),
                }
            }
        }
        app.rescan();
        app.publish();
        app
    }

    // ---- persistence

    pub fn zone_map(&self) -> ZoneMap {
        ZoneMap { version: SAVE_VERSION, level: self.sh.level.get(), tune: self.sh.tune.get(), velocity: self.sh.velocity.get(), octave: self.octave, zones: self.zones.clone() }
    }

    pub fn apply_map(&mut self, m: ZoneMap) {
        self.sh.level.set(m.level);
        self.sh.tune.set(m.tune);
        self.sh.velocity.set(m.velocity);
        self.octave = m.octave;
        self.zones = m.zones;
        self.sel = self.sel.min(self.zones.len().saturating_sub(1));
        for key in self.zones.iter().map(|z| z.sound.clone()).collect::<Vec<_>>() {
            self.ensure_loaded(&key);
        }
    }

    pub fn save_now(&mut self) {
        self.dirty = 0;
        if let Some(p) = &self.save_path {
            if let Err(e) = self.zone_map().save(p) {
                self.status = format!("Save failed: {e}");
            }
        }
    }

    fn touch(&mut self) {
        self.dirty = 1;
        self.publish();
    }

    // ---- sounds

    fn path_of(&self, key: &str) -> PathBuf {
        self.root.join(key)
    }

    fn key_of(&self, path: &Path) -> String {
        path.strip_prefix(&self.root).unwrap_or(path).to_string_lossy().into_owned()
    }

    fn rescan(&mut self) {
        fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
            let Ok(rd) = std::fs::read_dir(dir) else { return };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    if depth < 3 {
                        walk(&p, depth + 1, out);
                    }
                } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| crate::apps::collection::decode::EXTENSIONS.iter().any(|y| x.eq_ignore_ascii_case(y))) {
                    out.push(p);
                }
            }
        }
        let mut found = Vec::new();
        walk(&self.root.join("samples"), 0, &mut found);
        walk(&self.capture_dir, 0, &mut found);
        let mut keys: Vec<String> = found.iter().map(|p| self.key_of(p)).collect();
        keys.sort();
        keys.dedup();
        self.files = keys;
    }

    /// Starts decoding `key` on a worker thread if it isn't known yet.
    fn ensure_loaded(&mut self, key: &str) {
        if key.is_empty() || self.lib.contains_key(key) {
            return;
        }
        self.lib.insert(key.to_string(), Slot::Loading);
        let (tx, path, key) = (self.load_tx.clone(), self.path_of(key), key.to_string());
        std::thread::spawn(move || {
            let r = load_sound(&path);
            tx.send((key, r)).ok();
        });
    }

    /// Makes `sound` available under `key` (decoded or captured).
    pub fn insert_sound(&mut self, key: &str, sound: Sound) {
        let peaks = sound.peaks();
        self.lib.insert(key.to_string(), Slot::Ready { sound: Arc::new(sound), peaks });
        self.publish();
    }

    fn pump_loads(&mut self) {
        let mut changed = false;
        while let Ok((key, r)) = self.load_rx.try_recv() {
            match r {
                Ok(s) => {
                    let peaks = s.peaks();
                    self.lib.insert(key, Slot::Ready { sound: Arc::new(s), peaks });
                }
                Err(e) => {
                    self.status = format!("{key}: {e}");
                    self.lib.insert(key, Slot::Failed(e));
                }
            }
            changed = true;
        }
        if changed {
            self.publish();
        }
    }

    /// Builds the audio-side bank from the current zones and hands it over.
    fn publish(&mut self) {
        let mut zones = Vec::new();
        for z in &self.zones {
            let Some(Slot::Ready { sound, .. }) = self.lib.get(&z.sound) else { continue };
            let len = sound.frames() as i64;
            let (mut ls, mut le) = ((z.loop_start as f64 * len as f64) as i64, (z.loop_end as f64 * len as f64) as i64);
            // A degenerate loop would repeat a few samples as a buzz: fall back to the whole sound.
            if le - ls < 16 {
                ls = 0;
                le = len;
            }
            let theta = (z.pan as f64 + 1.0) * PI / 4.0;
            let g = z.level * std::f32::consts::SQRT_2;
            zones.push(BankZone {
                lo: z.lo,
                hi: z.hi,
                root: z.root,
                vel_lo: z.vel_lo,
                vel_hi: z.vel_hi,
                mode: z.mode,
                sound: Arc::clone(sound),
                lp: (z.mode == Mode::Loop && le - ls >= 16).then_some((ls, le)),
                base: sound.rate as f64 * 2f64.powf(z.tune as f64 / 1200.0),
                gl: g * theta.cos() as f32,
                gr: g * theta.sin() as f32,
                attack: z.attack,
                release: z.release,
            });
        }
        let bank = Arc::new(Bank { zones });
        self.published.push(Arc::clone(&bank));
        if let Ok(mut p) = self.sh.pending.lock() {
            *p = Some(bank);
        }
        self.prune();
    }

    /// Drops banks the audio thread has let go of (keeping the newest), so the
    /// memory is freed here and not in the callback.
    fn prune(&mut self) {
        let n = self.published.len();
        let mut i = 0;
        self.published.retain(|b| {
            i += 1;
            i == n || Arc::strong_count(b) > 1
        });
    }

    // ---- editing

    fn zone(&self) -> Option<&Zone> {
        self.zones.get(self.sel)
    }

    fn assign_sound(&mut self, key: &str) {
        self.ensure_loaded(key);
        if let Some(z) = self.zones.get_mut(self.sel) {
            z.sound = key.to_string();
        } else {
            self.zones.push(Zone::new(key));
            self.sel = self.zones.len() - 1;
        }
        self.touch();
    }

    fn add_zone(&mut self) {
        let z = match self.zone() {
            Some(z) => z.clone(),
            None => Zone::new(self.files.first().map(String::as_str).unwrap_or("")),
        };
        self.ensure_loaded(&z.sound.clone());
        self.zones.push(z);
        self.sel = self.zones.len() - 1;
        self.touch();
    }

    fn delete_zone(&mut self) {
        if self.sel < self.zones.len() {
            self.zones.remove(self.sel);
            self.sel = self.sel.min(self.zones.len().saturating_sub(1));
            self.touch();
        }
    }

    fn note_learned(&mut self, note: u8) {
        let Some(z) = self.zones.get_mut(self.sel) else { return };
        match self.learn {
            Learn::Off => return,
            Learn::Lo => {
                z.lo = note;
                z.hi = z.hi.max(note);
                self.learn = Learn::Off;
            }
            Learn::Hi => {
                z.hi = note;
                z.lo = z.lo.min(note);
                self.learn = Learn::Off;
            }
            Learn::Root => {
                z.root = note;
                self.learn = Learn::Off;
            }
            Learn::Key => {
                z.lo = note;
                z.hi = note;
                z.root = note;
                self.learn = Learn::Off;
            }
            Learn::Range => {
                z.lo = note;
                z.hi = note;
                self.learn = Learn::Hi;
            }
        }
        z.sanitize();
        self.touch();
    }

    fn step(&self) -> f32 {
        self.sensitivity.get().max(0.01) * 10.0
    }

    fn edit(&mut self, row: usize, d: i32) {
        if d == 0 {
            return;
        }
        let k = self.step();
        let df = d as f32;
        match row {
            R_ZONE => {
                if !self.zones.is_empty() {
                    self.sel = (self.sel as i32 + d.signum()).rem_euclid(self.zones.len() as i32) as usize;
                }
                return;
            }
            R_SOUND => {
                if self.files.is_empty() {
                    return;
                }
                let cur = self.zone().and_then(|z| self.files.iter().position(|f| *f == z.sound));
                let next = match cur {
                    Some(i) => (i as i32 + d.signum()).rem_euclid(self.files.len() as i32) as usize,
                    None => 0,
                };
                let key = self.files[next].clone();
                self.assign_sound(&key);
                return;
            }
            R_LEARN => {
                let i = Learn::ALL.iter().position(|l| *l == self.learn).unwrap_or(0) as i32;
                self.learn = Learn::ALL[(i + d.signum()).rem_euclid(Learn::ALL.len() as i32) as usize];
                return;
            }
            R_SOURCE => {
                self.source = cycle_source(self.source, d.signum(), self.audio_bus.len());
                return;
            }
            R_OCTAVE => {
                self.octave = (self.octave + d.signum()).clamp(-3, 3);
                self.touch();
                return;
            }
            R_MASTER => self.sh.level.set((self.sh.level.get() + df * 0.02 * k).clamp(0.0, 1.0)),
            R_MASTER_TUNE => self.sh.tune.set((self.sh.tune.get() + d.signum() as f32 * 0.5).clamp(-24.0, 24.0)),
            R_VELOCITY => self.sh.velocity.set((self.sh.velocity.get() + df * 0.02 * k).clamp(0.0, 1.0)),
            R_RECORD | R_DELETE => return,
            _ => {
                let Some(z) = self.zones.get_mut(self.sel) else { return };
                let sgn = d.signum();
                match row {
                    R_LO => z.lo = (z.lo as i32 + sgn).clamp(0, 127) as u8,
                    R_HI => z.hi = (z.hi as i32 + sgn).clamp(0, 127) as u8,
                    R_ROOT => z.root = (z.root as i32 + sgn).clamp(0, 127) as u8,
                    R_VEL_LO => z.vel_lo = (z.vel_lo as i32 + sgn).clamp(1, 127) as u8,
                    R_VEL_HI => z.vel_hi = (z.vel_hi as i32 + sgn).clamp(1, 127) as u8,
                    R_MODE => {
                        let i = Mode::ALL.iter().position(|m| *m == z.mode).unwrap_or(0) as i32;
                        z.mode = Mode::ALL[(i + sgn).rem_euclid(3) as usize];
                    }
                    R_TUNE => z.tune += sgn as f32 * 5.0,
                    R_LEVEL => z.level += df * 0.02 * k,
                    R_PAN => z.pan += df * 0.04 * k,
                    R_LOOP_START => z.loop_start += df * 0.005 * k,
                    R_LOOP_END => z.loop_end += df * 0.005 * k,
                    R_ATTACK => z.attack *= 1.12f32.powi(d),
                    R_RELEASE => z.release *= 1.12f32.powi(d),
                    _ => return,
                }
                // Keep the pair consistent in the direction the user is turning.
                match row {
                    R_LO if z.lo > z.hi => z.hi = z.lo,
                    R_VEL_LO if z.vel_lo > z.vel_hi => z.vel_hi = z.vel_lo,
                    R_LOOP_START if z.loop_start > z.loop_end => z.loop_end = z.loop_start,
                    _ => {}
                }
                match row {
                    R_HI if z.hi < z.lo => z.lo = z.hi,
                    R_VEL_HI if z.vel_hi < z.vel_lo => z.vel_lo = z.vel_hi,
                    R_LOOP_END if z.loop_end < z.loop_start => z.loop_start = z.loop_end,
                    _ => {}
                }
                z.sanitize();
            }
        }
        self.touch();
    }

    fn press(&mut self, row: usize) {
        match row {
            R_ZONE => self.add_zone(),
            R_SOUND => self.rescan(),
            R_DELETE => self.delete_zone(),
            R_RECORD => self.toggle_record(),
            R_LEARN => self.learn = Learn::Off,
            R_SOURCE => self.source = NO_SOURCE,
            R_OCTAVE => {
                self.octave = 0;
                self.touch();
            }
            R_MASTER => {
                self.sh.level.set(0.8);
                self.touch();
            }
            R_MASTER_TUNE => {
                self.sh.tune.set(0.0);
                self.touch();
            }
            R_VELOCITY => {
                self.sh.velocity.set(0.6);
                self.touch();
            }
            _ => {
                if let Some(z) = self.zones.get_mut(self.sel) {
                    let d = Zone::new("");
                    match row {
                        R_LO => z.lo = d.lo,
                        R_HI => z.hi = d.hi,
                        R_ROOT => z.root = d.root,
                        R_VEL_LO => z.vel_lo = d.vel_lo,
                        R_VEL_HI => z.vel_hi = d.vel_hi,
                        R_MODE => z.mode = d.mode,
                        R_TUNE => z.tune = 0.0,
                        R_LEVEL => z.level = 1.0,
                        R_PAN => z.pan = 0.0,
                        R_LOOP_START => z.loop_start = 0.0,
                        R_LOOP_END => z.loop_end = 1.0,
                        R_ATTACK => z.attack = d.attack,
                        R_RELEASE => z.release = d.release,
                        _ => return,
                    }
                    self.touch();
                }
            }
        }
    }

    // ---- capture

    fn toggle_record(&mut self) {
        if self.recording {
            self.sh.rec_stop.store(true, Ordering::Relaxed);
            return;
        }
        let Some(source) = (self.source != NO_SOURCE).then(|| self.audio_bus.get(self.source)).flatten() else {
            self.status = "Pick a Rec Source first".into();
            return;
        };
        let store = Vec::with_capacity(REC_MAX);
        if let Ok(mut cmd) = self.sh.rec_cmd.lock() {
            *cmd = Some(RecCmd::Start { store, source });
        }
        self.recording = true;
        self.status = "Recording...".into();
    }

    fn finish_capture(&mut self, data: Vec<f32>, rate: f32) {
        self.recording = false;
        if data.iter().all(|s| s.abs() < 1e-6) {
            self.status = "Capture was silent: nothing kept".into();
            return;
        }
        let mut n = 1;
        let (key, path) = loop {
            let key = format!("saves/sampler/captures/capture-{n:03}.wav");
            let p = self.path_of(&key);
            if !p.exists() && !self.lib.contains_key(&key) {
                break (key, p);
            }
            n += 1;
        };
        // In-memory apps (tests, no save path) don't write to disk.
        if self.save_path.is_some() {
            if let Err(e) = write_capture(&path, &data, rate) {
                self.status = format!("Could not write capture: {e}");
            }
        }
        let secs = data.len() as f32 / rate;
        self.insert_sound(&key, Sound::mono(data, rate));
        self.zones.push(Zone::new(&key));
        self.sel = self.zones.len() - 1;
        self.rescan();
        self.touch();
        self.status = format!("Captured {secs:.1} s as a new zone");
    }

    // ---- display text

    fn sound_label(&self, key: &str) -> String {
        if key.is_empty() {
            return "(none)".into();
        }
        let name = Path::new(key).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| key.into());
        match self.lib.get(key) {
            Some(Slot::Loading) => format!("{name} (loading)"),
            Some(Slot::Failed(_)) => format!("{name} (missing)"),
            _ => name,
        }
    }

    fn rows(&self) -> Vec<(String, String, bool)> {
        let z = self.zone();
        let zv = |f: &dyn Fn(&Zone) -> String| z.map(f).unwrap_or_else(|| "-".into());
        let secs = |s: f32| if s < 1.0 { format!("{:.0} ms", s * 1000.0) } else { format!("{s:.2} s") };
        let rec = if self.recording { format!("REC {:.1} s - press to stop", self.sh.rec_len.load(Ordering::Relaxed) as f32 / 48_000.0) } else { "Press to record".into() };
        let v: Vec<(&str, String)> = vec![
            ("Zone", if self.zones.is_empty() { "none - press to add".into() } else { format!("{}/{}  (press: add)", self.sel + 1, self.zones.len()) }),
            ("Sound", zv(&|z| self.sound_label(&z.sound))),
            ("Key Lo", zv(&|z| note_name(z.lo as i32))),
            ("Key Hi", zv(&|z| note_name(z.hi as i32))),
            ("Root", zv(&|z| note_name(z.root as i32))),
            ("Learn", self.learn.label().into()),
            ("Vel Lo", zv(&|z| z.vel_lo.to_string())),
            ("Vel Hi", zv(&|z| z.vel_hi.to_string())),
            ("Mode", zv(&|z| z.mode.label().into())),
            ("Tune", zv(&|z| format!("{:+.0} ct", z.tune))),
            ("Level", zv(&|z| format!("{:.0}%", z.level * 100.0))),
            ("Pan", zv(&|z| if z.pan.abs() < 0.005 { "C".into() } else if z.pan < 0.0 { format!("L{:.0}", -z.pan * 100.0) } else { format!("R{:.0}", z.pan * 100.0) })),
            ("Loop Start", zv(&|z| format!("{:.1}%", z.loop_start * 100.0))),
            ("Loop End", zv(&|z| format!("{:.1}%", z.loop_end * 100.0))),
            ("Attack", zv(&|z| secs(z.attack))),
            ("Release", zv(&|z| secs(z.release))),
            ("Delete Zone", "Press to delete".into()),
            ("Rec Source", self.audio_bus.source_name(self.source)),
            ("Record", rec),
            ("Pad Octave", format!("{:+}", self.octave)),
            ("Master", format!("{:.0}%", self.sh.level.get() * 100.0)),
            ("Master Tune", format!("{:+.1} st", self.sh.tune.get())),
            ("Velocity", format!("{:.0}%", self.sh.velocity.get() * 100.0)),
        ];
        v.into_iter().map(|(n, s)| (n.to_string(), s, false)).collect()
    }
}

impl App for SamplerApp {
    fn supports_pad_lock(&self) -> bool {
        true
    }

    fn controller_settings(&self) -> Option<Vec<crate::app::Setting>> {
        Some(self.instrument_settings())
    }

    fn adjust_setting(&mut self, index: usize, delta: i32) {
        if index < ROWS {
            self.edit(index, delta);
        }
    }

    fn tick(&mut self, input: &Input) {
        self.pump_loads();
        self.prune();
        if self.recording {
            if let Some((data, rate)) = self.sh.rec_done.try_lock().ok().and_then(|mut d| d.take()) {
                self.finish_capture(data, rate);
            }
        }

        let octave = self.octave;
        self.keys.update(input, true, |p| pad_note(p, octave));
        let held: Vec<u8> = self.keys.held().to_vec();
        let fresh: Vec<u8> = held.iter().copied().filter(|n| !self.prev_held.contains(n)).collect();
        self.prev_held = held;
        for n in fresh {
            self.last_note = Some(n);
            self.note_learned(n);
        }

        self.list.navigate_input(input, ROWS, self.nav.get() as i32);
        let row = self.list.selected.min(ROWS - 1);
        self.edit(row, input.knob2);
        if input.knob2_press || input.knob1_press {
            self.press(row);
        }

        if self.dirty > 0 {
            self.dirty += 1;
            // Debounced: a knob turn fires many edits, one write is enough.
            if self.dirty > 30 {
                self.save_now();
            }
        }
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        let (w, h) = (WIDTH as i32, HEIGHT as i32);
        Rectangle::new(Point::new(0, 0), Size::new(WIDTH as u32, HEIGHT as u32)).into_styled(PrimitiveStyle::with_fill(BG)).draw(fb).ok();
        let title = MonoTextStyle::new(&SPLEEN_8X16, AMBER);
        let dim = MonoTextStyle::new(&SPLEEN_6X12, DIM);
        let ink = MonoTextStyle::new(&SPLEEN_6X12, INK);
        Text::new("SAMPLER", Point::new(12, 16), title).draw(fb).ok();
        let info = format!("{} zones  {} voices", self.zones.len(), self.sh.voices.load(Ordering::Relaxed));
        Text::new(&info, Point::new(w - 12 - info.len() as i32 * 6, 14), dim).draw(fb).ok();

        // Keyboard map: 128 keys across the width, zones as bars on up to four lanes.
        let (kx, kw, ky) = (12, w - 24, 26);
        let key_x = |n: i32| kx + n * kw / 128;
        Rectangle::new(Point::new(kx, ky), Size::new(kw as u32, 46)).into_styled(PrimitiveStyle::with_fill(PLATE)).draw(fb).ok();
        for oct in 0..11 {
            let x = key_x(oct * 12);
            Line::new(Point::new(x, ky + 40), Point::new(x, ky + 45)).into_styled(PrimitiveStyle::with_stroke(FAINT, 1)).draw(fb).ok();
            if oct % 2 == 0 {
                Text::new(&format!("C{}", oct - 1), Point::new(x + 2, ky + 44), MonoTextStyle::new(&SPLEEN_6X12, FAINT)).draw(fb).ok();
            }
        }
        let mut lanes: [Vec<(u8, u8)>; 4] = Default::default();
        for (i, z) in self.zones.iter().enumerate() {
            let lane = (0..4).find(|&l| lanes[l].iter().all(|&(a, b)| z.hi < a || z.lo > b)).unwrap_or(3);
            lanes[lane].push((z.lo, z.hi));
            let (x0, x1) = (key_x(z.lo as i32), key_x(z.hi as i32 + 1));
            let y = ky + 3 + lane as i32 * 9;
            let col = ZONE_COLORS[i % ZONE_COLORS.len()];
            let sel = i == self.sel;
            Rectangle::new(Point::new(x0, y), Size::new((x1 - x0).max(2) as u32, 7)).into_styled(PrimitiveStyle::with_fill(if sel { col } else { dim_of(col) })).draw(fb).ok();
            if sel {
                Rectangle::new(Point::new(x0 - 1, y - 1), Size::new((x1 - x0).max(2) as u32 + 2, 9)).into_styled(PrimitiveStyle::with_stroke(INK, 1)).draw(fb).ok();
            }
            let rx = key_x(z.root as i32) + 1;
            Line::new(Point::new(rx, y), Point::new(rx, y + 6)).into_styled(PrimitiveStyle::with_stroke(BG, 1)).draw(fb).ok();
        }
        for &n in self.keys.held() {
            let x = key_x(n as i32) + 1;
            Line::new(Point::new(x, ky), Point::new(x, ky + 39)).into_styled(PrimitiveStyle::with_stroke(HELD, 1)).draw(fb).ok();
        }

        // Waveform of the selected zone's sound with its loop points.
        let wy = ky + 54;
        let wh = 44;
        Rectangle::new(Point::new(kx, wy), Size::new(kw as u32, wh as u32)).into_styled(PrimitiveStyle::with_fill(PLATE)).draw(fb).ok();
        if let Some(z) = self.zone() {
            match self.lib.get(&z.sound) {
                Some(Slot::Ready { peaks, .. }) => {
                    let mid = wy + wh / 2;
                    let col = ZONE_COLORS[self.sel % ZONE_COLORS.len()];
                    for x in 0..kw {
                        let (lo, hi) = peaks[(x as usize * PEAKS / kw as usize).min(PEAKS - 1)];
                        let (y0, y1) = (mid - (hi.min(1.0) * (wh / 2 - 2) as f32) as i32, mid - (lo.max(-1.0) * (wh / 2 - 2) as f32) as i32);
                        Line::new(Point::new(kx + x, y0), Point::new(kx + x, y1.max(y0))).into_styled(PrimitiveStyle::with_stroke(col, 1)).draw(fb).ok();
                    }
                    if z.mode == Mode::Loop {
                        for f in [z.loop_start, z.loop_end] {
                            let x = kx + (f * (kw - 1) as f32) as i32;
                            Line::new(Point::new(x, wy), Point::new(x, wy + wh - 1)).into_styled(PrimitiveStyle::with_stroke(HELD, 1)).draw(fb).ok();
                        }
                    }
                }
                Some(Slot::Failed(e)) => {
                    Text::new(&format!("Can't load: {e}"), Point::new(kx + 6, wy + 24), dim).draw(fb).ok();
                }
                Some(Slot::Loading) => {
                    Text::new("Loading...", Point::new(kx + 6, wy + 24), dim).draw(fb).ok();
                }
                None => {
                    Text::new("No sound: turn Sound to pick a file from samples/", Point::new(kx + 6, wy + 24), dim).draw(fb).ok();
                }
            }
        } else {
            Text::new("No zones. Put WAV files in samples/, select Zone and press to add one,", Point::new(kx + 6, wy + 16), dim).draw(fb).ok();
            Text::new("or capture an app: pick a Rec Source, then Record.", Point::new(kx + 6, wy + 30), dim).draw(fb).ok();
        }

        // Parameter list.
        let rows: Vec<(String, String)> = self.rows().into_iter().map(|(n, v, _)| (n, v)).collect();
        let ly = wy + wh + 22;
        let visible = ((h - 28 - ly) / 17).max(3) as usize;
        self.list.draw_themed(fb, kx, ly, 17, visible, &rows, AMBER, DIM, Rgb565::new(7, 11, 3));
        let line = if !self.status.is_empty() {
            self.status.clone()
        } else {
            self.last_note.map_or("Pads / keys play the zones".to_string(), |n| format!("Last key {}", note_name(n as i32)))
        };
        Text::new(&line, Point::new(w - 12 - line.len() as i32 * 6, h - 30), ink).draw(fb).ok();
    }

    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.rows()
    }

    fn slint_selected(&self) -> usize {
        self.list.selected
    }

    fn audio_processor(&mut self) -> Option<Box<dyn AudioProcessor>> {
        if self.taken {
            return None;
        }
        self.taken = true;
        let mut p = Processor::new(Arc::clone(&self.sh), Arc::clone(&self.keys.queue));
        // Start with whatever bank is already parked.
        if let Ok(mut pend) = self.sh.pending.lock() {
            if let Some(b) = pend.take() {
                p.bank = b;
            }
        }
        Some(Box::new(p))
    }
}

/// A zone colour at about 55% brightness, for unselected zones.
fn dim_of(c: Rgb565) -> Rgb565 {
    Rgb565::new(c.r() * 11 / 20, c.g() * 11 / 20, c.b() * 11 / 20)
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn crate::app::App> {
    Box::new(SamplerApp::new(ctx.named("sensitivity"), ctx.named("nav_speed"), ctx.get(), ctx.get(), ctx.get()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn app_at(root: PathBuf, save: Option<PathBuf>, bus: Arc<AudioBus>) -> SamplerApp {
        SamplerApp::with_paths(Arc::new(AtomicF32::new(0.1)), Arc::new(AtomicF32::new(3.0)), Arc::new(ModBus::new()), bus, Arc::new(MixerBus::new()), root, save)
    }

    fn app() -> SamplerApp {
        app_at(std::env::temp_dir().join("sampler-test-none"), None, Arc::new(AudioBus::new()))
    }

    fn sine(freq: f32, rate: f32, seconds: f32) -> Vec<f32> {
        (0..(rate * seconds) as usize).map(|i| (2.0 * std::f32::consts::PI * freq * i as f32 / rate).sin() * 0.5).collect()
    }

    /// A zone playing a sine through the full app path.
    fn add(app: &mut SamplerApp, key: &str, sound: Sound, f: impl FnOnce(&mut Zone)) {
        app.insert_sound(key, sound);
        let mut z = Zone::new(key);
        f(&mut z);
        app.zones.push(z);
        app.sel = app.zones.len() - 1;
        app.publish();
    }

    fn press(app: &mut SamplerApp, notes: &[(usize, u8)]) {
        let mut input = Input::default();
        for &(n, v) in notes {
            input.midi_keys.0[n] = v;
        }
        app.tick(&input);
    }

    fn render(p: &mut Box<dyn AudioProcessor>, frames: usize) -> Vec<f32> {
        let mut out = Vec::new();
        let mut buf = vec![0.0f32; 512 * 2];
        while out.len() < frames {
            p.process(&mut buf, 2, SR);
            out.extend(buf.chunks(2).map(|f| f[0]));
        }
        out.truncate(frames);
        out
    }

    /// Frequency by rising zero crossings, with linear interpolation of each crossing.
    fn freq(x: &[f32]) -> f32 {
        let mut first = None;
        let mut last = 0.0;
        let mut n = 0;
        for i in 1..x.len() {
            if x[i - 1] < 0.0 && x[i] >= 0.0 {
                let t = i as f32 - 1.0 + (-x[i - 1]) / (x[i] - x[i - 1]);
                if first.is_none() {
                    first = Some(t);
                } else {
                    n += 1;
                }
                last = t;
            }
        }
        n as f32 * SR / (last - first.unwrap_or(0.0)).max(1.0)
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|s| s * s).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn one_sound_spreads_over_the_keyboard_at_the_right_pitch() {
        // 500 Hz at root C4 (60); every other key must land on its equal-tempered pitch.
        for (note, semis) in [(60u8, 0.0f32), (72, 12.0), (67, 7.0), (48, -12.0), (55, -5.0), (84, 24.0)] {
            let mut a = app();
            add(&mut a, "s", Sound::mono(sine(500.0, SR, 1.0), SR), |z| z.mode = Mode::Loop);
            let mut p = a.audio_processor().unwrap();
            press(&mut a, &[(note as usize, 100)]);
            let _ = render(&mut p, 4800);
            let got = freq(&render(&mut p, 24_000));
            let want = 500.0 * 2f32.powf(semis / 12.0);
            assert!((got / want - 1.0).abs() < 0.003, "note {note}: wanted {want} Hz, measured {got} Hz");
        }
    }

    #[test]
    fn a_sound_at_another_sample_rate_still_plays_at_its_recorded_pitch() {
        let mut a = app();
        add(&mut a, "s", Sound::mono(sine(500.0, 44_100.0, 1.0), 44_100.0), |z| z.mode = Mode::Loop);
        let mut p = a.audio_processor().unwrap();
        press(&mut a, &[(60, 100)]);
        let _ = render(&mut p, 4800);
        let got = freq(&render(&mut p, 24_000));
        assert!((got / 500.0 - 1.0).abs() < 0.003, "{got}");
    }

    #[test]
    fn zone_tune_and_global_tune_shift_the_pitch() {
        let mut a = app();
        add(&mut a, "s", Sound::mono(sine(500.0, SR, 1.0), SR), |z| {
            z.mode = Mode::Loop;
            z.tune = 100.0;
        });
        a.sh.tune.set(-1.0);
        let mut p = a.audio_processor().unwrap();
        press(&mut a, &[(60, 100)]);
        let _ = render(&mut p, 4800);
        let got = freq(&render(&mut p, 24_000));
        // +100 cents and -1 semitone cancel.
        assert!((got / 500.0 - 1.0).abs() < 0.003, "{got}");
    }

    #[test]
    fn playing_up_filters_content_above_the_new_nyquist_instead_of_aliasing() {
        // 18 kHz an octave up would be 36 kHz, past Nyquist: a naive interpolator folds it to
        // 12 kHz at full level. The band-limited resampler must remove it.
        let mut a = app();
        add(&mut a, "s", Sound::mono(sine(18_000.0, SR, 1.0), SR), |z| z.mode = Mode::Loop);
        let mut p = a.audio_processor().unwrap();
        press(&mut a, &[(72, 127)]);
        let _ = render(&mut p, 4800);
        let up = rms(&render(&mut p, 9600));
        let mut b = app();
        add(&mut b, "s", Sound::mono(sine(18_000.0, SR, 1.0), SR), |z| z.mode = Mode::Loop);
        let mut q = b.audio_processor().unwrap();
        press(&mut b, &[(60, 127)]);
        let _ = render(&mut q, 4800);
        let same = rms(&render(&mut q, 9600));
        assert!(same > 0.05, "the unshifted 18 kHz tone should be audible, got {same}");
        assert!(up < same * 0.05, "aliasing leaked through: {up} vs {same}");
    }

    #[test]
    fn releasing_a_key_fades_to_silence_and_frees_the_voice() {
        let mut a = app();
        add(&mut a, "s", Sound::mono(sine(300.0, SR, 2.0), SR), |z| {
            z.mode = Mode::Loop;
            z.release = 0.1;
        });
        let mut p = a.audio_processor().unwrap();
        press(&mut a, &[(60, 100)]);
        assert!(rms(&render(&mut p, 9600)) > 0.1, "a held key must sound");
        press(&mut a, &[]);
        let _ = render(&mut p, 24_000);
        let tail = render(&mut p, 4800);
        assert!(tail.iter().all(|s| s.abs() < 0.001), "release must decay to silence");
        assert_eq!(a.sh.voices.load(Ordering::Relaxed), 0, "the voice must be freed");
    }

    #[test]
    fn one_shot_ignores_release_and_gate_stops_at_the_end_of_the_sound() {
        let mut a = app();
        add(&mut a, "s", Sound::mono(sine(300.0, SR, 0.5), SR), |z| z.mode = Mode::OneShot);
        let mut p = a.audio_processor().unwrap();
        press(&mut a, &[(60, 100)]);
        let _ = render(&mut p, 2400);
        press(&mut a, &[]);
        assert!(rms(&render(&mut p, 4800)) > 0.1, "a one-shot keeps playing after key-up");
        let _ = render(&mut p, 24_000);
        assert_eq!(a.sh.voices.load(Ordering::Relaxed), 0, "and ends with the sound");
    }

    #[test]
    fn a_sustain_loop_outlasts_the_sound_while_held() {
        let mut a = app();
        add(&mut a, "s", Sound::mono(sine(500.0, SR, 0.2), SR), |z| {
            z.mode = Mode::Loop;
            z.loop_start = 0.25;
            z.loop_end = 1.0;
        });
        let mut p = a.audio_processor().unwrap();
        press(&mut a, &[(60, 100)]);
        let _ = render(&mut p, 48_000);
        let held = render(&mut p, 9600);
        assert!(rms(&held) > 0.2, "1 s into a 0.2 s sound the loop must still be sounding");
        assert!((freq(&held) / 500.0 - 1.0).abs() < 0.005, "the loop join must not disturb the pitch: {}", freq(&held));
    }

    #[test]
    fn separate_zones_play_their_own_sounds_on_their_own_keys() {
        let mut a = app();
        add(&mut a, "low", Sound::mono(sine(300.0, SR, 1.0), SR), |z| {
            z.lo = 0;
            z.hi = 59;
            z.root = 50;
            z.mode = Mode::Loop;
        });
        add(&mut a, "high", Sound::mono(sine(900.0, SR, 1.0), SR), |z| {
            z.lo = 60;
            z.hi = 127;
            z.root = 72;
            z.mode = Mode::Loop;
        });
        let mut p = a.audio_processor().unwrap();
        for (note, want) in [(50u8, 300.0f32), (72, 900.0), (62, 900.0 * 2f32.powf(-10.0 / 12.0)), (53, 300.0 * 2f32.powf(3.0 / 12.0))] {
            press(&mut a, &[(note as usize, 100)]);
            let _ = render(&mut p, 4800);
            let got = freq(&render(&mut p, 24_000));
            assert!((got / want - 1.0).abs() < 0.004, "note {note}: wanted {want}, got {got}");
            press(&mut a, &[]);
            let _ = render(&mut p, 48_000);
        }
    }

    #[test]
    fn velocity_ranges_choose_the_zone() {
        let mut a = app();
        add(&mut a, "soft", Sound::mono(sine(300.0, SR, 1.0), SR), |z| {
            z.vel_hi = 64;
            z.mode = Mode::Loop;
        });
        add(&mut a, "hard", Sound::mono(sine(900.0, SR, 1.0), SR), |z| {
            z.vel_lo = 65;
            z.mode = Mode::Loop;
        });
        let mut p = a.audio_processor().unwrap();
        for (vel, want) in [(30u8, 300.0f32), (110, 900.0)] {
            press(&mut a, &[(60, vel)]);
            let _ = render(&mut p, 4800);
            let got = freq(&render(&mut p, 24_000));
            assert!((got / want - 1.0).abs() < 0.004, "velocity {vel}: wanted {want}, got {got}");
            press(&mut a, &[]);
            let _ = render(&mut p, 48_000);
        }
    }

    #[test]
    fn pan_places_the_sound_and_overlapping_zones_layer() {
        let mut a = app();
        add(&mut a, "s", Sound::mono(sine(300.0, SR, 1.0), SR), |z| {
            z.mode = Mode::Loop;
            z.pan = 1.0;
        });
        let mut p = a.audio_processor().unwrap();
        press(&mut a, &[(60, 100)]);
        let mut buf = vec![0.0f32; 4096];
        p.process(&mut buf, 2, SR);
        p.process(&mut buf, 2, SR);
        let (l, r): (Vec<f32>, Vec<f32>) = buf.chunks(2).map(|f| (f[0], f[1])).unzip();
        assert!(rms(&l) < 1e-3 && rms(&r) > 0.05, "hard right must leave the left silent");
        add(&mut a, "s2", Sound::mono(sine(300.0, SR, 1.0), SR), |z| {
            z.mode = Mode::Loop;
            z.pan = 1.0;
        });
        press(&mut a, &[]);
        let _ = render(&mut p, 48_000);
        press(&mut a, &[(60, 100)]);
        assert_eq!(a.sh.voices.load(Ordering::Relaxed), 0);
        let _ = render(&mut p, 1024);
        assert_eq!(a.sh.voices.load(Ordering::Relaxed), 2, "two zones covering one key sound together");
    }

    #[test]
    fn stealing_keeps_polyphony_bounded_and_nothing_hangs() {
        let mut a = app();
        add(&mut a, "s", Sound::mono(sine(300.0, SR, 1.0), SR), |z| z.mode = Mode::Loop);
        let mut p = a.audio_processor().unwrap();
        let notes: Vec<(usize, u8)> = (40..64).map(|n| (n, 100)).collect();
        press(&mut a, &notes);
        let out = render(&mut p, 4800);
        assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        let live = a.sh.voices.load(Ordering::Relaxed);
        assert!(live <= VOICES, "{live}");
        let _ = render(&mut p, 2400);
        // After the 5 ms steal fades, only the sixteen newest notes remain.
        assert_eq!(a.sh.voices.load(Ordering::Relaxed), POLYPHONY);
    }

    #[test]
    fn the_zone_map_round_trips_through_its_file() {
        let dir = std::env::temp_dir().join(format!("sampler-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("zones.toml");
        let mut a = app_at(dir.clone(), Some(path.clone()), Arc::new(AudioBus::new()));
        a.zones.push(Zone { lo: 36, hi: 47, root: 40, vel_lo: 10, vel_hi: 90, tune: -35.0, level: 0.7, pan: -0.4, mode: Mode::Loop, loop_start: 0.2, loop_end: 0.8, attack: 0.01, release: 0.4, ..Zone::new("samples/kick.wav") });
        a.zones.push(Zone::new("samples/pad/c3.wav"));
        a.octave = 2;
        a.sh.level.set(0.55);
        a.sh.tune.set(1.5);
        a.sh.velocity.set(0.25);
        a.save_now();
        assert!(path.exists());
        let b = app_at(dir.clone(), Some(path.clone()), Arc::new(AudioBus::new()));
        assert_eq!(b.zone_map(), a.zone_map());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_zone_map_from_a_newer_version_or_with_wild_values_is_handled() {
        assert!(ZoneMap::from_toml("version = 99\nlevel = 0.5\ntune = 0.0\nvelocity = 0.5\noctave = 0\n").is_err());
        let m = ZoneMap::from_toml("version = 1\nlevel = 9.0\ntune = 0.0\nvelocity = 0.5\noctave = 7\n[[zones]]\nsound = \"x.wav\"\nlo = 90\nhi = 10\nroot = 60\nvel_lo = 1\nvel_hi = 127\ntune = 0.0\nlevel = 1.0\npan = 5.0\nmode = \"gate\"\nloop_start = 0.9\nloop_end = 0.1\nattack = 0.0\nrelease = 0.0\n").unwrap();
        let z = &m.zones[0];
        assert!(z.lo <= z.hi && z.loop_start <= z.loop_end && z.pan <= 1.0 && z.release >= 0.005);
        assert_eq!((m.level, m.octave), (1.0, 3));
    }

    #[test]
    fn wav_files_load_at_their_own_rate_and_channel_count() {
        let dir = std::env::temp_dir().join(format!("sampler-wav-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("st.wav");
        let spec = hound::WavSpec { channels: 2, sample_rate: 22_050, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        let mut w = hound::WavWriter::create(&path, spec).unwrap();
        for i in 0..1000 {
            w.write_sample((i * 10) as i16).unwrap();
            w.write_sample(-(i * 10) as i16).unwrap();
        }
        w.finalize().unwrap();
        let s = load_sound(&path).unwrap();
        assert_eq!((s.frames(), s.rate, s.r.len()), (1000, 22_050.0, 1000));
        assert!((s.l[500] - 5000.0 / 32768.0).abs() < 1e-4 && (s.r[500] + 5000.0 / 32768.0).abs() < 1e-4);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_zone_loads_its_file_in_the_background_and_then_plays_it() {
        let dir = std::env::temp_dir().join(format!("sampler-load-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("samples")).unwrap();
        let spec = hound::WavSpec { channels: 1, sample_rate: 48_000, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
        let mut w = hound::WavWriter::create(dir.join("samples/tone.wav"), spec).unwrap();
        for s in sine(400.0, SR, 1.0) {
            w.write_sample(s).unwrap();
        }
        w.finalize().unwrap();
        let mut a = app_at(dir.clone(), None, Arc::new(AudioBus::new()));
        assert_eq!(a.files, vec!["samples/tone.wav".to_string()]);
        // Turn the Sound row: that creates a zone for the file and starts loading it.
        a.edit(R_SOUND, 1);
        assert_eq!(a.zones.len(), 1);
        a.zones[0].mode = Mode::Loop;
        for _ in 0..200 {
            a.tick(&Input::default());
            if matches!(a.lib.get("samples/tone.wav"), Some(Slot::Ready { .. })) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        a.publish();
        let mut p = a.audio_processor().unwrap();
        press(&mut a, &[(60, 100)]);
        let _ = render(&mut p, 4800);
        let got = freq(&render(&mut p, 24_000));
        assert!((got / 400.0 - 1.0).abs() < 0.003, "{got}");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn learn_sets_a_zones_keys_from_the_keyboard() {
        let mut a = app();
        a.zones.push(Zone::new("x"));
        a.learn = Learn::Range;
        press(&mut a, &[(40, 100)]);
        press(&mut a, &[]);
        press(&mut a, &[(52, 100)]);
        press(&mut a, &[]);
        assert_eq!((a.zones[0].lo, a.zones[0].hi, a.learn), (40, 52, Learn::Off));
        a.learn = Learn::Key;
        press(&mut a, &[(70, 100)]);
        assert_eq!((a.zones[0].lo, a.zones[0].hi, a.zones[0].root), (70, 70, 70));
    }

    #[test]
    fn capturing_an_app_on_the_audio_bus_makes_a_playable_zone() {
        let bus = Arc::new(AudioBus::new());
        let source = bus.register("Other");
        let mut a = app_at(std::env::temp_dir().join("sampler-test-rec"), None, Arc::clone(&bus));
        a.source = bus.index_of("Other").unwrap();
        let mut p = a.audio_processor().unwrap();
        let tone = sine(440.0, SR, 1.0);
        let mut feed = |p: &mut Box<dyn AudioProcessor>, block: usize| {
            let mut buf = vec![0.0f32; 512 * 2];
            let s = &tone[block * 512..(block + 1) * 512];
            *source.lock().unwrap() = s.to_vec();
            p.process(&mut buf, 2, SR);
        };
        a.toggle_record();
        assert!(a.recording);
        for b in 0..40 {
            feed(&mut p, b);
        }
        assert!(a.sh.rec_active.load(Ordering::Relaxed));
        a.toggle_record();
        feed(&mut p, 40);
        a.tick(&Input::default());
        assert!(!a.recording, "the capture should have been collected: {}", a.status);
        assert_eq!(a.zones.len(), 1);
        let Some(Slot::Ready { sound, .. }) = a.lib.get(&a.zones[0].sound) else { panic!("capture not stored") };
        assert!((41 * 512 - sound.frames() as i32).abs() <= 512, "length {}", sound.frames());
        assert!((sound.rate - SR).abs() < 1.0);
        // And the captured zone plays at the captured pitch on its root.
        a.zones[0].mode = Mode::Loop;
        a.publish();
        press(&mut a, &[(60, 100)]);
        let _ = render(&mut p, 2400);
        let got = freq(&render(&mut p, 8000));
        assert!((got / 440.0 - 1.0).abs() < 0.01, "{got}");
    }

    #[test]
    fn recording_without_a_source_does_nothing() {
        let mut a = app();
        a.toggle_record();
        assert!(!a.recording);
        assert!(a.status.contains("Rec Source"));
    }

    #[test]
    fn the_screen_draws_with_and_without_zones() {
        let mut a = app();
        let mut fb = FrameBuffer::new();
        a.draw(&mut fb);
        add(&mut a, "s", Sound::mono(sine(300.0, SR, 0.5), SR), |_| {});
        press(&mut a, &[(60, 100)]);
        a.draw(&mut fb);
        assert_eq!(a.slint_rows().len(), ROWS);
    }
}
