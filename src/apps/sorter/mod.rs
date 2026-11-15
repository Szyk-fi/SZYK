//! Sorter (AI): your sample library, sorted by what each sound *is*.
//!
//! Every WAV in the library is heard by a small network on the NPU
//! (`assets/npu/sorter_embed.pmxn` + `sorter_head.pmxn`, trained by
//! `tools/npu/train_sorter.py`): its first ~300 ms becomes a 32-band mel
//! spectrogram, the first network turns that into 48 numbers that place
//! it in a "sounds like" space, and the second names it -- kick, snare,
//! clap, closed or open hat, cymbal, tom, rim, metal, shaker, hand
//! percussion, bass, tonal or texture. Beside the network the analysis
//! measures what a browser needs: a waveform outline, peak and RMS level,
//! the pitch of a held note, the tempo of a loop.
//!
//! Then, in three views (F2 cycles them):
//! * MAP lays the whole library out as islands, similar sounds together
//!   (the embedding's two main directions), each kind in its own colour
//!   with a soft halo and a name. The D-pad walks to the nearest sound that
//!   way; the pads play the 16 sounds most like the one you're on. L1 + left or right zooms
//!   (1x to 96x) and the view follows the sound you're on, a minimap shows
//!   where you are; touch taps a sound, drags the map, toggles kinds.
//!   Dots are sized by loudness or length (a ring for a loop). A card
//!   shows the sound you're on, and follows what you audition.
//! * LIST goes through the library as rows with waveform thumbnails, in
//!   one of five orders (typical of its kind, name, length, loudness,
//!   or most like the sound you're on).
//! * KIT builds a 16-pad kit around the sound you're on: for every slot
//!   (kick, snare, hats, ...) the sample of that kind that sounds most
//!   like it, so the kit hangs together. Swap a pad for the next best,
//!   lock the ones you like, take another variation, then export: it
//!   copies into `media/Kits/`, where Chop, the Sample Drum and the
//!   Sequencer find it (the exported folders are not listed again here).
//!
//! The network was trained only on synthesized sounds; its tests check
//! it on drums from generators it never saw. It's good at drum one-shots
//! and broad strokes (a bass note vs a pad); it isn't a genre tagger,
//! and a loop is named by its first hit. A long sound can't be a short
//! drum: the name takes the length into account (see `duration_prior`).
//!
//! The analysis runs on a worker (the NPU's job), and is remembered in
//! `saves/sorter/index.json` so a library is only heard once.

use crate::app::{App, Input, SlintExtra};
use crate::apps::ai_input::Worker;
use crate::apps::kids_kit::{self as kit, Extra, Size2, Sound};
use crate::apps::neural::{self, Decimator, Load, Model, Spectrum};
use crate::display::FrameBuffer;
use crate::led_output::PadColor;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

#[path = "view.rs"]
mod view;
pub use view::{Mark, SorterExtra};

const NAME: &str = "Sorter";
static EMBED_MODEL: &[u8] = include_bytes!("../../../assets/npu/sorter_embed.pmxn");
static HEAD_MODEL: &[u8] = include_bytes!("../../../assets/npu/sorter_head.pmxn");
const SR16: f32 = 16_000.0;
const FRAME: usize = 512;
const HOP: usize = 192;
const FRAMES: usize = 24;
const MELS: usize = 32;
const PRE: usize = 1;
const FLOOR: f32 = -10.0;
pub const CLIP: usize = FRAME + HOP * (FRAMES - 1);
pub const EMBED: usize = 48;
pub const CLASSES: [&str; 14] = ["kick", "snare", "clap", "closed hat", "open hat", "cymbal", "tom", "rim", "metal", "shaker", "hand perc", "bass", "tonal", "texture"];
const N_CLASSES: usize = CLASSES.len();
/// The extra "kind" after the classes: everything heard as a loop.
const LOOPS: usize = N_CLASSES;
/// Kinds a sound can be filed under: the classes, then loops.
const CATS: usize = N_CLASSES + 1;
/// Every kind showing.
const ALL: u16 = (1 << CATS) - 1;
/// What the analysis stores per sound; an older index is heard again.
const ANALYSIS_VER: u8 = 2;
/// Waveform outline bins kept per sound.
pub const WAVE_BINS: usize = 48;
/// Exported kits live in `Kits/` under this name; they copy sounds that are already listed, so a scan skips them.
const EXPORT_PREFIX: &str = "Sorter Kit";

fn kind_name(c: usize) -> &'static str {
    if c == LOOPS {
        "loops"
    } else {
        CLASSES[c % N_CLASSES]
    }
}

/// The kind a sound is filed under.
fn cat_of(e: &Entry) -> usize {
    if e.a.is_loop {
        LOOPS
    } else {
        e.a.class
    }
}

/// The most files one scan will take. A big sample library is the point.
const MAX_FILES: usize = 50_000;
/// The map's size on screen, in the panel's own pixels (see flavour_sampler_sorter.slint), and the pixels drawn per one of those.
const MAP_W: usize = 520;
const MAP_H: usize = 316;
/// How much of the map the library fills at zoom 1 (the rest is a margin, so no dot sits on the edge).
const MAP_E: f32 = 0.86;
/// The most the map zooms in.
const MAX_ZOOM: f32 = 96.0;
/// The longest file analysed (and auditioned), seconds.
const MAX_SECS: f32 = 20.0;

/// One colour per kind, bright enough on the dark glass and apart from its neighbours; loops are drawn in ice white.
const COLORS: [(u8, u8, u8); N_CLASSES] = [
    (255, 94, 86),
    (255, 163, 64),
    (255, 213, 84),
    (190, 235, 88),
    (96, 222, 128),
    (64, 214, 200),
    (84, 170, 255),
    (128, 134, 255),
    (186, 124, 255),
    (244, 122, 214),
    (232, 176, 124),
    (214, 128, 92),
    (232, 240, 250),
    (150, 166, 192),
];

/// The four colours a hardware pad can light, matched to the kind's own colour on the map: reds for the first kinds,
/// yellows and oranges, greens and teals, blues and violets (loops and the pale kinds take blue).
pub fn pad_family(cat: usize) -> PadColor {
    match cat {
        0 | 1 => PadColor::Red,
        2 | 3 | 10 | 11 => PadColor::Yellow,
        4 | 5 => PadColor::Green,
        _ => PadColor::Blue,
    }
}

/// A kind's colour as 0xRRGGBB.
fn class_hex(c: usize) -> u32 {
    if c == LOOPS {
        return 0xD8E2EE;
    }
    let (r, g, b) = COLORS[c % N_CLASSES];
    ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}

fn class_rgb(c: usize) -> [f32; 3] {
    let h = class_hex(c);
    [(h >> 16 & 255) as f32 / 255.0, (h >> 8 & 255) as f32 / 255.0, (h & 255) as f32 / 255.0]
}

/// 12345 as "12,345".
fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

fn clip_line(a: (f32, f32), b: (f32, f32), w: f32, h: f32) -> Option<((f32, f32), (f32, f32))> {
    // Liang-Barsky
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for (p, q) in [(-dx, a.0), (dx, w - a.0), (-dy, a.1), (dy, h - a.1)] {
        if p.abs() < 1e-9 {
            if q < 0.0 {
                return None;
            }
        } else {
            let r = q / p;
            if p < 0.0 {
                if r > t1 {
                    return None;
                }
                t0 = t0.max(r);
            } else {
                if r < t0 {
                    return None;
                }
                t1 = t1.min(r);
            }
        }
    }
    Some(((a.0 + t0 * dx, a.1 + t0 * dy), (a.0 + t1 * dx, a.1 + t1 * dy)))
}

/// The kit KIT builds: the kind of sound on each pad (pad 1 at top left).
const KIT_SLOTS: [usize; 16] = [0, 1, 3, 4, 2, 7, 6, 6, 9, 8, 10, 5, 0, 1, 11, 12];

/// Triangular mel filters on a 512-point FFT, as `features.mel_filters(32, 512)`.
fn mel_filters() -> Vec<Vec<f32>> {
    let hz_to_mel = |f: f64| 2595.0 * (1.0 + f / 700.0).log10();
    let mel_to_hz = |m: f64| 700.0 * (10f64.powf(m / 2595.0) - 1.0);
    let (lo, hi) = (hz_to_mel(60.0), hz_to_mel(7600.0));
    let pts: Vec<f64> = (0..MELS + 2).map(|i| mel_to_hz(lo + (hi - lo) * i as f64 / (MELS + 1) as f64)).collect();
    (0..MELS)
        .map(|m| {
            let (a, c, b) = (pts[m], pts[m + 1], pts[m + 2]);
            (0..FRAME / 2 + 1)
                .map(|k| {
                    let f = k as f64 * SR16 as f64 / FRAME as f64;
                    ((f - a) / (c - a)).min((b - f) / (b - c)).max(0.0) as f32
                })
                .collect()
        })
        .collect()
}

/// [32 mels, 24 frames], channel-major, as `features.sort_features`.
pub struct Features {
    spec: Spectrum,
    fb: Vec<Vec<f32>>,
}

