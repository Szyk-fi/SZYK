//! Whole-track analysis for the decks, run on a loader thread when a track
//! loads (it allocates; it never runs on the audio callback): a constant-
//! tempo beat grid with a downbeat guess, a key estimate, and a three-band
//! energy envelope that the deck screen draws as a frequency-coloured
//! waveform.
//!
//! Limits, stated rather than hidden: one tempo per track (no tempo maps
//! for live drummers), 4/4 assumed for the downbeat, and the key comes from
//! the scale-template heuristic in `analysis::key`, not a trained model.
mod tempo;

use crate::analysis::key::{self, Key};
use crate::spectrum::{Spectrum, Window};
use rove_sdk::media::Track;

/// Analysis step in track frames: about 11.6 ms at 44.1 kHz, fine enough
/// that the zoomed waveform at 8 s across shows each hi-hat.
pub const HOP: usize = 512;
const WINDOW: usize = 1024;
const CHROMA_SIZE: usize = 8192;
/// Band edges for the coloured waveform, the same split DJ mixers' EQs use.
const LOW_HZ: f64 = 250.0;
const HIGH_HZ: f64 = 4000.0;
/// Kick-drum band, which carries the downbeat.
const KICK_HZ: f64 = 150.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Grid {
    pub bpm: f64,
    /// Seconds of the first downbeat (bar line) at or after the start.
    pub anchor: f64,
    /// How strongly the onsets fold onto the grid, 0..1.
    pub confidence: f64,
}

