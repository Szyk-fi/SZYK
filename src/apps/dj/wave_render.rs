//! The DJ's waveforms as pictures, drawn from the audio's own peaks.
//!
//! A Slint shape per bin can only ever look like an envelope. A real waveform is a dense column-per-pixel picture where
//! every pixel column is the loudest and the RMS of the few milliseconds it covers, coloured by what is in that moment.
//! So this draws RGBA pixels and the panel shows them as images.
//!
//! Standard library only, so the panel preview tool can include this very file.
//!
//! The look follows the three-band convention of pro DJ software: low is blue and spans the full envelope, mid is amber
//! and shorter, high is white and shorter still, so a kick looks blue-heavy and a hat looks white at the centre. With
//! stems separated, the same envelope is split into drums, bass, vocals and other, each tinted, with the whole
//! silhouette dim behind.

/// Resolution of the peak table. 400 per second is 2.5 ms, finer than one pixel of a four-second window.
pub const HZ: f32 = 400.0;

pub const STEM_COLOURS: [[u8; 3]; 4] = [[255, 122, 47], [47, 107, 255], [255, 79, 163], [143, 92, 255]];
const LOW: [f32; 3] = [47.0, 107.0, 255.0];
const MID: [f32; 3] = [255.0, 154.0, 46.0];
const HIGH: [f32; 3] = [244.0, 244.0, 244.0];

/// Peak and RMS of every 2.5 ms of a track, quantised to a byte each (loudness curve, so quiet detail survives).
#[derive(Default)]
pub struct Table {
    pub peak: Vec<u8>,
    pub rms: Vec<u8>,
    /// Peak per stem on the same grid; empty until the track is separated.
    pub stem: [Vec<u8>; 4],
}

fn quant(v: f32) -> u8 {
    (v.clamp(0.0, 1.0).sqrt() * 255.0) as u8
}
fn dequant(b: u8) -> f32 {
    let v = b as f32 / 255.0;
    v * v
}

impl Table {
    /// `frame(i)` is stereo frame `i` of `len`, at `rate`.
    pub fn from_frames(len: usize, rate: f32, frame: impl Fn(usize) -> [f32; 2]) -> Table {
        let hop = (rate / HZ).round().max(1.0) as usize;
        let n = len.div_ceil(hop);
        let (mut peak, mut rms) = (Vec::with_capacity(n), Vec::with_capacity(n));
        let mut i = 0;
        while i < len {
            let end = (i + hop).min(len);
            let (mut p, mut e) = (0f32, 0f32);
            for j in i..end {
                let f = frame(j);
                p = p.max(f[0].abs()).max(f[1].abs());
                e += f[0] * f[0] + f[1] * f[1];
            }
            peak.push(quant(p));
            rms.push(quant((e / (2 * (end - i)) as f32).sqrt()));
            i = end;
        }
        Table { peak, rms, stem: Default::default() }
    }
    /// The peaks of one separated stem on the same grid as the table.
    pub fn stem_peaks(frames: &[[f32; 2]], rate: f32) -> Vec<u8> {
        let hop = (rate / HZ).round().max(1.0) as usize;
        frames.chunks(hop).map(|c| quant(c.iter().fold(0f32, |m, f| m.max(f[0].abs()).max(f[1].abs())))).collect()
    }
    pub fn seconds(&self) -> f32 {
        self.peak.len() as f32 / HZ
    }
    /// Largest value of `v` over `[t0, t1)` seconds as 0..1, 0 outside the track.
    fn max_in(v: &[u8], t0: f64, t1: f64) -> f32 {
        if t1 <= 0.0 || v.is_empty() {
            return 0.0;
        }
        let a = (t0.max(0.0) * HZ as f64) as usize;
        let b = (((t1 * HZ as f64).ceil()) as usize).max(a + 1).min(v.len());
        if a >= v.len() {
            return 0.0;
        }
        v[a..b].iter().map(|x| dequant(*x)).fold(0.0, f32::max)
    }
}