impl Features {
    pub fn new() -> Features {
        Features { spec: Spectrum::new(FRAME, FRAME), fb: mel_filters() }
    }
    pub fn compute(&mut self, clip: &[f32], out: &mut [f32]) {
        for t in 0..FRAMES {
            let mag = self.spec.compute(&clip[t * HOP..t * HOP + FRAME]);
            for m in 0..MELS {
                out[m * FRAMES + t] = self.fb[m].iter().zip(mag.iter()).map(|(w, x)| w * x).sum();
            }
        }
        let peak = out[..MELS * FRAMES].iter().cloned().fold(0.0f32, f32::max).max(1e-9);
        for v in out[..MELS * FRAMES].iter_mut() {
            *v = ((*v / peak).max(1e-9)).ln().max(FLOOR);
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Analysis {
    pub class: usize,
    pub probs: Vec<f32>,
    /// Unit length.
    pub emb: Vec<f32>,
    pub secs: f32,
    /// Hits found across the whole file (spectral-flux onsets).
    #[serde(default)]
    pub hits: u32,
    /// Several hits spread over its length: a loop or phrase, named by its
    /// first hit but kept out of the kit's one-shot pads.
    #[serde(default)]
    pub is_loop: bool,
    /// Which version of the analysis read it; an older reading is made again.
    #[serde(default)]
    pub ver: u8,
    /// Highest sample, linear 0..1.
    #[serde(default)]
    pub peak: f32,
    /// Level over the half second after the attack, linear.
    #[serde(default)]
    pub rms: f32,
    /// Seconds until it has faded 50 dB below its peak.
    #[serde(default)]
    pub active: f32,
    /// The pitch of a held note, Hz; 0 for an unpitched sound.
    #[serde(default)]
    pub pitch: f32,
    /// A loop's tempo, beats a minute (an estimate); 0 for anything else.
    #[serde(default)]
    pub bpm: f32,
    /// The waveform's outline, `WAVE_BINS` peaks 0..255 (square-root scaled, so the quiet tail shows).
    #[serde(default)]
    pub wave: Vec<u8>,
}

impl Analysis {
    /// Sure enough of the name to put it on a kit pad.
    pub fn confident(&self) -> bool {
        self.probs.get(self.class).copied().unwrap_or(0.0) >= 0.5
    }
}

/// Hits in a 16 kHz signal: frames whose rise in log-spectral energy
/// (half-wave-rectified spectral flux) stands well above the local
/// average, the noise floor and a tenth of the file's strongest attack,
/// at least 80 ms apart. Returns the hit
/// times in seconds.
pub fn find_hits(x16: &[f32]) -> Vec<f32> {
    const N: usize = 512;
    const H: usize = 256;
    if x16.len() < N * 2 {
        return if x16.iter().any(|v| v.abs() > 1e-4) { vec![0.0] } else { Vec::new() };
    }
    let mut spec = Spectrum::new(N, N);
    let mut prev: Vec<f32> = vec![0.0; N / 2 + 1];
    let mut flux = Vec::new();
    let mut energy = Vec::new();
    let mut t = 0;
    while t + N <= x16.len() {
        let mag = spec.compute(&x16[t..t + N]);
        let mut f = 0.0f32;
        let mut e = 0.0f32;
        for (k, &m) in mag.iter().enumerate() {
            let l = (1.0 + 100.0 * m).ln();
            f += (l - prev[k]).max(0.0);
            prev[k] = l;
            e += m * m;
        }
        flux.push(f);
        energy.push(e);
        t += H;
    }
    let peak_e = energy.iter().cloned().fold(0.0f32, f32::max).max(1e-12);
    // A hit must also be a real attack for this file -- a tenth of its
    // strongest -- or a held note's vibrato counts as a stream of hits.
    let peak_f = flux.iter().cloned().fold(0.0f32, f32::max);
    let mut hits = Vec::new();
    let mut last: Option<usize> = None;
    for i in 0..flux.len() {
        let lo = i.saturating_sub(8);
        let hi = (i + 9).min(flux.len());
        let mean = flux[lo..hi].iter().sum::<f32>() / (hi - lo) as f32;
        let local_max = flux[i.saturating_sub(2)..(i + 3).min(flux.len())].iter().all(|&v| v <= flux[i]);
        let loud = energy[i.min(energy.len() - 1)..(i + 3).min(energy.len())].iter().cloned().fold(0.0f32, f32::max) > peak_e * 1e-3;
        if local_max && loud && flux[i] > 1.5 * mean + 1.0 && flux[i] >= 0.1 * peak_f && last.map_or(true, |l| i - l >= 5) {
            hits.push((i * H) as f32 / SR16);
            last = Some(i);
        }
    }
    hits
}

/// The two networks and the front end.
pub struct Analyzer {
    emb: Model,
    head: Model,
    feats: Features,
    x: Vec<f32>,
    e: Vec<f32>,
    logits: Vec<f32>,
    pub load: Load,
}

impl Analyzer {
    pub fn new() -> Analyzer {
        let emb = Model::from_bytes(EMBED_MODEL).expect("sorter embed model");
        let head = Model::from_bytes(HEAD_MODEL).expect("sorter head model");
        let load = Load::new(emb.macs() + head.macs());
        Analyzer { emb, head, feats: Features::new(), x: vec![0.0; MELS * FRAMES], e: vec![0.0; EMBED], logits: vec![0.0; N_CLASSES], load }
    }

    /// Analyses a sound (mono, 48 kHz).
    pub fn analyse(&mut self, audio: &[f32]) -> Analysis {
        let t = std::time::Instant::now();
        let mut d = Decimator::new();
        let mut x16 = Vec::with_capacity(audio.len() / 3 + 16);
        let n = audio.len().min((MAX_SECS * 48_000.0) as usize);
        d.push(&audio[..n], 48_000.0, &mut x16);
        let peak = x16.iter().fold(0.0f32, |a, v| a.max(v.abs()));
        // The onset: the first sample within 34 dB of the peak.
        let onset = x16.iter().position(|v| v.abs() > peak * 0.02).unwrap_or(0);
        let start = onset as i64 - (PRE * HOP) as i64;
        let clip: Vec<f32> = (0..CLIP as i64).map(|i| {
            let j = start + i;
            if j < 0 || j as usize >= x16.len() {
                0.0
            } else {
                x16[j as usize]
            }
        }).collect();
        self.feats.compute(&clip, &mut self.x);
        self.emb.run(&self.x, &mut self.e);
        self.head.run(&self.e, &mut self.logits);
        let mut probs = self.logits.clone();
        neural::softmax(&mut probs);
        self.load.tick(t.elapsed());
        let norm = self.e.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
        let secs = audio.len() as f32 / 48_000.0;
        let hits = find_hits(&x16);
        let span = match (hits.first(), hits.last()) {
            (Some(a), Some(b)) => b - a,
            _ => 0.0,
        };
        let shown = (x16.len() as f32 / SR16).max(1e-3);
        let is_loop = shown >= 0.8 && hits.len() >= 4 && span >= 0.5 * shown;
        let m = measure(&audio[..n], onset);
        if !is_loop {
            duration_prior(&mut probs, (m.active - onset as f32 / SR16).max(0.0));
        }
        let pitch = if is_loop { 0.0 } else { pitch_of(&x16, onset) };
        let bpm = if is_loop { tempo(&hits) } else { 0.0 };
        Analysis {
            class: neural::argmax(&probs),
            probs,
            emb: self.e.iter().map(|v| v / norm).collect(),
            secs,
            hits: hits.len() as u32,
            is_loop,
            ver: ANALYSIS_VER,
            peak: m.peak,
            rms: m.rms,
            active: m.active,
            pitch,
            bpm,
            wave: m.wave,
        }
    }
}

/// What a sound measures, apart from what the network hears.
struct Measures {
    peak: f32,
    rms: f32,
    active: f32,
    wave: Vec<u8>,
}

/// Peak, the level after the attack, how long it lasts and its outline (48 kHz audio; `onset` in 16 kHz samples).
fn measure(a: &[f32], onset: usize) -> Measures {
    let peak = a.iter().fold(0.0f32, |p, v| p.max(v.abs()));
    if a.is_empty() || peak <= 0.0 {
        return Measures { peak: 0.0, rms: 0.0, active: 0.0, wave: vec![0; WAVE_BINS] };
    }
    let last = a.iter().rposition(|v| v.abs() > peak * 0.0032).unwrap_or(0);
    let from = (onset * 3).min(a.len() - 1);
    let to = (from + 24_000).min(a.len());
    let rms = (a[from..to].iter().map(|v| v * v).sum::<f32>() / (to - from).max(1) as f32).sqrt();
    let wave = (0..WAVE_BINS)
        .map(|b| {
            let (i0, i1) = (b * a.len() / WAVE_BINS, ((b + 1) * a.len() / WAVE_BINS).max(b * a.len() / WAVE_BINS + 1).min(a.len()));
            let m = a[i0..i1].iter().fold(0.0f32, |p, v| p.max(v.abs()));
            ((m / peak).sqrt() * 255.0).round() as u8
        })
        .collect();
    Measures { peak, rms, active: (last + 1) as f32 / 48_000.0, wave }
}

/// A long sound is not a short drum. The network heard 0.3 s of a hit it was trained to see fade within about two
/// seconds, so on a long note it can lean "kick" with no better reason than a low start. Past three seconds
/// of sound, the kinds that cannot last that long lose most of their weight (a sure drum with a long tail stays a
/// drum: it only tips the unsure).
fn duration_prior(probs: &mut [f32], tail_secs: f32) {
    if tail_secs <= 3.0 {
        return;
    }
    let w = if tail_secs > 6.0 { 0.02 } else { 0.1 };
    for c in [0, 1, 2, 3, 7] {
        probs[c] *= w;
    }
    let sum: f32 = probs.iter().sum::<f32>().max(1e-9);
    for p in probs.iter_mut() {
        *p /= sum;
    }
}

/// The pitch of a held note in Hz, or 0: the normalised autocorrelation of 75 ms a little after the attack, taking the
/// first strong peak (the fundamental, not a multiple of it).
fn pitch_of(x: &[f32], onset: usize) -> f32 {
    const N: usize = 1200;
    const MIN_LAG: usize = 16;
    const MAX_LAG: usize = 530;
    let start = onset + 800;
    if x.len() < start + N + MAX_LAG + 2 {
        return 0.0;
    }
    let w = &x[start..start + N + MAX_LAG + 1];
    let e0: f32 = w[..N].iter().map(|v| v * v).sum();
    if e0 < 1e-5 {
        return 0.0;
    }
    let mut nac = vec![0.0f32; MAX_LAG + 2];
    for lag in MIN_LAG..=MAX_LAG {
        let (mut c, mut e1) = (0.0f32, 0.0f32);
        for i in 0..N {
            c += w[i] * w[i + lag];
            e1 += w[i + lag] * w[i + lag];
        }
        nac[lag] = c / (e0 * e1).sqrt().max(1e-9);
    }
    let best = nac[MIN_LAG..=MAX_LAG].iter().cloned().fold(0.0f32, f32::max);
    if best < 0.85 {
        return 0.0;
    }
    for lag in MIN_LAG + 1..MAX_LAG {
        if nac[lag] >= 0.93 * best && nac[lag] >= nac[lag - 1] && nac[lag] >= nac[lag + 1] {
            let (a, b, c) = (nac[lag - 1], nac[lag], nac[lag + 1]);
            let d = a - 2.0 * b + c;
            let off = if d.abs() > 1e-9 { 0.5 * (a - c) / d } else { 0.0 };
            return SR16 / (lag as f32 + off);
        }
    }
    0.0
}

/// "A3" for 220 Hz.
pub fn note_name(hz: f32) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    let midi = (69.0 + 12.0 * (hz.max(1.0) / 440.0).log2()).round() as i32;
    format!("{}{}", NAMES[midi.rem_euclid(12) as usize], midi.div_euclid(12) - 1)
}

/// A loop's tempo from where its hits fall: the commonest short spacing, folded into 70 to 160 beats a minute. An
/// estimate (it can land on half or double time); 0 when there are too few hits to tell.
fn tempo(hits: &[f32]) -> f32 {
    if hits.len() < 6 {
        return 0.0;
    }
    let mut gaps: Vec<f32> = hits.windows(2).map(|w| w[1] - w[0]).filter(|g| *g > 0.08).collect();
    if gaps.len() < 4 {
        return 0.0;
    }
    gaps.sort_by(|a, b| a.total_cmp(b));
    let mut bpm = 60.0 / gaps[gaps.len() / 4];
    while bpm < 70.0 {
        bpm *= 2.0;
    }
    while bpm >= 160.0 {
        bpm /= 2.0;
    }
    bpm
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Entry {
    /// Relative to the library folder.
    pub path: String,
    pub bytes: u64,
    pub modified: u64,
    pub a: Analysis,
}

impl Entry {
    pub fn name(&self) -> String {
        Path::new(&self.path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
    }
}

pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// The two main directions of the embeddings (power iteration on the
/// covariance), and every entry's position along them scaled to 0..1.
pub fn project(entries: &[Entry]) -> Vec<(f32, f32)> {
    let n = entries.len();
    if n == 0 {
        return Vec::new();
    }
    let mut mean = vec![0.0f64; EMBED];
    for e in entries {
        for (m, v) in mean.iter_mut().zip(&e.a.emb) {
            *m += *v as f64 / n as f64;
        }
    }
    let mut cov = vec![vec![0.0f64; EMBED]; EMBED];
    for e in entries {
        let d: Vec<f64> = e.a.emb.iter().zip(&mean).map(|(v, m)| *v as f64 - m).collect();
        for i in 0..EMBED {
            for j in 0..EMBED {
                cov[i][j] += d[i] * d[j];
            }
        }
    }
    let mut dirs: Vec<Vec<f64>> = Vec::new();
    for k in 0..2 {
        let mut v: Vec<f64> = (0..EMBED).map(|i| if i % 2 == k { 1.0 } else { 0.3 }).collect();
        for _ in 0..60 {
            let mut w: Vec<f64> = (0..EMBED).map(|i| (0..EMBED).map(|j| cov[i][j] * v[j]).sum()).collect();
            for d in &dirs {
                let p: f64 = w.iter().zip(d.iter()).map(|(a, b)| a * b).sum();
                for (wi, di) in w.iter_mut().zip(d.iter()) {
                    *wi -= p * di;
                }
            }
            let nrm = w.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-12);
            v = w.iter().map(|x| x / nrm).collect();
        }
        dirs.push(v);
    }
    let pts: Vec<(f64, f64)> = entries
        .iter()
        .map(|e| {
            let d: Vec<f64> = e.a.emb.iter().zip(&mean).map(|(v, m)| *v as f64 - m).collect();
            (d.iter().zip(&dirs[0]).map(|(a, b)| a * b).sum(), d.iter().zip(&dirs[1]).map(|(a, b)| a * b).sum())
        })
        .collect();
    let (x0, x1) = pts.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p.0), hi.max(p.0)));
    let (y0, y1) = pts.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p.1), hi.max(p.1)));
    let mut out: Vec<(f32, f32)> = pts.iter().map(|p| (((p.0 - x0) / (x1 - x0).max(1e-9)) as f32, ((p.1 - y0) / (y1 - y0).max(1e-9)) as f32)).collect();
    relieve(&mut out);
    out
}

/// Dot-collision relief: sounds that land on (nearly) the same spot, as a drawer of 40 near-identical kicks does,
/// are nudged apart so every dot can be seen and picked. A few passes of pairwise pushing over a spatial hash:
/// deterministic, linear in the number of dots, and the map keeps its shape (a dot moves by at most a few
/// separations). The separation shrinks with the library so a 10,000-sound map is not blown apart.
pub fn relieve(pts: &mut [(f32, f32)]) {
    let n = pts.len();
    if n < 2 {
        return;
    }
    let d = (0.35 / (n as f32).sqrt()).clamp(0.004, 0.02);
    let cells = (1.0 / d).ceil() as i32 + 1;
    for _ in 0..6 {
        let mut grid: std::collections::HashMap<(i32, i32), Vec<usize>> = std::collections::HashMap::new();
        for (i, p) in pts.iter().enumerate() {
            grid.entry(((p.0 / d) as i32, (p.1 / d) as i32)).or_default().push(i);
        }
        let mut push = vec![(0.0f32, 0.0f32); n];
        for i in 0..n {
            let (cx, cy) = ((pts[i].0 / d) as i32, (pts[i].1 / d) as i32);
            for gx in (cx - 1).max(0)..=(cx + 1).min(cells) {
                for gy in (cy - 1).max(0)..=(cy + 1).min(cells) {
                    let Some(list) = grid.get(&(gx, gy)) else { continue };
                    for &j in list {
                        if j <= i {
                            continue;
                        }
                        let (dx, dy) = (pts[j].0 - pts[i].0, pts[j].1 - pts[i].1);
                        let dist = (dx * dx + dy * dy).sqrt();
                        if dist >= d {
                            continue;
                        }
                        // exactly on top of each other: split along an angle taken from the indices
                        let (ux, uy) = if dist < 1e-7 {
                            let a = (i as f32 * 2.399_963 + j as f32 * 0.618).rem_euclid(std::f32::consts::TAU);
                            (a.cos(), a.sin())
                        } else {
                            (dx / dist, dy / dist)
                        };
                        let m = (d - dist) * 0.5;
                        push[i].0 -= ux * m;
                        push[i].1 -= uy * m;
                        push[j].0 += ux * m;
                        push[j].1 += uy * m;
                    }
                }
            }
        }
        for (p, q) in pts.iter_mut().zip(&push) {
            p.0 = (p.0 + q.0).clamp(0.0, 1.0);
            p.1 = (p.1 + q.1).clamp(0.0, 1.0);
        }
    }
}

