//! Scribble's sounds: what goes on the platter and under the pads.
//!
//! Everything built in is made here from sine waves and noise, the same every time (no recordings, nothing from
//! anyone else). A player's own WAV files are read with the reader the other sample apps use (`chop::read_wav`,
//! mono at 48 kHz).
//!
//! A `Sound` is kept at four sizes, each half the one before (a half-band filter, then every second sample), so it
//! can be read at any speed without aliasing: turning the platter faster reads a smaller copy. Reading is a
//! four-point Hermite curve through the samples, in either direction.

use std::f32::consts::{PI, TAU};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

pub const RATE: f32 = 48_000.0;
/// The copies a sound is kept at: full size and three halvings.
pub const LEVELS: usize = 4;
/// The bins of the picture of a sound (one ring of bars).
pub const PEAKS: usize = 120;
/// A player's file is cut to this many seconds (the platter's ring is one sound, not a whole record side).
pub const MAX_SECONDS: f32 = 30.0;
/// What every sound Scribble makes itself is scaled by: half scale, -6 dB. The breaks and the "ah" come out of a tanh
/// at full scale and the kit's hits peak near it, so a one-shot fired over a break went past full scale, hit the
/// engine's clamp and then the Mixer's tanh: that is what made Scribble sound overblown. Trimming them here (and not
/// the whole output) leaves what Scribble hears from another app (REEL, RISER) and the player's own files at their
/// own level.
pub const HEADROOM: f32 = 0.5;

fn trimmed(mut x: Vec<f32>) -> Vec<f32> {
    for v in x.iter_mut() {
        *v *= HEADROOM;
    }
    x
}

pub struct Sound {
    pub name: String,
    pub lv: [Vec<f32>; LEVELS],
    pub peaks: [f32; PEAKS],
    /// Its tempo and length in beats, when it is a loop with a known tempo (0: not known).
    pub bpm: f32,
    pub beats: f32,
}

/// The half-band low pass used to halve a sound: 31 taps, a Blackman window.
fn halve(x: &[f32]) -> Vec<f32> {
    const N: i32 = 15;
    let taps: Vec<f32> = (-N..=N)
        .map(|k| {
            let s = if k == 0 { 0.5 } else { (PI * k as f32 * 0.5).sin() / (PI * k as f32) };
            let w = 0.42 + 0.5 * (PI * k as f32 / (N + 1) as f32).cos() + 0.08 * (2.0 * PI * k as f32 / (N + 1) as f32).cos();
            s * w
        })
        .collect();
    let n = x.len() as i32;
    (0..(n + 1) / 2)
        .map(|j| {
            let mut acc = 0.0;
            for (t, k) in taps.iter().zip(-N..=N) {
                // the sound is a loop: the filter reads round its ends
                acc += t * x[(2 * j + k).rem_euclid(n.max(1)) as usize];
            }
            acc
        })
        .collect()
}

impl Sound {
    pub fn new(name: &str, mut data: Vec<f32>, bpm: f32, beats: f32) -> Sound {
        if data.len() < 64 {
            data.resize(64, 0.0);
        }
        for v in data.iter_mut() {
            if !v.is_finite() {
                *v = 0.0;
            }
        }
        let mut peaks = [0.0f32; PEAKS];
        let n = data.len();
        for (i, v) in data.iter().enumerate() {
            let b = i * PEAKS / n;
            peaks[b] = peaks[b].max(v.abs());
        }
        let top = peaks.iter().fold(1e-6f32, |m, p| m.max(*p));
        for p in peaks.iter_mut() {
            *p /= top;
        }
        let l1 = halve(&data);
        let l2 = halve(&l1);
        let l3 = halve(&l2);
        Sound { name: name.to_uppercase(), lv: [data, l1, l2, l3], peaks, bpm, beats }
    }
    pub fn len(&self) -> usize {
        self.lv[0].len()
    }
    pub fn seconds(&self) -> f32 {
        self.len() as f32 / RATE
    }

