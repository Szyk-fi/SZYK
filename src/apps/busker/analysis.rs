//! Listening to the guitar: a short-time Fourier transform of the input, and from it
//!
//! * a **chromagram** (how much of each of the twelve pitch classes is sounding) and a **chord** found by template
//!   matching it against the 48 major, minor, dominant-seventh and minor-seventh chords, with hysteresis so a held
//!   chord does not flicker between readings;
//! * the spectrum's **persistent narrow peaks**, which is what the feedback hunter in `safe.rs` looks for.
//!
//! The window is 8192 samples (171 ms at 48 kHz, 5.9 Hz between bins) and a new reading comes every 2048 samples
//! (43 ms). That window is the price of telling neighbouring low notes apart, and it is most of Shadow's latency: a
//! new chord is read about 0.1 to 0.2 s after it is struck, then has to win three readings in a row (another 0.13 s).
//! Limits, plainly: two or three notes are often all a strummed voicing gives clearly, so a power chord (root and
//! fifth) reads as major, a chord with its third missing or buried is a guess, inversions report the chord and not
//! the bass note, and anything beyond the four qualities (sus, add9, diminished) lands on the nearest of them.
//!
//! Runs on the audio thread with everything allocated up front (the FFT plan and its scratch included).

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use std::sync::Arc;

pub const WIN: usize = 8192;
pub const HOP: usize = 2048;
/// Chord qualities: the intervals above the root.
pub const QUALITIES: [&[usize]; 4] = [&[0, 4, 7], &[0, 3, 7], &[0, 4, 7, 10], &[0, 3, 7, 10]];
/// Readings in a row a new chord must win before it is taken.
pub const HOLD: u32 = 3;
/// How far (cosine similarity) a new chord must beat the one held.
pub const MARGIN: f32 = 0.03;
/// Below this best match there is no chord.
pub const MIN_SCORE: f32 = 0.62;
/// How far the best chord must stand above the average of all 48. A flat chroma (noise, a hum's many partials, a
/// cymbal through the mic) matches every template about equally well, often above `MIN_SCORE`; a real chord does
/// not. In the tests strummed chords stand 0.49 to 0.60 above the mean and white noise at most 0.17; the figure is set
/// between them from those synthetic strums, not from recordings of a guitar.
pub const MIN_CONTRAST: f32 = 0.3;
/// Below this (mean magnitude across the guitar's range, relative) the input is too quiet to read.
const MIN_ENERGY: f32 = 5.0e-5;

pub struct Analyzer {
    fft: Arc<dyn Fft<f32>>,
    ring: Vec<f32>,
    w: usize,
    fill: usize,
    since: usize,
    buf: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    window: Vec<f32>,
    /// |X(k)| of the newest reading, bins 0..WIN/2.
    pub mag: Vec<f32>,
    /// Pitch class (0 = C) of each bin used for chroma, 255 for a bin outside the range.
    pc_of: Vec<u8>,
    pc_w: Vec<f32>,
    rate: f32,
    pub chroma: [f32; 12],
    pub chord: i32,
    pub score: f32,
    /// The best chord's score less the mean score of all 48, at the newest reading.
    pub contrast: f32,
    pub candidate: i32,
    run: u32,
    /// Readings made (one per hop).
    pub readings: u64,
}