/// For each kit slot, the entry of that kind most like `seed`, each used
/// once; `variation` skips that many of the best matches.
pub fn build_kit(entries: &[Entry], seed: Option<&[f32]>, variation: usize) -> [Option<usize>; 16] {
    build_kit_keeping(entries, seed, variation, &[None; 16])
}

/// `build_kit`, with the slots in `keep` left as they are (a locked pad), their sounds counting as used.
pub fn build_kit_keeping(entries: &[Entry], seed: Option<&[f32]>, variation: usize, keep: &[Option<usize>; 16]) -> [Option<usize>; 16] {
    let mut used = vec![false; entries.len()];
    for &k in keep.iter().flatten() {
        if k < used.len() {
            used[k] = true;
        }
    }
    let mut kit = [None; 16];
    for (slot, &class) in KIT_SLOTS.iter().enumerate() {
        if keep[slot].is_some() {
            kit[slot] = keep[slot];
            continue;
        }
        let cands = slot_candidates(entries, class, seed, &used);
        if let Some(&i) = cands.get(variation.min(cands.len().saturating_sub(1))) {
            used[i] = true;
            kit[slot] = Some(i);
        }
    }
    kit
}

/// The sounds that suit a pad of `class`, best first: one-shots of that kind the network is sure of that no other pad
/// has, ranked by likeness to `seed` (or by how typical of the kind they are).
pub fn slot_candidates(entries: &[Entry], class: usize, seed: Option<&[f32]>, used: &[bool]) -> Vec<usize> {
    let mut cands: Vec<(usize, f32)> = entries
        .iter()
        .enumerate()
        // one-shots it's sure about: never a loop on the kick pad
        .filter(|(i, e)| e.a.class == class && !used.get(*i).copied().unwrap_or(false) && !e.a.is_loop && e.a.confident())
        .map(|(i, e)| (i, seed.map_or(e.a.probs[class], |s| cosine(s, &e.a.emb))))
        .collect();
    cands.sort_by(|a, b| b.1.total_cmp(&a.1));
    cands.into_iter().map(|(i, _)| i).collect()
}

pub struct Shared {
    pub entries: Mutex<Vec<Entry>>,
    /// Files waiting to be heard.
    queue: Mutex<Vec<PathBuf>>,
    pub total: AtomicUsize,
    pub done: AtomicUsize,
    pub busy: AtomicBool,
    /// Counts every sound heard, so the layout knows the library changed even when its size did not.
    pub version: AtomicUsize,
    load: Mutex<String>,
    root: PathBuf,
}

/// The worker: one file at a time.
struct Job {
    s: Arc<Shared>,
    an: Analyzer,
}

impl Job {
    fn step(&mut self) -> bool {
        let next = self.s.queue.lock().ok().and_then(|mut q| q.pop());
        let Some(path) = next else {
            self.s.busy.store(false, Ordering::Relaxed);
            return false;
        };
        self.s.busy.store(true, Ordering::Relaxed);
        if let Ok(audio) = crate::apps::chop::read_wav(&path) {
            if !audio.is_empty() {
                let a = self.an.analyse(&audio);
                let (bytes, modified) = file_stamp(&path);
                let rel = path.strip_prefix(&self.s.root).unwrap_or(&path).to_string_lossy().to_string();
                if let Ok(mut es) = self.s.entries.lock() {
                    es.retain(|e| e.path != rel);
                    es.push(Entry { path: rel, bytes, modified, a });
                }
                self.s.version.fetch_add(1, Ordering::Relaxed);
            }
        }
        self.s.done.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut l) = self.s.load.lock() {
            *l = self.an.load.summary();
        }
        true
    }
}

fn file_stamp(p: &Path) -> (u64, u64) {
    let m = std::fs::metadata(p).ok();
    let bytes = m.as_ref().map_or(0, |m| m.len());
    let modified = m.and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    (bytes, modified)
}

/// Plays one sample at a time for auditioning; a new one cuts the old
/// with a 3 ms crossfade, so walking the map never clicks.
struct Player {
    slot: Arc<Mutex<Option<Arc<Vec<f32>>>>>,
    cur: Option<(Arc<Vec<f32>>, usize)>,
    old: Option<(Arc<Vec<f32>>, usize)>,
    fade: f32,
    /// Where it is and how long it is, for the panel's playhead: plain stores, nothing waits or allocates.
    pos: Arc<AtomicUsize>,
    len: Arc<AtomicUsize>,
}

impl Player {
    fn read(v: &mut Option<(Arc<Vec<f32>>, usize)>) -> f32 {
        let Some((d, p)) = v.as_mut() else { return 0.0 };
        if *p >= d.len() {
            *v = None;
            return 0.0;
        }
        let y = d[*p];
        *p += 1;
        y
    }
}

impl Extra for Player {
    fn block(&mut self, _frames: usize, _sr: f32) {
        if let Ok(mut s) = self.slot.try_lock() {
            if let Some(n) = s.take() {
                self.old = self.cur.take();
                self.cur = Some((n, 0));
                self.fade = 0.0;
            }
        }
        match &self.cur {
            Some((d, p)) => {
                self.len.store(d.len(), Ordering::Relaxed);
                self.pos.store(*p, Ordering::Relaxed);
            }
            None => self.pos.store(self.len.load(Ordering::Relaxed), Ordering::Relaxed),
        }
    }
    fn frame(&mut self, sr: f32) -> (f32, f32) {
        self.fade = (self.fade + 1.0 / (0.003 * sr)).min(1.0);
        let y = Player::read(&mut self.cur) * self.fade + Player::read(&mut self.old) * (1.0 - self.fade);
        if self.fade >= 1.0 {
            self.old = None;
        }
        // the kit halves its output: give it back
        (y * 2.0, y * 2.0)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum View {
    Map,
    List,
    Kit,
}
const VIEWS: [View; 3] = [View::Map, View::List, View::Kit];

/// The orders LIST can sort in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sort {
    Typical,
    Name,
    Length,
    Loud,
    Similar,
}
const SORTS: [Sort; 5] = [Sort::Typical, Sort::Name, Sort::Length, Sort::Loud, Sort::Similar];

impl Sort {
    fn label(self) -> &'static str {
        match self {
            Sort::Typical => "TYPICAL",
            Sort::Name => "NAME",
            Sort::Length => "LENGTH",
            Sort::Loud => "LOUD",
            Sort::Similar => "SIMILAR",
        }
    }
}

/// What the menu (R1) holds besides its actions.
#[derive(Clone, Copy)]
struct Options {
    /// Dots sized by level, not by length.
    size_by_loud: bool,
    /// Walking the map plays each sound it lands on.
    audition_on_walk: bool,
    /// Thin lines from the sound you're on to the ones the pads play.
    lines: bool,
    /// Kind names on the islands.
    names: bool,
}

/// Menu rows: view, dots, audition, lines, names, rescan, export.
const MENU_ROWS: usize = 7;

struct ListCache {
    key: (u16, Sort, usize, usize, usize),
    rows: Arc<Vec<usize>>,
}

pub struct Sorter {
    sound: Sound,
    pub s: Arc<Shared>,
    worker: Option<Worker>,
    media: PathBuf,
    index: Option<PathBuf>,
    view: usize,
    menu: bool,
    menu_sel: usize,
    opts: Options,
    /// The entry you're on (index into entries).
    cur: usize,
    /// The first open puts you on a typical sound, not on whatever was heard first.
    cursor_chosen: bool,
    /// The kinds showing (one bit each, loops last); a filter for the map, the list and the pads.
    mask: u16,
    sort: Sort,
    list_pos: usize,
    points: Vec<(f32, f32)>,
    points_for: usize,
    points_ver: usize,
    /// Sounds per kind.
    counts: [usize; CATS],
    /// Where each kind's island is, for its name: (kind, map position, count).
    anchors: Vec<(usize, (f32, f32), usize)>,
    neighbours: Vec<usize>,
    kit: [Option<usize>; 16],
    locked: [bool; 16],
    kit_sel: usize,
    variation: usize,
    kit_seed: Option<usize>,
    play: Arc<Mutex<Option<Arc<Vec<f32>>>>>,
    /// Where the audio thread is in what it plays, and how long that is (it only stores).
    play_pos: Arc<AtomicUsize>,
    play_len: Arc<AtomicUsize>,
    auditioning: Option<usize>,
    cache: HashMap<String, Arc<Vec<f32>>>,
    prev: [bool; 16],
    prev_l1: bool,
    message: (String, u32),
    saved_at: usize,
    frame: u64,
    /// The map's zoom (1 = the whole library) easing toward `zoom_target`,
    /// and the centre of what's in view, in map coordinates (0..1).
    zoom: f32,
    zoom_target: f32,
    pan: (f32, f32),
    /// The view follows the sound you're on (keys), or stays where a drag left it (touch).
    follow: bool,
    drag: Option<(f32, f32)>,
    last_project: u64,
    list_cache: ListCache,
    map: view::MapCache,
    scan_started: Option<std::time::Instant>,
    /// Render aid: `PORTAMAX_SORTER_SCENE=list|kit|menu|zoom|solo` puts the app in that state once, so stills can show it.
    scene: Option<String>,
}

impl Sorter {
    pub fn new(sound: Sound, media: PathBuf, index: Option<PathBuf>) -> Sorter {
        sound.set_reverb(0.0);
        sound.set_volume(1.0);
        let s = Arc::new(Shared { entries: Mutex::new(Vec::new()), queue: Mutex::new(Vec::new()), total: AtomicUsize::new(0), done: AtomicUsize::new(0), busy: AtomicBool::new(false), version: AtomicUsize::new(0), load: Mutex::new(String::new()), root: media.clone() });
        let mut so = Sorter {
            sound,
            s,
            worker: None,
            media,
            index,
            view: 0,
            menu: false,
            menu_sel: 0,
            opts: Options { size_by_loud: true, audition_on_walk: true, lines: true, names: true },
            cur: 0,
            cursor_chosen: false,
            mask: ALL,
            sort: Sort::Typical,
            list_pos: 0,
            points: Vec::new(),
            points_for: usize::MAX,
            points_ver: usize::MAX,
            counts: [0; CATS],
            anchors: Vec::new(),
            neighbours: Vec::new(),
            kit: [None; 16],
            locked: [false; 16],
            kit_sel: 0,
            variation: 0,
            kit_seed: None,
            play: Arc::new(Mutex::new(None)),
            play_pos: Arc::new(AtomicUsize::new(0)),
            play_len: Arc::new(AtomicUsize::new(0)),
            auditioning: None,
            cache: HashMap::new(),
            prev: [false; 16],
            prev_l1: false,
            message: (String::new(), 0),
            saved_at: 0,
            frame: 0,
            zoom: 1.0,
            zoom_target: 1.0,
            pan: (0.5, 0.5),
            follow: true,
            drag: None,
            last_project: 0,
            list_cache: ListCache { key: (0, Sort::Typical, usize::MAX, 0, 0), rows: Arc::new(Vec::new()) },
            map: view::MapCache::default(),
            scan_started: None,
            scene: if cfg!(test) { None } else { std::env::var("PORTAMAX_SORTER_SCENE").ok() },
        };
        so.load_index();
        so
    }

    fn flash(&mut self, m: impl Into<String>) {
        self.message = (m.into(), 180);
    }

    fn load_index(&mut self) {
        let Some(p) = self.index.as_ref() else { return };
        let Ok(j) = std::fs::read_to_string(p) else { return };
        if let Ok(es) = serde_json::from_str::<Vec<Entry>>(&j) {
            let es: Vec<Entry> = es.into_iter().filter(|e| e.a.emb.len() == EMBED && e.a.probs.len() == N_CLASSES).collect();
            self.saved_at = es.len();
            *self.s.entries.lock().unwrap() = es;
        }
    }

    fn save_index(&mut self) {
        let Some(p) = self.index.clone() else { return };
        let es = self.s.entries.lock().unwrap().clone();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(j) = serde_json::to_string(&es) {
            let _ = std::fs::write(&p, j);
        }
        self.saved_at = es.len();
    }

    /// Finds new or changed WAVs and queues them; forgets removed ones. A sound heard by an older version of the
    /// analysis is heard again (it stays listed, as it was, until the new reading replaces it).
    pub fn rescan(&mut self) {
        let mut files = Vec::new();
        scan(&self.media, &mut files, 0);
        let mut es = self.s.entries.lock().unwrap();
        let known: HashMap<String, (u64, u64)> = es.iter().filter(|e| e.a.ver >= ANALYSIS_VER).map(|e| (e.path.clone(), (e.bytes, e.modified))).collect();
        let present: std::collections::HashSet<String> = files.iter().map(|p| p.strip_prefix(&self.media).unwrap_or(p).to_string_lossy().to_string()).collect();
        es.retain(|e| present.contains(&e.path));
        drop(es);
        let todo: Vec<PathBuf> = files
            .into_iter()
            .filter(|p| {
                let rel = p.strip_prefix(&self.media).unwrap_or(p).to_string_lossy().to_string();
                known.get(&rel) != Some(&file_stamp(p))
            })
            .collect();
        self.s.total.store(todo.len(), Ordering::Relaxed);
        self.s.done.store(0, Ordering::Relaxed);
        self.scan_started = (!todo.is_empty()).then(std::time::Instant::now);
        if !todo.is_empty() {
            self.s.busy.store(true, Ordering::Relaxed);
        }
        *self.s.queue.lock().unwrap() = todo;
        self.points_for = usize::MAX;
        self.s.version.fetch_add(1, Ordering::Relaxed);
    }