impl Grid {
    pub fn period(&self) -> f64 {
        60.0 / self.bpm
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Analysis {
    pub grid: Option<Grid>,
    pub key: Option<Key>,
    /// Seconds per entry of `bands`.
    pub hop_seconds: f64,
    /// Low, mid and high energy per hop, 0..1 on one shared scale (98th
    /// percentile of the loudest band) after a tilt that lifts the highs.
    pub bands: [Vec<f32>; 3],
}

fn mono(track: &Track, start: usize, out: &mut [f32]) {
    for (i, s) in out.iter_mut().enumerate() {
        let [l, r] = track.frame((start + i) as isize);
        *s = 0.5 * (l + r);
    }
}

fn bin_of(hz: f64, size: usize, rate: u32) -> usize {
    (hz * size as f64 / f64::from(rate)).round() as usize
}

/// Music's energy falls with frequency, so mids and highs are lifted
/// (x2, x4) before all three share one scale: a band that is absent stays
/// absent, and quiet hats still show beside a loud kick.
const TILT: [f32; 3] = [1.0, 2.0, 4.0];

fn normalize(bands: &mut [Vec<f32>; 3]) {
    for (band, tilt) in bands.iter_mut().zip(TILT) {
        for v in band.iter_mut() {
            *v *= tilt;
        }
    }
    let mut loudest: Vec<f32> = (0..bands[0].len())
        .map(|i| bands[0][i].max(bands[1][i]).max(bands[2][i]))
        .collect();
    loudest.sort_by(f32::total_cmp);
    let top = loudest
        .get(loudest.len() * 98 / 100)
        .copied()
        .unwrap_or(0.0);
    if top > 1e-9 {
        for v in bands.iter_mut().flatten() {
            *v = (*v / top).min(1.0);
        }
    }
}

/// Key from a chromagram summed over the whole track.
fn key_of(track: &Track) -> Option<Key> {
    let mut spectrum = Spectrum::new(CHROMA_SIZE, Window::Hann)?;
    let rate = track.rate();
    let lo = bin_of(55.0, CHROMA_SIZE, rate).max(1);
    let hi = bin_of(2000.0, CHROMA_SIZE, rate);
    let classes: Vec<usize> = (0..=hi)
        .map(|b| {
            let hz = b as f64 * f64::from(rate) / CHROMA_SIZE as f64;
            let semis = (12.0 * (hz.max(1.0) / 440.0).log2()).round() as i64;
            // A = 9 when C = 0.
            (semis + 9).rem_euclid(12) as usize
        })
        .collect();
    let mut chroma = [0.0f64; 12];
    let mut block = vec![0.0f32; CHROMA_SIZE];
    let mut start = 0;
    while start + CHROMA_SIZE <= track.len() {
        mono(track, start, &mut block);
        let mags = spectrum.analyze(&block)?;
        for b in lo..=hi.min(mags.len() - 1) {
            chroma[classes[b]] += mags[b] * mags[b];
        }
        start += CHROMA_SIZE;
    }
    key::estimate(&chroma)
}

pub fn analyze(track: &Track) -> Option<Analysis> {
    let rate = track.rate();
    let mut spectrum = Spectrum::new(WINDOW, Window::Hann)?;
    let bins = WINDOW / 2 + 1;
    let low = bin_of(LOW_HZ, WINDOW, rate).min(bins);
    let high = bin_of(HIGH_HZ, WINDOW, rate).min(bins);
    let kick = bin_of(KICK_HZ, WINDOW, rate).clamp(1, bins);
    let hops = track.len().saturating_sub(WINDOW) / HOP;
    let mut bands = [
        Vec::with_capacity(hops),
        Vec::with_capacity(hops),
        Vec::with_capacity(hops),
    ];
    let mut flux = Vec::with_capacity(hops);
    let mut kick_flux = Vec::with_capacity(hops);
    let mut previous = vec![0.0f64; bins];
    let mut previous_linear = vec![0.0f64; bins];
    let mut block = vec![0.0f32; WINDOW];
    for h in 0..hops {
        mono(track, h * HOP, &mut block);
        let mags = spectrum.analyze(&block)?;
        let energy = |range: core::ops::Range<usize>| {
            mags[range].iter().map(|m| m * m).sum::<f64>().sqrt() as f32
        };
        bands[0].push(energy(0..low));
        bands[1].push(energy(low..high));
        bands[2].push(energy(high..bins));
        // Log-compressed spectral flux finds every hit, quiet hats too, for
        // the tempo. The kick band's rise stays linear, so the loudest low
        // hit counts most when placing the grid.
        let (mut all, mut lows) = (0.0, 0.0);
        for (b, ((&m, p), q)) in mags
            .iter()
            .zip(previous.iter_mut())
            .zip(previous_linear.iter_mut())
            .enumerate()
        {
            let now = (1.0 + 100.0 * m).ln();
            all += (now - *p).max(0.0);
            if b < kick {
                lows += (m - *q).max(0.0);
            }
            *p = now;
            *q = m;
        }
        flux.push(if h == 0 { 0.0 } else { all });
        // A kick hits low and broadband at once; an off-beat bass note is
        // low only, a hat broadband only. The product favours the kick.
        kick_flux.push(if h == 0 { 0.0 } else { lows * all });
    }
    normalize(&mut bands);
    let hop_seconds = HOP as f64 / f64::from(rate);
    // Flux at hop h compares windows h-1 and h, so a hit lands about half
    // a window past the hop start.
    let offset = (WINDOW / 2) as f64 / f64::from(rate);
    let grid = tempo::grid(&flux, &kick_flux, hop_seconds, offset).map(|g| {
        let mut g = attack(track, g);
        // The attack step can move the grid half a beat, so choose the
        // bar line again from the corrected beats.
        g.anchor = tempo::downbeat(&kick_flux, hop_seconds, offset, g.anchor, g.period());
        g
    });
    Some(Analysis {
        grid,
        key: key_of(track),
        hop_seconds,
        bands,
    })
}

/// Near each line of a grid starting at `anchor`: (the steepest jump in
/// the waveform's 1 ms peak level, how far from the line it starts).
fn attacks(track: &Track, anchor: f64, period: f64) -> Vec<(f32, f64)> {
    let rate = f64::from(track.rate());
    let block = ((rate / 1000.0) as isize).max(1);
    let (before, after) = (60isize, 40isize);
    let mut out = Vec::new();
    let mut levels = Vec::new();
    let mut t = anchor;
    while out.len() < 256 && ((t * rate) as usize) < track.len() {
        let centre = (t * rate) as isize;
        levels.clear();
        levels.extend((-before..after).map(|k| {
            let start = centre + k * block;
            (start..start + block)
                .map(|i| {
                    let [l, r] = track.frame(i);
                    (0.5 * (l + r)).abs()
                })
                .fold(0.0f32, f32::max)
        }));
        // The rise over 3 ms into each block.
        let (i, jump) = (3..levels.len())
            .map(|i| {
                (
                    i,
                    levels[i] - levels[i - 3..i].iter().copied().fold(0.0, f32::max),
                )
            })
            .fold((0, 0.0f32), |b, c| if c.1 > b.1 { c } else { b });
        // The jump shows in block i; the attack starts a block before.
        out.push((jump, ((i as isize - before - 1) * block) as f64 / rate));
        t += period;
    }
    out
}

fn median(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values.get(values.len() / 2).copied().unwrap_or(0.0)
}

/// Spectral frames blur a hit over a window, and a loud off-beat bass or
/// hat can draw the grid half a beat off. Kicks are the biggest jumps in
/// the waveform: keep whichever of the grid and its off-beat has the
/// bigger typical jump, then move it to where those attacks start.
fn attack(track: &Track, mut grid: Grid) -> Grid {
    let period = grid.period();
    let on = attacks(track, grid.anchor, period);
    let off = attacks(track, grid.anchor + period / 2.0, period);
    let size = |a: &[(f32, f64)]| median(a.iter().map(|x| f64::from(x.0)).collect());
    let (chosen, base) = if size(&off) > size(&on) {
        (off, grid.anchor + period / 2.0)
    } else {
        (on, grid.anchor)
    };
    let starts: Vec<f64> = chosen.iter().filter(|x| x.0 > 0.02).map(|x| x.1).collect();
    if starts.len() >= 8 {
        grid.anchor = (base + median(starts)).rem_euclid(4.0 * period);
    }
    grid
}

/// Camelot wheel name (8A = A minor), what DJs read for harmonic mixing.
pub fn camelot(key: &Key) -> String {
    // Position of each tonic (C = 0) on the wheel: major keys B, minor A.
    const MAJOR: [u8; 12] = [8, 3, 10, 5, 12, 7, 2, 9, 4, 11, 6, 1];
    const MINOR: [u8; 12] = [5, 12, 7, 2, 9, 4, 11, 6, 1, 8, 3, 10];
    let t = usize::from(key.tonic % 12);
    match key.mode {
        key::Mode::Major => format!("{}B", MAJOR[t]),
        key::Mode::Minor => format!("{}A", MINOR[t]),
    }
}