    #[inline]
    fn at(d: &[f32], pos: f64) -> f32 {
        let n = d.len() as i64;
        let i = pos.floor() as i64;
        let t = (pos - i as f64) as f32;
        let g = |k: i64| d[(i + k).rem_euclid(n) as usize];
        let (a, b, c, e) = (g(-1), g(0), g(1), g(2));
        let c1 = 0.5 * (c - a);
        let c2 = a - 2.5 * b + 2.0 * c - 0.5 * e;
        let c3 = 0.5 * (e - a) + 1.5 * (b - c);
        ((c3 * t + c2) * t + c1) * t + b
    }

    /// The sound at `pos` (in full-size samples, any number: it loops) while it is being read at `rate` samples a
    /// sample (either sign). Above 1 the smaller copies are mixed in, so nothing over half the read rate is left.
    #[inline]
    pub fn read(&self, pos: f64, rate: f32) -> f32 {
        let lv = rate.abs().max(1.0).log2().min((LEVELS - 1) as f32);
        let i = lv as usize;
        let f = lv - i as f32;
        let a = Self::at(&self.lv[i], pos / (1u32 << i) as f64);
        if f < 1e-3 || i + 1 >= LEVELS {
            return a;
        }
        a + (Self::at(&self.lv[i + 1], pos / (1u32 << (i + 1)) as f64) - a) * f
    }
}