    /// For tests: analyses everything queued, here and now.
    #[cfg(test)]
    fn analyse_all(&mut self) {
        let mut job = Job { s: Arc::clone(&self.s), an: Analyzer::new() };
        while job.step() {}
    }

    fn entries(&self) -> Vec<Entry> {
        self.s.entries.lock().map(|e| e.clone()).unwrap_or_default()
    }

    fn visible(&self, e: &Entry) -> bool {
        self.mask & (1 << cat_of(e)) != 0
    }

    /// Lays the library out again when it has changed. While the worker is
    /// still listening this is throttled: with thousands of sounds the
    /// projection is real work, and it shouldn't run on every new file.
    fn refresh(&mut self) {
        let s = Arc::clone(&self.s);
        let es = s.entries.lock().unwrap_or_else(|p| p.into_inner());
        let busy = self.s.busy.load(Ordering::Relaxed);
        let ver = self.s.version.load(Ordering::Relaxed);
        let due = self.points_for == usize::MAX || self.points.is_empty() || !busy || self.frame.saturating_sub(self.last_project) >= 150;
        if (es.len() != self.points_for || ver != self.points_ver) && due {
            self.points = project(&es);
            self.points_for = es.len();
            self.points_ver = ver;
            self.last_project = self.frame;
            if self.cur >= es.len() {
                self.cur = 0;
            }
            self.counts = [0; CATS];
            for e in es.iter() {
                self.counts[cat_of(e)] += 1;
            }
            self.anchors = cluster_anchors(&es, &self.points);
            if !self.cursor_chosen && !es.is_empty() {
                self.cur = typical_start(&es);
                self.cursor_chosen = true;
            }
            self.find_neighbours(&es);
        }
    }

    fn find_neighbours(&mut self, es: &[Entry]) {
        self.neighbours.clear();
        let Some(c) = es.get(self.cur) else { return };
        let mask = self.mask;
        let mut by: Vec<(usize, f32)> = es.iter().enumerate().filter(|(i, e)| *i != self.cur && mask & (1 << cat_of(e)) != 0).map(|(i, e)| (i, cosine(&c.a.emb, &e.a.emb))).collect();
        by.sort_by(|a, b| b.1.total_cmp(&a.1));
        self.neighbours = by.into_iter().take(16).map(|(i, _)| i).collect();
    }

    fn select(&mut self, i: usize) {
        self.cur = i;
        let s = Arc::clone(&self.s);
        let es = s.entries.lock().unwrap_or_else(|p| p.into_inner());
        self.find_neighbours(&es);
    }

    fn audition(&mut self, i: usize) {
        let path = {
            let es = self.s.entries.lock().unwrap_or_else(|p| p.into_inner());
            es.get(i).map(|e| e.path.clone())
        };
        let Some(key) = path else { return };
        let data = if let Some(d) = self.cache.get(&key) {
            Arc::clone(d)
        } else {
            let Ok(mut a) = crate::apps::chop::read_wav(&self.media.join(&key)) else {
                self.flash("couldn't read it");
                return;
            };
            a.truncate((MAX_SECS * 48_000.0) as usize);
            let d = Arc::new(a);
            if self.cache.len() > 64 {
                self.cache.clear();
            }
            self.cache.insert(key, Arc::clone(&d));
            d
        };
        self.auditioning = Some(i);
        *self.play.lock().unwrap() = Some(data);
    }

    /// The nearest sound (of the kinds showing) from the current one in a direction on the map.
    fn walk(&mut self, dx: f32, dy: f32) {
        let Some(&(x, y)) = self.points.get(self.cur) else { return };
        let mut best = None;
        let mut best_d = f32::MAX;
        {
            let es = self.s.entries.lock().unwrap_or_else(|p| p.into_inner());
            for (i, &(px, py)) in self.points.iter().enumerate() {
                if i == self.cur || es.get(i).map_or(true, |e| !self.visible(e)) {
                    continue;
                }
                let (vx, vy) = (px - x, py - y);
                let along = vx * dx + vy * dy;
                if along <= 1e-6 {
                    continue;
                }
                let across = (vx * dy - vy * dx).abs();
                // prefer straight ahead: sideways distance counts double
                let d = along + 2.0 * across;
                if d < best_d {
                    best_d = d;
                    best = Some(i);
                }
            }
        }
        if let Some(i) = best {
            self.select(i);
            self.follow = true;
            if self.opts.audition_on_walk {
                self.audition(i);
            }
        }
    }

    /// The sounds of the kinds showing, in the order LIST sorts them.
    fn sorted(&self, es: &[Entry]) -> Vec<usize> {
        let mut v: Vec<usize> = (0..es.len()).filter(|&i| self.visible(&es[i])).collect();
        let typical = |e: &Entry| if e.a.is_loop { e.a.hits as f32 } else { e.a.probs[e.a.class] };
        match self.sort {
            // one kind at a time, the most typical first
            Sort::Typical => v.sort_by(|&a, &b| cat_of(&es[a]).cmp(&cat_of(&es[b])).then(typical(&es[b]).total_cmp(&typical(&es[a])))),
            Sort::Name => v.sort_by_key(|&i| es[i].name().to_lowercase()),
            Sort::Length => v.sort_by(|&a, &b| es[a].a.secs.total_cmp(&es[b].a.secs)),
            Sort::Loud => v.sort_by(|&a, &b| es[b].a.rms.total_cmp(&es[a].a.rms)),
            Sort::Similar => {
                if let Some(c) = es.get(self.cur) {
                    let sim = |i: usize| if i == self.cur { 2.0 } else { cosine(&c.a.emb, &es[i].a.emb) };
                    v.sort_by(|&a, &b| sim(b).total_cmp(&sim(a)));
                }
            }
        }
        v
    }

    /// The list for the current kinds and order, sorted again only when one of them (or the library) changes: it
    /// is far too much work per frame at 10,000.
    fn list_with(&mut self, es: &[Entry]) -> Arc<Vec<usize>> {
        let key = (self.mask, self.sort, es.len(), self.points_ver, if self.sort == Sort::Similar { self.cur } else { 0 });
        if self.list_cache.key != key {
            self.list_cache = ListCache { key, rows: Arc::new(self.sorted(es)) };
        }
        Arc::clone(&self.list_cache.rows)
    }

    fn list(&mut self) -> Arc<Vec<usize>> {
        let s = Arc::clone(&self.s);
        let es = s.entries.lock().unwrap_or_else(|p| p.into_inner());
        self.list_with(&es)
    }

    /// Puts the list's selection on the sound you're on, if it's in the list.
    fn sync_list(&mut self) {
        let list = self.list();
        self.list_pos = list.iter().position(|&i| i == self.cur).unwrap_or(self.list_pos.min(list.len().saturating_sub(1)));
    }

    /// The kinds showing changed: the pads' neighbours and the list follow.
    fn after_mask(&mut self) {
        let s = Arc::clone(&self.s);
        {
            let es = s.entries.lock().unwrap_or_else(|p| p.into_inner());
            self.find_neighbours(&es);
        }
        self.sync_list();
    }

    /// Chip `id` was tapped: 0 is ALL; 1.. are the kinds. From everything, a tap solos a kind; after that it
    /// adds or removes kinds, and emptying the set shows everything again.
    fn chip_tap(&mut self, id: usize) {
        if id == 0 {
            self.mask = ALL;
        } else if id <= CATS {
            let b = 1u16 << (id - 1);
            if self.mask == ALL {
                self.mask = b;
            } else {
                self.mask ^= b;
                if self.mask == 0 {
                    self.mask = ALL;
                }
            }
        }
        self.after_mask();
    }

    /// L1: solo the next kind that has sounds in it (after the last, everything again).
    fn cycle_kind(&mut self, dir: i32) {
        let kinds: Vec<usize> = (0..CATS).filter(|&c| self.counts[c] > 0).collect();
        if kinds.is_empty() {
            return;
        }
        let at = if self.mask.count_ones() == 1 && self.mask != ALL { kinds.iter().position(|&k| self.mask == 1 << k).map_or(0, |p| p + 1) } else { 0 };
        let next = (at as i32 + dir).rem_euclid(kinds.len() as i32 + 1) as usize;
        self.mask = if next == 0 { ALL } else { 1 << kinds[next - 1] };
        self.after_mask();
        let note = if next == 0 { "all kinds".to_string() } else { format!("{} only", kind_name(kinds[next - 1])) };
        self.flash(note);
    }

    fn set_view(&mut self, v: usize) {
        self.view = v % VIEWS.len();
        self.menu = false;
        match VIEWS[self.view] {
            View::List => self.sync_list(),
            View::Kit if self.kit_seed.is_none() && self.counts.iter().any(|&c| c > 0) => self.make_kit(),
            _ => {}
        }
    }

    /// Where the map point `p` lands in the map's own pixels.
    fn to_map(&self, p: (f32, f32)) -> (f32, f32) {
        (((p.0 - self.pan.0) * self.zoom * MAP_E + 0.5) * MAP_W as f32, ((self.pan.1 - p.1) * self.zoom * MAP_E + 0.5) * MAP_H as f32)
    }

    /// Eases the zoom (on a log scale, so it feels even) and keeps the view
    /// on the sound you're on (or where a drag left it), never far past the edge of the map.
    fn ease_view(&mut self) {
        self.zoom = (self.zoom.ln() + (self.zoom_target.ln() - self.zoom.ln()) * 0.25).exp();
        if (self.zoom - self.zoom_target).abs() < 0.002 {
            self.zoom = self.zoom_target;
        }
        let want = if self.zoom_target <= 1.0 {
            (0.5, 0.5)
        } else if self.follow {
            self.points.get(self.cur).copied().unwrap_or((0.5, 0.5))
        } else {
            self.pan
        };
        let goal = self.clamp_pan(want);
        self.pan.0 += (goal.0 - self.pan.0) * 0.3;
        self.pan.1 += (goal.1 - self.pan.1) * 0.3;
        if (goal.0 - self.pan.0).abs() < 1e-4 && (goal.1 - self.pan.1).abs() < 1e-4 {
            self.pan = goal;
        }
    }

    fn clamp_pan(&self, p: (f32, f32)) -> (f32, f32) {
        let half = 0.5 / (self.zoom * MAP_E);
        let (lo, hi) = (half - 0.06, 1.0 - half + 0.06);
        if lo >= hi {
            (0.5, 0.5)
        } else {
            (p.0.clamp(lo, hi), p.1.clamp(lo, hi))
        }
    }

    fn zoom_by(&mut self, steps: i32) {
        self.zoom_target = (self.zoom_target * 1.5f32.powi(steps.clamp(-4, 4))).clamp(1.0, MAX_ZOOM);
    }

    /// A tap at (x, y) on the map: the nearest sound of the kinds showing within reach is the one you're on, and plays.
    fn tap_map(&mut self, x: f32, y: f32) {
        let mut best = None;
        let mut best_d = 22.0f32 * 22.0;
        {
            let es = self.s.entries.lock().unwrap_or_else(|p| p.into_inner());
            for (i, &p) in self.points.iter().enumerate() {
                if es.get(i).map_or(true, |e| !self.visible(e)) {
                    continue;
                }
                let (sx, sy) = self.to_map(p);
                let d = (sx - x) * (sx - x) + (sy - y) * (sy - y);
                if d < best_d {
                    best_d = d;
                    best = Some(i);
                }
            }
        }
        if let Some(i) = best {
            self.select(i);
            self.follow = false;
            self.audition(i);
        }
    }

    fn drag_map(&mut self, x: f32, y: f32) {
        let Some((px, py)) = self.drag else { return };
        self.drag = Some((x, y));
        if self.zoom_target <= 1.0 {
            return;
        }
        self.follow = false;
        let (kx, ky) = (1.0 / (MAP_W as f32 * self.zoom * MAP_E), 1.0 / (MAP_H as f32 * self.zoom * MAP_E));
        let p = (self.pan.0 - (x - px) * kx, self.pan.1 + (y - py) * ky);
        self.pan = self.clamp_pan(p);
    }

    /// One kind's one-shots (most typical first) or loops, for the counts a menu shows.
    #[allow(dead_code)]
    fn class_list(es: &[Entry], class: usize) -> Vec<usize> {
        let mut v: Vec<(usize, f32)> = if class == LOOPS {
            es.iter().enumerate().filter(|(_, e)| e.a.is_loop).map(|(i, e)| (i, e.a.hits as f32)).collect()
        } else {
            es.iter().enumerate().filter(|(_, e)| e.a.class == class && !e.a.is_loop).map(|(i, e)| (i, e.a.probs[class])).collect()
        };
        v.sort_by(|a, b| b.1.total_cmp(&a.1));
        v.into_iter().map(|(i, _)| i).collect()
    }

