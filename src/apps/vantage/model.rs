//! Vantage's rules, with no sound and no picture in them: what a depth-sensor reading means, how a hand's closeness
//! becomes a pitch, a chord or an arpeggio, and how a hand that comes and goes is tracked.
//!
//! The sensors. The Rove has two time-of-flight depth sensors, one each side of the screen. The firmware gives each one
//! number, 0 = no hand in range, rising to 1 as a hand comes close (`Input::hands`). One number per sensor, no angle,
//! no zones. Everything in this file works on that number. The picture builds its "scans" from the history of it, and
//! says so (docs/VANTAGE.md).

use crate::app::music_scales;
use crate::apps::voice_kit::Def;

/// The settings' indices (the order of `DEFS`).
pub const P_MODE: usize = 0;
pub const P_VOICE: usize = 1;
pub const P_HAND: usize = 2;
pub const P_OTHER: usize = 3;
pub const P_SCALE: usize = 4;
pub const P_ROOT: usize = 5;
pub const P_LOW: usize = 6;
pub const P_RANGE: usize = 7;
pub const P_GLIDE: usize = 8;
pub const P_HOLD: usize = 9;
pub const P_VIEW: usize = 10;
pub const P_CURVE_P: usize = 11;
pub const P_CURVE_O: usize = 12;
pub const P_FAR: usize = 13;
pub const P_NEAR: usize = 14;
pub const P_BRIGHT: usize = 15;
pub const P_VIB: usize = 16;
pub const P_ECHO: usize = 17;
pub const P_SPACE: usize = 18;
pub const P_CHORD: usize = 19;
pub const P_PATTERN: usize = 20;
pub const P_RATE: usize = 21;
pub const P_BPM: usize = 22;
pub const P_OFFSET: usize = 23;
pub const P_DEPTH: usize = 24;
pub const NP: usize = 25;

pub const MODES: [&str; 4] = ["LEAD", "DUET", "CHORD", "ARP"];
pub const VOICES: [&str; 6] = ["SINE", "SAW", "BELL", "PULSE", "CHOIR", "PLUCK"];
pub const HANDS: [&str; 2] = ["LEFT", "RIGHT"];
pub const OTHERS: [&str; 5] = ["VOLUME", "TIMBRE", "BOTH", "SPACE", "MOTION"];
pub const CURVES: [&str; 5] = ["LINEAR", "EASE IN", "EASE OUT", "S-CURVE", "REVERSE"];
pub const HOLDS: [&str; 2] = ["OFF", "LATCH"];
pub const VIEWS: [&str; 5] = ["LIDAR", "CLOUD", "TERRAIN", "AURORA", "RINGS"];
/// Where zone grids come from: whatever the sensors give (AUTO), the simulator's sensor model, or never.
pub const DEPTHS: [&str; 3] = ["AUTO", "MODEL", "OFF"];
pub const CHORDS: [&str; 7] = ["TRIAD", "7TH", "SUS2", "SUS4", "9TH", "POWER", "OPEN"];
pub const PATTERNS: [&str; 5] = ["UP", "DOWN", "UP-DOWN", "RANDOM", "SKIP"];
/// Arpeggio steps, in beats (a beat is a quarter note).
pub const RATES: [(&str, f32); 6] = [("1/4", 1.0), ("1/8", 0.5), ("1/8T", 1.0 / 3.0), ("1/16", 0.25), ("1/16T", 1.0 / 6.0), ("1/32", 0.125)];
pub const GLIDES_MS: [f32; 10] = [0.0, 5.0, 10.0, 20.0, 40.0, 80.0, 150.0, 250.0, 400.0, 700.0];