impl Analyzer {
    /// Built on the interface thread: the FFT is planned and every buffer sized here.
    pub fn new() -> Analyzer {
        let fft = FftPlanner::<f32>::new().plan_fft_forward(WIN);
        let scratch = vec![Complex::new(0.0, 0.0); fft.get_inplace_scratch_len()];
        let window = (0..WIN).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / WIN as f32).cos()).collect();
        let mut a = Analyzer {
            fft,
            ring: vec![0.0; WIN],
            w: 0,
            fill: 0,
            since: 0,
            buf: vec![Complex::new(0.0, 0.0); WIN],
            scratch,
            window,
            mag: vec![0.0; WIN / 2],
            pc_of: vec![255; WIN / 2],
            pc_w: vec![0.0; WIN / 2],
            rate: 0.0,
            chroma: [0.0; 12],
            chord: -1,
            score: 0.0,
            contrast: 0.0,
            candidate: -1,
            run: 0,
            readings: 0,
        };
        a.set_rate(48_000.0);
        a
    }

    /// The bin-to-pitch-class map for a sample rate. No allocation (the tables keep their size).
    fn set_rate(&mut self, sr: f32) {
        if (sr - self.rate).abs() < 0.5 {
            return;
        }
        self.rate = sr;
        let df = sr / WIN as f32;
        for k in 0..WIN / 2 {
            let f = k as f32 * df;
            // 110 Hz to 2.5 kHz: below that two semitones share a bin, above it the guitar's partials thin out
            // and pick and string noise take over.
            if !(110.0..=2500.0).contains(&f) {
                self.pc_of[k] = 255;
                self.pc_w[k] = 0.0;
                continue;
            }
            let midi = 69.0 + 12.0 * (f / 440.0).log2();
            let near = midi.round();
            // a bin weighs most when it sits on a semitone and nothing when it sits half way between two
            let off = (midi - near).abs();
            self.pc_of[k] = (near as i32).rem_euclid(12) as u8;
            self.pc_w[k] = (1.0 - 2.0 * off).max(0.0);
        }
    }

    /// One input sample. Returns true when a new reading was made (every `HOP` samples).
    #[inline]
    pub fn push(&mut self, x: f32, sr: f32) -> bool {
        self.ring[self.w] = if x.is_finite() { x } else { 0.0 };
        self.w = (self.w + 1) % WIN;
        self.fill = (self.fill + 1).min(WIN);
        self.since += 1;
        if self.since >= HOP && self.fill >= WIN {
            self.since = 0;
            self.set_rate(sr);
            self.read();
            return true;
        }
        false
    }

    fn read(&mut self) {
        for i in 0..WIN {
            let x = self.ring[(self.w + i) % WIN];
            self.buf[i] = Complex::new(x * self.window[i], 0.0);
        }
        self.fft.process_with_scratch(&mut self.buf, &mut self.scratch);
        // magnitudes scaled so a full-scale sine reads about 1
        let norm = 4.0 / WIN as f32;
        for k in 0..WIN / 2 {
            self.mag[k] = self.buf[k].norm() * norm;
        }
        self.readings += 1;
        self.chroma_and_chord();
    }

    fn chroma_and_chord(&mut self) {
        let mut c = [0.0f32; 12];
        let mut energy = 0.0;
        let mut n = 0.0;
        for k in 1..WIN / 2 - 1 {
            let pc = self.pc_of[k];
            if pc == 255 {
                continue;
            }
            let m = self.mag[k];
            energy += m;
            n += 1.0;
            // only local peaks count: the window's skirts would otherwise smear every note into its neighbours
            if m >= self.mag[k - 1] && m >= self.mag[k + 1] {
                // square-root compression so the loudest partial does not drown the rest of the chord
                c[pc as usize] += self.pc_w[k] * m.sqrt();
            }
        }
        let quiet = n == 0.0 || energy / n < MIN_ENERGY;
        let top = c.iter().cloned().fold(0.0f32, f32::max);
        for i in 0..12 {
            let v = if quiet || top <= 0.0 { 0.0 } else { c[i] / top };
            // a short memory across readings: a strum's decay does not reset the picture
            self.chroma[i] = 0.5 * self.chroma[i] + 0.5 * v;
        }
        if quiet {
            // silence: the chord is kept (the band may still be finishing the bar), the contest is not
            self.run = 0;
            self.candidate = -1;
            return;
        }
        let (best, best_s) = best_chord(&self.chroma);
        let held = if self.chord >= 0 { template_score(&self.chroma, self.chord) } else { 0.0 };
        let mean = (0..48).map(|c| template_score(&self.chroma, c)).sum::<f32>() / 48.0;
        self.contrast = best_s - mean;
        if best_s < MIN_SCORE || self.contrast < MIN_CONTRAST {
            self.run = 0;
            self.candidate = -1;
            self.score = held;
            return;
        }
        if best == self.chord {
            self.run = 0;
            self.candidate = -1;
            self.score = best_s;
            return;
        }
        if best == self.candidate {
            self.run += 1;
        } else {
            self.candidate = best;
            self.run = 1;
        }
        if self.run >= HOLD && best_s > held + MARGIN {
            self.chord = best;
            self.score = best_s;
            self.run = 0;
            self.candidate = -1;
        } else {
            self.score = held;
        }
    }

    /// Forgets the chord (a new song).
    pub fn forget(&mut self) {
        self.chord = -1;
        self.candidate = -1;
        self.run = 0;
        self.score = 0.0;
    }

    pub fn bin_hz(&self, k: f32) -> f32 {
        k * self.rate / WIN as f32
    }
}

/// How strongly each harmonic of a plucked string shows up, relative to the one below it. A note's chroma profile is
/// its first six harmonics at these weights (Gomez's harmonic templates, 2006): the octaves land on the root, the
/// third harmonic on the fifth, the fifth harmonic on the major third. So a minor chord's template already expects
/// the faint major third its root's fifth harmonic brings, and does not mistake it for a major chord.
const HARM_DECAY: f32 = 0.6;
const HARM_PC: [usize; 6] = [0, 0, 7, 0, 4, 7];

/// The template of chord `c` (`root * 4 + quality`): the sum of its notes' harmonic profiles, the root a little
/// heavier (a strum's bass note is usually the root).
pub fn template(c: i32) -> [f32; 12] {
    let mut t = [0.0f32; 12];
    if c < 0 {
        return t;
    }
    let root = (c / 4) as usize % 12;
    for (j, iv) in QUALITIES[(c % 4) as usize].iter().enumerate() {
        let w = if j == 0 { 1.15 } else { 1.0 };
        let mut a = 1.0;
        for hpc in HARM_PC {
            t[(root + iv + hpc) % 12] += w * a;
            a *= HARM_DECAY;
        }
    }
    t
}

/// Cosine similarity of a chroma vector and chord `c`.
pub fn template_score(chroma: &[f32; 12], c: i32) -> f32 {
    if c < 0 {
        return 0.0;
    }
    let t = template(c);
    let dot: f32 = (0..12).map(|i| chroma[i] * t[i]).sum();
    let na = chroma.iter().map(|x| x * x).sum::<f32>().sqrt();
    let nb = t.iter().map(|x| x * x).sum::<f32>().sqrt();
    if na <= 1e-9 {
        0.0
    } else {
        dot / (na * nb)
    }
}

/// The best of the 48 chords and its score.
pub fn best_chord(chroma: &[f32; 12]) -> (i32, f32) {
    let mut best = (-1, 0.0f32);
    for c in 0..48 {
        let s = template_score(chroma, c);
        if s > best.1 + 1e-6 {
            best = (c, s);
        }
    }
    best
}