    /// Builds the 16-pad kit around the sound you're on; pads you locked stay as they are.
    fn make_kit(&mut self) {
        let keep: [Option<usize>; 16] = std::array::from_fn(|p| if self.locked[p] { self.kit[p] } else { None });
        let (kit, seed) = {
            let es = self.s.entries.lock().unwrap_or_else(|p| p.into_inner());
            let seed = es.get(self.cur).map(|e| e.a.emb.clone());
            (build_kit_keeping(&es, seed.as_deref(), self.variation, &keep), seed.is_some())
        };
        self.kit = kit;
        self.kit_seed = seed.then_some(self.cur);
        let filled = self.kit.iter().filter(|k| k.is_some()).count();
        self.flash(format!("kit: {filled} of 16 pads filled"));
    }

    /// Puts the next (or previous) best sound of the pad's kind on the pad you're on, and locks it there.
    fn swap_pad(&mut self, dir: i32) {
        let slot = self.kit_sel;
        let picked = {
            let es = self.s.entries.lock().unwrap_or_else(|p| p.into_inner());
            let mut used = vec![false; es.len()];
            for (p, k) in self.kit.iter().enumerate() {
                if let (true, Some(k)) = (p != slot, k) {
                    if *k < used.len() {
                        used[*k] = true;
                    }
                }
            }
            let seed = self.kit_seed.and_then(|i| es.get(i)).map(|e| e.a.emb.clone());
            let c = slot_candidates(&es, KIT_SLOTS[slot], seed.as_deref(), &used);
            let at = self.kit[slot].and_then(|k| c.iter().position(|&x| x == k));
            let next = match at {
                Some(p) => (p as i32 + dir).clamp(0, c.len() as i32 - 1) as usize,
                None => 0,
            };
            c.get(next).copied()
        };
        match picked {
            Some(i) => {
                self.kit[slot] = Some(i);
                self.locked[slot] = true;
                self.audition(i);
            }
            None => self.flash(format!("no other {} in the library", CLASSES[KIT_SLOTS[slot]])),
        }
    }

    /// Copies the kit's files into media/Kits/Sorter Kit N/.
    pub fn export_kit(&mut self) -> Option<PathBuf> {
        let es = self.entries();
        if self.kit.iter().all(|k| k.is_none()) {
            self.flash("build a kit first");
            return None;
        }
        let kits = self.media.join("Kits");
        let mut n = 1;
        while kits.join(format!("{EXPORT_PREFIX} {n}")).exists() {
            n += 1;
        }
        let dir = kits.join(format!("{EXPORT_PREFIX} {n}"));
        if std::fs::create_dir_all(&dir).is_err() {
            self.flash("couldn't make the folder");
            return None;
        }
        let mut copied = 0;
        for (slot, k) in self.kit.iter().enumerate() {
            let Some(e) = k.and_then(|i| es.get(i)) else { continue };
            let class = CLASSES[KIT_SLOTS[slot]];
            let name = format!("{:02} {} - {}.wav", slot + 1, class, e.name());
            if std::fs::copy(self.media.join(&e.path), dir.join(name)).is_ok() {
                copied += 1;
            }
        }
        self.flash(format!("exported {copied} sounds to Kits/{EXPORT_PREFIX} {n}"));
        Some(dir)
    }
}

/// Where each kind's island is: the busiest neighbourhood of that kind's sounds, for its name to sit on.
fn cluster_anchors(es: &[Entry], pts: &[(f32, f32)]) -> Vec<(usize, (f32, f32), usize)> {
    const G: usize = 12;
    let n = es.len().min(pts.len());
    let cell = |p: (f32, f32)| (((p.0 * G as f32) as usize).min(G - 1), ((p.1 * G as f32) as usize).min(G - 1));
    let mut out = Vec::new();
    for cat in 0..CATS {
        let members: Vec<usize> = (0..n).filter(|&i| cat_of(&es[i]) == cat).collect();
        if members.is_empty() {
            continue;
        }
        let mut grid = [0u32; G * G];
        for &i in &members {
            let (cx, cy) = cell(pts[i]);
            grid[cy * G + cx] += 1;
        }
        let (mut best, mut best_n) = ((0usize, 0usize), 0u32);
        for gy in 0..G {
            for gx in 0..G {
                let mut c = 0;
                for y in gy.saturating_sub(1)..=(gy + 1).min(G - 1) {
                    for x in gx.saturating_sub(1)..=(gx + 1).min(G - 1) {
                        c += grid[y * G + x];
                    }
                }
                if c > best_n {
                    best_n = c;
                    best = (gx, gy);
                }
            }
        }
        let (mut sx, mut sy, mut k) = (0.0f32, 0.0f32, 0u32);
        for &i in &members {
            let (cx, cy) = cell(pts[i]);
            if cx.abs_diff(best.0) <= 1 && cy.abs_diff(best.1) <= 1 {
                sx += pts[i].0;
                sy += pts[i].1;
                k += 1;
            }
        }
        out.push((cat, (sx / k.max(1) as f32, sy / k.max(1) as f32), members.len()));
    }
    out
}

/// A good first sound to be on: the most typical sound of the biggest kind of one-shot.
fn typical_start(es: &[Entry]) -> usize {
    let mut n = [0usize; CATS];
    for e in es {
        n[cat_of(e)] += 1;
    }
    let big = (0..N_CLASSES).max_by_key(|&c| n[c]).unwrap_or(0);
    es.iter().enumerate().filter(|(_, e)| cat_of(e) == big).max_by(|a, b| a.1.a.probs[big].total_cmp(&b.1.a.probs[big])).map_or(0, |(i, _)| i)
}


fn scan(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth > 6 || out.len() >= MAX_FILES {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            // kits Sorter exported are copies of sounds already listed
            if p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(EXPORT_PREFIX)) {
                continue;
            }
            scan(&p, out, depth + 1);
        } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav")) {
            out.push(p);
        }
    }
}

/// What a touch on the panel means: `(code, argument)` pairs sent through `slint_pointer_pick`. A map position is
/// packed as `x * 2048 + y` (both in the map's own pixels).
mod touch {
    pub const VIEW: i32 = 4001;
    pub const CHIP: i32 = 4002;
    pub const MAP_TAP: i32 = 4010;
    pub const MAP_DOWN: i32 = 4011;
    pub const MAP_MOVE: i32 = 4012;
    pub const MAP_UP: i32 = 4013;
    pub const ZOOM_IN: i32 = 4014;
    pub const ZOOM_OUT: i32 = 4015;
    pub const ZOOM_FIT: i32 = 4016;
    pub const PAD: i32 = 4020;
    pub const PLAY: i32 = 4021;
    pub const ROW: i32 = 4030;
    pub const SORT: i32 = 4031;
    pub const SCROLL: i32 = 4032;
    pub const CELL: i32 = 4040;
    pub const BUILD: i32 = 4041;
    pub const TAKE: i32 = 4042;
    pub const LOCK: i32 = 4043;
    pub const SWAP: i32 = 4044;
    pub const EXPORT: i32 = 4045;
    pub const MENU: i32 = 4050;
    pub const MENU_ROW: i32 = 4051;
    pub fn unpack(v: f32) -> (f32, f32) {
        let n = v.round() as i32;
        ((n / 2048) as f32, (n % 2048) as f32)
    }
}

impl Sorter {
    /// A change (+1 / -1) to a menu row, or the action it holds.
    fn menu_change(&mut self, row: usize, dir: i32) {
        match row {
            0 => {
                let v = (self.view as i32 + dir).rem_euclid(VIEWS.len() as i32) as usize;
                self.set_view(v);
                self.menu = true;
            }
            1 => self.opts.size_by_loud = !self.opts.size_by_loud,
            2 => self.opts.audition_on_walk = !self.opts.audition_on_walk,
            3 => self.opts.lines = !self.opts.lines,
            4 => self.opts.names = !self.opts.names,
            5 => {
                self.rescan();
                self.flash("listening for new and changed sounds");
            }
            _ => {
                self.export_kit();
            }
        }
    }

    fn touch(&mut self, code: i32, arg: f32) {
        let n = arg.round() as i32;
        match code {
            touch::VIEW => self.set_view(n.max(0) as usize),
            touch::CHIP => self.chip_tap(n.max(0) as usize),
            touch::MAP_TAP => {
                let (x, y) = touch::unpack(arg);
                self.tap_map(x, y);
            }
            touch::MAP_DOWN => self.drag = Some(touch::unpack(arg)),
            touch::MAP_MOVE => {
                let (x, y) = touch::unpack(arg);
                self.drag_map(x, y);
            }
            touch::MAP_UP => self.drag = None,
            touch::ZOOM_IN => self.zoom_by(1),
            touch::ZOOM_OUT => self.zoom_by(-1),
            touch::ZOOM_FIT => {
                self.zoom_target = 1.0;
                self.follow = true;
            }
            touch::PAD => {
                if let Some(&i) = self.neighbours.get(n.max(0) as usize) {
                    self.audition(i);
                    self.select(i);
                    self.follow = true;
                }
            }
            touch::PLAY => {
                let c = self.cur;
                self.audition(c);
            }
            touch::ROW => {
                let list = self.list();
                if let Some(&i) = list.get(n.max(0) as usize) {
                    self.list_pos = n as usize;
                    self.select(i);
                    self.audition(i);
                }
            }
            touch::SORT => {
                self.sort = SORTS[(n.max(0) as usize).min(SORTS.len() - 1)];
                self.sync_list();
            }
            touch::SCROLL => {
                let len = self.list().len();
                if len > 0 {
                    self.list_pos = (self.list_pos as i32 + n).clamp(0, len as i32 - 1) as usize;
                }
            }
            touch::CELL => {
                let p = (n.max(0) as usize).min(15);
                self.kit_sel = p;
                if let Some(i) = self.kit[p] {
                    self.audition(i);
                }
            }
            touch::BUILD => self.make_kit(),
            touch::TAKE => {
                self.variation = (self.variation as i32 + n.signum()).clamp(0, 9) as usize;
                self.make_kit();
            }
            touch::LOCK => self.locked[self.kit_sel] = !self.locked[self.kit_sel] && self.kit[self.kit_sel].is_some(),
            touch::SWAP => self.swap_pad(n.signum()),
            touch::EXPORT => {
                self.export_kit();
            }
            touch::MENU => {
                self.menu = !self.menu;
            }
            touch::MENU_ROW => {
                self.menu_sel = (n.max(0) as usize).min(MENU_ROWS - 1);
                self.menu_change(self.menu_sel, 1);
            }
            _ => {}
        }
    }

    /// The menu sheet: D-pad up/down picks a row, left/right changes it, SELECT runs it, R1 closes it.
    fn tick_menu(&mut self, input: &Input) {
        if input.navigation_steps != 0 {
            self.menu_sel = (self.menu_sel as i32 + input.navigation_steps.signum()).rem_euclid(MENU_ROWS as i32) as usize;
        }
        if input.knob2 != 0 && self.menu_sel < 5 {
            self.menu_change(self.menu_sel, input.knob2.signum());
        }
        if input.knob1_press {
            self.menu_change(self.menu_sel, 1);
        }
    }

    /// The pads: each plays one of the sounds most like the one you're on (and goes there).
    fn pads_neighbours(&mut self, pressed: &[usize]) {
        for &p in pressed {
            if let Some(&i) = self.neighbours.get(p) {
                self.audition(i);
                self.select(i);
                self.follow = true;
            }
        }
    }

    /// Render aid: puts the app in the state `PORTAMAX_SORTER_SCENE` names, once there is a library to show.
    fn apply_scene(&mut self) {
        let Some(scene) = self.scene.take() else { return };
        match scene.as_str() {
            "list" => self.set_view(1),
            "kit" => self.set_view(2),
            "menu" => self.menu = true,
            "zoom" => {
                self.zoom_target = 3.5;
                self.zoom = 3.5;
                let at = self.points.get(self.cur).copied().unwrap_or((0.5, 0.5));
                self.pan = self.clamp_pan(at);
            }
            "solo" => {
                if let Some(c) = (0..CATS).max_by_key(|&c| self.counts[c]) {
                    self.mask = 1 << c;
                    self.after_mask();
                }
            }
            _ => {}
        }
    }
}

