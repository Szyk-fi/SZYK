//! Note segmentation for Slicer: where does one played note end and the next
//! begin? Pure functions on a mono 48 kHz buffer, no audio-thread code.
//!
//! Two independent detectors feed one list of cut points:
//!
//! * **Onsets** from a log-magnitude spectral flux (frame 1024, hop 256, a
//!   one-bin max filter on the previous frame so vibrato does not count as
//!   new energy: the SuperFlux idea), picked against a local-mean threshold,
//!   plus a plain energy-rise detector for notes that change level without
//!   changing colour (repeated same-pitch notes, ghost notes).
//! * **Pitch changes** from a YIN pitch track (de Cheveigne and Kawahara,
//!   2002: cumulative-mean-normalised difference function, absolute
//!   threshold 0.15, parabolic refinement). The difference function is
//!   computed with an FFT cross-correlation so a minute of audio takes well
//!   under a second. A cut is made where the stable pitch moves by more than a
//!   threshold for two consecutive voiced frames, which is how a legato
//!   phrase (no gap, no new attack) is split into its notes.
//!
//! The two lists are merged with a minimum-length rule, every cut is moved to
//! the nearest zero crossing, each slice's tail is trimmed where it has
//! decayed to silence, and each slice gets the median of the YIN track over
//! its body as its pitch (a MIDI note number with the cents in the fraction).

pub const SR: f32 = 48_000.0;
/// Hop of the onset detector, samples (5.3 ms).
pub const HOP: usize = 256;
const FFT_N: usize = 1024;
/// Hop of the pitch tracker, samples (10.7 ms).
pub const PITCH_HOP: usize = 512;
const YIN_W: usize = 1024;
/// Longest period searched: 960 samples = 50 Hz.
const TAU_MAX: usize = 960;
/// Shortest period searched: 32 samples = 1500 Hz.
const TAU_MIN: usize = 32;
const YIN_N: usize = 2048;
const YIN_THRESHOLD: f64 = 0.15;
/// Quietest a frame may be (RMS) and still be given a pitch.
const VOICED_RMS: f32 = 0.004;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    /// 0..1: how small a change still counts as a new note.
    pub sensitivity: f32,
    /// Closest two cuts may be, milliseconds.
    pub min_len_ms: f32,
}

impl Default for Params {
    fn default() -> Self {
        Params { sensitivity: 0.5, min_len_ms: 60.0 }
    }
}

/// One detected note.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub start: usize,
    pub end: usize,
    /// MIDI note number with cents in the fraction, when the body is pitched.
    pub pitch: Option<f32>,
    /// 0..1, how clearly periodic the body is (YIN: one minus the dip depth).
    pub clarity: f32,
}

// ---------------------------------------------------------------------------
// FFT

struct Fft {
    n: usize,
    rev: Vec<usize>,
    cos: Vec<f64>,
    sin: Vec<f64>,
}

impl Fft {
    fn new(n: usize) -> Fft {
        assert!(n.is_power_of_two());
        let bits = n.trailing_zeros();
        let rev = (0..n).map(|i| if bits == 0 { 0 } else { i.reverse_bits() >> (usize::BITS - bits) }).collect();
        let cos = (0..n / 2).map(|k| (-2.0 * std::f64::consts::PI * k as f64 / n as f64).cos()).collect();
        let sin = (0..n / 2).map(|k| (-2.0 * std::f64::consts::PI * k as f64 / n as f64).sin()).collect();
        Fft { n, rev, cos, sin }
    }

