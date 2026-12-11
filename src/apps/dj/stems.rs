//! Stem separation for the DJ: split a stereo track into DRUMS, BASS, VOCALS
//! and OTHER that always sum back to the original (the stems are masks of the
//! one spectrogram, not four independent guesses, so soloing and muting
//! everything again is bit-for-bit the track, up to float rounding).
//!
//! This file is the *signal-processing* separator, and it is honest about
//! what that is. It is not a neural network and will not match a trained model
//! such as HTDemucs on a dense mix:
//!   * DRUMS are the percussive part, found by median filtering across
//!     frequency versus across time (harmonic/percussive separation,
//!     Fitzgerald, "Harmonic/Percussive Separation using Median Filtering",
//!     DAFx 2010).
//!   * BASS is the harmonic part below a soft ~120-240 Hz crossover, so a kick
//!     (percussive) stays in the drums and a sustained bass line goes here.
//!   * VOCALS are the harmonic mid-band that sits in the centre of the stereo
//!     image (left/right coherent and level-balanced): lead vocal, but also any
//!     centre-panned lead instrument. This is why a neural model is the better
//!     answer; the `Separator` trait is where it plugs in (see `NeuralSeparator`).
//!   * OTHER is everything else.
//!
//! Everything is offline: it runs on a worker thread when a track is prepared,
//! never in the audio callback. Long tracks are done in overlapping blocks
//! with complementary cross-fades, which keeps memory bounded and the sum exact.
use rustfft::{num_complex::Complex, FftPlanner};

pub const NAMES: [&str; 4] = ["DRUMS", "BASS", "VOCALS", "OTHER"];
pub const DRUMS: usize = 0;
pub const BASS: usize = 1;
pub const VOCALS: usize = 2;
pub const OTHER: usize = 3;

const N: usize = 2048;
const HOP: usize = N / 4;
const BINS: usize = N / 2 + 1;
/// Median window lengths (frames along time for harmonic, bins along frequency for percussive).
const TIME_MED: usize = 17;
const FREQ_MED: usize = 17;
const WIN: usize = if TIME_MED > FREQ_MED { TIME_MED } else { FREQ_MED };

pub type Frame = [f32; 2];

pub struct Stems {
    pub rate: f32,
    pub parts: [Vec<Frame>; 4],
}

/// Anything that can split a track. The DSP one is always available; a trained
/// model is a second implementation that is used when its weights are installed.
pub trait Separator {
    fn name(&self) -> &'static str;
    fn separate(&self, samples: &[Frame], rate: f32) -> Result<Stems, String>;
}

pub struct DspSeparator;
impl Separator for DspSeparator {
    fn name(&self) -> &'static str {
        "DSP (harmonic/percussive + stereo centre)"
    }
    fn separate(&self, samples: &[Frame], rate: f32) -> Result<Stems, String> {
        Ok(separate_blocks(samples, rate))
    }
}

/// Where a neural model would be loaded from. There is deliberately no fake
/// here: until a model runtime and weights are installed this reports that, and
/// `best_separator` falls back to `DspSeparator`.
pub struct NeuralSeparator;
impl NeuralSeparator {
    pub fn model_path() -> std::path::PathBuf {
        std::env::var_os("ROVE_STEM_MODEL").map(Into::into).unwrap_or_else(|| crate::util::saves_dir().join("models").join("htdemucs.onnx"))
    }
}
impl Separator for NeuralSeparator {
    fn name(&self) -> &'static str {
        "neural (HTDemucs)"
    }
    fn separate(&self, _samples: &[Frame], _rate: f32) -> Result<Stems, String> {
        let p = Self::model_path();
        if !p.exists() {
            return Err(format!("stem model not installed ({})", p.display()));
        }
        Err("neural stem runtime is not built into this binary".into())
    }
}