impl App for Sorter {
    fn wants_fullscreen(&self) -> bool {
        true
    }
    fn slint_extra(&mut self) -> SlintExtra {
        SlintExtra::Sorter(self.build_extra())
    }
    fn slint_row_shapes(&self) -> Vec<crate::app::RowShape> {
        use crate::app::RowShape as S;
        // View is a pick; the sound count is a reading; the zoom runs 1..MAX_ZOOM in multiplicative steps, so its bar is logarithmic.
        vec![
            S::choice(self.view, VIEWS.len()),
            S::Readout,
            S::Slider((self.zoom_target.max(1.0).ln() / MAX_ZOOM.ln()).clamp(0.0, 1.0)),
            S::Plain,
        ]
    }
    fn slint_rows(&self) -> Vec<(String, String, bool)> {
        let es = self.s.entries.lock().unwrap_or_else(|p| p.into_inner());
        vec![
            ("View".into(), ["Map", "List", "Kit"][self.view].to_string(), false),
            ("Sounds".into(), format!("{}", es.len()), false),
            ("Zoom".into(), format!("{:.1}x", self.zoom), false),
            ("Current".into(), es.get(self.cur).map(|e| e.name()).unwrap_or_default(), false),
        ]
    }
    fn grid_mode_label(&self) -> Option<&'static str> {
        Some(match VIEWS[self.view] {
            View::Map => "MAP",
            View::List => "LIST",
            View::Kit => "KIT",
        })
    }
    fn toggle_grid_mode(&mut self) {
        let v = self.view + 1;
        self.set_view(v);
    }
    fn on_enter(&mut self) {
        self.menu = false;
        self.rescan();
    }
    fn grid_led_overlay(&self) -> [PadColor; 16] {
        std::array::from_fn(|p| match VIEWS[self.view] {
            View::Kit => {
                if self.kit[p].is_none() {
                    PadColor::Off
                } else if p == self.kit_sel {
                    PadColor::Yellow
                } else if self.locked[p] {
                    PadColor::Blue
                } else {
                    PadColor::Green
                }
            }
            _ => {
                // the pads mirror the sixteen most alike sounds, in the colour family of each one's kind
                let es = self.s.entries.lock().unwrap_or_else(|e| e.into_inner());
                match self.neighbours.get(p).and_then(|&i| es.get(i)) {
                    Some(e) => pad_family(cat_of(e)),
                    None => PadColor::Off,
                }
            }
        })
    }
    fn slint_pointer_pick(&mut self, x: f32, y: f32) {
        self.touch(x.round() as i32, y);
    }

    fn tick(&mut self, input: &Input) {
        self.frame += 1;
        if self.message.1 > 0 {
            self.message.1 -= 1;
        }
        // The worker starts the first time there's something to hear.
        if self.worker.is_none() && self.s.busy.load(Ordering::Relaxed) && !cfg!(test) {
            let mut job = Job { s: Arc::clone(&self.s), an: Analyzer::new() };
            self.worker = Some(Worker::spawn("sorter-npu", move || {
                // a few files per wake, so a big library doesn't crawl
                for _ in 0..4 {
                    if !job.step() {
                        break;
                    }
                }
            }));
        }
        if self.frame % 30 == 1 {
            self.refresh();
            let n = self.s.entries.lock().map(|e| e.len()).unwrap_or(0);
            if !self.s.busy.load(Ordering::Relaxed) && n != self.saved_at {
                self.save_index();
            }
            if self.scene.is_some() && self.cursor_chosen {
                self.apply_scene();
            }
        }
        self.ease_view();
        let pressed: Vec<usize> = (0..16).filter(|&p| input.grid[p] && !self.prev[p]).collect();
        self.prev = input.grid;
        let l1 = input.shoulders[0] && !self.prev_l1;
        self.prev_l1 = input.shoulders[0];
        // R1 is MENU, as everywhere on the console
        if input.shoulder_press[1] {
            self.menu = !self.menu;
        }
        if self.menu {
            self.tick_menu(input);
            return;
        }
        match VIEWS[self.view] {
            View::Map => {
                if l1 {
                    self.cycle_kind(1);
                }
                if input.dial1() != 0 {
                    self.zoom_by(input.dial1());
                }
                if input.navigation_steps != 0 {
                    self.walk(0.0, -input.navigation_steps.signum() as f32);
                }
                if input.knob2 != 0 {
                    self.walk(input.knob2.signum() as f32, 0.0);
                }
                if input.knob1_press {
                    let c = self.cur;
                    self.audition(c);
                }
                self.pads_neighbours(&pressed);
            }
            View::List => {
                if l1 {
                    self.cycle_kind(1);
                }
                if input.knob2 != 0 {
                    let at = SORTS.iter().position(|&s| s == self.sort).unwrap_or(0) as i32;
                    self.sort = SORTS[(at + input.knob2.signum()).rem_euclid(SORTS.len() as i32) as usize];
                    self.sync_list();
                }
                let list = self.list();
                let step = input.navigation_steps + input.knob1 * 6;
                if step != 0 && !list.is_empty() {
                    self.list_pos = (self.list_pos as i32 + step).clamp(0, list.len() as i32 - 1) as usize;
                    let i = list[self.list_pos];
                    self.select(i);
                    self.audition(i);
                }
                if input.knob1_press {
                    if let Some(&i) = list.get(self.list_pos) {
                        self.select(i);
                        self.audition(i);
                    }
                }
                self.pads_neighbours(&pressed);
            }
            View::Kit => {
                if l1 {
                    self.touch(touch::LOCK, 0.0);
                }
                if input.knob1_press {
                    self.make_kit();
                }
                if input.knob1 != 0 {
                    self.kit_sel = (self.kit_sel as i32 + input.knob1.signum()).rem_euclid(16) as usize;
                    if let Some(i) = self.kit[self.kit_sel] {
                        self.audition(i);
                    }
                }
                if input.knob2 != 0 {
                    self.variation = (self.variation as i32 + input.knob2.signum()).clamp(0, 9) as usize;
                    self.make_kit();
                }
                if input.navigation_steps != 0 {
                    self.swap_pad(input.navigation_steps.signum());
                }
                if input.knob2_press {
                    self.export_kit();
                }
                for p in pressed {
                    self.kit_sel = p;
                    if let Some(i) = self.kit[p] {
                        self.audition(i);
                    }
                }
            }
        }
    }

    /// The panel is Slint's; this is only the plain picture a bare framebuffer shows.
    fn draw(&mut self, fb: &mut FrameBuffer) {
        let bg = kit::rgb(8, 14, 20);
        kit::round_rect(fb, 0, 0, 640, 360, 0, bg);
        kit::text(fb, NAME, 14, 12, Size2::Medium, kit::WHITE, -1);
        let n = self.s.entries.lock().map(|e| e.len()).unwrap_or(0);
        kit::text(fb, &format!("{} sounds", thousands(n)), 14, 40, Size2::Small, kit::rgb(147, 169, 181), -1);
    }

    fn audio_processor(&mut self) -> Option<Box<dyn crate::audio::AudioProcessor>> {
        let p = Player { slot: Arc::clone(&self.play), cur: None, old: None, fade: 1.0, pos: Arc::clone(&self.play_pos), len: Arc::clone(&self.play_len) };
        Some(self.sound.processor(None, Some(Box::new(p))))
    }
}