    /// In place; `inverse` also divides by n.
    fn run(&self, re: &mut [f64], im: &mut [f64], inverse: bool) {
        let n = self.n;
        for i in 0..n {
            let j = self.rev[i];
            if j > i {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut len = 2;
        while len <= n {
            let half = len / 2;
            let stride = n / len;
            for start in (0..n).step_by(len) {
                for k in 0..half {
                    let (wr, wi) = (self.cos[k * stride], if inverse { -self.sin[k * stride] } else { self.sin[k * stride] });
                    let (a, b) = (start + k, start + k + half);
                    let (tr, ti) = (re[b] * wr - im[b] * wi, re[b] * wi + im[b] * wr);
                    re[b] = re[a] - tr;
                    im[b] = im[a] - ti;
                    re[a] += tr;
                    im[a] += ti;
                }
            }
            len *= 2;
        }
        if inverse {
            let s = 1.0 / n as f64;
            for i in 0..n {
                re[i] *= s;
                im[i] *= s;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Pitch

/// A YIN pitch track: one entry per `PITCH_HOP` frame starting at
/// `i * PITCH_HOP`. `midi` is NaN where the frame is unvoiced.
pub struct Track {
    pub midi: Vec<f32>,
    pub clarity: Vec<f32>,
}

/// Pitch of one frame: `x` holds at least `YIN_W + TAU_MAX` samples from the frame start.
fn yin_frame(fft: &Fft, x: &[f32], re: &mut [f64], im: &mut [f64], re2: &mut [f64], im2: &mut [f64]) -> Option<(f32, f32)> {
    let w = YIN_W;
    let rms = (x[..w].iter().map(|v| v * v).sum::<f32>() / w as f32).sqrt();
    if rms < VOICED_RMS {
        return None;
    }
    let total = (w + TAU_MAX).min(x.len());
    re.fill(0.0);
    im.fill(0.0);
    re2.fill(0.0);
    im2.fill(0.0);
    for j in 0..w {
        re[j] = x[j] as f64;
    }
    for j in 0..total {
        re2[j] = x[j] as f64;
    }
    fft.run(re, im, false);
    fft.run(re2, im2, false);
    // r(tau) = sum_j x[j] x[j+tau] = IFFT(conj(X) * Y)
    for k in 0..YIN_N {
        let (a, b, c, d) = (re[k], -im[k], re2[k], im2[k]);
        re[k] = a * c - b * d;
        im[k] = a * d + b * c;
    }
    fft.run(re, im, true);
    let e0: f64 = x[..w].iter().map(|v| (*v as f64) * (*v as f64)).sum();
    // cum[tau] = sum_{j<w} x[j+tau]^2, by sliding.
    let mut cum = e0;
    let mut d = vec![0.0f64; TAU_MAX + 1];
    for tau in 1..=TAU_MAX {
        let out = x[tau - 1] as f64;
        let inn = x.get(tau - 1 + w).copied().unwrap_or(0.0) as f64;
        cum += inn * inn - out * out;
        d[tau] = (e0 + cum - 2.0 * re[tau]).max(0.0);
    }
    let mut cm = vec![1.0f64; TAU_MAX + 1];
    let mut run = 0.0;
    for tau in 1..=TAU_MAX {
        run += d[tau];
        cm[tau] = if run > 1e-12 { d[tau] * tau as f64 / run } else { 1.0 };
    }
    let mut tau = TAU_MIN;
    let mut found = None;
    while tau < TAU_MAX {
        if cm[tau] < YIN_THRESHOLD {
            while tau + 1 < TAU_MAX && cm[tau + 1] < cm[tau] {
                tau += 1;
            }
            found = Some(tau);
            break;
        }
        tau += 1;
    }
    let tau = found?;
    let (a, b, c) = (cm[tau - 1], cm[tau], cm[tau + 1]);
    let denom = a - 2.0 * b + c;
    let refined = if denom.abs() > 1e-12 { tau as f64 + 0.5 * (a - c) / denom } else { tau as f64 };
    let f0 = SR as f64 / refined;
    Some(((69.0 + 12.0 * (f0 / 440.0).log2()) as f32, (1.0 - b).clamp(0.0, 1.0) as f32))
}

pub fn pitch_track(data: &[f32]) -> Track {
    let fft = Fft::new(YIN_N);
    let (mut re, mut im, mut re2, mut im2) = (vec![0.0; YIN_N], vec![0.0; YIN_N], vec![0.0; YIN_N], vec![0.0; YIN_N]);
    let mut midi = Vec::new();
    let mut clarity = Vec::new();
    let mut t = 0;
    // Only frames with the whole window and the longest lag inside the clip: a lag that runs off
    // the end compares the signal with silence and gives wrong pitches.
    while t + YIN_W + TAU_MAX <= data.len() {
        let frame = &data[t..t + YIN_W + TAU_MAX];
        match yin_frame(&fft, frame, &mut re, &mut im, &mut re2, &mut im2) {
            Some((m, c)) => {
                midi.push(m);
                clarity.push(c);
            }
            None => {
                midi.push(f32::NAN);
                clarity.push(0.0);
            }
        }
        t += PITCH_HOP;
    }
    Track { midi, clarity }
}

/// The pitch of `data[start..end]`: the median of the voiced frames that lie
/// wholly inside it. `None` when fewer than 40% of those frames are voiced.
pub fn slice_pitch(track: &Track, start: usize, end: usize) -> Option<(f32, f32)> {
    let first = start.div_ceil(PITCH_HOP);
    let mut vals = Vec::new();
    let mut clar = 0.0;
    let mut frames = 0;
    // A frame also looks up to a lag ahead of itself, so near the end of the slice it hears the
    // next note. Keep that margin when the slice is long enough to afford it.
    for limit in [end.saturating_sub(TAU_MAX * 2 / 3), end] {
        vals.clear();
        clar = 0.0;
        frames = 0;
        let mut i = first;
        while i * PITCH_HOP + YIN_W <= limit && i < track.midi.len() {
            frames += 1;
            if track.midi[i].is_finite() {
                vals.push(track.midi[i]);
                clar += track.clarity[i];
            }
            i += 1;
        }
        if frames >= 3 {
            break;
        }
    }
    if frames == 0 || vals.is_empty() || (vals.len() as f32) < 0.4 * frames as f32 {
        return None;
    }
    vals.sort_by(|a, b| a.partial_cmp(b).unwrap());
    Some((vals[vals.len() / 2], clar / vals.len() as f32))
}

/// Pitch of one range, tracking only that range (used after a split or a marker move).
pub fn pitch_of(data: &[f32], start: usize, end: usize) -> Option<(f32, f32)> {
    let (s, e) = (start.min(data.len()), end.min(data.len()));
    if e <= s + YIN_W {
        return None;
    }
    let t = pitch_track(&data[s..e]);
    slice_pitch(&t, 0, e - s)
}

// ---------------------------------------------------------------------------
// Onsets

/// Log-magnitude spectral flux, one value per hop.
fn flux(data: &[f32]) -> Vec<f32> {
    let fft = Fft::new(FFT_N);
    let win: Vec<f64> = (0..FFT_N).map(|i| 0.5 - 0.5 * (2.0 * std::f64::consts::PI * i as f64 / FFT_N as f64).cos()).collect();
    // Only frames that lie wholly inside the clip: a window running off the end sees the
    // clip stop, which smears energy across the spectrum and looks like an onset.
    let frames = data.len().div_ceil(HOP);
    let last_full = if data.len() >= FFT_N { (data.len() - FFT_N) / HOP } else { 0 };
    let (mut re, mut im) = (vec![0.0; FFT_N], vec![0.0; FFT_N]);
    let mut prev = vec![0.0f64; FFT_N / 2];
    let mut cur = vec![0.0f64; FFT_N / 2];
    let mut out = vec![0.0f32; frames];
    for n in 0..frames.min(last_full + 1) {
        let t = n * HOP;
        for i in 0..FFT_N {
            re[i] = data.get(t + i).copied().unwrap_or(0.0) as f64 * win[i];
            im[i] = 0.0;
        }
        fft.run(&mut re, &mut im, false);
        for k in 0..FFT_N / 2 {
            // 256 is the magnitude a full-scale sine has under a Hann window.
            let mag = (re[k] * re[k] + im[k] * im[k]).sqrt() / 256.0;
            cur[k] = (1.0 + 100.0 * mag).ln();
        }
        if n > 0 {
            let mut f = 0.0;
            for k in 0..FFT_N / 2 {
                let p = prev[k.saturating_sub(1)].max(prev[k]).max(prev[(k + 1).min(FFT_N / 2 - 1)]);
                f += (cur[k] - p).max(0.0);
            }
            out[n] = f as f32;
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    out
}

/// RMS in dB per hop (window 512).
fn envelope_db(data: &[f32]) -> Vec<f32> {
    (0..data.len().div_ceil(HOP))
        .map(|n| {
            let a = (n * HOP).saturating_sub(128);
            let b = (n * HOP + 384).min(data.len());
            let e = if b > a { data[a..b].iter().map(|v| v * v).sum::<f32>() / (b - a) as f32 } else { 0.0 };
            10.0 * (e + 1e-12).log10()
        })
        .collect()
}

fn rms_per_hop(data: &[f32]) -> Vec<f32> {
    (0..data.len().div_ceil(HOP))
        .map(|n| {
            let a = n * HOP;
            let b = (a + HOP).min(data.len());
            (data[a..b].iter().map(|v| v * v).sum::<f32>() / (b - a).max(1) as f32).sqrt()
        })
        .collect()
}

#[derive(Clone, Copy, Debug)]
struct Cand {
    pos: usize,
    strength: f32,
    /// Higher wins when two cuts are closer than the minimum length.
    prio: u8,
}

/// Moves `pos` to the quietest zero crossing within +-96 samples.
fn snap_zero(data: &[f32], pos: usize) -> usize {
    let lo = pos.saturating_sub(96).max(1);
    let hi = (pos + 96).min(data.len().saturating_sub(1));
    let mut best = None;
    for i in lo..hi {
        if data[i - 1] * data[i] <= 0.0 {
            let d = i.abs_diff(pos);
            if best.is_none_or(|(bd, _)| d < bd) {
                best = Some((d, i));
            }
        }
    }
    best.map_or(pos.min(data.len()), |(_, i)| i)
}

/// RMS just after `pos` over RMS just before it.
fn level_ratio(data: &[f32], pos: usize) -> f32 {
    let rms = |a: usize, b: usize| {
        let (a, b) = (a.min(data.len()), b.min(data.len()));
        if b > a { (data[a..b].iter().map(|v| v * v).sum::<f32>() / (b - a) as f32).sqrt() } else { 0.0 }
    };
    rms(pos + 128, pos + 640) / rms(pos.saturating_sub(512), pos).max(1e-9)
}

/// Finds where an energy rise near `approx` begins. Returns `(position, rose)`;
/// `rose` is false when the level does not really change there (a pure colour change,
/// as between legato notes).
fn refine_onset(data: &[f32], approx: usize) -> (usize, bool) {
    let lo = approx.saturating_sub(2048);
    let hi = (approx + 512).min(data.len());
    if hi <= lo + 256 {
        return (approx.min(data.len()), false);
    }
    // |x| smoothed with a 64-sample box, by running sum, starting a box early so the
    // first entries are not a warm-up ramp that looks like an attack.
    let box_len = 64;
    let eb = lo.saturating_sub(box_len);
    let end = (hi + 128).min(data.len());
    let mut env = vec![0.0f32; end - eb];
    let mut sum = 0.0;
    for i in 0..env.len() {
        sum += data[eb + i].abs();
        if i >= box_len {
            sum -= data[eb + i - box_len].abs();
        }
        env[i] = sum / box_len as f32;
    }
    let off = lo - eb;
    let mut best = (0.0f32, eb + off + 128);
    for i in off + 128..(hi - eb).min(env.len().saturating_sub(128)) {
        let rise = env[i + 128] - env[i - 128];
        if rise > best.0 {
            best = (rise, eb + i);
        }
    }
    let at = best.1 - eb;
    let top = (at + 128).min(env.len() - 1);
    // A real attack: the RMS after the rise (half a window long, so a low tone's wave shape
    // averages out) is well above the RMS before it. A colour change at constant level is not.
    let rms = |a: usize, b: usize| {
        let (a, b) = (a.min(data.len()), b.min(data.len()));
        if b > a { (data[a..b].iter().map(|v| v * v).sum::<f32>() / (b - a) as f32).sqrt() } else { 0.0 }
    };
    let (before, after) = (rms(best.1.saturating_sub(512), best.1), rms(best.1 + 128, best.1 + 640));
    let rose = after > 1.8 * before && after - before > 2e-3;
    // Walk back from the top of the rise to where the level was still a tenth of it, and add
    // 0.5 ms of pre-roll so the attack's first cycle is not clipped.
    let mut j = top;
    while j > 0 && env[j] > 0.1 * env[top] {
        j -= 1;
    }
    ((eb + j).saturating_sub(24), rose)
}

struct Run {
    a: usize,
    b: usize,
    med: f32,
}

fn median(v: &[f32]) -> f32 {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    s[s.len() / 2]
}

/// Splits the pitch track into runs of one stable pitch. A frame that jumps away is an outlier
/// unless the next voiced frames agree with it; a stretch of silence or noise ends the run.
fn pitch_runs(track: &Track, thr: f32) -> Vec<Run> {
    let m = &track.midi;
    let mut out = Vec::new();
    let mut cur: Option<(usize, usize, Vec<f32>)> = None;
    let mut gap = 0;
    let finish = |c: (usize, usize, Vec<f32>), out: &mut Vec<Run>| out.push(Run { a: c.0, b: c.1, med: median(&c.2) });
    for i in 0..m.len() {
        let v = m[i];
        if !v.is_finite() {
            gap += 1;
            if gap >= 3 {
                if let Some(c) = cur.take() {
                    finish(c, &mut out);
                }
            }
            continue;
        }
        gap = 0;
        let Some((_, b, vals)) = cur.as_mut() else {
            cur = Some((i, i, vec![v]));
            continue;
        };
        let med = median(&vals[vals.len().saturating_sub(8)..]);
        if (v - med).abs() <= thr {
            vals.push(v);
            *b = i;
            continue;
        }
        let (mut seen, mut same) = (0, 0);
        let mut j = i + 1;
        while j < m.len() && j <= i + 3 && seen < 2 {
            if m[j].is_finite() {
                seen += 1;
                if (m[j] - v).abs() <= thr && (m[j] - med).abs() > thr {
                    same += 1;
                }
            }
            j += 1;
        }
        if seen > 0 && same == seen {
            let c = cur.take().unwrap();
            finish(c, &mut out);
            cur = Some((i, i, vec![v]));
        }
    }
    if let Some(c) = cur.take() {
        finish(c, &mut out);
    }
    out
}

/// Mean absolute difference between the signal and itself `lag` samples away, over `[a, b)`.
fn lag_error(data: &[f32], a: usize, b: usize, lag: f32, forward: bool) -> f32 {
    let mut sum = 0.0;
    for j in a..b {
        let q = if forward { j as f32 + lag } else { j as f32 - lag };
        let i = q.floor() as usize;
        let f = q - i as f32;
        let y = data[i] * (1.0 - f) + data[i + 1] * f;
        sum += (data[j] - y).abs();
    }
    sum / (b - a).max(1) as f32
}

/// Cuts where the pitch moves from one stable run to the next. The YIN frames near a change hear
/// both notes, so the cut itself is placed by testing, for every position in the doubtful zone,
/// how well the signal before it repeats at the old period and the signal after it at the new one.
fn pitch_cuts(data: &[f32], track: &Track, thr: f32) -> Vec<(usize, f32)> {
    const MIN_RUN: usize = 5;
    let runs: Vec<Run> = pitch_runs(track, thr).into_iter().filter(|r| r.b + 1 - r.a >= MIN_RUN).collect();
    let mut out = Vec::new();
    for w in runs.windows(2) {
        let (r1, r2) = (&w[0], &w[1]);
        if r2.a.saturating_sub(r1.b) > 8 || (r2.med - r1.med).abs() <= thr {
            continue;
        }
        let period = |m: f32| SR / (440.0 * 2f32.powf((m - 69.0) / 12.0));
        let (p1, p2) = (period(r1.med), period(r2.med));
        let lw = ((3.0 * p1.max(p2)) as usize).clamp(384, 1500);
        let lo = (r1.b * PITCH_HOP + 256).max(lw + p1 as usize + 2);
        let hi = (r2.a * PITCH_HOP + 512).min(data.len().saturating_sub(lw + p2 as usize + 4));
        if hi <= lo {
            continue;
        }
        let mut costs = Vec::new();
        let mut b = lo;
        while b <= hi {
            let scale = data[b - lw..b + lw].iter().map(|v| v.abs()).sum::<f32>() / (2 * lw) as f32 + 1e-9;
            let c = (lag_error(data, b - lw, b, p1, false) + lag_error(data, b, b + lw, p2, true)) / scale;
            costs.push((b, c));
            b += 16;
        }
        let best = costs.iter().fold(f32::MAX, |m, c| m.min(c.1));
        let near: Vec<usize> = costs.iter().filter(|c| c.1 <= best * 1.05 + 1e-4).map(|c| c.0).collect();
            out.push((near.iter().sum::<usize>() / near.len(), 0.6));
    }
    out
}

pub fn analyse(data: &[f32], p: &Params) -> Vec<Found> {
    let track = pitch_track(data);
    analyse_with(data, p, &track)
}

pub fn analyse_with(data: &[f32], p: &Params, track: &Track) -> Vec<Found> {
    let n = data.len();
    let peak = data.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    if n < 2048 || peak < 1e-3 {
        return Vec::new();
    }
    let sens = p.sensitivity.clamp(0.0, 1.0);
    let min_len = ((p.min_len_ms.max(5.0) / 1000.0) * SR) as usize;
    let floor = (peak * 0.005).max(1e-4);
    let rms = rms_per_hop(data);
    let mut cands: Vec<Cand> = Vec::new();

    // A clip that starts mid-note starts a slice at 0.
    let lead = rms.iter().take(2).fold(0.0f32, |m, v| m.max(*v));
    if lead > floor * 4.0 {
        cands.push(Cand { pos: 0, strength: 1.0, prio: 4 });
    }

    // Spectral-flux onsets.
    let fl = flux(data);
    let fmax = fl.iter().fold(0.0f32, |m, v| m.max(*v));
    if fmax > 0.0 {
        let a = 3.0 - 2.4 * sens;
        let g = 0.20 - 0.17 * sens;
        let w = 24usize;
        let mut last_kept: Option<usize> = None;
        for i in 2..fl.len().saturating_sub(1) {
            let lo = i.saturating_sub(3);
            let hi = (i + 3).min(fl.len() - 1);
            if fl[i] < fl[lo..=hi].iter().fold(0.0f32, |m, v| m.max(*v)) || fl[i] <= fl[i - 1] {
                continue;
            }
            let (ma, mb) = (i.saturating_sub(w), (i + w).min(fl.len()));
            let mean = fl[ma..mb].iter().sum::<f32>() / (mb - ma) as f32;
            if fl[i] > mean * (1.0 + a) && fl[i] > g * fmax {
                if last_kept.is_some_and(|l| i - l < 3) {
                    continue;
                }
                last_kept = Some(i);
                let approx = i * HOP + FFT_N / 2;
                let (pos, rose) = refine_onset(data, approx);
                // The detector fires on the frame that holds the new sound, so the cut
                // is never later than that frame's start plus its window.
                let pos = if rose { pos } else { (i * HOP + FFT_N / 2).min(n) };
                // A change of colour at a falling level is a fade or a decay, not a new note.
                if !rose && level_ratio(data, pos) < 0.7 {
                    continue;
                }
                cands.push(Cand { pos, strength: fl[i] / fmax, prio: if rose { 3 } else { 1 } });
            }
        }
    }

    // Energy rises: repeated or ghost notes the colour detector can miss.
    let db = envelope_db(data);
    let rise_db = 14.0 - 9.0 * sens;
    let mut i = 4;
    while i < db.len() {
        let before = db[i - 4..i].iter().fold(f32::MAX, |m, v| m.min(*v));
        if db[i] - before > rise_db && db[i] > 20.0 * (floor + 1e-9).log10() + 6.0 {
            let (pos, rose) = refine_onset(data, i * HOP + HOP);
            if rose {
                cands.push(Cand { pos, strength: ((db[i] - before) / 30.0).clamp(0.2, 1.0), prio: 3 });
            }
            i += 6;
        } else {
            i += 1;
        }
    }

    // Pitch changes between two stable runs of the pitch track.
    for (pos, strength) in pitch_cuts(data, track, 1.0 - 0.6 * sens) {
        cands.push(Cand { pos, strength, prio: 2 });
    }

    // Quiet onsets are only cut at higher sensitivity: relative to the loudest moment,
    // 26 dB down at 0 and 56 dB down at 1.
    let ref_db = db.iter().fold(f32::MIN, |m, v| m.max(*v));
    let gate_db = ref_db - (26.0 + 30.0 * sens);
    cands.retain(|c| c.prio == 2 || c.pos == 0 || db[(c.pos / HOP + 2).min(db.len() - 1)] >= gate_db);

    // Merge: closer than the minimum length keeps the higher priority, then the stronger.
    cands.sort_by_key(|c| c.pos);
    let mut cuts: Vec<Cand> = Vec::new();
    for c in cands {
        match cuts.last_mut() {
            Some(l) if c.pos - l.pos < min_len => {
                if (c.prio, (c.strength * 1000.0) as i32) > (l.prio, (l.strength * 1000.0) as i32) {
                    *l = c;
                }
            }
            _ => cuts.push(c),
        }
    }
    // At most 128 slices: keep the strongest cuts.
    if cuts.len() > super::model::MAX_SLICES {
        cuts.sort_by(|a, b| (b.prio, b.strength).partial_cmp(&(a.prio, a.strength)).unwrap());
        cuts.truncate(super::model::MAX_SLICES);
        cuts.sort_by_key(|c| c.pos);
    }
    let starts: Vec<usize> = cuts.iter().map(|c| if c.pos == 0 { 0 } else { snap_zero(data, c.pos) }).collect();

    // Slices: from each cut to where the note has died away or the next cut.
    let mut out = Vec::new();
    for (k, &s) in starts.iter().enumerate() {
        let limit = starts.get(k + 1).copied().unwrap_or(n);
        if limit <= s + 480 {
            continue;
        }
        let h0 = s / HOP;
        let h1 = (limit / HOP).min(rms.len());
        if h1 <= h0 {
            continue;
        }
        let seg_peak = rms[h0..h1].iter().fold(0.0f32, |m, v| m.max(*v));
        if seg_peak < floor {
            continue;
        }
        let tail_thr = (seg_peak * 0.03).max(floor);
        let mut last = h0;
        for h in h0..h1 {
            if rms[h] > tail_thr {
                last = h;
            }
        }
        let end = ((last + 2) * HOP + 240).min(limit);
        if end <= s + 480 {
            continue;
        }
        let (pitch, clarity) = match slice_pitch(track, s, end) {
            Some((m, c)) => (Some(m), c),
            None => (None, 0.0),
        };
        out.push(Found { start: s, end, pitch, clarity });
    }
    out
}

/// "C#4 +12c": the note name nearest `midi`, and how many cents off it is.
pub fn note_name(midi: f32) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    let n = midi.round();
    let cents = ((midi - n) * 100.0).round() as i32;
    let ni = n as i32;
    let name = format!("{}{}", NAMES[ni.rem_euclid(12) as usize], ni.div_euclid(12) - 1);
    if cents == 0 { name } else { format!("{name} {cents:+}c") }
}

/// Just the note, no cents: for pad labels.
pub fn note_short(midi: f32) -> String {
    const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
    let ni = midi.round() as i32;
    format!("{}{}", NAMES[ni.rem_euclid(12) as usize], ni.div_euclid(12) - 1)
}