const fn d(label: &'static str, min: i32, max: i32, default: i32, step: i32, wrap: bool) -> Def {
    Def { label, min, max, default, step, wrap }
}
/// The settings, in the order of the `P_` indices. Labels are what a patch file and the preset banks call them.
pub static DEFS: [Def; NP] = [
    d("Mode", 0, 3, 0, 1, true),
    d("Voice", 0, 5, 0, 1, true),
    d("Pitch hand", 0, 1, 1, 1, true),
    d("Other hand", 0, 4, 1, 1, true),
    d("Scale", 0, SCALE_COUNT - 1, 7, 1, true),
    d("Root", 0, 11, 0, 1, true),
    d("Low note", 24, 72, 48, 1, false),
    d("Range", 1, 5, 2, 1, false),
    d("Glide", 0, 9, 4, 1, false),
    d("Hold", 0, 1, 0, 1, true),
    d("View", 0, 4, 0, 1, true),
    d("Pitch curve", 0, 4, 0, 1, true),
    d("Other curve", 0, 4, 0, 1, true),
    d("Far cut", 0, 9, 1, 1, false),
    d("Near cut", 0, 8, 1, 1, false),
    d("Brightness", 0, 10, 6, 1, false),
    d("Vibrato", 0, 10, 0, 1, false),
    d("Echo", 0, 10, 3, 1, false),
    d("Space", 0, 10, 4, 1, false),
    d("Chord", 0, 6, 0, 1, true),
    d("Pattern", 0, 4, 0, 1, true),
    d("Rate", 0, 5, 1, 1, true),
    d("Tempo", 60, 200, 100, 2, false),
    d("Duet offset", -12, 24, 12, 1, false),
    d("Depth data", 0, 2, 0, 1, true),
];

/// Scale 0 is "FREE" (the pitch is continuous); scale n is `music_scales::SCALE_TYPES[n - 1]`.
pub const SCALE_COUNT: i32 = 17;

pub fn scale_label(v: i32) -> String {
    if v <= 0 {
        "FREE".to_string()
    } else {
        music_scales::SCALE_TYPES[(v as usize - 1) % music_scales::SCALE_TYPES.len()].0.to_uppercase()
    }
}

/// A hand's response curve: a closeness in 0..1 to a position in 0..1.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Curve {
    Linear,
    /// Slow near the far end, fast near the sensor: fine control over the low part of the range.
    EaseIn,
    /// Fast at the far end, slow near the sensor: fine control over the top.
    EaseOut,
    S,
    /// Far is high: the response flipped, so the farther the hand the higher the value.
    Reverse,
}
impl Curve {
    pub fn from_index(i: i32) -> Curve {
        match i {
            1 => Curve::EaseIn,
            2 => Curve::EaseOut,
            3 => Curve::S,
            4 => Curve::Reverse,
            _ => Curve::Linear,
        }
    }
    #[inline]
    pub fn apply(self, v: f32) -> f32 {
        let v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
        match self {
            Curve::Linear => v,
            Curve::EaseIn => v * v,
            Curve::EaseOut => 1.0 - (1.0 - v) * (1.0 - v),
            Curve::S => v * v * (3.0 - 2.0 * v),
            Curve::Reverse => 1.0 - v,
        }
    }
}

/// What the sensor window is: readings under `far` are "no hand", readings over `near` are "as close as it goes".
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Window {
    pub far: f32,
    pub near: f32,
}
impl Window {
    /// From the FAR CUT (0..9) and NEAR CUT (0..8) settings.
    pub fn from_settings(far_cut: i32, near_cut: i32) -> Window {
        Window { far: 0.02 + 0.03 * far_cut.clamp(0, 9) as f32, near: 1.0 - 0.04 * near_cut.clamp(0, 8) as f32 }
    }
    /// A reading in 0..1 spread over the window: 0 at `far`, 1 at `near`.
    #[inline]
    pub fn norm(&self, raw: f32) -> f32 {
        let raw = sane(raw);
        ((raw - self.far) / (self.near - self.far).max(0.05)).clamp(0.0, 1.0)
    }
}