pub fn best_separator() -> Box<dyn Separator> {
    if NeuralSeparator.separate(&[], 44100.0).is_ok() {
        Box::new(NeuralSeparator)
    } else {
        Box::new(DspSeparator)
    }
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn median_of(buf: &mut [f32]) -> f32 {
    let mid = buf.len() / 2;
    let (_, m, _) = buf.select_nth_unstable_by(mid, |a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    *m
}

fn hann() -> Vec<f32> {
    (0..N).map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos()).collect()
}

/// Separate one block (no cross-fading). Output has exactly `samples.len()` frames.
pub fn separate_block(samples: &[Frame], rate: f32) -> [Vec<Frame>; 4] {
    let len = samples.len();
    let mut out: [Vec<Frame>; 4] = std::array::from_fn(|_| vec![[0.0; 2]; len]);
    if len == 0 {
        return out;
    }
    let win = hann();
    // Hann analysis and synthesis at 75% overlap sum to 1.5.
    let norm = 1.0 / 1.5;
    let frames = (len + N).div_ceil(HOP) + 1;
    let mut planner = FftPlanner::<f32>::new();
    let fwd = planner.plan_fft_forward(N);
    let inv = planner.plan_fft_inverse(N);

    // Spectrum of both channels, frame-major. The first frame starts N-HOP before sample 0.
    let origin = -((N - HOP) as isize);
    let mut spec = [vec![Complex::new(0.0f32, 0.0); frames * BINS], vec![Complex::new(0.0f32, 0.0); frames * BINS]];
    let mut buf = vec![Complex::new(0.0f32, 0.0); N];
    for ch in 0..2 {
        for t in 0..frames {
            let start = origin + (t * HOP) as isize;
            for i in 0..N {
                let idx = start + i as isize;
                let s = if idx >= 0 && (idx as usize) < len { samples[idx as usize][ch] } else { 0.0 };
                buf[i] = Complex::new(s * win[i], 0.0);
            }
            fwd.process(&mut buf);
            spec[ch][t * BINS..(t + 1) * BINS].copy_from_slice(&buf[..BINS]);
        }
    }

    // Combined L/R power drives the harmonic/percussive split. A mid-only magnitude would be blind to
    // out-of-phase (wide) material and hand it to the wrong stem.
    let mag: Vec<f32> = (0..frames * BINS).map(|i| ((spec[0][i].norm_sqr() + spec[1][i].norm_sqr()) * 0.5).sqrt()).collect();
    let mut harm = vec![0.0f32; frames * BINS];
    let mut perc = vec![0.0f32; frames * BINS];
    let mut window = [0.0f32; WIN];
    for f in 0..BINS {
        for t in 0..frames {
            let mut n = 0;
            let lo = t.saturating_sub(TIME_MED / 2);
            let hi = (t + TIME_MED / 2 + 1).min(frames);
            for tt in lo..hi {
                window[n] = mag[tt * BINS + f];
                n += 1;
            }
            harm[t * BINS + f] = median_of(&mut window[..n]);
        }
    }
    for t in 0..frames {
        let row = &mag[t * BINS..(t + 1) * BINS];
        for f in 0..BINS {
            let lo = f.saturating_sub(FREQ_MED / 2);
            let hi = (f + FREQ_MED / 2 + 1).min(BINS);
            let n = hi - lo;
            window[..n].copy_from_slice(&row[lo..hi]);
            perc[t * BINS + f] = median_of(&mut window[..n]);
        }
    }

    // Masks. They sum to one in every bin, which is what keeps the stems summing to the input.
    let hz = |f: usize| f as f32 * rate / N as f32;
    let mut masks: [Vec<f32>; 4] = std::array::from_fn(|_| vec![0.0f32; frames * BINS]);
    for t in 0..frames {
        for f in 0..BINS {
            let i = t * BINS + f;
            let (h2, p2) = (harm[i] * harm[i], perc[i] * perc[i]);
            let h = if h2 + p2 > 1e-20 { h2 / (h2 + p2) } else { 0.5 };
            let p = 1.0 - h;
            let low = 1.0 - smoothstep(120.0, 240.0, hz(f));
            let band = smoothstep(150.0, 250.0, hz(f)) * (1.0 - smoothstep(6000.0, 10000.0, hz(f)));
            let (l, r) = (spec[0][i], spec[1][i]);
            let (el, er) = (l.norm_sqr(), r.norm_sqr());
            // Centre-ness: left/right in phase and similar in level.
            let coherence = if el + er > 1e-20 { ((l * r.conj()).re * 2.0 / (el + er)).clamp(0.0, 1.0) } else { 0.0 };
            let balance = if el.max(er) > 1e-20 { el.min(er).sqrt() / el.max(er).sqrt() } else { 0.0 };
            let centre = coherence * coherence * balance;
            let rest = h * (1.0 - low);
            let vox = rest * centre * band;
            masks[DRUMS][i] = p;
            masks[BASS][i] = h * low;
            masks[VOCALS][i] = vox;
            masks[OTHER][i] = rest - vox;
        }
    }

    // Resynthesise each stem from the masked spectra.
    for s in 0..4 {
        for ch in 0..2 {
            for t in 0..frames {
                let start = origin + (t * HOP) as isize;
                let m = &masks[s][t * BINS..(t + 1) * BINS];
                let sp = &spec[ch][t * BINS..(t + 1) * BINS];
                for f in 0..BINS {
                    buf[f] = sp[f] * m[f];
                }
                for f in 1..N / 2 {
                    buf[N - f] = buf[f].conj();
                }
                inv.process(&mut buf);
                for i in 0..N {
                    let idx = start + i as isize;
                    if idx >= 0 && (idx as usize) < len {
                        out[s][idx as usize][ch] += buf[i].re / N as f32 * win[i] * norm;
                    }
                }
            }
        }
    }
    out
}

/// Whole-track separation in overlapping blocks (bounded memory), exact-sum cross-fades.
pub fn separate_blocks(samples: &[Frame], rate: f32) -> Stems {
    let block = (rate * 20.0) as usize;
    let overlap = (rate * 1.0) as usize;
    let mut parts: [Vec<Frame>; 4] = std::array::from_fn(|_| vec![[0.0; 2]; samples.len()]);
    if samples.len() <= block {
        return Stems { rate, parts: separate_block(samples, rate) };
    }
    let step = block - overlap;
    let mut start = 0;
    while start < samples.len() {
        let end = (start + block).min(samples.len());
        let first = start == 0;
        let last = end == samples.len();
        let piece = separate_block(&samples[start..end], rate);
        for s in 0..4 {
            for (i, fr) in piece[s].iter().enumerate() {
                let up = if first || i >= overlap { 1.0 } else { i as f32 / overlap as f32 };
                let down = if last || end - start - i > overlap { 1.0 } else { (end - start - i) as f32 / overlap as f32 };
                let w = up * down;
                parts[s][start + i][0] += fr[0] * w;
                parts[s][start + i][1] += fr[1] * w;
            }
        }
        if last {
            break;
        }
        start += step;
    }
    Stems { rate, parts }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 22050.0;

    fn energy(v: &[Frame]) -> f32 {
        v.iter().map(|f| f[0] * f[0] + f[1] * f[1]).sum::<f32>()
    }

    /// A mix with known parts: kick-ish clicks (drums), 55 Hz sustained bass (centre),
    /// a 440 Hz harmonic voice (centre), and a 660 Hz pad that is opposite on the two sides.
    fn mix(seconds: f32) -> (Vec<Frame>, [Vec<Frame>; 4]) {
        let n = (SR * seconds) as usize;
        let mut parts: [Vec<Frame>; 4] = std::array::from_fn(|_| vec![[0.0; 2]; n]);
        for i in 0..n {
            let t = i as f32 / SR;
            let beat = (t * 4.0).fract();
            let click = if beat < 0.01 { (1.0 - beat / 0.01) * (rand_noise(i) * 0.9) } else { 0.0 };
            parts[DRUMS][i] = [click, click];
            let b = (std::f32::consts::TAU * 55.0 * t).sin() * 0.4;
            parts[BASS][i] = [b, b];
            let v = ((std::f32::consts::TAU * 440.0 * t).sin() + 0.5 * (std::f32::consts::TAU * 880.0 * t).sin()) * 0.25;
            parts[VOCALS][i] = [v, v];
            let p = (std::f32::consts::TAU * 660.0 * t).sin() * 0.2;
            parts[OTHER][i] = [p, -p];
        }
        let sum: Vec<Frame> = (0..n).map(|i| [0, 1].map(|c| (0..4).map(|s| parts[s][i][c]).sum::<f32>())).map(|a| [a[0], a[1]]).collect();
        (sum, parts)
    }

    fn rand_noise(i: usize) -> f32 {
        let mut x = (i as u32).wrapping_mul(2654435761).wrapping_add(0x9E3779B9);
        x ^= x >> 15;
        x = x.wrapping_mul(2246822519);
        x ^= x >> 13;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }

    #[test]
    fn stems_sum_back_to_the_original() {
        let (sum, _) = mix(3.0);
        let stems = separate_blocks(&sum, SR);
        let mut worst = 0.0f32;
        for i in 0..sum.len() {
            for c in 0..2 {
                let rec: f32 = (0..4).map(|s| stems.parts[s][i][c]).sum();
                worst = worst.max((rec - sum[i][c]).abs());
            }
        }
        assert!(worst < 2e-3, "reconstruction error {worst}");
    }

    #[test]
    fn each_part_lands_mostly_in_its_own_stem() {
        let (sum, truth) = mix(4.0);
        let stems = separate_blocks(&sum, SR);
        // Skip the first and last half second (STFT edges).
        let a = (SR * 0.5) as usize;
        let b = sum.len() - a;
        let share = |stem: usize, part: usize| -> f32 {
            // How much of `part`'s energy shows up in `stem`, as a share of that stem's energy from all parts.
            let mine = |s: usize| -> f32 {
                // Correlate stem s with the true part: energy of projection.
                let (mut dot, mut norm) = (0.0f32, 0.0f32);
                for i in a..b {
                    for c in 0..2 {
                        dot += stems.parts[s][i][c] * truth[part][i][c];
                        norm += truth[part][i][c] * truth[part][i][c];
                    }
                }
                (dot / norm.max(1e-9)).clamp(0.0, 1.5)
            };
            mine(stem)
        };
        // The bass line must be mostly in BASS, the drums mostly in DRUMS.
        assert!(share(BASS, BASS) > 0.7, "bass in BASS {}", share(BASS, BASS));
        assert!(share(DRUMS, DRUMS) > 0.5, "drums in DRUMS {}", share(DRUMS, DRUMS));
        assert!(share(BASS, DRUMS) < 0.35, "drums leaking into BASS {}", share(BASS, DRUMS));
        // The centred voice goes to VOCALS; the wide pad goes to OTHER, not VOCALS.
        assert!(share(VOCALS, VOCALS) > 0.6, "voice in VOCALS {}", share(VOCALS, VOCALS));
        assert!(share(OTHER, OTHER) > 0.6, "pad in OTHER {}", share(OTHER, OTHER));
        assert!(share(VOCALS, OTHER) < 0.25, "wide pad leaking into VOCALS {}", share(VOCALS, OTHER));
        assert!(energy(&stems.parts[VOCALS][a..b]) > 0.0);
    }

    #[test]
    fn long_tracks_in_blocks_still_sum_exactly() {
        // Force several blocks by using a low rate so 20 s blocks are short.
        let rate = 2000.0;
        let n = (rate * 70.0) as usize;
        let sig: Vec<Frame> = (0..n).map(|i| [((i as f32) * 0.05).sin() * 0.3 + rand_noise(i) * 0.02, ((i as f32) * 0.05).sin() * 0.3]).collect();
        let stems = separate_blocks(&sig, rate);
        let mut worst = 0.0f32;
        for i in 0..n {
            for c in 0..2 {
                let rec: f32 = (0..4).map(|s| stems.parts[s][i][c]).sum();
                worst = worst.max((rec - sig[i][c]).abs());
            }
        }
        assert!(worst < 3e-3, "block cross-fade broke the sum: {worst}");
    }

    #[test]
    fn neural_separator_reports_missing_model_and_dsp_is_the_fallback() {
        std::env::set_var("ROVE_STEM_MODEL", "/nonexistent/model.onnx");
        let err = NeuralSeparator.separate(&[], 44100.0).err().unwrap();
        assert!(err.contains("not installed"), "{err}");
        assert_eq!(best_separator().name(), DspSeparator.name());
        std::env::remove_var("ROVE_STEM_MODEL");
    }

    #[test]
    fn empty_input_is_fine() {
        let s = separate_blocks(&[], 44100.0);
        assert!(s.parts.iter().all(|p| p.is_empty()));
    }
}