/// What the picture needs to know that is not in the table.
pub struct Look<'a> {
    /// (low, mid, high) energy around time `t`, any scale; only their proportions are used.
    pub bands: &'a dyn Fn(f64) -> [f32; 3],
    /// Beat period and the time of beat 0, when the grid is trusted.
    pub grid: Option<(f64, f64)>,
    pub stems: bool,
    /// Divides the peaks so a quiet track still fills the picture (1.0 for none).
    pub gain: f32,
    /// Chop mode: (time of slice 1 in seconds, seconds per slice). The next eight slices are tinted in the pad colours.
    pub chop: Option<(f64, f64)>,
}

fn put(px: &mut [u8], w: usize, x: usize, y: usize, c: [f32; 3], a: f32) {
    let o = (y * w + x) * 4;
    for k in 0..3 {
        px[o + k] = (px[o + k] as f32 * (1.0 - a) + c[k] * a).clamp(0.0, 255.0) as u8;
    }
    px[o + 3] = 255;
}

/// Draws a mirrored column of height `amp` (0..1 of the half height) in colour `c`, with an anti-aliased tip.
fn column(px: &mut [u8], w: usize, h: usize, x: usize, amp: f32, c: [f32; 3], alpha: f32) {
    let half = h as f32 / 2.0;
    let len = (amp.clamp(0.0, 1.0) * half).max(0.0);
    let whole = len.floor() as usize;
    for d in 0..whole.min(h / 2) {
        put(px, w, x, h / 2 + d, c, alpha);
        put(px, w, x, (h / 2).saturating_sub(d + 1), c, alpha);
    }
    let frac = len - whole as f32;
    if frac > 0.02 && whole < h / 2 {
        put(px, w, x, h / 2 + whole, c, alpha * frac);
        put(px, w, x, (h / 2).saturating_sub(whole + 1), c, alpha * frac);
    }
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// The zoomed waveform: `span` seconds across `w` pixels centred on `centre`. Returns `w * h * 4` opaque RGBA bytes.
pub fn detail(t: &Table, look: &Look, centre: f64, span: f64, w: usize, h: usize) -> Vec<u8> {
    let mut px = vec![0u8; w * h * 4];
    for i in 0..w * h {
        px[i * 4 + 3] = 255;
    }
    let per_px = span / w as f64;
    // the centre line, so empty space still reads as a track lane
    for x in 0..w {
        put(&mut px, w, x, h / 2, [60.0, 60.0, 60.0], 0.6);
    }
    for x in 0..w {
        let t0 = centre - span / 2.0 + x as f64 * per_px;
        let t1 = t0 + per_px;
        let past = if x < w / 2 { 0.42 } else { 1.0 };
        let peak = (Table::max_in(&t.peak, t0, t1) * look.gain).min(1.0);
        if peak <= 0.0 {
            continue;
        }
        let rms = (Table::max_in(&t.rms, t0, t1) * look.gain).min(peak);
        if look.stems && t.stem.iter().all(|s| !s.is_empty()) {
            // silhouette of the whole mix, then the four stems over it, biggest first so the small ones stay visible
            column(&mut px, w, h, x, peak, [70.0, 70.0, 70.0], 0.55 * past);
            let s: [f32; 4] = std::array::from_fn(|k| (Table::max_in(&t.stem[k], t0, t1) * look.gain).min(1.0));
            let mut order = [0usize, 1, 2, 3];
            order.sort_by(|a, b| s[*b].partial_cmp(&s[*a]).unwrap_or(std::cmp::Ordering::Equal));
            for k in order {
                let c = STEM_COLOURS[k];
                column(&mut px, w, h, x, s[k], [c[0] as f32, c[1] as f32, c[2] as f32], 0.9 * past);
            }
        } else {
            let b = (look.bands)((t0 + t1) / 2.0);
            let top = b[0].max(b[1]).max(b[2]).max(1e-6);
            let rel = [b[0] / top, b[1] / top, b[2] / top];
            // blue is the envelope itself; amber and white are the same shape scaled by how much mid and high there is
            column(&mut px, w, h, x, peak, LOW, 0.95 * past);
            column(&mut px, w, h, x, peak * (0.35 + 0.65 * rel[1]).min(1.0) * 0.92, MID, 0.95 * past);
            column(&mut px, w, h, x, peak * (0.15 + 0.85 * rel[2]).min(1.0) * 0.72, HIGH, 0.95 * past);
            // the RMS core is brighter: the body of the sound inside its transients
            column(&mut px, w, h, x, rms * 0.9, mix(LOW, [255.0, 255.0, 255.0], 0.35), 0.35 * past);
        }
    }
    if let Some((period, anchor)) = look.grid {
        if period > 0.05 {
            let first = ((centre - span / 2.0 - anchor) / period).floor() as i64;
            let last = ((centre + span / 2.0 - anchor) / period).ceil() as i64;
            for n in first..=last {
                let bt = anchor + n as f64 * period;
                let x = ((bt - (centre - span / 2.0)) / per_px).round();
                if x >= 0.0 && (x as usize) < w {
                    let bar = n.rem_euclid(4) == 0;
                    for y in 0..h {
                        if bar || y < h / 7 || y > h - h / 7 {
                            put(&mut px, w, x as usize, y, [255.0, 255.0, 255.0], if bar { 0.38 } else { 0.22 });
                        }
                    }
                }
            }
        }
    }
    if let Some((origin, slice)) = look.chop {
        const PAD: [[f32; 3]; 8] = [[255.0, 59.0, 92.0], [255.0, 138.0, 61.0], [255.0, 199.0, 44.0], [77.0, 227.0, 138.0], [39.0, 211.0, 195.0], [61.0, 155.0, 255.0], [123.0, 107.0, 255.0], [214.0, 92.0, 255.0]];
        for n in 0..8usize {
            let a = ((origin + n as f64 * slice - (centre - span / 2.0)) / per_px).round();
            let b = ((origin + (n + 1) as f64 * slice - (centre - span / 2.0)) / per_px).round();
            for x in (a.max(0.0) as usize)..(b.max(0.0) as usize).min(w) {
                for y in 0..h {
                    put(&mut px, w, x, y, PAD[n], 0.13);
                }
            }
            if a >= 0.0 && (a as usize) < w {
                for y in 0..h {
                    for dx in 0..2usize {
                        if (a as usize) + dx < w {
                            put(&mut px, w, a as usize + dx, y, PAD[n], 1.0);
                        }
                    }
                }
            }
        }
    }
    px
}

/// The whole track in a thin strip: played part in the deck colour, the rest dim.
pub fn overview(t: &Table, tint: [f32; 3], played: f32, w: usize, h: usize) -> Vec<u8> {
    let mut px = vec![0u8; w * h * 4];
    for i in 0..w * h {
        px[i * 4 + 3] = 255;
    }
    let total = t.seconds().max(0.01) as f64;
    for x in 0..w {
        let t0 = x as f64 / w as f64 * total;
        let t1 = (x + 1) as f64 / w as f64 * total;
        let peak = Table::max_in(&t.peak, t0, t1);
        let rms = Table::max_in(&t.rms, t0, t1).min(peak);
        let on = (x as f32 / w as f32) < played;
        column(&mut px, w, h, x, peak.max(0.03), tint, if on { 0.5 } else { 0.18 });
        column(&mut px, w, h, x, rms, tint, if on { 0.85 } else { 0.3 });
    }
    let x = ((played.clamp(0.0, 1.0) * w as f32) as usize).min(w - 1);
    for y in 0..h {
        put(&mut px, w, x, y, [255.0, 255.0, 255.0], 1.0);
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pulse_table() -> Table {
        // 4 s: a loud burst at 1.0-1.1 s, a quiet tone elsewhere
        Table::from_frames(48000 * 4, 48000.0, |i| {
            let t = i as f32 / 48000.0;
            let a = if (1.0..1.1).contains(&t) { 0.9 } else { 0.1 };
            let x = (t * 440.0 * std::f32::consts::TAU).sin() * a;
            [x, x]
        })
    }
    fn look() -> Look<'static> {
        Look { bands: &|_| [1.0, 0.5, 0.2], grid: Some((0.5, 0.0)), stems: false, gain: 1.0, chop: None }
    }

    #[test]
    fn table_has_one_entry_per_two_and_a_half_ms_and_keeps_the_burst() {
        let t = pulse_table();
        assert_eq!(t.peak.len(), 1600);
        assert!(dequant(t.peak[420]) > 0.7 && dequant(t.peak[100]) < 0.2);
    }

    #[test]
    fn a_loud_moment_draws_taller_than_a_quiet_one_and_the_picture_is_opaque() {
        let t = pulse_table();
        let (w, h) = (400, 80);
        let img = detail(&t, &look(), 2.0, 4.0, w, h);
        assert_eq!(img.len(), w * h * 4);
        assert!(img.chunks(4).all(|p| p[3] == 255));
        let lit = |x: usize| (0..h).filter(|y| img[(y * w + x) * 4..(y * w + x) * 4 + 3].iter().any(|v| *v > 40)).count();
        // second 1.05 is at x = (1.05 - 0) / 4 * 400 = 105; second 3.0 is at x = 300 (off a beat line, 0.5 s grid hits 3.0: use 3.2)
        let loud = lit(105);
        let quiet = lit(320);
        assert!(loud > quiet * 3, "{loud} vs {quiet}");
    }

    #[test]
    fn the_past_is_dimmer_than_the_future_for_the_same_sound() {
        let t = Table::from_frames(48000 * 4, 48000.0, |i| {
            let x = (i as f32 * 0.05).sin() * 0.8;
            [x, x]
        });
        let img = detail(&t, &Look { grid: None, ..look() }, 2.0, 2.0, 400, 80);
        let bright = |x: usize| (0..80).map(|y| img[(y * 400 + x) * 4] as u32 + img[(y * 400 + x) * 4 + 2] as u32).max().unwrap();
        assert!(bright(300) > bright(100) + 40);
    }

    #[test]
    fn stems_replace_the_band_colours_and_each_shows_its_own_colour() {
        let mut t = pulse_table();
        let frames: Vec<[f32; 2]> = (0..48000 * 4).map(|i| { let x = (i as f32 * 0.02).sin() * 0.6; [x, x] }).collect();
        t.stem = [Table::stem_peaks(&frames, 48000.0), Table::stem_peaks(&vec![[0.0; 2]; 48000 * 4], 48000.0), Table::stem_peaks(&vec![[0.0; 2]; 48000 * 4], 48000.0), Table::stem_peaks(&vec![[0.0; 2]; 48000 * 4], 48000.0)];
        let img = detail(&t, &Look { stems: true, ..look() }, 2.0, 2.0, 200, 80);
        // right of the playhead, near the centre: the drums stem is orange (r high, b low)
        let o = (40 * 200 + 150) * 4;
        assert!(img[o] > 180 && img[o + 2] < 90, "{:?}", &img[o..o + 3]);
    }

    #[test]
    fn overview_marks_the_playhead_and_dims_the_unplayed_part() {
        let t = pulse_table();
        let img = overview(&t, [61.0, 214.0, 255.0], 0.5, 200, 30);
        let at = |x: usize, y: usize| img[(y * 200 + x) * 4 + 1];
        assert_eq!(at(100, 3), 255, "the playhead column is white");
        assert!(at(20, 15) > at(180, 15), "played is brighter than to come");
    }

    #[test]
    fn nothing_outside_the_track_is_drawn() {
        let t = pulse_table();
        let img = detail(&t, &Look { grid: None, ..look() }, -10.0, 2.0, 100, 40);
        assert!(img.chunks(4).filter(|p| p[0] > 100).count() == 0);
    }
}