/// A reading as the rest of the code may trust it: anything that is not a finite number is "no hand".
#[inline]
pub fn sane(raw: f32) -> f32 {
    if raw.is_finite() {
        raw.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// One hand as the engine follows it: presence with a little hysteresis and a debounce (a sensor drops single readings
/// now and then), and a smoothed position. Plain numbers, so it runs on the audio thread.
#[derive(Clone, Copy, Debug)]
pub struct HandTrack {
    pub present: bool,
    /// The window-normalised closeness, smoothed, 0..1.
    pub v: f32,
    /// Seconds the reading has been under the threshold while `present` (the debounce).
    gap: f32,
    smooth: f32,
}
/// A reading must stay absent this long before the hand counts as gone.
pub const DEBOUNCE_S: f32 = 0.06;
/// The smoothing of a reading, in seconds (one pole).
pub const SMOOTH_S: f32 = 0.012;

impl HandTrack {
    pub const fn new() -> HandTrack {
        HandTrack { present: false, v: 0.0, gap: 0.0, smooth: 0.0 }
    }
    /// Steps by `dt` seconds with the raw reading. Returns whether the hand is present now.
    pub fn update(&mut self, raw: f32, dt: f32, w: &Window) -> bool {
        let raw = sane(raw);
        let on_level = w.far + 0.012;
        let off_level = w.far;
        if self.present {
            if raw <= off_level {
                self.gap += dt;
                if self.gap >= DEBOUNCE_S {
                    self.present = false;
                    self.gap = 0.0;
                }
            } else {
                self.gap = 0.0;
            }
        } else if raw > on_level {
            self.present = true;
            self.gap = 0.0;
            // a hand arriving starts where it is, not at the far end
            self.smooth = raw;
        }
        if self.present {
            // while the debounce runs the last good reading stands
            if raw > off_level {
                let k = 1.0 - (-dt / SMOOTH_S).exp();
                self.smooth += (raw - self.smooth) * k;
            }
            self.v = w.norm(self.smooth);
        } else {
            self.v = 0.0;
            self.smooth = 0.0;
        }
        self.present
    }
    pub fn clear(&mut self) {
        *self = HandTrack::new();
    }
}
impl Default for HandTrack {
    fn default() -> Self {
        HandTrack::new()
    }
}

/// The notes of a scale on a root as a bit set over MIDI notes 0..127 (bit n = note n is in the scale).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ScaleMask(pub u128);

impl ScaleMask {
    /// `scale` as the setting counts it (0 = free: every note).
    pub fn new(scale: i32, root: i32) -> ScaleMask {
        if scale <= 0 {
            return ScaleMask(u128::MAX);
        }
        let iv = music_scales::intervals(scale as usize - 1);
        let mut bits = 0u128;
        for n in 0..128 {
            let pc = (n as i32 - root).rem_euclid(12);
            if iv.contains(&pc) {
                bits |= 1u128 << n;
            }
        }
        ScaleMask(bits)
    }
    #[inline]
    pub fn has(&self, note: i32) -> bool {
        (0..128).contains(&note) && (self.0 >> note) & 1 == 1
    }
    pub fn count_in(&self, lo: i32, hi: i32) -> usize {
        (lo.max(0)..=hi.min(127)).filter(|n| self.has(*n)).count()
    }
    /// The in-scale note nearest `x` (semitones, may be fractional); ties go up.
    pub fn nearest(&self, x: f32) -> i32 {
        let x = if x.is_finite() { x.clamp(0.0, 127.0) } else { 60.0 };
        let c = x.round() as i32;
        for d in 0..12 {
            let (up, down) = (c + d, c - d);
            let (u, dn) = (self.has(up), self.has(down));
            match (u, dn) {
                (true, true) => {
                    // the nearer one by the real distance
                    return if (up as f32 - x).abs() <= (x - down as f32).abs() { up } else { down };
                }
                (true, false) => return up,
                (false, true) => return down,
                _ => {}
            }
        }
        c
    }
    /// The in-scale note `steps` scale steps above `from` (negative: below). `from` need not be in the scale.
    pub fn step(&self, from: i32, steps: i32) -> i32 {
        let mut n = if self.has(from) { from } else { self.nearest(from as f32) };
        let dir = if steps >= 0 { 1 } else { -1 };
        let mut left = steps.abs();
        while left > 0 {
            let mut m = n + dir;
            while (0..128).contains(&m) && !self.has(m) {
                m += dir;
            }
            if !(0..128).contains(&m) {
                break;
            }
            n = m;
            left -= 1;
        }
        n
    }
}

/// The pitch a hand asks for: closeness `v` (0..1, already through the window) over `range` octaves from `low`.
pub fn pitch_of(v: f32, curve: Curve, low: i32, range_oct: i32) -> f32 {
    low as f32 + 12.0 * range_oct.clamp(1, 5) as f32 * curve.apply(v)
}

/// A scale quantiser with hysteresis: the held note changes only when the hand is clearly nearer the new one.
pub fn quantise(mask: &ScaleMask, semis: f32, held: Option<i32>) -> i32 {
    let q = mask.nearest(semis);
    match held {
        Some(h) if h != q && mask.has(h) => {
            // stay on `h` until the hand is 0.15 of a semitone further past the halfway point
            let (dh, dq) = ((semis - h as f32).abs(), (semis - q as f32).abs());
            if dh <= dq + 0.15 {
                h
            } else {
                q
            }
        }
        _ => q,
    }
}

/// The notes (MIDI) of a chord of `kind` on the scale, rooted at `root_note`. Returns how many (1..=4).
/// Diatonic stacking by scale steps; a chromatic or free scale uses fixed semitone templates.
pub fn chord_notes(mask: &ScaleMask, scale: i32, root_note: i32, kind: i32, spread: bool, out: &mut [i32; 4]) -> usize {
    // diatonic steps and semitone templates for each kind: TRIAD 7TH SUS2 SUS4 9TH POWER OPEN
    const STEPS: [[i32; 4]; 7] = [[0, 2, 4, 0], [0, 2, 4, 6], [0, 1, 4, 0], [0, 3, 4, 0], [0, 2, 4, 8], [0, 4, 7, 0], [0, 4, 9, 0]];
    const COUNT: [usize; 7] = [3, 4, 3, 3, 4, 2, 3];
    const SEMIS: [[i32; 4]; 7] = [[0, 4, 7, 0], [0, 4, 7, 11], [0, 2, 7, 0], [0, 5, 7, 0], [0, 4, 7, 14], [0, 7, 12, 0], [0, 7, 16, 0]];
    let k = kind.clamp(0, 6) as usize;
    let n = COUNT[k];
    let fixed = scale <= 1; // free or chromatic
    for i in 0..n {
        out[i] = if fixed {
            root_note + SEMIS[k][i]
        } else if k == 5 {
            // POWER: root and fifth (scale step 4)
            [root_note, mask.step(root_note, 4), 0, 0][i]
        } else if k == 6 {
            // OPEN: root, fifth, and the third a ninth up (an open voicing)
            [root_note, mask.step(root_note, 4), mask.step(root_note, 2) + 12, 0][i]
        } else {
            mask.step(root_note, STEPS[k][i])
        };
        out[i] = out[i].clamp(0, 127);
    }
    if spread && n >= 3 {
        // the second note an octave up: a wider voicing
        out[1] = (out[1] + 12).min(127);
    }
    out[..n].sort_unstable();
    n
}

/// The order an arpeggio visits `len` notes: the index at step `step`. `rng` is a xorshift state for RANDOM.
pub fn arp_index(pattern: i32, step: u32, len: usize, rng: &mut u32) -> usize {
    let len = len.max(1);
    let s = step as usize;
    match pattern {
        1 => len - 1 - (s % len),
        2 => {
            // up and back, without playing the end notes twice
            if len == 1 {
                0
            } else {
                let period = 2 * (len - 1);
                let p = s % period;
                if p < len {
                    p
                } else {
                    period - p
                }
            }
        }
        3 => {
            if *rng == 0 {
                *rng = 0x9E37_79B9;
            }
            *rng ^= *rng << 13;
            *rng ^= *rng >> 17;
            *rng ^= *rng << 5;
            (*rng as usize) % len
        }
        4 => {
            // SKIP: 0 2 1 3 ... (every other note, then the ones between)
            let order = [0usize, 2, 1, 3, 2, 4, 3, 5];
            order[s % order.len()] % len
        }
        _ => s % len,
    }
}

/// Fills `out` with the arpeggio's notes: the chord, then the chord an octave up. Returns the count (up to 8).
pub fn arp_notes(mask: &ScaleMask, scale: i32, root_note: i32, kind: i32, out: &mut [i32; 8]) -> usize {
    let mut c = [0i32; 4];
    let n = chord_notes(mask, scale, root_note, kind, false, &mut c);
    let mut m = 0;
    for oct in 0..2 {
        for note in c.iter().take(n) {
            let v = *note + 12 * oct;
            if v <= 127 && m < 8 {
                out[m] = v;
                m += 1;
            }
        }
    }
    m
}

/// One step of an arpeggio at `bpm` and `rate_index`, in samples.
pub fn arp_step_samples(bpm: i32, rate_index: i32, sr: f32, speed: f32) -> f32 {
    let beats = RATES[rate_index.clamp(0, 5) as usize].1;
    (60.0 / bpm.clamp(30, 300) as f32 * beats * sr / speed.clamp(0.25, 4.0)).max(1.0)
}

/// The arpeggio's step rate when the hand sets it: closer is faster, over 0.5x to 2x of the set rate.
pub fn motion_speed(v: f32) -> f32 {
    0.5 * 4f32.powf(v.clamp(0.0, 1.0))
}

/// Name of a note, "C4" (MIDI 60). Flats are not used.
pub fn note_name(n: i32) -> String {
    crate::util::note_name(n)
}

/// The note name without its octave.
pub fn pitch_class_name(n: i32) -> &'static str {
    music_scales::ROOT_NAMES[n.rem_euclid(12) as usize]
}

/// A hue (0..1) for a pitch: the circle of fifths round the colour wheel, so a perfect fifth is a clear step in colour
/// and the notes of one key sit together.
pub fn hue_of(note: f32) -> f32 {
    let pc = note.rem_euclid(12.0);
    ((pc * 7.0).rem_euclid(12.0)) / 12.0
}

/// Hue, saturation and value to 0xRRGGBB.
pub fn hsv(h: f32, s: f32, v: f32) -> u32 {
    let h = (h.rem_euclid(1.0)) * 6.0;
    let i = h.floor();
    let f = h - i;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    let (r, g, b) = match i as i32 % 6 {
        0 => (v, t, p),
        1 => (q, v, p),
        2 => (p, v, t),
        3 => (p, q, v),
        4 => (t, p, v),
        _ => (v, p, q),
    };
    (((r * 255.0) as u32) << 16) | (((g * 255.0) as u32) << 8) | (b * 255.0) as u32
}

/// A ring of the last `N` readings of one hand (for the picture's history; the UI thread's, not the audio's).
#[derive(Clone)]
pub struct Trace<const N: usize> {
    pub v: [f32; N],
    pub s: [f32; N],
    head: usize,
    pub filled: usize,
}
impl<const N: usize> Trace<N> {
    pub fn new() -> Trace<N> {
        Trace { v: [0.0; N], s: [0.0; N], head: 0, filled: 0 }
    }
    /// Adds a reading (closeness 0..1, and the pitch it asked for, semitones). A negative `v` (or NaN) is "no hand".
    pub fn push(&mut self, v: f32, semis: f32) {
        self.v[self.head] = if v.is_finite() && v >= 0.0 { v.min(1.0) } else { -1.0 };
        self.s[self.head] = if semis.is_finite() { semis } else { 0.0 };
        self.head = (self.head + 1) % N;
        self.filled = (self.filled + 1).min(N);
    }
    /// The reading `age` steps ago (0 = the newest), as (closeness, pitch); closeness is -1 where there was no hand.
    pub fn ago(&self, age: usize) -> (f32, f32) {
        if age >= self.filled {
            return (-1.0, 0.0);
        }
        let i = (self.head + N - 1 - age) % N;
        (self.v[i], self.s[i])
    }
    pub fn clear(&mut self) {
        *self = Trace::new();
    }
}
impl<const N: usize> Default for Trace<N> {
    fn default() -> Self {
        Trace::new()
    }
}