pub struct Rng(pub u32);
impl Rng {
    /// -1..1
    #[inline]
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

fn secs(s: f32) -> usize {
    (s * RATE) as usize
}

/// The eight hits of the kit: kick, snare, hat, open hat, clap, rim, 808, perc.
pub const KIT_NAMES: [&str; 8] = ["KICK", "SNARE", "HAT", "OPEN", "CLAP", "RIM", "808", "PERC"];

fn hit(which: usize) -> Vec<f32> {
    let mut r = Rng(0x9E37_79B9 ^ (which as u32 + 1).wrapping_mul(2_654_435_761));
    let len = secs([0.32, 0.26, 0.07, 0.34, 0.24, 0.06, 0.9, 0.2][which]);
    let mut out = vec![0.0f32; len];
    let (mut ph, mut lp, mut hp) = (0.0f32, 0.0f32, 0.0f32);
    for (i, o) in out.iter_mut().enumerate() {
        let t = i as f32 / RATE;
        let noise = r.next();
        *o = match which {
            0 => {
                ph += TAU * (45.0 + 110.0 * (-t * 38.0).exp()) / RATE;
                ph.sin() * (-t * 9.0).exp() + noise * 0.08 * (-t * 300.0).exp()
            }
            1 => {
                ph += TAU * (175.0 + 60.0 * (-t * 60.0).exp()) / RATE;
                lp += 0.55 * (noise - lp);
                ph.sin() * 0.5 * (-t * 22.0).exp() + (noise - lp * 0.6) * 0.6 * (-t * 17.0).exp()
            }
            2 | 3 => {
                lp += 0.35 * (noise - lp);
                (noise - lp) * 0.6 * (-t * if which == 2 { 90.0 } else { 11.0 }).exp()
            }
            4 => {
                lp += 0.3 * (noise - lp);
                hp += 0.05 * (lp - hp);
                let burst = [0.0, 0.011, 0.023].iter().map(|s| if t >= *s { (-(t - s) * 180.0).exp() } else { 0.0 }).fold(0.0f32, f32::max);
                (lp - hp) * 1.6 * (burst * 0.8 + 0.5 * (-t * 16.0).exp())
            }
            5 => {
                ph += TAU * 1720.0 / RATE;
                (ph.sin() * 0.6 + noise * 0.25) * (-t * 130.0).exp()
            }
            6 => {
                ph += TAU * (48.0 + 60.0 * (-t * 30.0).exp()) / RATE;
                (ph.sin() * 1.4).tanh() * (-t * 3.2).exp()
            }
            _ => {
                ph += TAU * 420.0 / RATE;
                (ph + 1.8 * (ph * 1.48).sin() * (-t * 25.0).exp()).sin() * 0.7 * (-t * 20.0).exp()
            }
        };
    }
    // a few samples up and down at the ends, so a hit never starts or stops on a step
    let n = out.len();
    for k in 0..48.min(n) {
        out[n - 1 - k] *= k as f32 / 48.0;
    }
    for k in 0..8.min(n) {
        out[k] *= k as f32 / 8.0;
    }
    out
}

/// A drum break: sixteenths at `bpm`, the pattern a row of letters for each of kick, snare, hat, open hat and 808
/// ('x' a hit, 'o' a soft one), with `swing` of a sixteenth.
fn brk(bpm: f32, swing: f32, rows: [&str; 5]) -> Vec<f32> {
    const VOICE: [usize; 5] = [0, 1, 2, 3, 6];
    const GAIN: [f32; 5] = [1.0, 0.85, 0.5, 0.45, 0.6];
    let steps = rows[0].len();
    let step = 60.0 / bpm / 4.0;
    let mut out = vec![0.0f32; secs(step * steps as f32)];
    let n = out.len();
    for (r, row) in rows.iter().enumerate() {
        let h = &kit().hits[VOICE[r]];
        for (s, ch) in row.bytes().enumerate() {
            let g = GAIN[r]
                * match ch {
                    b'x' => 0.9,
                    b'o' => 0.45,
                    _ => continue,
                };
            let at = secs((s as f32 + if s % 2 == 1 { swing } else { 0.0 }) * step);
            for (k, v) in h.iter().enumerate() {
                // the tail of the last hits runs round into the start: the break is a loop
                out[(at + k) % n] += v * g;
            }
        }
    }
    for v in out.iter_mut() {
        *v = (*v * 0.9).tanh();
    }
    out
}

/// A sung "ah" on one note: a saw through three vowel resonances, 1.8 s (one turn at 33 1/3).
fn ah() -> Vec<f32> {
    let n = secs(1.8);
    let mut out = vec![0.0f32; n];
    let mut res = [(0.0f32, 0.0f32); 3];
    let mut ph = 0.0f32;
    for (i, o) in out.iter_mut().enumerate() {
        let t = i as f32 / RATE;
        ph = (ph + (196.0 * (1.0 + 0.006 * (TAU * 5.2 * t).sin())) / RATE).fract();
        let saw = 2.0 * ph - 1.0;
        let mut y = 0.0;
        for (k, (f, g)) in [(730.0f32, 1.0f32), (1090.0, 0.6), (2440.0, 0.3)].iter().enumerate() {
            let w = TAU * f / RATE;
            let (lo, band) = &mut res[k];
            *lo += w * *band;
            *band += w * (saw - *lo - 0.12 * *band);
            y += *band * g * 0.12;
        }
        let env = (t * 14.0).min(1.0) * ((1.8 - t) * 5.0).clamp(0.0, 1.0);
        *o = (y * env).tanh();
    }
    out
}

/// A minor chord on saws with a falling filter, 0.9 s.
fn stab() -> Vec<f32> {
    let n = secs(0.9);
    let mut out = vec![0.0f32; n];
    let mut ph = [0.0f32; 6];
    let mut lp = 0.0f32;
    for (i, o) in out.iter_mut().enumerate() {
        let t = i as f32 / RATE;
        let mut y = 0.0;
        for (k, f) in [220.0f32, 261.63, 329.63, 220.9, 262.5, 330.6].iter().enumerate() {
            ph[k] = (ph[k] + f / RATE).fract();
            y += 2.0 * ph[k] - 1.0;
        }
        lp += (0.04 + 0.5 * (-t * 9.0).exp()) * (y / 6.0 - lp);
        *o = lp * (t * 400.0).min(1.0) * (-t * 4.5).exp() * ((0.9 - t) * 30.0).clamp(0.0, 1.0);
    }
    out
}

/// A steady 440 Hz tone, one second (a whole number of cycles, so it loops clean): for hearing what the platter does.
fn tone() -> Vec<f32> {
    // full scale here; `builtins` trims it to 0.5 like every other built-in sound
    (0..secs(1.0)).map(|i| (TAU * 440.0 * i as f32 / RATE).sin()).collect()
}

pub struct Kit {
    pub hits: [Vec<f32>; 8],
}

pub fn kit() -> &'static Kit {
    static K: OnceLock<Kit> = OnceLock::new();
    K.get_or_init(|| Kit { hits: std::array::from_fn(|w| trimmed(hit(w))) })
}

