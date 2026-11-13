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
//! The capture is written to `saves/sampler/captures/` (`saves/sampler-2/...` for a copy) and becomes a new
//! zone over the whole keyboard. Real sample content is never committed.
//!
//! The zone map persists in `saves/sampler/zones.toml`, human-editable.
//!
//! Voices: 16 notes of polyphony. A new note beyond that steals the quietest
//! releasing voice, else the oldest, and the victim gets a 5 ms fade-out in a
//! spare slot instead of a hard cut, so stealing is click-free.

use super::mi_kit::{pad_note, Keys, NoteQueue};
use crate::{
    app::{App, Input, RowShape, SlintExtra},
    apps::kids_kit as kit,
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
    atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering},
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

// ------------------------------------------------------------------ starter sounds

/// Sounds the app makes itself, so it can be played before any file is added.
/// Each is synthesised here (nothing is a recording): three single-cycle
/// oscillator waves, a Karplus-Strong string, a struck-bar bell, and three
/// small drums. Keys in the library are `builtin:<id>`.
pub const STARTERS: [(&str, &str); 9] = [
    ("sine", "Sine (one cycle)"),
    ("saw", "Saw (one cycle)"),
    ("square", "Square (one cycle)"),
    ("pluck", "Plucked string"),
    ("bell", "Struck bell"),
    ("kick", "Kick"),
    ("snare", "Snare"),
    ("hat", "Hi-hat"),
    ("noise", "Noise"),
];

const C4_HZ: f64 = 261.625_565_3;
const STARTER_RATE: f32 = 48_000.0;
const CYCLE: usize = 256;

fn xorshift(state: &mut u32) -> f32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    (*state as f32 / u32::MAX as f32) * 2.0 - 1.0
}

fn normalise(v: &mut [f32], peak: f32) {
    let m = v.iter().fold(0.0f32, |m, x| m.max(x.abs())).max(1e-9);
    for x in v.iter_mut() {
        *x *= peak / m;
    }
}

/// Builds starter sound `id`, or `None` for an unknown id.
pub fn starter_sound(id: &str) -> Option<Sound> {
    let sr = STARTER_RATE as f64;
    let secs = |s: f64| (s * sr) as usize;
    let mut rng = 0x1234_5678u32;
    let mut v: Vec<f32>;
    match id {
        // One cycle is 256 samples whose *declared* rate is 256 x C4, so the
        // resampler plays it at exactly C4 with no tuning error: a wavetable
        // read the way a sampler reads any sound. Harmonics stop at 127, so
        // the cycle itself is band-limited at its root.
        "sine" | "saw" | "square" => {
            v = (0..CYCLE)
                .map(|n| {
                    let t = n as f64 / CYCLE as f64;
                    match id {
                        "sine" => (2.0 * PI * t).sin() as f32,
                        "saw" => (1..128).map(|h| (2.0 * PI * h as f64 * t).sin() / h as f64).sum::<f64>() as f32,
                        _ => (1..128).step_by(2).map(|h| (2.0 * PI * h as f64 * t).sin() / h as f64).sum::<f64>() as f32,
                    }
                })
                .collect();
            normalise(&mut v, 0.8);
            return Some(Sound::mono(v, (CYCLE as f64 * C4_HZ) as f32));
        }
        "pluck" => {
            // Karplus-Strong: a noise burst circulating in a delay line through a
            // two-point average. The average adds half a sample of delay, and an
            // allpass takes up the fractional remainder so the pitch is exact.
            let d = sr / C4_HZ - 0.5;
            let n = d.floor() as usize;
            let frac = d - n as f64;
            let a = ((1.0 - frac) / (1.0 + frac)) as f32;
            let mut line: Vec<f32> = (0..n).map(|_| xorshift(&mut rng)).collect();
            let mut prev_lp = 0.0f32;
            // Soften the burst: a plucked string is not white.
            for x in line.iter_mut() {
                prev_lp += (*x - prev_lp) * 0.6;
                *x = prev_lp;
            }
            let (mut idx, mut last, mut ap_x, mut ap_y) = (0usize, 0.0f32, 0.0f32, 0.0f32);
            v = Vec::with_capacity(secs(3.0));
            for _ in 0..secs(3.0) {
                let cur = line[idx];
                let lp = 0.996 * 0.5 * (cur + last);
                last = cur;
                let y = a * (lp - ap_y) + ap_x;
                ap_x = lp;
                ap_y = y;
                line[idx] = y;
                idx = (idx + 1) % n;
                v.push(cur);
            }
            normalise(&mut v, 0.8);
        }
        "bell" => {
            // Free-bar overtones (1, 2.76, 5.40, 8.93 x the fundamental), the higher ones dying sooner.
            let parts = [(1.0, 1.0, 4.0), (2.756, 0.6, 2.6), (5.404, 0.35, 1.5), (8.933, 0.2, 0.8)];
            v = (0..secs(3.5))
                .map(|n| {
                    let t = n as f64 / sr;
                    parts.iter().map(|&(r, a, t60)| a * (-6.9078 * t / t60).exp() * (2.0 * PI * C4_HZ * r * t).sin()).sum::<f64>() as f32
                })
                .collect();
            normalise(&mut v, 0.8);
        }
        "kick" => {
            let mut ph = 0.0f64;
            v = (0..secs(0.5))
                .map(|n| {
                    let t = n as f64 / sr;
                    let f = 45.0 + 110.0 * (-t / 0.04).exp();
                    ph += 2.0 * PI * f / sr;
                    (ph.sin() * (-t / 0.14).exp()) as f32
                })
                .collect();
            normalise(&mut v, 0.9);
        }
        "snare" => {
            let mut lp = 0.0f32;
            v = (0..secs(0.4))
                .map(|n| {
                    let t = n as f64 / sr;
                    let noise = xorshift(&mut rng);
                    lp += (noise - lp) * 0.35;
                    let hp = noise - lp;
                    ((2.0 * PI * 190.0 * t).sin() * (-t / 0.05).exp() * 0.6 + hp as f64 * (-t / 0.08).exp()) as f32
                })
                .collect();
            normalise(&mut v, 0.85);
        }
        "hat" => {
            let mut lp = 0.0f32;
            v = (0..secs(0.2))
                .map(|n| {
                    let t = n as f64 / sr;
                    let noise = xorshift(&mut rng);
                    lp += (noise - lp) * 0.7;
                    ((noise - lp) as f64 * (-t / 0.035).exp()) as f32
                })
                .collect();
            normalise(&mut v, 0.7);
        }
        "noise" => {
            v = (0..secs(1.0)).map(|_| xorshift(&mut rng)).collect();
            normalise(&mut v, 0.7);
        }
        _ => return None,
    }
    Some(Sound::mono(v, STARTER_RATE))
}

/// The zone a starter sound starts out as. Drums land on one key each, in
/// General MIDI places (36, 38, 42), so three of them make a kit; the
/// others cover the keyboard from C4.
fn starter_zone(id: &str) -> Zone {
    let key = format!("builtin:{id}");
    let mut z = Zone::new(&key);
    match id {
        "sine" | "saw" | "square" | "noise" => {
            z.mode = Mode::Loop;
            z.release = 0.25;
        }
        "pluck" => z.release = 0.5,
        "bell" => z.release = 1.0,
        _ => {
            let k = match id {
                "kick" => 36,
                "snare" => 38,
                _ => 42,
            };
            z.mode = Mode::OneShot;
            z.lo = k;
            z.hi = k;
            z.root = k;
        }
    }
    z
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
    /// A zone that is never reached by a key: the library's audition.
    preview: Option<usize>,
}