pub fn create(ctx: &crate::app::AppContext, _id: &str) -> Box<dyn App> {
    let modbus: Arc<crate::modbus::ModBus> = ctx.get();
    let mixer: Arc<crate::mixer_bus::MixerBus> = ctx.get();
    let bus: Arc<crate::audio_bus::AudioBus> = ctx.get();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let media = std::env::var_os("PORTAMAX_MEDIA_DIR").map(PathBuf::from).unwrap_or_else(|| root.join("media"));
    // PORTAMAX_SORTER_INDEX keeps the remembered analysis somewhere else (the renders use it).
    let index = (!cfg!(test)).then(|| std::env::var_os("PORTAMAX_SORTER_INDEX").map(PathBuf::from).unwrap_or_else(|| root.join(format!("saves/{}/index.json", crate::util::instance::save_key("sorter")))));
    Box::new(Sorter::new(Sound::new(NAME, &modbus, &mixer, &bus), media, index))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_hardware_pads_light_in_the_colour_family_of_the_sound_they_hold() {
        use super::pad_family;
        assert_eq!(pad_family(0), PadColor::Red);
        assert_eq!(pad_family(4), PadColor::Green);
        assert_eq!(pad_family(LOOPS), PadColor::Blue);
        let mut s = big_library(40);
        s.refresh();
        let lit = s.grid_led_overlay();
        assert!(lit.iter().filter(|c| **c != PadColor::Off).count() == s.neighbours.len().min(16));
    }

    #[test]
    fn relief_pulls_a_pile_of_identical_dots_apart_and_leaves_the_rest_alone() {
        // forty kicks on one spot, and three far-away sounds
        let mut pts: Vec<(f32, f32)> = vec![(0.5, 0.5); 40];
        pts.extend([(0.05, 0.9), (0.9, 0.1), (0.2, 0.2)]);
        let far = pts[40..].to_vec();
        super::relieve(&mut pts);
        assert_eq!(&pts[40..], &far[..], "dots with room do not move");
        let d = (0.35f32 / (43f32).sqrt()).clamp(0.004, 0.02);
        let mut closest = f32::MAX;
        for i in 0..40 {
            assert!((0.0..=1.0).contains(&pts[i].0) && (0.0..=1.0).contains(&pts[i].1));
            for j in i + 1..40 {
                closest = closest.min(((pts[i].0 - pts[j].0).powi(2) + (pts[i].1 - pts[j].1).powi(2)).sqrt());
            }
        }
        assert!(closest > d * 0.4, "the pile is spread: closest pair {closest}, wanted about {d}");
        let spread = pts[..40].iter().fold(0.0f32, |a, p| a.max(((p.0 - 0.5).powi(2) + (p.1 - 0.5).powi(2)).sqrt()));
        assert!(spread < 8.0 * d, "and it stays a cluster: {spread}");
        let mut again = vec![(0.5, 0.5); 40];
        again.extend(far);
        super::relieve(&mut again);
        assert_eq!(again, pts, "deterministic");
    }

    use super::*;
    use crate::apps::kids_kit::tests::render;
    use crate::apps::kids_kit::{Drum, Note, Tone};
    use std::time::Instant;

    #[test]
    fn the_models_match_python_bit_for_bit() {
        crate::apps::neural::tests::check_vectors(EMBED_MODEL, include_str!("../../../assets/npu/sorter_embed.test.json"));
        crate::apps::neural::tests::check_vectors(HEAD_MODEL, include_str!("../../../assets/npu/sorter_head.test.json"));
    }

    #[test]
    fn features_match_python() {
        let v: serde_json::Value = serde_json::from_str(include_str!("../../../assets/npu/sorter.features.json")).unwrap();
        let clip: Vec<f32> = v["clip"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32).collect();
        let want: Vec<f32> = v["features"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32).collect();
        let mut out = vec![0.0; MELS * FRAMES];
        Features::new().compute(&clip, &mut out);
        let worst = out.iter().zip(&want).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
        assert!(worst < 1e-3, "{worst}");
    }

    /// A sound from the device's own synths, which the network never
    /// heard in training (left channel, 48 kHz, 0.8 s).
    fn kit_sound(f: impl FnOnce(&Sound)) -> Vec<f32> {
        let snd = Sound::detached();
        snd.set_reverb(0.0);
        let mut p = snd.processor(None, None);
        f(&snd);
        let st = render(&mut p, 75);
        st.chunks(2).map(|c| c[0]).collect()
    }

    #[test]
    fn it_names_drums_it_never_heard_in_training() {
        let mut an = Analyzer::new();
        let cases: Vec<(&str, Vec<f32>, &[&str])> = vec![
            ("kick", kit_sound(|s| s.drum(Drum::Kick, 1.0)), &["kick"]),
            ("snare", kit_sound(|s| s.drum(Drum::Snare, 1.0)), &["snare", "clap"]),
            ("hat", kit_sound(|s| s.drum(Drum::Hat, 1.0)), &["closed hat", "shaker"]),
            ("open hat", kit_sound(|s| s.drum(Drum::OpenHat, 1.0)), &["open hat", "cymbal"]),
            ("clap", kit_sound(|s| s.drum(Drum::Clap, 1.0)), &["clap", "snare"]),
            ("rim", kit_sound(|s| s.drum(Drum::Rim, 1.0)), &["rim", "hand perc"]),
            ("cowbell", kit_sound(|s| s.drum(Drum::Cowbell, 1.0)), &["metal"]),
            ("woodblock", kit_sound(|s| s.drum(Drum::Woodblock, 1.0)), &["hand perc", "rim"]),
            ("high tom", kit_sound(|s| s.drum(Drum::HiTom, 1.0)), &["tom", "hand perc"]),
            ("low tom", kit_sound(|s| s.drum(Drum::LowTom, 1.0)), &["tom", "kick"]),
            ("shaker", kit_sound(|s| s.drum(Drum::Shaker, 1.0)), &["shaker", "closed hat"]),
            ("bass note", kit_sound(|s| s.play(Note::new(Tone::Bass, 33.0).len(0.7))), &["bass"]),
            ("organ chord", kit_sound(|s| {
                for n in [60.0, 64.0, 67.0] {
                    s.play(Note::new(Tone::Organ, n).len(0.7));
                }
            }), &["tonal", "texture"]),
            ("harp", kit_sound(|s| s.play(Note::new(Tone::Pluck, 67.0).len(0.5))), &["tonal"]),
        ];
        let mut right = 0;
        let mut report = String::new();
        for (name, audio, ok) in &cases {
            let a = an.analyse(audio);
            let got = CLASSES[a.class];
            let hit = ok.contains(&got);
            right += hit as usize;
            report += &format!("\n  {name:12} -> {got:10} {:3.0}% {}", a.probs[a.class] * 100.0, if hit { "" } else { "  <-- wrong" });
        }
        println!("{report}");
        // Exact names on unseen generators: most, not all.
        assert!(right * 100 >= cases.len() * 75, "{right}/{} right:{report}", cases.len());
    }

    #[test]
    fn a_long_sound_is_not_a_short_drum() {
        // the network is unsure and leans "kick" on a long note: the length decides
        let mut p = vec![0.0; N_CLASSES];
        p[0] = 0.5;
        p[11] = 0.3;
        p[12] = 0.2;
        duration_prior(&mut p, 12.0);
        assert_eq!(neural::argmax(&p), 11, "a twelve second sound is not a kick");
        assert!((p.iter().sum::<f32>() - 1.0).abs() < 1e-4);
        // a sure drum with a long tail stays a drum
        let mut p = vec![0.01; N_CLASSES];
        p[0] = 0.87;
        duration_prior(&mut p, 5.0);
        assert_eq!(neural::argmax(&p), 0);
        // and nothing changes for a short one
        let mut p = vec![0.1; N_CLASSES];
        p[3] = 0.9;
        let before = p.clone();
        duration_prior(&mut p, 0.4);
        assert_eq!(p, before);
    }

    #[test]
    fn it_measures_what_a_browser_shows() {
        let mut an = Analyzer::new();
        // a 220 Hz sine, one second, with a fade-out
        let sine: Vec<f32> = (0..48_000).map(|i| (i as f32 * 220.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.5 * (1.0 - i as f32 / 48_000.0)).collect();
        let a = an.analyse(&sine);
        assert_eq!(a.ver, ANALYSIS_VER);
        assert_eq!(a.wave.len(), WAVE_BINS);
        assert!(a.wave[0] > a.wave[WAVE_BINS - 1], "it fades out");
        assert!((a.peak - 0.5).abs() < 0.02, "{}", a.peak);
        assert!(a.rms > 0.15 && a.rms < 0.4, "{}", a.rms);
        assert!((a.pitch - 220.0).abs() < 3.0, "{} Hz", a.pitch);
        assert_eq!(note_name(a.pitch), "A3");
        assert_eq!(note_name(440.0), "A4");
        assert_eq!(note_name(32.7), "C1");
        // a loop's spacing is a tempo
        let beats: Vec<f32> = (0..9).map(|i| i as f32 * 0.5).collect();
        assert_eq!(tempo(&beats).round(), 120.0);
        let sixteenths: Vec<f32> = (0..17).map(|i| i as f32 * 0.125).collect();
        assert_eq!(tempo(&sixteenths).round(), 120.0);
        assert_eq!(tempo(&[0.0, 1.0]), 0.0);
        // silence has no level, no pitch
        let q = an.analyse(&vec![0.0; 4800]);
        assert_eq!((q.peak, q.pitch), (0.0, 0.0));
    }

    #[test]
    fn similar_sounds_are_close() {
        let mut an = Analyzer::new();
        let k1 = an.analyse(&kit_sound(|s| s.drum(Drum::Kick, 1.0)));
        let k2 = an.analyse(&kit_sound(|s| s.drum(Drum::Kick, 0.5)));
        let h = an.analyse(&kit_sound(|s| s.drum(Drum::Hat, 1.0)));
        assert!(cosine(&k1.emb, &k2.emb) > 0.95, "a kick is like itself at any level");
        assert!(cosine(&k1.emb, &k2.emb) > cosine(&k1.emb, &h.emb) + 0.2, "and unlike a hat");
    }

    fn library() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pmx_sorter_{}_{}", std::process::id(), rand_tag()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("drums")).unwrap();
        let sounds: Vec<(&str, Vec<f32>)> = vec![
            ("drums/kick.wav", kit_sound(|s| s.drum(Drum::Kick, 1.0))),
            ("drums/kick soft.wav", kit_sound(|s| s.drum(Drum::Kick, 0.6))),
            ("drums/snare.wav", kit_sound(|s| s.drum(Drum::Snare, 1.0))),
            ("drums/hat.wav", kit_sound(|s| s.drum(Drum::Hat, 1.0))),
            ("drums/open.wav", kit_sound(|s| s.drum(Drum::OpenHat, 1.0))),
            ("drums/clap.wav", kit_sound(|s| s.drum(Drum::Clap, 1.0))),
            ("bass.wav", kit_sound(|s| s.play(Note::new(Tone::Bass, 33.0).len(0.7)))),
        ];
        for (p, a) in sounds {
            crate::apps::chop::write_wav(&dir.join(p), &a).unwrap();
        }
        dir
    }

    fn rand_tag() -> u64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos() as u64 % 1_000_000
    }

    #[test]
    fn it_sorts_a_library_builds_a_kit_and_exports_it() {
        let dir = library();
        let index = dir.join("index.json");
        let mut s = Sorter::new(Sound::detached(), dir.clone(), Some(index.clone()));
        s.rescan();
        assert_eq!(s.s.total.load(Ordering::Relaxed), 7);
        s.analyse_all();
        s.refresh();
        let es = s.entries();
        assert_eq!(es.len(), 7);
        let kick = es.iter().position(|e| e.path.ends_with("kick.wav")).unwrap();
        assert_eq!(CLASSES[es[kick].a.class], "kick");
        assert!(es[kick].a.wave.iter().any(|&v| v > 200) && es[kick].a.rms > 0.0);
        // the nearest sound to the kick is the other kick
        s.select(kick);
        assert!(es[s.neighbours[0]].path.contains("kick soft"), "{}", es[s.neighbours[0]].path);
        // a kit around it: the kick pad gets a kick
        s.make_kit();
        assert!(s.kit[0].is_some_and(|i| es[i].a.class == 0));
        let out = s.export_kit().unwrap();
        let files: Vec<String> = std::fs::read_dir(&out).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert!(files.iter().any(|f| f.starts_with("01 kick")), "{files:?}");
        // remembered: a new Sorter doesn't need to listen again
        s.save_index();
        let mut s2 = Sorter::new(Sound::detached(), dir.clone(), Some(index));
        assert_eq!(s2.entries().len(), 7);
        s2.rescan();
        // the exported kit's copies are the same sounds again: not listed twice
        assert_eq!(s2.s.total.load(Ordering::Relaxed), 0);
        // audition plays the file, and says where it is
        let mut p = s2.audio_processor().unwrap();
        s2.audition(0);
        let out = render(&mut p, 10);
        assert!(out.iter().any(|x| x.abs() > 0.01));
        assert!(s2.play_len.load(Ordering::Relaxed) > 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_older_reading_is_heard_again() {
        let dir = library();
        let mut s = Sorter::new(Sound::detached(), dir.clone(), None);
        s.rescan();
        s.analyse_all();
        for e in s.s.entries.lock().unwrap().iter_mut() {
            e.a.ver = 0;
        }
        s.rescan();
        assert_eq!(s.s.total.load(Ordering::Relaxed), 7, "all seven are heard again, and stay listed meanwhile");
        assert_eq!(s.entries().len(), 7);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn mk(x: f32, y: f32, class: usize) -> (Entry, (f32, f32)) {
        let mut probs = vec![0.01; N_CLASSES];
        probs[class] = 0.9;
        let mut emb = vec![0.0; EMBED];
        emb[class % EMBED] = 1.0;
        emb[(class + 1) % EMBED] = x * 0.1;
        (Entry { path: format!("{x},{y}"), bytes: 0, modified: 0, a: Analysis { class, probs, emb, secs: 0.1 + x, hits: 1, is_loop: false, ver: ANALYSIS_VER, peak: 0.5, rms: 0.1 + x * 0.1, active: 0.1, pitch: 0.0, bpm: 0.0, wave: vec![128; WAVE_BINS] } }, (x, y))
    }

    fn small(points: &[(f32, f32, usize)]) -> Sorter {
        let mut s = Sorter::new(Sound::detached(), PathBuf::from("/nonexistent"), None);
        let (es, pts): (Vec<Entry>, Vec<(f32, f32)>) = points.iter().map(|&(x, y, c)| mk(x, y, c)).unzip();
        s.points_for = es.len();
        s.counts = [0; CATS];
        for e in &es {
            s.counts[cat_of(e)] += 1;
        }
        s.anchors = cluster_anchors(&es, &pts);
        *s.s.entries.lock().unwrap() = es;
        s.points = pts;
        s.points_ver = s.s.version.load(Ordering::Relaxed);
        s.cursor_chosen = true;
        s
    }

    #[test]
    fn the_map_walks_toward_where_you_point() {
        let mut s = small(&[(0.5, 0.5, 0), (0.9, 0.5, 0), (0.5, 0.9, 0), (0.1, 0.5, 0)]);
        s.cur = 0;
        s.walk(1.0, 0.0);
        assert_eq!(s.cur, 1);
        s.walk(-1.0, 0.0);
        assert_eq!(s.cur, 0);
        s.walk(0.0, 1.0);
        assert_eq!(s.cur, 2);
    }

    #[test]
    fn kinds_filter_the_map_the_pads_and_the_list() {
        let mut s = small(&[(0.1, 0.1, 0), (0.2, 0.1, 0), (0.8, 0.8, 1), (0.9, 0.8, 1), (0.5, 0.5, 11)]);
        s.cur = 0;
        s.after_mask();
        assert_eq!(s.neighbours.len(), 4);
        // from everything, a tap solos a kind; the pads and the list only know it
        s.chip_tap(1 + 1);
        assert_eq!(s.mask, 1 << 1);
        assert_eq!(s.list().len(), 2);
        assert!(s.neighbours.iter().all(|&i| s.entries()[i].a.class == 1));
        // a second tap adds another; tapping a shown one takes it away; the last one off shows everything
        s.chip_tap(1);
        assert_eq!(s.mask, 0b11);
        s.chip_tap(2);
        s.chip_tap(1);
        assert_eq!(s.mask, ALL);
        // walking skips what's hidden: from the kick, "right" goes to the nearest snare only when kicks are hidden
        s.mask = 1 << 1;
        s.after_mask();
        s.cur = 0;
        s.walk(1.0, 0.0);
        assert!(s.entries()[s.cur].a.class == 1);
        // L1 steps through the kinds that have sounds, then back to everything
        s.mask = ALL;
        s.cycle_kind(1);
        assert_eq!(s.mask, 1 << 0);
        s.cycle_kind(1);
        assert_eq!(s.mask, 1 << 1);
        s.cycle_kind(1);
        assert_eq!(s.mask, 1 << 11);
        s.cycle_kind(1);
        assert_eq!(s.mask, ALL);
    }

    #[test]
    fn the_list_sorts_five_ways() {
        let mut s = small(&[(0.3, 0.1, 0), (0.1, 0.2, 0), (0.9, 0.3, 0), (0.6, 0.4, 0)]);
        s.cur = 1;
        let order = |s: &mut Sorter, by: Sort| -> Vec<String> {
            s.sort = by;
            let es = s.entries();
            s.list().iter().map(|&i| es[i].path.clone()).collect()
        };
        assert_eq!(order(&mut s, Sort::Length), ["0.1,0.2", "0.3,0.1", "0.6,0.4", "0.9,0.3"]);
        assert_eq!(order(&mut s, Sort::Loud), ["0.9,0.3", "0.6,0.4", "0.3,0.1", "0.1,0.2"]);
        assert_eq!(order(&mut s, Sort::Name)[0], "0.1,0.2");
        // most like the sound you're on: that sound first
        assert_eq!(order(&mut s, Sort::Similar)[0], "0.1,0.2");
        s.sync_list();
        assert_eq!(s.list_pos, 0);
    }

    #[test]
    fn a_kit_can_swap_and_lock_pads() {
        // five kicks, two snares, a clap: the first kick is the seed
        let mut s = small(&[(0.1, 0.1, 0), (0.2, 0.1, 0), (0.3, 0.1, 0), (0.4, 0.1, 0), (0.5, 0.1, 0), (0.6, 0.6, 1), (0.7, 0.6, 1), (0.8, 0.7, 2)]);
        s.cur = 0;
        s.make_kit();
        let first = s.kit[0].unwrap();
        // pad 1 (a kick) swaps to the next best kick, and stays locked there through a rebuild
        s.kit_sel = 0;
        s.swap_pad(1);
        let swapped = s.kit[0].unwrap();
        assert_ne!(first, swapped);
        assert!(s.locked[0]);
        s.variation = 1;
        s.make_kit();
        assert_eq!(s.kit[0], Some(swapped), "a locked pad survives a new take");
        // the other kick pad (13) does not take the locked one's sound
        assert_ne!(s.kit[12], Some(swapped));
        // unlock: it is free to change
        s.touch(touch::LOCK, 0.0);
        assert!(!s.locked[0]);
        // a pad with nothing of its kind has nothing to swap
        s.kit_sel = 6;
        s.swap_pad(1);
        assert!(s.kit[6].is_none() && s.message.0.contains("no other"), "{}", s.message.0);
    }

    #[test]
    fn the_panel_is_driven_by_touch_and_keys() {
        let mut s = small(&[(0.1, 0.1, 0), (0.5, 0.5, 1), (0.9, 0.9, 2), (0.2, 0.8, 3)]);
        s.cur = 0;
        let r = |s: &mut Sorter, i: Input| s.tick(&i);
        // F2 cycles the views; a view tab picks one
        s.toggle_grid_mode();
        assert_eq!(s.view, 1);
        s.touch(touch::VIEW, 2.0);
        assert_eq!(s.view, 2);
        assert!(s.kit_seed.is_some(), "the first look at KIT builds a kit");
        s.touch(touch::VIEW, 0.0);
        // R1 opens the menu; the D-pad walks its rows and a push changes one
        r(&mut s, Input { shoulder_press: [false, true], ..Default::default() });
        assert!(s.menu);
        r(&mut s, Input { navigation_steps: 1, knob1_press: true, ..Default::default() });
        assert!(!s.opts.size_by_loud);
        r(&mut s, Input { shoulder_press: [false, true], ..Default::default() });
        assert!(!s.menu);
        // a tap on the map picks the nearest sound
        let (x, y) = s.to_map(s.points[2]);
        s.touch(touch::MAP_TAP, (x as i32 * 2048 + y as i32) as f32);
        assert_eq!(s.cur, 2);
        // zoom buttons, fit
        s.touch(touch::ZOOM_IN, 0.0);
        assert!(s.zoom_target > 1.4);
        s.touch(touch::ZOOM_FIT, 0.0);
        assert_eq!(s.zoom_target, 1.0);
        // a chip taps to a kind and back
        s.touch(touch::CHIP, 1.0);
        assert_eq!(s.mask, 1);
        s.touch(touch::CHIP, 0.0);
        assert_eq!(s.mask, ALL);
    }

    /// What it makes of a real library: `PORTAMAX_SORTER_DIR=path cargo
    /// test -- --ignored sorter_report --nocapture`. A report, not a pass
    /// mark -- real samples have no right answers on file.
    #[test]
    #[ignore]
    fn sorter_report() {
        let Some(dir) = std::env::var_os("PORTAMAX_SORTER_DIR").map(PathBuf::from) else { return };
        let mut files = Vec::new();
        scan(&dir, &mut files, 0);
        let mut an = Analyzer::new();
        for p in files {
            let Ok(a) = crate::apps::chop::read_wav(&p) else { continue };
            let r = an.analyse(&a);
            let mut top: Vec<(usize, f32)> = r.probs.iter().copied().enumerate().collect();
            top.sort_by(|a, b| b.1.total_cmp(&a.1));
            println!(
                "{:60} {:5.2}s {:>3} hits {:4}  {:10} {:3.0}%   then {} {:.0}%   {:5.1} dB  {}  {}",
                p.strip_prefix(&dir).unwrap_or(&p).display(),
                r.secs,
                r.hits,
                if r.is_loop { "LOOP" } else { "" },
                CLASSES[top[0].0],
                top[0].1 * 100.0,
                CLASSES[top[1].0],
                top[1].1 * 100.0,
                20.0 * r.rms.max(1e-6).log10(),
                if r.pitch > 0.0 { note_name(r.pitch) } else { "-".into() },
                if r.bpm > 0.0 { format!("{:.0} bpm", r.bpm) } else { "-".into() }
            );
        }
    }

    /// Hears a folder and writes the index a render of the app will open with:
    /// `PORTAMAX_SORTER_DIR=media PORTAMAX_SORTER_INDEX=out.json cargo test --release --bins warm_the_index -- --ignored`.
    #[test]
    #[ignore]
    fn warm_the_index() {
        let (Some(dir), Some(out)) = (std::env::var_os("PORTAMAX_SORTER_DIR").map(PathBuf::from), std::env::var_os("PORTAMAX_SORTER_INDEX").map(PathBuf::from)) else { return };
        let mut s = Sorter::new(Sound::detached(), dir, Some(out));
        s.rescan();
        s.analyse_all();
        s.save_index();
        println!("{} sounds heard", s.entries().len());
    }

    #[test]
    fn loops_are_told_from_one_shots() {
        let mut an = Analyzer::new();
        // a two-bar beat from the kit: kick, hat, snare, hat ...
        let snd = Sound::detached();
        snd.set_reverb(0.0);
        let mut p = snd.processor(None, None);
        let mut beat = Vec::new();
        for step in 0..16 {
            snd.drum([Drum::Kick, Drum::Hat, Drum::Snare, Drum::Hat][step % 4], 1.0);
            beat.extend(render(&mut p, 12).chunks(2).map(|c| c[0]));
        }
        let a = an.analyse(&beat);
        assert!(a.is_loop, "{} hits in {:.2}s", a.hits, a.secs);
        // The kicks and snares are all found; hi-hats are mostly above
        // 8 kHz, beyond what 16 kHz analysis hears, so some go uncounted.
        assert!(a.hits >= 8, "{}", a.hits);
        assert!(a.bpm >= 70.0 && a.bpm < 160.0, "a loop has a tempo: {}", a.bpm);
        // one kick with a long tail, and a long held organ chord: not loops
        let k = an.analyse(&kit_sound(|s| s.drum(Drum::Kick, 1.0)));
        assert!(!k.is_loop && k.hits <= 3, "kick: {} hits", k.hits);
        let pad = an.analyse(&kit_sound(|s| {
            for n in [60.0, 64.0, 67.0] {
                s.play(Note::new(Tone::Organ, n).len(0.75));
            }
        }));
        assert!(!pad.is_loop, "chord: {} hits", pad.hits);
        // and a kit never puts a loop on a pad
        let mk = |a: Analysis| Entry { path: String::new(), bytes: 0, modified: 0, a };
        let mut loop_kick = a.clone();
        loop_kick.class = 0;
        loop_kick.probs[0] = 1.0;
        let es = vec![mk(loop_kick)];
        assert_eq!(build_kit(&es, None, 0)[0], None);
    }

    /// 10,000 sounds in clusters, the way a real library lumps by kind.
    fn big_library(n: usize) -> Sorter {
        let mut r = 0x9E37_79B9u32;
        let mut rnd = move || {
            r ^= r << 13;
            r ^= r >> 17;
            r ^= r << 5;
            (r >> 8) as f32 / 16_777_216.0
        };
        let mut es = Vec::new();
        let mut pts = Vec::new();
        let centres: Vec<(f32, f32)> = (0..N_CLASSES).map(|_| (0.1 + 0.8 * rnd(), 0.1 + 0.8 * rnd())).collect();
        for i in 0..n {
            let class = (rnd() * N_CLASSES as f32) as usize % N_CLASSES;
            let (cx, cy) = centres[class];
            let (gx, gy) = ((rnd() + rnd() + rnd() - 1.5) * 0.28, (rnd() + rnd() + rnd() - 1.5) * 0.28);
            pts.push(((cx + gx).clamp(0.0, 1.0), (cy + gy).clamp(0.0, 1.0)));
            let mut probs = vec![0.01; N_CLASSES];
            probs[class] = 0.8;
            es.push(Entry { path: format!("lib/{class}/sample {i}.wav"), bytes: 0, modified: 0, a: Analysis { class, probs, emb: vec![0.0; EMBED], secs: 0.05 + rnd() * rnd() * 4.0, hits: 1, is_loop: i % 9 == 0, ver: ANALYSIS_VER, peak: 0.8, rms: 0.02 + rnd() * 0.3, active: 0.5, pitch: 0.0, bpm: 0.0, wave: vec![100; WAVE_BINS] } });
        }
        let mut s = Sorter::new(Sound::detached(), PathBuf::from("/nonexistent"), None);
        s.counts = [0; CATS];
        for e in &es {
            s.counts[cat_of(e)] += 1;
        }
        s.anchors = cluster_anchors(&es, &pts);
        *s.s.entries.lock().unwrap() = es;
        s.points = pts;
        s.points_for = n;
        s.cursor_chosen = true;
        s.cur = n / 3;
        s.neighbours = (1..=16).map(|k| (n / 3 + k * 7) % n).collect();
        s
    }

    fn dump(buf: &[u8], w: usize, h: usize, path: &str) {
        let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
        for px in buf.chunks(4) {
            out.extend_from_slice(&px[..3]);
        }
        std::fs::write(path, out).unwrap();
    }

    /// With 10,000 sounds the panel's data is made in a frame's time, at every
    /// zoom. Set SORTER_PPM_DIR to keep the map for a look.
    #[test]
    fn a_ten_thousand_sound_map_zooms_and_draws_fast() {
        let mut s = big_library(10_000);
        for (name, z) in [("zoom1", 1.0f32), ("zoom6", 6.0), ("zoom30", 30.0)] {
            s.zoom_target = z;
            for _ in 0..40 {
                s.ease_view();
            }
            assert!((s.zoom - z).abs() < 0.05, "zoom eases to its target");
            let x = s.build_extra();
            // a new position each time, as a zoom or a pan makes; the fastest of the frames counts, so a loaded
            // machine (other builds running) does not fail a test about how much work a frame is
            let mut ms = f32::MAX;
            for k in 0..8 {
                s.pan.0 += 0.0005 * k as f32;
                let t = Instant::now();
                let _ = s.build_extra();
                ms = ms.min(t.elapsed().as_secs_f32() * 1000.0);
            }
            eprintln!("{name}: {ms:.1} ms a frame");
            assert!(ms < 150.0, "{name} took {ms} ms");
            if let Ok(dir) = std::env::var("SORTER_PPM_DIR") {
                let (w, h) = x.map_size;
                dump(x.map.as_ref().unwrap(), w as usize, h as usize, &format!("{dir}/{name}.ppm"));
            }
        }
    }

    #[test]
    fn zoom_is_clamped_and_the_view_stays_on_the_map() {
        let mut s = big_library(500);
        s.zoom_target = 9999.0;
        s.zoom_target = s.zoom_target.clamp(1.0, MAX_ZOOM);
        for _ in 0..60 {
            s.ease_view();
        }
        assert!((s.zoom - MAX_ZOOM).abs() < 0.5);
        let half = 0.5 / (s.zoom * MAP_E);
        assert!(s.pan.0 >= half - 0.07 && s.pan.0 <= 1.0 - half + 0.07 && s.pan.1 >= half - 0.07 && s.pan.1 <= 1.0 - half + 0.07);
        // the sound you're on is on screen
        let (x, y) = s.to_map(s.points[s.cur]);
        assert!(x >= 0.0 && x <= MAP_W as f32 && y >= 0.0 && y <= MAP_H as f32, "({x}, {y})");
        // at zoom 1 every sound is on the map with a margin: none sits on the edge
        let mut s = big_library(500);
        for &p in &s.points.clone() {
            let (x, y) = s.to_map(p);
            assert!(x >= 0.05 * MAP_W as f32 && x <= 0.95 * MAP_W as f32 && y >= 0.05 * MAP_H as f32 && y <= 0.95 * MAP_H as f32, "({x}, {y})");
        }
        // and the knob zooms it in a step at a time
        s.view = 0;
        s.tick(&Input { knob1: 1, ..Default::default() });
        assert!(s.zoom_target > 1.4 && s.zoom_target < 1.6);
        s.tick(&Input { knob1: -3, ..Default::default() });
        assert_eq!(s.zoom_target, 1.0);
        // a drag moves a zoomed map and lets go of the sound you're on
        s.zoom_target = 8.0;
        for _ in 0..40 {
            s.ease_view();
        }
        let before = s.pan;
        s.touch(touch::MAP_DOWN, (200 * 2048 + 100) as f32);
        s.touch(touch::MAP_MOVE, (150 * 2048 + 100) as f32);
        s.touch(touch::MAP_UP, 0.0);
        assert!(s.pan.0 >= before.0 - 1e-6 && !s.follow, "dragging left moves the view right");
    }

    #[test]
    fn the_panel_shows_each_state() {
        // nothing heard and nothing to hear: the empty state; listening with nothing yet: the first-listen state
        let mut s = Sorter::new(Sound::detached(), PathBuf::from("/nonexistent"), None);
        assert_eq!(s.build_extra().state, 1);
        s.s.busy.store(true, Ordering::Relaxed);
        s.s.total.store(40, Ordering::Relaxed);
        s.s.done.store(10, Ordering::Relaxed);
        let x = s.build_extra();
        assert_eq!(x.state, 2);
        assert!((x.progress - 0.25).abs() < 1e-3);
        // with sounds: the three views each fill their part of it
        let mut s = small(&[(0.1, 0.1, 0), (0.5, 0.5, 1), (0.9, 0.9, 2), (0.2, 0.8, 3)]);
        s.cur = 0;
        s.neighbours = vec![1, 2, 3];
        let x = s.build_extra();
        assert_eq!(x.state, 0);
        assert!(x.map.is_some() && x.card.has && x.chips.len() == 5 && x.pads.len() == 16 && x.pads.iter().filter(|p| p.on).count() == 3);
        assert_eq!(x.names.iter().filter(|n| n.shown).count(), 4, "each island has its name");
        s.view = 1;
        let x = s.build_extra();
        assert_eq!(x.rows.len(), 4);
        s.set_view(2);
        let x = s.build_extra();
        assert_eq!(x.cells.len(), 16);
        assert!(x.cells.iter().filter(|c| c.filled).count() >= 3 && x.cells.iter().any(|c| !c.filled), "the kinds it has are filled, the rest say so");
        s.menu = true;
        assert_eq!(s.build_extra().menu_rows.len(), MENU_ROWS);
    }

    #[test]
    fn the_library_scan_takes_more_than_the_old_5000() {
        assert!(MAX_FILES >= 20_000);
        assert_eq!(thousands(10402), "10,402");
        assert_eq!(thousands(12), "12");
    }
}