/// The two sounds beside the drums under SCRATCH's one-shot pads.
pub fn extras() -> &'static [Vec<f32>; 2] {
    static E: OnceLock<[Vec<f32>; 2]> = OnceLock::new();
    E.get_or_init(|| [trimmed(stab()), trimmed(ah())])
}

/// The built-in sounds for the platter, in the order the SOUND row steps through them.
pub fn builtins() -> &'static [Arc<Sound>] {
    static B: OnceLock<Vec<Arc<Sound>>> = OnceLock::new();
    B.get_or_init(|| {
        let s = |name: &str, d: Vec<f32>, bpm: f32, beats: f32| Arc::new(Sound::new(name, trimmed(d), bpm, beats));
        vec![
            s("Break 01", brk(92.0, 0.18, ["x.....x...x.....x.....x..xx.....", "....x.......x.......x..o....x..o", "x.x.x.x.x.x.x.x.x.x.x.x.x.x.x.x.", "..............x...............x.", "x.........x.....x.........x....."]), 92.0, 8.0),
            s("Break 02", brk(100.0, 0.0, ["x..x..x...x..x..x..x..x...x.x...", "....x..o.o..x.......x..o.o..x.xx", "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx", "......x.......x.......x.......x.", "x.......x.......x.......x......."]), 100.0, 8.0),
            s("Break 03", brk(86.0, 0.3, ["x.......x.x.....x.......x.x.....", "....x.......x.......x.......x...", "x..xx..xx..xx..xx..xx..xx..xx..x", "..x.......x.......x.......x.....", "x.....x.........x.....x........."]), 86.0, 8.0),
            s("Break 04", brk(110.0, 0.1, ["x.x...x..x....x.x.x...x..x......", "....x.......x..o....x.......xooo", "x.xxx.xxx.xxx.xxx.xxx.xxx.xxx.xx", "...x.......x.......x.......x....", "x.....x.....x...x.....x.....x..."]), 110.0, 8.0),
            s("Ah", ah(), 0.0, 0.0),
            s("Stab", stab(), 0.0, 0.0),
            s("Tone", tone(), 0.0, 0.0),
        ]
    })
}

/// The player's own files: every WAV under `dir`, by path.
pub fn scan(dir: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
        if depth > 6 || out.len() >= 400 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')) {
                continue;
            }
            if p.is_dir() {
                walk(&p, out, depth + 1);
            } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("wav")) {
                out.push(p);
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, &mut out, 0);
    out
}