/// The note number voices carry when they were started by the library's preview.
const PREVIEW_TAG: u8 = 255;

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
    cv_tune: Arc<AtomicF32>,
    /// V/Oct transposes the notes it starts, Trig plays the last key (middle C if none) while high, and Level is a
    /// 0..1 gain on the voice ahead of the Mixer fader.
    jacks: crate::modbus::ModuleJacks,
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
    /// Bumped whenever the preview should restart or stop; `preview_on` says which.
    preview_gen: AtomicU32,
    preview_on: AtomicBool,
    preview_playing: AtomicBool,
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
    /// The knob-and-Level-jack gain and the Mixer fader gain of the last block (each ramps to the next).
    raw: f32,
    mix: f32,
    jacks: crate::modbus::ModuleJacks,
    trig: crate::modbus::TrigNote,
    rec: Option<Recording>,
    rate: f32,
    seen_preview: u32,
}

impl Processor {
    fn new(sh: Arc<Shared>, notes: Arc<NoteQueue>) -> Processor {
        let jacks = sh.jacks.clone();
        Processor { sh, notes, bank: Arc::new(Bank::default()), voices: (0..VOICES).map(|_| Voice::idle()).collect(), kernel: Kernel::new(), clock: 0, raw: 0.0, mix: 0.0, jacks, trig: crate::modbus::TrigNote::new(), rec: None, rate: 48_000.0, seen_preview: 0 }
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

    fn note_on(&mut self, note: u8, vel: u8, semitones: f32) {
        let bank = Arc::clone(&self.bank);
        // The key picks the zones; V/Oct only shifts the pitch they play at, read where the note starts.
        let pitch = (note as f32 + semitones).round().clamp(0.0, 127.0) as u8;
        for (zi, z) in bank.zones.iter().enumerate() {
            if note < z.lo || note > z.hi || vel < z.vel_lo || vel > z.vel_hi {
                continue;
            }
            self.start_voice(&bank, zi, note, pitch, vel);
        }
    }

    /// Starts zone `zi` of `bank`: `tag` is the note that releases it, `pitch` the
    /// note whose distance from the root sets the transposition.
    fn start_voice(&mut self, bank: &Arc<Bank>, zi: usize, tag: u8, pitch: u8, vel: u8) {
        let z = &bank.zones[zi];
        let vs = self.sh.velocity.get().clamp(0.0, 1.0);
        let vgain = (1.0 - vs) + vs * (vel as f32 / 127.0);
        let rate = self.rate;
        let slot = self.alloc();
        self.clock += 1;
        let age = self.clock;
        let v = &mut self.voices[slot];
        v.bank = Some(Arc::clone(bank));
        v.zone = zi;
        v.note = tag;
        v.age = age;
        v.stage = Stage::Attack;
        v.held = true;
        v.stolen = false;
        v.looping = z.mode == Mode::Loop && z.lp.is_some();
        v.pos = 0.0;
        v.inc_base = z.base * 2f64.powf((pitch as f64 - z.root as f64) / 12.0);
        v.env = 0.0;
        v.atk_step = 1.0 / (z.attack.max(0.001) * rate);
        v.rel_mul = 0.0;
        v.gl = z.gl * vgain;
        v.gr = z.gr * vgain;
    }

    /// Fades out whatever the preview is playing.
    fn stop_preview(&mut self) {
        let rate = self.rate;
        for v in self.voices.iter_mut() {
            if v.note == PREVIEW_TAG && v.stage != Stage::Idle {
                let secs = v.bank.as_ref().map_or(0.05, |b| b.zones[v.zone].release.min(0.3));
                v.held = false;
                v.release(secs, rate);
            }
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
        let fired = self.jacks.poll_trig();
        let st = self.jacks.semitones();
        while let Some(e) = self.notes.pop() {
            if e.velocity > 0 {
                self.trig.played(e.note);
                self.note_on(e.note, e.velocity, st);
            } else {
                self.note_off(e.note);
            }
        }
        // The V/Oct of a Trig note is part of its key (it is struck at last key + V/Oct).
        let jacks = self.jacks.clone();
        for ev in self.trig.step(&jacks, fired, st).into_iter().flatten() {
            match ev {
                crate::modbus::NoteEdge::On(n) => self.note_on(n, 100, 0.0),
                crate::modbus::NoteEdge::Off(n) => self.note_off(n),
            }
        }
        let gen = self.sh.preview_gen.load(Ordering::Acquire);
        if gen != self.seen_preview {
            self.seen_preview = gen;
            self.stop_preview();
            if self.sh.preview_on.load(Ordering::Relaxed) {
                if let Some(zi) = self.bank.preview {
                    let bank = Arc::clone(&self.bank);
                    let root = bank.zones[zi].root;
                    self.start_voice(&bank, zi, PREVIEW_TAG, root, 100);
                }
            }
        }
        let frames = out.len() / channels;
        self.record(frames);

        let tune_st = (self.sh.tune.get() + self.sh.cv_tune.get() * 12.0).clamp(-48.0, 48.0) as f64;
        let tune_mul = 2f64.powf(tune_st / 12.0) / rate as f64;
        // The audio bus carries the voice at its own level with the Mixer fader at unity (`raw`), so a processor
        // reading it never hears the fader; only the output has the fader.
        let raw = self.sh.level.get().clamp(0.0, 1.0) * self.jacks.level();
        let mix = (self.sh.mix_level.get() + self.sh.ext_mix_level.get()).clamp(0.0, 2.0);
        let raw_step = (raw - self.raw) / frames.max(1) as f32;
        let mix_step = (mix - self.mix) / frames.max(1) as f32;
        let (mut raw_g, mut mix_g) = (self.raw, self.mix);
        self.raw = raw;
        self.mix = mix;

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
                raw_g += raw_step;
                mix_g += mix_step;
                let gain = raw_g * mix_g;
                let (l, r) = (soft_limit(al[i] * gain), soft_limit(ar[i] * gain));
                let (l, r) = (if l.is_finite() { l } else { 0.0 }, if r.is_finite() { r } else { 0.0 });
                let (tl, tr) = (soft_limit(al[i] * raw_g), soft_limit(ar[i] * raw_g));
                peak = peak.max(l.abs()).max(r.abs());
                let frame = &mut out[(done + i) * channels..(done + i + 1) * channels];
                if channels == 1 {
                    frame[0] = (l + r) * 0.5;
                } else {
                    frame[0] = l;
                    frame[1] = r;
                }
                if let Some(b) = bus.as_mut() {
                    let t = (tl + tr) * 0.5;
                    b.push(if t.is_finite() { t } else { 0.0 });
                }
            }
            done += n;
        }
        self.sh.peak.set(peak);
        self.sh.voices.store(self.voices.iter().filter(|v| v.stage != Stage::Idle && v.note != PREVIEW_TAG).count(), Ordering::Relaxed);
        self.sh.preview_playing.store(self.voices.iter().any(|v| v.stage != Stage::Idle && v.note == PREVIEW_TAG), Ordering::Relaxed);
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

/// A zone as the audio thread uses it, with its sound resolved.
fn bank_zone(z: &Zone, sound: &Arc<Sound>) -> BankZone {
    let len = sound.frames() as i64;
    let (mut ls, mut le) = ((z.loop_start as f64 * len as f64) as i64, (z.loop_end as f64 * len as f64) as i64);
    // A degenerate loop would repeat a few samples as a buzz: fall back to the whole sound.
    if le - ls < 16 {
        ls = 0;
        le = len;
    }
    let theta = (z.pan as f64 + 1.0) * PI / 4.0;
    let g = z.level * std::f32::consts::SQRT_2;
    BankZone {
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
    }
}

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
    /// `saves/sampler` for the original, `saves/sampler-2` for copy 2: where its captures live.
    dir: String,
    dirty: u32,
    source: usize,
    recording: bool,
    status: String,
    taken: bool,
    view: View,
    lib_dir: String,
    lib_list: ParamList,
    preview_key: Option<String>,
    preview_pending: bool,
    pressed: bool,
    drag: Drag,
    mouse_note: Option<u8>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum View {
    Main,
    Library,
}

/// What a mouse or finger that is down is doing.
#[derive(Clone, Copy, PartialEq)]
enum Drag {
    None,
    /// A parameter cell: its row and the pointer position accumulated since the last step.
    Cell(usize, f32, f32),
    /// A loop marker on the waveform (false = start, true = end).
    Loop(bool),
    Key,
}

/// One line of the library.
#[derive(Clone, PartialEq, Debug)]
enum Item {
    Up,
    Dir { path: String, label: String },
    File { key: String, label: String },
}

impl Item {
    fn label(&self) -> &str {
        match self {
            Item::Up => "..",
            Item::Dir { label, .. } | Item::File { label, .. } => label,
        }
    }
}

impl SamplerApp {
    pub fn new(sensitivity: Arc<AtomicF32>, nav: Arc<AtomicF32>, mods: Arc<ModBus>, audio_bus: Arc<AudioBus>, mixer: Arc<MixerBus>) -> Self {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let save = (!cfg!(test)).then(|| root.join(format!("saves/{}/zones.toml", crate::util::instance::save_key("sampler"))));
        // A first run (no zone map saved yet) starts with a plucked string across the keyboard, so it sounds at once.
        let first_run = save.as_ref().is_none_or(|p| !p.exists());
        let mut app = Self::with_paths(sensitivity, nav, mods, audio_bus, mixer, root, save);
        if first_run {
            app.add_zone_with("builtin:pluck");
            app.publish();
        }
        app
    }

    /// `root` anchors the relative sound paths in zones; `save_path` is where
    /// the zone map lives (`None` keeps it in memory only).
    pub fn with_paths(sensitivity: Arc<AtomicF32>, nav: Arc<AtomicF32>, mods: Arc<ModBus>, audio_bus: Arc<AudioBus>, mixer: Arc<MixerBus>, root: PathBuf, save_path: Option<PathBuf>) -> Self {
        let output = audio_bus.register(APP_NAME);
        let (mix_level, ext_mix_level) = mixer.register(APP_NAME, &mods);
        let sh = Arc::new(Shared {
            mix_level,
            ext_mix_level,
            cv_tune: mods.register(format!("{APP_NAME}: Tune")),
            jacks: crate::modbus::ModuleJacks::register(&mods, APP_NAME, crate::modbus::jack::VOCT | crate::modbus::jack::TRIG | crate::modbus::jack::LEVEL),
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
            preview_gen: AtomicU32::new(0),
            preview_on: AtomicBool::new(false),
            preview_playing: AtomicBool::new(false),
        });
        let (load_tx, load_rx) = mpsc::channel();
        let dir = format!("saves/{}", crate::util::instance::save_key("sampler"));
        let capture_dir = root.join(&dir).join("captures");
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
            dir,
            dirty: 0,
            source: NO_SOURCE,
            recording: false,
            status: String::new(),
            taken: false,
            view: View::Main,
            lib_dir: String::new(),
            lib_list: ParamList::new(),
            preview_key: None,
            preview_pending: false,
            pressed: false,
            drag: Drag::None,
            mouse_note: None,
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
        if let Some(id) = key.strip_prefix("builtin:") {
            match starter_sound(id) {
                Some(sound) => {
                    let peaks = sound.peaks();
                    self.lib.insert(key.to_string(), Slot::Ready { sound: Arc::new(sound), peaks });
                }
                None => {
                    self.lib.insert(key.to_string(), Slot::Failed("unknown starter sound".into()));
                }
            }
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
            if self.preview_pending {
                if let Some(Slot::Ready { .. }) = self.preview_key.as_ref().and_then(|k| self.lib.get(k)) {
                    self.preview_pending = false;
                    self.sh.preview_on.store(true, Ordering::Relaxed);
                    self.sh.preview_gen.fetch_add(1, Ordering::Release);
                }
            }
        }
    }

    /// Builds the audio-side bank from the current zones and hands it over.
    fn publish(&mut self) {
        let mut zones: Vec<BankZone> = self
            .zones
            .iter()
            .filter_map(|z| match self.lib.get(&z.sound) {
                Some(Slot::Ready { sound, .. }) => Some(bank_zone(z, sound)),
                _ => None,
            })
            .collect();
        let mut preview = None;
        if let Some(key) = &self.preview_key {
            if let Some(Slot::Ready { sound, .. }) = self.lib.get(key) {
                let mut z = self.zone_for_key(key);
                if z.mode == Mode::Gate {
                    z.mode = Mode::OneShot;
                }
                z.release = z.release.min(0.3);
                let mut bz = bank_zone(&z, sound);
                // No key ever matches this zone.
                bz.lo = 255;
                bz.hi = 0;
                preview = Some(zones.len());
                zones.push(bz);
            }
        }
        let bank = Arc::new(Bank { zones, preview });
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
        let fresh = self.zone_for_key(key);
        if let Some(z) = self.zones.get_mut(self.sel) {
            z.sound = key.to_string();
            if key.starts_with("builtin:") {
                z.mode = fresh.mode;
                z.release = fresh.release;
            }
        } else {
            self.zones.push(fresh);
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
            R_SOUND => self.open_library(),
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

    // ---- library and preview

    fn zone_for_key(&self, key: &str) -> Zone {
        match key.strip_prefix("builtin:") {
            Some(id) => starter_zone(id),
            None => Zone::new(key),
        }
    }

    fn read_dir(&self, rel: &str) -> Vec<Item> {
        let Ok(rd) = std::fs::read_dir(self.root.join(rel)) else { return Vec::new() };
        let (mut dirs, mut files) = (Vec::new(), Vec::new());
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let p = e.path();
            if p.is_dir() {
                dirs.push(Item::Dir { path: format!("{rel}/{name}"), label: name });
            } else if crate::apps::collection::decode::supported(&p) {
                files.push(Item::File { key: format!("{rel}/{name}"), label: name });
            }
        }
        let by_label = |a: &Item, b: &Item| a.label().to_lowercase().cmp(&b.label().to_lowercase());
        dirs.sort_by(by_label);
        files.sort_by(by_label);
        dirs.extend(files);
        dirs
    }

    /// What the library shows for `dir` (empty = the top): always starts with a way back.
    fn listing(&self, dir: &str) -> Vec<Item> {
        let mut out = vec![Item::Up];
        match dir {
            "" => {
                out.push(Item::Dir { path: "builtin:".into(), label: "Starter sounds".into() });
                out.push(Item::Dir { path: format!("{}/captures", self.dir), label: "Captures".into() });
                out.extend(self.read_dir("samples"));
            }
            "builtin:" => out.extend(STARTERS.iter().map(|(id, name)| Item::File { key: format!("builtin:{id}"), label: name.to_string() })),
            d => out.extend(self.read_dir(d)),
        }
        out
    }

    fn parent_dir(&self, dir: &str) -> String {
        match dir.rsplit_once('/') {
            Some((p, _)) if p != "samples" && p != self.dir && p != "saves" => p.to_string(),
            _ => String::new(),
        }
    }

    fn open_library(&mut self) {
        self.rescan();
        self.view = View::Library;
        self.lib_list.selected = 0;
        self.pressed = false;
    }

    fn close_library(&mut self) {
        self.stop_preview();
        self.view = View::Main;
    }

    fn selected_item(&self) -> Option<Item> {
        self.listing(&self.lib_dir).get(self.lib_list.selected).cloned()
    }

    /// Does what tapping or pressing item `i` means: open, go up, or audition.
    fn lib_activate(&mut self, i: usize) {
        let Some(item) = self.listing(&self.lib_dir).get(i).cloned() else { return };
        self.lib_list.selected = i;
        match item {
            Item::Up => {
                if self.lib_dir.is_empty() {
                    self.close_library();
                } else {
                    self.lib_dir = self.parent_dir(&self.lib_dir);
                    self.lib_list.selected = 0;
                }
            }
            Item::Dir { path, .. } => {
                self.lib_dir = path;
                self.lib_list.selected = 0;
            }
            Item::File { key, .. } => self.toggle_preview(&key),
        }
    }

    /// Puts the selected library sound into the selected zone (`replace`), or into a new one.
    fn lib_use(&mut self, replace: bool) {
        let Some(Item::File { key, .. }) = self.selected_item() else {
            self.status = "Pick a sound first".into();
            return;
        };
        self.stop_preview();
        if replace && !self.zones.is_empty() {
            self.assign_sound(&key);
            self.status = "Sound set on the selected zone".into();
        } else {
            self.add_zone_with(&key);
            self.status = "Added a new zone".into();
        }
        self.view = View::Main;
    }

    fn add_zone_with(&mut self, key: &str) {
        let z = self.zone_for_key(key);
        self.ensure_loaded(key);
        self.zones.push(z);
        self.sel = self.zones.len() - 1;
        self.touch();
    }

    fn stop_preview(&mut self) {
        self.sh.preview_on.store(false, Ordering::Relaxed);
        self.sh.preview_gen.fetch_add(1, Ordering::Release);
        self.preview_pending = false;
    }

    fn toggle_preview(&mut self, key: &str) {
        if self.preview_key.as_deref() == Some(key) && (self.sh.preview_playing.load(Ordering::Relaxed) || self.preview_pending) {
            self.stop_preview();
            return;
        }
        self.preview_key = Some(key.to_string());
        self.ensure_loaded(key);
        if matches!(self.lib.get(key), Some(Slot::Ready { .. })) {
            self.publish();
            self.sh.preview_on.store(true, Ordering::Relaxed);
            self.sh.preview_gen.fetch_add(1, Ordering::Release);
        } else {
            // Still decoding: start when it arrives.
            self.preview_pending = true;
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
            let key = format!("{}/captures/capture-{n:03}.wav", self.dir);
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
        if let Some(id) = key.strip_prefix("builtin:") {
            return STARTERS.iter().find(|(i, _)| *i == id).map_or(key.to_string(), |(_, n)| n.to_string());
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
            ("Zone", if self.zones.is_empty() { "none - press to add".into() } else { format!("{} of {}", self.sel + 1, self.zones.len()) }),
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

// ---- screen layout, in the picture's own 640x360 pixels

#[derive(Clone, Copy)]
struct R {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

impl R {
    const fn new(x: i32, y: i32, w: i32, h: i32) -> R {
        R { x, y, w, h }
    }
    fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

const KEYMAP: R = R::new(12, 32, 616, 46);
const WAVE: R = R::new(12, 84, 616, 50);
const LIB_BTN: R = R::new(540, 4, 88, 22);
const TAB_NEW: R = R::new(500, 140, 60, 18);
const TAB_DEL: R = R::new(568, 140, 60, 18);
const LIB_BACK: R = R::new(12, 4, 84, 22);
const LIB_UP: R = R::new(584, 36, 44, 56);
const LIB_DOWN: R = R::new(584, 96, 44, 56);
const LIB_PREVIEW: R = R::new(12, 282, 150, 30);
const LIB_USE: R = R::new(172, 282, 220, 30);
const LIB_NEW: R = R::new(402, 282, 150, 30);
const LIB_ROWS: usize = 9;

const fn tab(i: usize) -> R {
    R::new(12 + i as i32 * 32, 140, 30, 18)
}

const fn cell(i: usize) -> R {
    R::new(12 + (i % 6) as i32 * 103, 166 + (i / 6) as i32 * 36, 101, 34)
}

fn fill(f: &mut FrameBuffer, r: R, c: Rgb565) {
    Rectangle::new(Point::new(r.x, r.y), Size::new(r.w as u32, r.h as u32)).into_styled(PrimitiveStyle::with_fill(c)).draw(f).ok();
}

fn frame(f: &mut FrameBuffer, r: R, c: Rgb565) {
    Rectangle::new(Point::new(r.x - 1, r.y - 1), Size::new(r.w as u32 + 2, r.h as u32 + 2)).into_styled(PrimitiveStyle::with_stroke(c, 1)).draw(f).ok();
}

fn label(f: &mut FrameBuffer, s: &str, x: i32, y: i32, c: Rgb565) {
    Text::new(s, Point::new(x, y), MonoTextStyle::new(&SPLEEN_6X12, c)).draw(f).ok();
}

fn button(f: &mut FrameBuffer, r: R, on: bool, text: &str) {
    fill(f, r, if on { AMBER } else { PLATE });
    let w = text.chars().count() as i32 * 6;
    label(f, text, r.x + (r.w - w) / 2, r.y + r.h / 2 + 4, if on { BG } else { INK });
}

fn clip(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        s.chars().take(n.saturating_sub(1)).collect::<String>() + "~"
    }
}

fn key_x(n: i32) -> i32 {
    KEYMAP.x + n * KEYMAP.w / 128
}

impl SamplerApp {
    /// Lane (0..4) each zone's bar sits on: the first lane where it doesn't overlap another.
    fn lanes(&self) -> Vec<usize> {
        let mut lanes: [Vec<(u8, u8)>; 4] = Default::default();
        self.zones
            .iter()
            .map(|z| {
                let lane = (0..4).find(|&l| lanes[l].iter().all(|&(a, b)| z.hi < a || z.lo > b)).unwrap_or(3);
                lanes[lane].push((z.lo, z.hi));
                lane
            })
            .collect()
    }

    fn zone_bar(z: &Zone, lane: usize) -> R {
        let (x0, x1) = (key_x(z.lo as i32), key_x(z.hi as i32 + 1));
        R::new(x0, KEYMAP.y + 3 + lane as i32 * 9, (x1 - x0).max(2), 7)
    }

    fn first_tab(&self) -> usize {
        self.sel.saturating_sub(14)
    }

    fn draw_main(&mut self, f: &mut FrameBuffer) {
        let (w, h) = (WIDTH as i32, HEIGHT as i32);
        fill(f, R::new(0, 0, w, h), BG);
        Text::new("SAMPLER", Point::new(12, 18), MonoTextStyle::new(&SPLEEN_8X16, AMBER)).draw(f).ok();
        let info = format!("{} zones  {} voices", self.zones.len(), self.sh.voices.load(Ordering::Relaxed));
        label(f, &info, 110, 16, DIM);
        button(f, LIB_BTN, false, "LIBRARY");

        // Zones laid over the 128 keys.
        fill(f, KEYMAP, PLATE);
        for oct in 0..11 {
            let x = key_x(oct * 12);
            Line::new(Point::new(x, KEYMAP.y + 40), Point::new(x, KEYMAP.y + 45)).into_styled(PrimitiveStyle::with_stroke(FAINT, 1)).draw(f).ok();
            if oct % 2 == 0 {
                label(f, &format!("C{}", oct - 1), x + 2, KEYMAP.y + 44, FAINT);
            }
        }
        for (i, (z, lane)) in self.zones.iter().zip(self.lanes()).enumerate() {
            let bar = Self::zone_bar(z, lane);
            let col = ZONE_COLORS[i % ZONE_COLORS.len()];
            fill(f, bar, if i == self.sel { col } else { dim_of(col) });
            if i == self.sel {
                frame(f, bar, INK);
            }
            let rx = key_x(z.root as i32) + 1;
            Line::new(Point::new(rx, bar.y), Point::new(rx, bar.y + 6)).into_styled(PrimitiveStyle::with_stroke(BG, 1)).draw(f).ok();
        }
        for &n in self.keys.held() {
            let x = key_x(n as i32) + 1;
            Line::new(Point::new(x, KEYMAP.y), Point::new(x, KEYMAP.y + 39)).into_styled(PrimitiveStyle::with_stroke(HELD, 1)).draw(f).ok();
        }

        // The selected zone's sound, with its loop points.
        fill(f, WAVE, PLATE);
        if let Some(z) = self.zone() {
            match self.lib.get(&z.sound) {
                Some(Slot::Ready { peaks, .. }) => {
                    let mid = WAVE.y + WAVE.h / 2;
                    let col = ZONE_COLORS[self.sel % ZONE_COLORS.len()];
                    for x in 0..WAVE.w {
                        let (lo, hi) = peaks[(x as usize * PEAKS / WAVE.w as usize).min(PEAKS - 1)];
                        let half = (WAVE.h / 2 - 2) as f32;
                        let (y0, y1) = (mid - (hi.min(1.0) * half) as i32, mid - (lo.max(-1.0) * half) as i32);
                        Line::new(Point::new(WAVE.x + x, y0), Point::new(WAVE.x + x, y1.max(y0))).into_styled(PrimitiveStyle::with_stroke(col, 1)).draw(f).ok();
                    }
                    if z.mode == Mode::Loop {
                        for fr in [z.loop_start, z.loop_end] {
                            let x = WAVE.x + (fr * (WAVE.w - 1) as f32) as i32;
                            Line::new(Point::new(x, WAVE.y), Point::new(x, WAVE.y + WAVE.h - 1)).into_styled(PrimitiveStyle::with_stroke(HELD, 2)).draw(f).ok();
                        }
                    }
                }
                Some(Slot::Failed(e)) => label(f, &format!("Can't load: {e}"), WAVE.x + 6, WAVE.y + 26, DIM),
                Some(Slot::Loading) => label(f, "Loading...", WAVE.x + 6, WAVE.y + 26, DIM),
                None => label(f, "No sound on this zone: open the Library", WAVE.x + 6, WAVE.y + 26, DIM),
            }
            label(f, &clip(&self.sound_label(&z.sound), 40), WAVE.x + 4, WAVE.y + 10, INK);
        } else {
            label(f, "No zones yet. Open the Library to add a sound,", WAVE.x + 6, WAVE.y + 20, DIM);
            label(f, "or pick a Rec Source below and Record another app.", WAVE.x + 6, WAVE.y + 34, DIM);
        }

        // Zone tabs.
        let first = self.first_tab();
        for i in first..self.zones.len().min(first + 15) {
            let on = i == self.sel;
            let col = ZONE_COLORS[i % ZONE_COLORS.len()];
            let r = tab(i - first);
            fill(f, r, if on { col } else { dim_of(col) });
            label(f, &(i + 1).to_string(), r.x + 4, r.y + 13, BG);
        }
        button(f, TAB_NEW, false, "+ ZONE");
        button(f, TAB_DEL, false, "DELETE");

        // Every parameter: tap a cell to pick it, drag it up and down to change it.
        let rows = self.rows();
        for (i, (name, value, _)) in rows.iter().enumerate() {
            let r = cell(i);
            fill(f, r, PLATE);
            if i == self.list.selected {
                frame(f, r, AMBER);
            }
            label(f, &clip(name, 16), r.x + 4, r.y + 12, DIM);
            let big = MonoTextStyle::new(&SPLEEN_6X12, if i == self.list.selected { AMBER } else { INK });
            Text::new(&clip(value, 16), Point::new(r.x + 4, r.y + 27), big).draw(f).ok();
        }
        let line = if !self.status.is_empty() {
            self.status.clone()
        } else {
            self.last_note.map_or("Pads / keys / touch play the zones. Drag a cell to change it.".to_string(), |n| format!("Last key {}", note_name(n as i32)))
        };
        label(f, &line, 12, h - 6, DIM);
    }

    fn draw_library(&mut self, f: &mut FrameBuffer) {
        let (w, h) = (WIDTH as i32, HEIGHT as i32);
        fill(f, R::new(0, 0, w, h), BG);
        button(f, LIB_BACK, false, "< BACK");
        let where_ = match self.lib_dir.as_str() {
            "" => "Library".to_string(),
            "builtin:" => "Library / Starter sounds".to_string(),
            d => format!("Library / {}", d.trim_start_matches(&format!("{}/", self.dir)).trim_start_matches("samples/")),
        };
        Text::new(&clip(&where_.to_uppercase(), 40), Point::new(108, 18), MonoTextStyle::new(&SPLEEN_8X16, AMBER)).draw(f).ok();
        let items = self.listing(&self.lib_dir);
        self.lib_list.selected = self.lib_list.selected.min(items.len().saturating_sub(1));
        let (start, end) = self.lib_list.centered_scroll_window(LIB_ROWS, items.len());
        for (row, i) in (start..end).enumerate() {
            let r = R::new(12, 36 + row as i32 * 26, 560, 24);
            let on = i == self.lib_list.selected;
            fill(f, r, if on { Rgb565::new(7, 11, 3) } else { PLATE });
            let (icon, name) = match &items[i] {
                Item::Up => ("<", if self.lib_dir.is_empty() { "Back to the sampler".to_string() } else { "Up one folder".to_string() }),
                Item::Dir { label, .. } => (">", label.clone()),
                Item::File { key, label } => (if self.preview_key.as_deref() == Some(key) && self.sh.preview_playing.load(Ordering::Relaxed) { "#" } else { "~" }, label.clone()),
            };
            label(f, icon, r.x + 6, r.y + 16, if on { AMBER } else { DIM });
            label(f, &clip(&name, 60), r.x + 24, r.y + 16, if on { AMBER } else { INK });
        }
        if items.len() == 1 {
            label(f, "Nothing here. Put WAV, FLAC, MP3, OGG or AIFF files in samples/", 12, 60, DIM);
        }
        button(f, LIB_UP, false, "UP");
        button(f, LIB_DOWN, false, "DOWN");
        let file = matches!(self.selected_item(), Some(Item::File { .. }));
        let playing = self.sh.preview_playing.load(Ordering::Relaxed) || self.preview_pending;
        button(f, LIB_PREVIEW, playing, if playing { "STOP" } else { "PREVIEW" });
        button(f, LIB_USE, false, "USE IN SELECTED ZONE");
        button(f, LIB_NEW, false, "NEW ZONE");
        if !file {
            for r in [LIB_PREVIEW, LIB_USE, LIB_NEW] {
                fill(f, R::new(r.x, r.y, r.w, r.h), BG);
                frame(f, r, FAINT);
            }
        }
        let info = match self.selected_item() {
            Some(Item::File { key, .. }) => match self.lib.get(&key) {
                Some(Slot::Ready { sound, .. }) => format!("{:.2} s  {:.1} kHz  {}", sound.frames() as f32 / sound.rate, sound.rate / 1000.0, if sound.r.is_empty() { "mono" } else { "stereo" }),
                Some(Slot::Failed(e)) => clip(e, 70),
                Some(Slot::Loading) => "Loading...".to_string(),
                None => "Tap PREVIEW to listen".to_string(),
            },
            _ => "Tap a folder to open it, a sound to hear it.".to_string(),
        };
        label(f, &info, 12, 332, INK);
        let hint = if self.status.is_empty() { "Knob1: pick  press: open / listen   Knob2 press: use".to_string() } else { self.status.clone() };
        label(f, &hint, 12, h - 6, DIM);
    }

    fn pointer_main(&mut self, x: f32, y: f32) {
        let (xi, yi) = (x as i32, y as i32);
        if self.pressed {
            match self.drag {
                Drag::Cell(row, last, acc) => {
                    // Seven pixels of travel is one step; up increases.
                    let acc = acc + (last - y);
                    let steps = (acc / 7.0).trunc();
                    if steps != 0.0 {
                        self.edit(row, steps as i32);
                    }
                    self.drag = Drag::Cell(row, y, acc - steps * 7.0);
                }
                Drag::Loop(end) => {
                    let fr = ((x - WAVE.x as f32) / (WAVE.w - 1) as f32).clamp(0.0, 1.0);
                    if let Some(z) = self.zones.get_mut(self.sel) {
                        if end {
                            z.loop_end = fr.max(z.loop_start);
                        } else {
                            z.loop_start = fr.min(z.loop_end);
                        }
                        z.sanitize();
                        self.touch();
                    }
                }
                Drag::Key => self.mouse_note = KEYMAP.contains(xi, yi).then(|| (((xi - KEYMAP.x) * 128 / KEYMAP.w).clamp(0, 127)) as u8),
                Drag::None => {}
            }
            return;
        }
        self.pressed = true;
        self.status.clear();
        if LIB_BTN.contains(xi, yi) {
            self.open_library();
        } else if KEYMAP.contains(xi, yi) {
            let note = (((xi - KEYMAP.x) * 128 / KEYMAP.w).clamp(0, 127)) as u8;
            let lanes = self.lanes();
            if let Some(i) = self.zones.iter().zip(&lanes).position(|(z, &l)| Self::zone_bar(z, l).contains(xi, yi)) {
                self.sel = i;
            }
            self.drag = Drag::Key;
            self.mouse_note = Some(note);
        } else if WAVE.contains(xi, yi) {
            // Grab whichever loop marker is close.
            if let Some(z) = self.zone().filter(|z| z.mode == Mode::Loop) {
                let at = |fr: f32| WAVE.x as f32 + fr * (WAVE.w - 1) as f32;
                let (ds, de) = ((x - at(z.loop_start)).abs(), (x - at(z.loop_end)).abs());
                if ds.min(de) < 14.0 {
                    self.drag = Drag::Loop(de < ds);
                }
            }
        } else if TAB_NEW.contains(xi, yi) {
            self.add_zone();
        } else if TAB_DEL.contains(xi, yi) {
            self.delete_zone();
        } else if let Some(i) = (0..15).find(|&i| tab(i).contains(xi, yi)) {
            let t = self.first_tab() + i;
            if t < self.zones.len() {
                self.sel = t;
            }
        } else if let Some(i) = (0..ROWS).find(|&i| cell(i).contains(xi, yi)) {
            self.list.selected = i;
            match i {
                R_SOUND | R_DELETE | R_RECORD => self.press(i),
                R_ZONE | R_MODE | R_LEARN | R_SOURCE => self.edit(i, 1),
                _ => self.drag = Drag::Cell(i, y, 0.0),
            }
        }
    }

    fn pointer_library(&mut self, x: f32, y: f32) {
        if self.pressed {
            return;
        }
        self.pressed = true;
        self.status.clear();
        let (xi, yi) = (x as i32, y as i32);
        let items = self.listing(&self.lib_dir);
        let sel = self.lib_list.selected;
        if LIB_BACK.contains(xi, yi) {
            self.close_library();
        } else if LIB_UP.contains(xi, yi) {
            self.lib_list.selected = sel.saturating_sub(1);
        } else if LIB_DOWN.contains(xi, yi) {
            self.lib_list.selected = (sel + 1).min(items.len().saturating_sub(1));
        } else if LIB_PREVIEW.contains(xi, yi) {
            if let Some(Item::File { key, .. }) = items.get(sel) {
                let key = key.clone();
                self.toggle_preview(&key);
            }
        } else if LIB_USE.contains(xi, yi) {
            self.lib_use(true);
        } else if LIB_NEW.contains(xi, yi) {
            self.lib_use(false);
        } else if yi >= 36 && xi >= 12 && xi < 572 {
            let (start, _) = self.lib_list.centered_scroll_window(LIB_ROWS, items.len());
            let i = start + ((yi - 36) / 26) as usize;
            if (yi - 36) % 26 < 24 && i < items.len() {
                self.lib_activate(i);
            }
        }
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
        let mut keyed = *input;
        if let Some(n) = self.mouse_note {
            keyed.midi_keys.0[n as usize] = 100;
        }
        self.keys.update(&keyed, true, |p| pad_note(p, octave));
        let held: Vec<u8> = self.keys.held().to_vec();
        let fresh: Vec<u8> = held.iter().copied().filter(|n| !self.prev_held.contains(n)).collect();
        self.prev_held = held;
        for n in fresh {
            self.last_note = Some(n);
            self.note_learned(n);
        }

        match self.view {
            View::Main => {
                self.list.navigate_input(input, ROWS, self.nav.get() as i32);
                let row = self.list.selected.min(ROWS - 1);
                self.edit(row, input.knob2);
                if input.knob2_press || input.knob1_press {
                    self.press(row);
                }
            }
            View::Library => {
                let n = self.listing(&self.lib_dir).len();
                self.lib_list.navigate_input(input, n, self.nav.get() as i32);
                if input.knob1_press {
                    let i = self.lib_list.selected;
                    self.lib_activate(i);
                }
                if input.knob2_press {
                    self.lib_use(true);
                }
            }
        }

        if self.dirty > 0 {
            self.dirty += 1;
            // Debounced: a knob turn fires many edits, one write is enough.
            if self.dirty > 30 {
                self.save_now();
            }
        }
    }

    fn wants_fullscreen(&self) -> bool {
        true
    }

    fn slint_extra(&mut self) -> SlintExtra {
        let mut fb = FrameBuffer::new();
        self.draw(&mut fb);
        kit::screen_extra(&fb)
    }

    fn draw(&mut self, fb: &mut FrameBuffer) {
        match self.view {
            View::Main => self.draw_main(fb),
            View::Library => self.draw_library(fb),
        }
    }

    /// A press with its position, drags with their positions, a negative position on release.
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        if !x.is_finite() || !y.is_finite() || x < 0.0 || y < 0.0 {
            self.pressed = false;
            self.drag = Drag::None;
            self.mouse_note = None;
            return;
        }
        match self.view {
            View::Main => self.pointer_main(x, y),
            View::Library => self.pointer_library(x, y),
        }
    }

    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        self.rows()
    }

    fn slint_selected(&self) -> usize {
        self.list.selected
    }

    /// The real range of every row, so each bar is the value's true place on it.
    fn slint_row_shapes(&self) -> Vec<RowShape> {
        let z = self.zone();
        let zs = |f: &dyn Fn(&Zone) -> RowShape| z.map_or(RowShape::Plain, f);
        // Attack and release step by a factor, so their bars are logarithmic over their 1 ms to 10 s range.
        let log = |v: f32| RowShape::slider(v.max(0.001).ln(), 0.001f32.ln(), 10f32.ln());
        let shapes = vec![
            if self.zones.len() > 1 { RowShape::choice(self.sel, self.zones.len()) } else { RowShape::Plain },
            RowShape::Plain,
            zs(&|z| RowShape::slider(z.lo as f32, 0.0, 127.0)),
            zs(&|z| RowShape::slider(z.hi as f32, 0.0, 127.0)),
            zs(&|z| RowShape::slider(z.root as f32, 0.0, 127.0)),
            RowShape::choice(Learn::ALL.iter().position(|l| *l == self.learn).unwrap_or(0), Learn::ALL.len()),
            zs(&|z| RowShape::slider(z.vel_lo as f32, 1.0, 127.0)),
            zs(&|z| RowShape::slider(z.vel_hi as f32, 1.0, 127.0)),
            zs(&|z| RowShape::choice(Mode::ALL.iter().position(|m| *m == z.mode).unwrap_or(0), Mode::ALL.len())),
            zs(&|z| RowShape::slider(z.tune, -1200.0, 1200.0)),
            zs(&|z| RowShape::slider(z.level, 0.0, 2.0)),
            zs(&|z| RowShape::slider(z.pan, -1.0, 1.0)),
            zs(&|z| RowShape::slider(z.loop_start, 0.0, 1.0)),
            zs(&|z| RowShape::slider(z.loop_end, 0.0, 1.0)),
            zs(&|z| log(z.attack)),
            zs(&|z| log(z.release)),
            RowShape::Plain,
            RowShape::Plain,
            RowShape::Plain,
            RowShape::slider(self.octave as f32, -3.0, 3.0),
            RowShape::slider(self.sh.level.get(), 0.0, 1.0),
            RowShape::slider(self.sh.tune.get(), -24.0, 24.0),
            RowShape::slider(self.sh.velocity.get(), 0.0, 1.0),
        ];
        debug_assert_eq!(shapes.len(), ROWS);
        shapes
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
    let k = |v: u8| (v as u16 * 11 / 20) as u8;
    Rgb565::new(k(c.r()), k(c.g()), k(c.b()))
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

    /// Pitch by autocorrelation with parabolic refinement, for sounds whose waveform
    /// is too busy for zero crossings (a fresh pluck is full of overtones).
    fn pitch_ac(x: &[f32]) -> f32 {
        let corr = |lag: usize| -> f32 { x[..x.len() - lag].iter().zip(&x[lag..]).map(|(a, b)| a * b).sum() };
        let (lo, hi) = (SR as usize / 2000, SR as usize / 60);
        let cs: Vec<f32> = (lo - 1..=hi + 1).map(corr).collect();
        let best = (1..cs.len() - 1).max_by(|&a, &b| cs[a].total_cmp(&cs[b])).unwrap();
        let (a, b, c) = (cs[best - 1], cs[best], cs[best + 1]);
        let off = 0.5 * (a - c) / (a - 2.0 * b + c);
        SR / ((best + lo - 1) as f32 + off)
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

    fn use_starter(a: &mut SamplerApp, id: &str) {
        a.add_zone_with(&format!("builtin:{id}"));
        a.publish();
    }

    #[test]
    fn every_starter_sound_exists_and_is_clean() {
        for (id, _) in STARTERS {
            let s = starter_sound(id).unwrap_or_else(|| panic!("{id}"));
            assert!(s.frames() > 100 && s.l.iter().all(|x| x.is_finite() && x.abs() <= 0.95), "{id}");
        }
        assert!(starter_sound("nope").is_none());
    }

    #[test]
    fn the_tonal_starters_play_at_the_pitch_of_their_root() {
        // Single-cycle waves and the string are exactly C4 at the root, and track the keyboard.
        for (id, note, want) in [("saw", 60u8, 261.63f32), ("saw", 72, 523.25), ("sine", 67, 392.0), ("square", 48, 130.81), ("pluck", 60, 261.63), ("pluck", 69, 440.0)] {
            let mut a = app();
            use_starter(&mut a, id);
            a.zones[0].mode = Mode::Loop;
            a.publish();
            let mut p = a.audio_processor().unwrap();
            press(&mut a, &[(note as usize, 100)]);
            let _ = render(&mut p, 4800);
            let tail = render(&mut p, 24_000);
            let got = if id == "pluck" { pitch_ac(&tail[2400..]) } else { freq(&tail) };
            assert!((got / want - 1.0).abs() < 0.006, "{id} note {note}: wanted {want}, got {got}");
        }
    }

    #[test]
    fn drum_starters_land_on_their_own_keys_as_one_shots() {
        let mut a = app();
        for id in ["kick", "snare", "hat"] {
            use_starter(&mut a, id);
        }
        let keys: Vec<(u8, u8, Mode)> = a.zones.iter().map(|z| (z.lo, z.hi, z.mode)).collect();
        assert_eq!(keys, vec![(36, 36, Mode::OneShot), (38, 38, Mode::OneShot), (42, 42, Mode::OneShot)]);
        let mut p = a.audio_processor().unwrap();
        press(&mut a, &[(36, 100)]);
        let x = render(&mut p, 2400);
        assert!(rms(&x) > 0.05);
        assert_eq!(a.sh.voices.load(Ordering::Relaxed), 1, "only the kick sounds");
        // Keys that no zone covers are silent.
        press(&mut a, &[]);
        let _ = render(&mut p, 48_000);
        press(&mut a, &[(40, 100)]);
        assert!(rms(&render(&mut p, 2400)) < 1e-4);
    }

    fn library_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sampler-{name}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("samples/drums")).unwrap();
        let spec = hound::WavSpec { channels: 1, sample_rate: 48_000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        for rel in ["samples/a.wav", "samples/drums/b.wav", "samples/readme.txt"] {
            if rel.ends_with(".wav") {
                let mut w = hound::WavWriter::create(dir.join(rel), spec).unwrap();
                for i in 0..4800 {
                    w.write_sample(((i as f32 * 0.05).sin() * 8000.0) as i16).unwrap();
                }
                w.finalize().unwrap();
            } else {
                std::fs::write(dir.join(rel), "x").unwrap();
            }
        }
        dir
    }

    #[test]
    fn the_library_lists_starters_captures_and_the_samples_folder() {
        let dir = library_root("lib");
        let a = app_at(dir.clone(), None, Arc::new(AudioBus::new()));
        let labels = |d: &str| a.listing(d).iter().map(|i| i.label().to_string()).collect::<Vec<_>>();
        assert_eq!(labels(""), vec!["..", "Starter sounds", "Captures", "drums", "a.wav"]);
        assert_eq!(labels("builtin:").len(), 1 + STARTERS.len());
        assert_eq!(labels("samples/drums"), vec!["..", "b.wav"], "non-audio files are skipped");
        let a = app();
        assert_eq!(a.parent_dir("samples/drums"), "");
        assert_eq!(a.parent_dir("builtin:"), "");
        assert_eq!(a.parent_dir("samples/drums/deep"), "samples/drums");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn using_a_library_sound_sets_a_zone_or_adds_one() {
        let dir = library_root("use");
        let mut a = app_at(dir.clone(), None, Arc::new(AudioBus::new()));
        a.open_library();
        assert_eq!(a.view, View::Library);
        // Root: .., Starter sounds, Captures, drums, a.wav -> open a.wav.
        a.lib_activate(4);
        assert_eq!(a.selected_item(), Some(Item::File { key: "samples/a.wav".into(), label: "a.wav".into() }));
        a.lib_use(true);
        assert_eq!((a.view, a.zones.len(), a.zones[0].sound.as_str()), (View::Main, 1, "samples/a.wav"));
        a.open_library();
        a.lib_activate(1);
        assert_eq!(a.lib_dir, "builtin:");
        a.lib_activate(0 + 1 + 3); // Pluck
        a.lib_use(true);
        assert_eq!((a.zones.len(), a.zones[0].sound.as_str()), (1, "builtin:pluck"), "replaced the selected zone");
        a.open_library();
        a.lib_dir = "builtin:".into();
        a.lib_list.selected = 6; // Kick
        a.lib_use(false);
        assert_eq!(a.zones.len(), 2, "a new zone");
        assert_eq!(a.zones[1].lo, 36);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn previewing_plays_the_sound_without_touching_the_keyboard_and_stops_on_request() {
        let mut a = app();
        let mut p = a.audio_processor().unwrap();
        a.toggle_preview("builtin:saw");
        let x = render(&mut p, 9600);
        assert!(rms(&x) > 0.05, "the preview sounds");
        assert!(a.sh.preview_playing.load(Ordering::Relaxed));
        assert_eq!(a.sh.voices.load(Ordering::Relaxed), 0, "and is not counted as a played voice");
        assert!((freq(&render(&mut p, 24_000)) / 261.63 - 1.0).abs() < 0.006, "it plays at the sound's own pitch");
        a.toggle_preview("builtin:saw");
        let _ = render(&mut p, 24_000);
        assert!(rms(&render(&mut p, 2400)) < 1e-3, "stopping fades it out");
        assert!(!a.sh.preview_playing.load(Ordering::Relaxed));
        // A file still being decoded starts as soon as it arrives.
        let dir = library_root("preview");
        let mut b = app_at(dir.clone(), None, Arc::new(AudioBus::new()));
        let mut q = b.audio_processor().unwrap();
        b.toggle_preview("samples/a.wav");
        for _ in 0..200 {
            b.tick(&Input::default());
            if !b.preview_pending {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(rms(&render(&mut q, 4800)) > 0.01, "the loaded file plays");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn touch_opens_the_library_picks_zones_drags_values_and_moves_loop_points() {
        let mut a = app();
        add(&mut a, "s", Sound::mono(sine(300.0, SR, 1.0), SR), |z| z.mode = Mode::Loop);
        add(&mut a, "t", Sound::mono(sine(500.0, SR, 1.0), SR), |_| {});
        let tap = |a: &mut SamplerApp, r: R| {
            a.slint_pointer_pick((r.x + r.w / 2) as f32, (r.y + r.h / 2) as f32);
            a.slint_pointer_pick(-1.0, -1.0);
        };
        tap(&mut a, tab(0));
        assert_eq!(a.sel, 0);
        // Drag the Level cell up three steps (21 px).
        let level = a.zones[0].level;
        let c = cell(R_LEVEL);
        let (x, y) = ((c.x + 10) as f32, (c.y + 10) as f32);
        a.slint_pointer_pick(x, y);
        a.slint_pointer_pick(x, y - 22.0);
        a.slint_pointer_pick(-1.0, -1.0);
        assert!(a.zones[0].level > level + 0.05, "{} from {level}", a.zones[0].level);
        assert_eq!(a.list.selected, R_LEVEL);
        // A tap on Mode cycles it.
        tap(&mut a, cell(R_MODE));
        assert_eq!(a.zones[0].mode, Mode::OneShot);
        a.zones[0].mode = Mode::Loop;
        // The loop end follows a drag on the waveform.
        let x = (WAVE.x + WAVE.w - 2) as f32;
        a.slint_pointer_pick(x, (WAVE.y + 20) as f32);
        a.slint_pointer_pick(WAVE.x as f32 + WAVE.w as f32 * 0.6, (WAVE.y + 20) as f32);
        a.slint_pointer_pick(-1.0, -1.0);
        assert!((a.zones[0].loop_end - 0.6).abs() < 0.01, "{}", a.zones[0].loop_end);
        // New and delete zone buttons.
        tap(&mut a, TAB_NEW);
        assert_eq!(a.zones.len(), 3);
        tap(&mut a, TAB_DEL);
        assert_eq!(a.zones.len(), 2);
        // Library and back.
        tap(&mut a, LIB_BTN);
        assert_eq!(a.view, View::Library);
        let mut fb = FrameBuffer::new();
        a.draw(&mut fb);
        tap(&mut a, LIB_BACK);
        assert_eq!(a.view, View::Main);
        // A touch on the key map plays that key through the zone.
        let mut p = a.audio_processor().unwrap();
        let (kx, ky) = (key_x(60) + 1, KEYMAP.y + 40);
        a.slint_pointer_pick(kx as f32, ky as f32);
        a.tick(&Input::default());
        assert!(rms(&render(&mut p, 9600)) > 0.05);
        a.slint_pointer_pick(-1.0, -1.0);
        assert!(a.wants_fullscreen());
    }

    #[test]
    fn tapping_library_rows_opens_folders_and_goes_back() {
        let dir = library_root("tap");
        let mut a = app_at(dir.clone(), None, Arc::new(AudioBus::new()));
        a.open_library();
        let row = |i: i32| ((20) as f32, (36 + i * 26 + 10) as f32);
        let tap = |a: &mut SamplerApp, (x, y): (f32, f32)| {
            a.slint_pointer_pick(x, y);
            a.slint_pointer_pick(-1.0, -1.0);
        };
        tap(&mut a, row(3));
        assert_eq!(a.lib_dir, "samples/drums");
        tap(&mut a, row(0));
        assert_eq!(a.lib_dir, "");
        tap(&mut a, row(0));
        assert_eq!(a.view, View::Main, ".. at the top leaves the library");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Writes the screens as PNGs for a look: `PORTAMAX_DUMP=dir cargo test dump_screens -- --ignored`.
    #[test]
    #[ignore]
    fn dump_screens() {
        let Some(dir) = std::env::var_os("PORTAMAX_DUMP") else { return };
        let dir = PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let save = |name: &str, fb: &FrameBuffer| {
            let mut rgb = Vec::new();
            for &p in fb.buffer() {
                rgb.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, p as u8]);
            }
            let mut enc = png::Encoder::new(std::fs::File::create(dir.join(name)).unwrap(), WIDTH as u32, HEIGHT as u32);
            enc.set_color(png::ColorType::Rgb);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(&rgb).unwrap();
        };
        let mut fb = FrameBuffer::new();
        let dir = library_root("dump");
        let mut a = app_at(dir.clone(), None, Arc::new(AudioBus::new()));
        use_starter(&mut a, "saw");
        a.zones[0].mode = Mode::Loop;
        a.zones[0].lo = 0;
        a.zones[0].hi = 59;
        a.zones[0].loop_start = 0.2;
        a.zones[0].loop_end = 0.7;
        use_starter(&mut a, "pluck");
        a.zones[1].lo = 60;
        a.zones[1].root = 72;
        for id in ["kick", "snare", "hat"] {
            use_starter(&mut a, id);
        }
        a.sel = 0;
        a.publish();
        press(&mut a, &[(60, 100), (64, 100)]);
        a.draw(&mut fb);
        save("sampler_main.png", &fb);
        a.open_library();
        a.lib_activate(1);
        a.lib_list.selected = 4;
        a.draw(&mut fb);
        save("sampler_library.png", &fb);
        std::fs::remove_dir_all(&dir).ok();
    }
}