/// A player's file as a sound, or why it could not be read.
pub fn load(path: &Path) -> Result<Sound, String> {
    let mut data = crate::apps::chop::read_wav(path)?;
    data.truncate(secs(MAX_SECONDS));
    let name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    Ok(Sound::new(&name, data, 0.0, 0.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    #[test]
    fn the_built_in_sounds_are_made_the_same_every_time_and_none_is_empty_or_clipped() {
        assert_eq!(builtins().len(), 7);
        for s in builtins() {
            assert!(s.len() > 20_000 && rms(&s.lv[0]) > 0.02, "{} has sound in it", s.name);
            assert!(s.lv[0].iter().all(|v| v.abs() <= 1.0), "{} stays inside full scale", s.name);
            assert!(s.peaks.iter().any(|p| *p > 0.9) && s.peaks.iter().all(|p| (0.0..=1.0).contains(p)));
            for k in 1..LEVELS {
                assert_eq!(s.lv[k].len(), (s.lv[k - 1].len() + 1) / 2);
            }
        }
        let rows = ["x.......", "....x...", "x.x.x.x.", "........", "x......."];
        assert_eq!(brk(92.0, 0.18, rows), brk(92.0, 0.18, rows));
        for (k, h) in kit().hits.iter().enumerate() {
            assert!(rms(h) > 0.01 && h[0] == 0.0 && h[h.len() - 1] == 0.0, "{} starts and ends at rest", KIT_NAMES[k]);
        }
        let b = &builtins()[0];
        assert!((b.seconds() - 8.0 * 60.0 / 92.0).abs() < 0.01, "break 01 is two bars at 92");
    }

    #[test]
    fn reading_a_sound_is_exact_on_a_sample_smooth_between_and_loops_round_its_ends() {
        let s = &builtins()[6];
        for i in [0usize, 1, 500, 47_999] {
            assert!((s.read(i as f64, 1.0) - s.lv[0][i]).abs() < 1e-6);
        }
        assert!((s.read(48_000.0 + 7.0, 1.0) - s.lv[0][7]).abs() < 1e-6, "it loops");
        assert!((s.read(-3.0, -1.0) - s.lv[0][47_997]).abs() < 1e-6, "and backwards");
        // between samples it is the sine it was made from
        let mut worst = 0.0f32;
        for k in 0..2000 {
            let p = 100.0 + k as f64 * 0.37;
            worst = worst.max((s.read(p, 0.37) - (TAU as f64 * 440.0 * p / RATE as f64).sin() as f32 * 0.5).abs());
        }
        assert!(worst < 2e-3, "off the true curve by {worst}");
    }

    #[test]
    fn read_fast_a_sound_does_not_alias() {
        // a 9 kHz tone read at 4 x would land on 36 kHz, which folds to 12 kHz: the smaller copies have filtered it out
        let hi: Vec<f32> = (0..48_000).map(|i| (TAU * 9000.0 * i as f32 / RATE).sin() * 0.5).collect();
        let s = Sound::new("hi", hi, 0.0, 0.0);
        let fast: Vec<f32> = (0..4000).map(|k| s.read(k as f64 * 4.0, 4.0)).collect();
        assert!(rms(&fast) < 0.01, "9 kHz at four times the speed is gone: {}", rms(&fast));
        // and a low tone is still there at the same speed
        let lo: Vec<f32> = (0..48_000).map(|i| (TAU * 500.0 * i as f32 / RATE).sin() * 0.5).collect();
        let s = Sound::new("lo", lo, 0.0, 0.0);
        let fast: Vec<f32> = (0..4000).map(|k| s.read(k as f64 * 4.0, 4.0)).collect();
        assert!((rms(&fast) - 0.3535).abs() < 0.02, "500 Hz at four times is 2 kHz, whole: {}", rms(&fast));
    }

    #[test]
    fn a_players_wav_is_read_and_a_folder_is_listed_in_order() {
        let dir = std::env::temp_dir().join(format!("scribble-sounds-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("b")).unwrap();
        let spec = hound::WavSpec { channels: 1, sample_rate: 48_000, bits_per_sample: 16, sample_format: hound::SampleFormat::Int };
        for rel in ["b/two.wav", "one.wav"] {
            let mut w = hound::WavWriter::create(dir.join(rel), spec).unwrap();
            for i in 0..4800 {
                w.write_sample(((TAU * 440.0 * i as f32 / RATE).sin() * 12_000.0) as i16).unwrap();
            }
            w.finalize().unwrap();
        }
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        let found = scan(&dir);
        assert_eq!(found.iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect::<Vec<_>>(), vec!["two.wav", "one.wav"]);
        let s = load(&found[1]).unwrap();
        assert_eq!((s.name.as_str(), s.len()), ("ONE", 4800));
        assert!(load(&dir.join("notes.txt")).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }
}
