//! Chisel's rules, with no sound and no picture in them: what a zone grid means (the fused frame, the relief, the pose of a
//! hand: height, tilt, openness), how a relief becomes a spectrum, how gestures and takes work and how a scan accumulates.
//!
//! Honest limits, from `docs/DEPTH_IMAGING.md`: each sensor sees a small window (about 19 degrees square, so 7 cm across at
//! 20 cm), the two windows are 16 cm apart and do not overlap below about 48 cm, a grid of up to 5 x 5 zones is measured one
//! zone at a time (a few scans a second), and nothing here has run on a real sensor: the features below are tuned on the
//! simulator's sensor model. "Open" is a proxy (width of what is seen and how rough it is), not a finger count.

use crate::apps::voice_kit::Def;
use crate::zone_sim::{Ambient, ModelCfg};
use crate::zones::*;

pub const P_GRID: usize = 0;
pub const P_BUDGET: usize = 1;
pub const P_DMODE: usize = 2;
pub const P_AMBIENT: usize = 3;
pub const P_XTALK: usize = 4;
pub const P_NOISE: usize = 5;
pub const P_REACH: usize = 6;
pub const P_SMOOTH: usize = 7;
pub const P_VIEW: usize = 8;
pub const P_DISPLAY: usize = 9;
pub const P_GHOST: usize = 10;
pub const P_STAGE: usize = 11;
pub const P_MAP: usize = 12;
pub const P_SCALE: usize = 13;
pub const P_ROOT: usize = 14;
pub const P_LOW: usize = 15;
pub const P_RANGE: usize = 16;
pub const P_GLIDE: usize = 17;
pub const P_BRIGHT: usize = 18;
pub const P_TILT: usize = 19;
pub const P_WIDTH: usize = 20;
pub const P_ECHO: usize = 21;
pub const P_SPACE: usize = 22;
pub const P_GEST: usize = 23;
pub const P_TAKE: usize = 24;
pub const NP: usize = 25;

pub const VIEWS: [&str; 6] = ["MESH", "WIRE", "POINTS", "HEIGHT", "CONTOUR", "SCAN"];
pub const MAPS: [&str; 2] = ["HARMONICS", "SLICES"];
pub const XTALKS: [&str; 2] = ["RAW", "CALIBRATED"];
pub const TAKE_SECS: [f32; 4] = [2.0, 4.0, 6.0, 8.0];
pub const NOISES: [&str; 5] = ["OFF", "HALF", "NORMAL", "1.5X", "DOUBLE"];

const fn d(label: &'static str, min: i32, max: i32, default: i32, step: i32, wrap: bool) -> Def {
    Def { label, min, max, default, step, wrap }
}
/// The settings, in the order of the `P_` indices. Labels are what a patch file and the preset banks call them.
pub static DEFS: [Def; NP] = [
    d("Grid", 0, 3, 3, 1, false),
    d("Pulses", 0, 4, 2, 1, false),
    d("Range mode", 0, 1, 1, 1, true),
    d("Ambient light", 0, 2, 1, 1, true),
    d("Window calibration", 0, 1, 1, 1, true),
    d("Noise", 0, 4, 2, 1, false),
    d("Reach", 20, 80, 45, 5, false),
    d("Smoothing", 0, 9, 4, 1, false),
    d("View", 0, 5, 0, 1, true),
    d("Smooth display", 0, 1, 1, 1, true),
    d("Model truth", 0, 1, 1, 1, true),
    d("Stage", 0, 1, 1, 1, true),
    d("Sculpt", 0, 1, 0, 1, true),
    d("Scale", 0, 16, 7, 1, true),
    d("Root", 0, 11, 0, 1, true),
    d("Low note", 24, 72, 40, 1, false),
    d("Range", 1, 5, 3, 1, false),
    d("Glide", 0, 9, 5, 1, false),
    d("Brightness", 0, 10, 6, 1, false),
    d("Tilt depth", 0, 10, 6, 1, false),
    d("Width", 0, 10, 4, 1, false),
    d("Echo", 0, 10, 3, 1, false),
    d("Space", 0, 10, 4, 1, false),
    d("Gestures", 0, 1, 1, 1, true),
    d("Take length", 0, 3, 2, 1, false),
];

/// The settings the sensor model needs, from a getter.
pub fn model_cfg(get: impl Fn(usize) -> i32) -> ModelCfg {
    ModelCfg {
        grid: Grid::from_index(get(P_GRID)),
        mode: DistMode::from_index(get(P_DMODE)),
        iters_k: ITERS_K[get(P_BUDGET).clamp(0, 4) as usize],
        ambient: Ambient::from_index(get(P_AMBIENT)),
        calibrated: get(P_XTALK) != 0,
        noise: get(P_NOISE).clamp(0, 4) as f32 * 0.5,
        dropout: 1.0,
    }
}

/// The nearest height the playing window starts at (the sensor's own minimum range is 4 cm).
pub const Z_NEAR: f32 = 5.0;

/// Closeness 0..1 of a height `z_cm` in a playing window that ends at `reach_cm`.
pub fn closeness(z_cm: f32, reach_cm: f32) -> f32 {
    if !z_cm.is_finite() {
        return 0.0;
    }
    ((reach_cm - z_cm) / (reach_cm - Z_NEAR).max(1.0)).clamp(0.0, 1.0)
}

// ------------------------------------------------------------------------------------------------ the fused frame

#[derive(Clone, Copy, Default, Debug)]
pub struct Cell {
    pub ok: bool,
    /// The point the zone ranged (cm, device space).
    pub p: [f32; 3],
    pub d_cm: f32,
    /// Signal rate relative to the limit (1 = the weakest return the part accepts).
    pub sig: f32,
}

/// What the two sensors report right now, as points in the device's space.
#[derive(Clone, Copy)]
pub struct Frame {
    pub grid: [Grid; 2],
    pub have: [bool; 2],
    pub cells: [[Cell; MAX_ZONES]; 2],
    pub source: ZoneSource,
    pub mode: DistMode,
    pub iters_k: u16,
    pub seq: [u32; 2],
    /// Frames per second the sensors give.
    pub rate_hz: f32,
}

impl Default for Frame {
    fn default() -> Self {
        Frame { grid: [Grid::G3x3; 2], have: [false; 2], cells: [[Cell::default(); MAX_ZONES]; 2], source: ZoneSource::Model, mode: DistMode::Short, iters_k: 0, seq: [0; 2], rate_hz: 0.0 }
    }
}

impl Frame {
    /// Anything that is not a sane grid is "this sensor is not there".
    pub fn build(r: &[Option<ZoneReading>; 2]) -> Frame {
        let mut f = Frame::default();
        for s in 0..2 {
            let Some(z) = r[s].as_ref().filter(|z| z.is_sane()) else { continue };
            let l = z.layout();
            f.have[s] = true;
            f.grid[s] = z.grid;
            f.seq[s] = z.seq;
            f.source = z.source;
            f.mode = z.mode;
            f.iters_k = z.iters_k;
            f.rate_hz = f.rate_hz.max(1000.0 / (z.frame_ms.max(1)) as f32);
            for k in 0..l.zones() {
                if z.valid(k) {
                    let p = zone_point(s, &l, k, z.dist_mm[k] as f32);
                    if p.iter().all(|v| v.is_finite()) && p[2] > 0.5 {
                        f.cells[s][k] = Cell { ok: true, p, d_cm: z.dist_mm[k] as f32 / 10.0, sig: z.conf[k] as f32 / 255.0 };
                    }
                }
            }
        }
        f
    }
    pub fn any(&self) -> bool {
        self.have[0] || self.have[1]
    }
    pub fn zone_total(&self) -> usize {
        (0..2).filter(|s| self.have[*s]).map(|s| self.grid[s].zones()).sum()
    }
    pub fn valid_count(&self) -> usize {
        (0..2).map(|s| self.cells[s][..self.grid[s].zones()].iter().filter(|c| c.ok).count()).sum()
    }
}

// ------------------------------------------------------------------------------------------------ the relief

pub const RC: usize = 10;
pub const RR: usize = 5;

/// A fixed 10 x 5 grid of closeness (0 = nothing returned) resampled from whatever grid the sensors gave: five columns for
/// each sensor, rows from the far side to the near side. It is in sensor space, so the gap between the two windows is not
/// in it. Resampling is smooth, so it does not add detail the sensors did not have.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Relief {
    pub v: [[f32; RC]; RR],
}
impl Default for Relief {
    fn default() -> Self {
        Relief { v: [[0.0; RC]; RR] }
    }
}

pub fn relief_of(f: &Frame, reach: f32) -> Relief {
    let mut r = Relief::default();
    for s in 0..2 {
        if !f.have[s] {
            continue;
        }
        let (nc, nr) = (f.grid[s].cols(), f.grid[s].rows());
        let at = |i: usize, j: usize| -> f32 {
            let c = &f.cells[s][j * nc + i];
            if c.ok && c.p[2] <= reach {
                closeness(c.p[2], reach)
            } else {
                0.0
            }
        };
        for a in 0..5 {
            let u = a as f32 * (nc - 1) as f32 / 4.0;
            for b in 0..RR {
                let w = b as f32 * (nr - 1) as f32 / (RR - 1) as f32;
                let (i0, j0) = (u.floor() as usize, w.floor() as usize);
                let (i1, j1) = ((i0 + 1).min(nc - 1), (j0 + 1).min(nr - 1));
                let (fx, fy) = (u - i0 as f32, w - j0 as f32);
                let v = at(i0, j0) * (1.0 - fx) * (1.0 - fy) + at(i1, j0) * fx * (1.0 - fy) + at(i0, j1) * (1.0 - fx) * fy + at(i1, j1) * fx * fy;
                r.v[b][s * 5 + a] = v.clamp(0.0, 1.0);
            }
        }
    }
    r
}

// ------------------------------------------------------------------------------------------------ the pose

/// What the hand is doing, from one frame.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Pose {
    pub present: bool,
    /// Mean height above the device, cm.
    pub z_cm: f32,
    /// Closeness 0..1 in the playing window (1 = at the nearest height).
    pub height: f32,
    pub x_cm: f32,
    pub y_cm: f32,
    /// Tilt of the surface seen, degrees: roll positive when the right side is farther, pitch positive when the far side is farther.
    pub roll_deg: f32,
    pub pitch_deg: f32,
    /// 0 closed, 1 open: a proxy from the width of what is seen and how rough it is.
    pub open: f32,
    /// Share of all zones that returned a measurement.
    pub fill: f32,
    pub rough_cm: f32,
    pub span_cm: f32,
    pub zones: u8,
    pub relief: Relief,
}
impl Default for Pose {
    fn default() -> Self {
        Pose { present: false, z_cm: 0.0, height: 0.0, x_cm: 0.0, y_cm: 0.0, roll_deg: 0.0, pitch_deg: 0.0, open: 0.0, fill: 0.0, rough_cm: 0.0, span_cm: 0.0, zones: 0, relief: Relief::default() }
    }
}

impl Pose {
    /// Smoothly moves every number towards `to` by `k` (0..1).
    pub fn approach(&mut self, to: &Pose, k: f32) {
        let k = k.clamp(0.0, 1.0);
        let m = |a: &mut f32, b: f32| *a += (b - *a) * k;
        if to.present && !self.present {
            // a hand that has just arrived takes its place at once, so the first note starts where the hand is
            *self = *to;
            return;
        }
        m(&mut self.z_cm, to.z_cm);
        m(&mut self.height, to.height);
        m(&mut self.x_cm, to.x_cm);
        m(&mut self.y_cm, to.y_cm);
        m(&mut self.roll_deg, to.roll_deg);
        m(&mut self.pitch_deg, to.pitch_deg);
        m(&mut self.open, to.open);
        m(&mut self.fill, to.fill);
        m(&mut self.rough_cm, to.rough_cm);
        m(&mut self.span_cm, to.span_cm);
        for r in 0..RR {
            for c in 0..RC {
                m(&mut self.relief.v[r][c], to.relief.v[r][c]);
            }
        }
        self.present = to.present;
        self.zones = to.zones;
    }

    /// A pose between two (for a take played back between its frames).
    pub fn lerp(a: &Pose, b: &Pose, u: f32) -> Pose {
        let mut p = *a;
        p.approach(b, u);
        p.present = if u < 0.5 { a.present } else { b.present };
        p
    }
}

/// The pose of whatever the sensors see, within `reach` cm.
pub fn pose_of(f: &Frame, reach: f32) -> Pose {
    let mut p = Pose { relief: relief_of(f, reach), ..Default::default() };
    // points inside the playing window
    let mut pts: [([f32; 3], f32); 2 * MAX_ZONES] = [([0.0; 3], 0.0); 2 * MAX_ZONES];
    let mut n = 0;
    let mut zmin = f32::INFINITY;
    for s in 0..2 {
        for k in 0..f.grid[s].zones() {
            let c = &f.cells[s][k];
            if c.ok && c.p[2] <= reach && c.p[2] >= 1.0 {
                let fp = Layout::new(f.grid[s]).footprint_cm(c.p[2]);
                pts[n] = (c.p, fp);
                zmin = zmin.min(c.p[2]);
                n += 1;
            }
        }
    }
    let total = f.zone_total().max(1);
    let min_cells = 2;
    if n < min_cells {
        return p;
    }
    // the nearest surface and what is within 12 cm of it is "the hand"; anything behind is background
    let mut obj = [([0.0f32; 3], 0.0f32); 2 * MAX_ZONES];
    let mut m = 0;
    for q in pts.iter().take(n) {
        if q.0[2] <= zmin + 12.0 {
            obj[m] = *q;
            m += 1;
        }
    }
    if m < min_cells {
        return p;
    }
    let inv = 1.0 / m as f32;
    let (mut sx, mut sy, mut sz) = (0.0, 0.0, 0.0);
    let (mut x_lo, mut x_hi) = (f32::INFINITY, f32::NEG_INFINITY);
    for q in obj.iter().take(m) {
        sx += q.0[0];
        sy += q.0[1];
        sz += q.0[2];
        x_lo = x_lo.min(q.0[0] - q.1 / 2.0);
        x_hi = x_hi.max(q.0[0] + q.1 / 2.0);
    }
    let (mx, my, mz) = (sx * inv, sy * inv, sz * inv);
    // least squares plane z = a x + b y + c
    let (mut sxx, mut sxy, mut syy, mut sxz, mut syz) = (0.0f32, 0.0, 0.0, 0.0, 0.0);
    for q in obj.iter().take(m) {
        let (dx, dy, dz) = (q.0[0] - mx, q.0[1] - my, q.0[2] - mz);
        sxx += dx * dx;
        sxy += dx * dy;
        syy += dy * dy;
        sxz += dx * dz;
        syz += dy * dz;
    }
    let det = sxx * syy - sxy * sxy;
    let (mut a, mut b) = (0.0f32, 0.0f32);
    // a tilt is only measured where the points spread over both directions; elsewhere it is not guessed
    if m >= 4 && det > 1e-3 * (sxx + syy).max(1e-6).powi(2) && sxx > 2.0 && syy > 0.5 {
        a = (sxz * syy - syz * sxy) / det;
        b = (syz * sxx - sxz * sxy) / det;
    } else if m >= 3 && sxx > 4.0 {
        a = sxz / sxx;
    }
    let mut ss = 0.0;
    for q in obj.iter().take(m) {
        let r = q.0[2] - (mz + a * (q.0[0] - mx) + b * (q.0[1] - my));
        ss += r * r;
    }
    let rough = (ss * inv).sqrt();
    let span = (x_hi - x_lo).max(0.0);
    p.present = true;
    p.z_cm = mz;
    p.height = closeness(mz, reach);
    p.x_cm = mx;
    p.y_cm = my;
    p.roll_deg = a.atan().to_degrees().clamp(-45.0, 45.0);
    p.pitch_deg = b.atan().to_degrees().clamp(-45.0, 45.0);
    p.span_cm = span;
    p.rough_cm = rough;
    p.open = (((span - 7.0) / 9.0).clamp(0.0, 1.0) * 0.6 + (rough / 1.4).clamp(0.0, 1.0) * 0.4).clamp(0.0, 1.0);
    p.fill = n as f32 / total as f32;
    p.zones = m.min(255) as u8;
    p
}

// ------------------------------------------------------------------------------------------------ the spectrum

pub const NH: usize = 24;
pub const NS: usize = 5;

/// The spectrum a relief sculpts: `NS` slices of `NH` harmonic amplitudes (0..1, before the engine matches loudness).
/// HARMONICS: the silhouette of the hand seen from the front (the highest point in each of the ten columns) is laid across
/// the 24 harmonics, left to right, over a natural roll-off; the same spectrum fills every slice. SLICES: each of the five
/// rows is its own spectrum, and the engine morphs between them as the hand tilts.
pub fn spectra(relief: &Relief, map: i32, bright: f32, out: &mut [f32; NS * NH]) {
    let tau = 1.7 - 1.2 * bright.clamp(0.0, 1.0);
    let profile = |cols: &[f32; RC], k: usize| -> f32 {
        let pos = (k as f32 / (NH - 1) as f32) * (RC - 1) as f32;
        let (i, fr) = (pos.floor() as usize, pos - pos.floor());
        let j = (i + 1).min(RC - 1);
        cols[i] * (1.0 - fr) + cols[j] * fr
    };
    let mut sil = [0.0f32; RC];
    for c in 0..RC {
        sil[c] = (0..RR).map(|r| relief.v[r][c]).fold(0.0, f32::max);
    }
    for s in 0..NS {
        let cols = if map == 0 { &sil } else { &relief.v[s] };
        for k in 0..NH {
            let p = profile(cols, k).clamp(0.0, 1.0);
            let roll = ((k + 1) as f32).powf(-tau);
            out[s * NH + k] = (0.10 + 0.90 * p.powf(1.2)) * roll;
        }
    }
}

// ------------------------------------------------------------------------------------------------ gestures

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Gesture {
    SweepLeft,
    SweepRight,
    Push,
    Pull,
}
impl Gesture {
    pub fn label(self) -> &'static str {
        match self {
            Gesture::SweepLeft => "SWEEP LEFT",
            Gesture::SweepRight => "SWEEP RIGHT",
            Gesture::Push => "PUSH",
            Gesture::Pull => "PULL",
        }
    }
}

/// Recognises sweeps (sideways) and pushes and pulls (toward and away from the device) in the path of the hand, one sample
/// per new scan. It needs at least three scans inside 0.8 s, so a slow grid cannot make gestures (it says so on screen).
#[derive(Clone, Copy)]
pub struct Gestures {
    t: [f32; 8],
    x: [f32; 8],
    z: [f32; 8],
    n: usize,
    quiet_until: f32,
}
impl Default for Gestures {
    fn default() -> Self {
        Gestures { t: [0.0; 8], x: [0.0; 8], z: [0.0; 8], n: 0, quiet_until: 0.0 }
    }
}
impl Gestures {
    pub const WINDOW_S: f32 = 0.8;
    pub fn clear(&mut self) {
        self.n = 0;
    }
    /// Feed one scan's pose at time `t` (seconds).
    pub fn update(&mut self, p: &Pose, t: f32) -> Option<Gesture> {
        if !p.present || !p.x_cm.is_finite() || !p.z_cm.is_finite() {
            self.n = 0;
            return None;
        }
        if self.n == 8 {
            self.t.copy_within(1.., 0);
            self.x.copy_within(1.., 0);
            self.z.copy_within(1.., 0);
            self.n = 7;
        }
        self.t[self.n] = t;
        self.x[self.n] = p.x_cm;
        self.z[self.n] = p.z_cm;
        self.n += 1;
        // only the samples inside the window
        let first = (0..self.n).find(|i| t - self.t[*i] <= Self::WINDOW_S)?;
        let used = self.n - first;
        if used < 3 || t < self.quiet_until {
            return None;
        }
        let (dx, dz) = (self.x[self.n - 1] - self.x[first], self.z[self.n - 1] - self.z[first]);
        let g = if dx.abs() > 9.0 && dz.abs() < 8.0 {
            Some(if dx > 0.0 { Gesture::SweepRight } else { Gesture::SweepLeft })
        } else if dz < -9.0 && dx.abs() < 9.0 {
            Some(Gesture::Push)
        } else if dz > 9.0 && dx.abs() < 9.0 {
            Some(Gesture::Pull)
        } else {
            None
        };
        if g.is_some() {
            self.quiet_until = t + 0.6;
            self.n = 0;
        }
        g
    }
}

// ------------------------------------------------------------------------------------------------ takes

pub const TAKE_HZ: f32 = 30.0;
pub const TAKE_MAX: usize = (8.0 * TAKE_HZ) as usize;

/// A recorded stretch of poses (up to 8 s at 30 a second), played back in a loop as a source of the same sound and as a
/// modulation source. Allocated once: recording never allocates.
pub struct Take {
    frames: Vec<Pose>,
    pub len: usize,
    pub recording: bool,
    pub playing: bool,
    cap: usize,
    pos: f32,
}
impl Take {
    pub fn new() -> Take {
        Take { frames: vec![Pose::default(); TAKE_MAX], len: 0, recording: false, playing: false, cap: TAKE_MAX, pos: 0.0 }
    }
    pub fn set_seconds(&mut self, s: f32) {
        self.cap = ((s * TAKE_HZ) as usize).clamp(2, TAKE_MAX);
    }
    pub fn start_recording(&mut self) {
        self.len = 0;
        self.recording = true;
        self.playing = false;
    }
    /// Stops recording; a take with fewer than a second of frames is dropped.
    pub fn stop_recording(&mut self) -> bool {
        self.recording = false;
        if (self.len as f32) < TAKE_HZ * 0.5 {
            self.len = 0;
            return false;
        }
        true
    }
    pub fn clear(&mut self) {
        self.len = 0;
        self.recording = false;
        self.playing = false;
        self.pos = 0.0;
    }
    pub fn seconds(&self) -> f32 {
        self.len as f32 / TAKE_HZ
    }
    /// Adds one frame while recording (stops by itself when the take is full).
    pub fn push(&mut self, p: &Pose) {
        if !self.recording {
            return;
        }
        if self.len >= self.cap {
            self.recording = false;
            return;
        }
        self.frames[self.len] = *p;
        self.len += 1;
        if self.len >= self.cap {
            self.recording = false;
        }
    }
    pub fn start_playing(&mut self) -> bool {
        if self.len < 2 {
            return false;
        }
        self.playing = true;
        self.pos = 0.0;
        true
    }
    /// The pose `dt` seconds on, looping.
    pub fn play(&mut self, dt: f32) -> Pose {
        if self.len == 0 {
            return Pose::default();
        }
        self.pos = (self.pos + dt * TAKE_HZ).rem_euclid(self.len as f32);
        let i = self.pos.floor() as usize % self.len;
        let j = (i + 1) % self.len;
        Pose::lerp(&self.frames[i], &self.frames[j], self.pos - self.pos.floor())
    }
    pub fn phase(&self) -> f32 {
        if self.len == 0 {
            0.0
        } else {
            self.pos / self.len as f32
        }
    }
    /// Frame `i` (for the picture's strip).
    pub fn frame(&self, i: usize) -> Option<&Pose> {
        (i < self.len).then(|| &self.frames[i])
    }
}

// ------------------------------------------------------------------------------------------------ the scan

pub const SX: usize = 32;
pub const SY: usize = 20;
/// Cell size, cm. The map covers x from -24 to 24 and y from -15 to 15.
pub const SCELL: f32 = 1.5;

/// A coarse composite of everything the two windows have measured since it was cleared: for each 1.5 cm cell the closest
/// surface seen there. The device cannot move (it has no orientation sensor to tell where it is), so the object moves
/// through the windows; what is not swept is not filled.
#[derive(Clone)]
pub struct ScanMap {
    pub v: [[f32; SX]; SY],
    pub hits: u32,
}
impl ScanMap {
    pub fn new() -> ScanMap {
        ScanMap { v: [[0.0; SX]; SY], hits: 0 }
    }
    pub fn clear(&mut self) {
        *self = ScanMap::new();
    }
    pub fn cell_of(x: f32, y: f32) -> Option<(usize, usize)> {
        let (cx, cy) = ((x + 24.0) / SCELL, (15.0 - y) / SCELL);
        (cx >= 0.0 && cy >= 0.0 && (cx as usize) < SX && (cy as usize) < SY).then(|| (cx as usize, cy as usize))
    }
    /// Deposits every measured zone of a frame at its real footprint.
    pub fn add(&mut self, f: &Frame, reach: f32) {
        for s in 0..2 {
            let l = Layout::new(f.grid[s]);
            for k in 0..f.grid[s].zones() {
                let c = &f.cells[s][k];
                if !c.ok || c.p[2] > reach {
                    continue;
                }
                let (fp, v) = (l.footprint_cm(c.p[2]), closeness(c.p[2], reach));
                let half = (fp / 2.0).max(SCELL * 0.5);
                let mut y = c.p[1] - half;
                while y <= c.p[1] + half {
                    let mut x = c.p[0] - half;
                    while x <= c.p[0] + half {
                        if let Some((cx, cy)) = Self::cell_of(x, y) {
                            if v > self.v[cy][cx] {
                                self.v[cy][cx] = v;
                            }
                        }
                        x += SCELL * 0.5;
                    }
                    y += SCELL * 0.5;
                }
                self.hits += 1;
            }
        }
    }
    /// Share of the map's cells that hold something.
    pub fn filled(&self) -> f32 {
        self.v.iter().flatten().filter(|v| **v > 0.0).count() as f32 / (SX * SY) as f32
    }
}

// ------------------------------------------------------------------------------------------------ what the pose asks of the sound

/// The numbers the audio thread needs, from a pose and the settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Perf {
    pub present: bool,
    /// Continuous MIDI note.
    pub note: f32,
    /// 0..1: how bright (spectral roll-off).
    pub bright: f32,
    /// 0..1: filter position.
    pub cutoff: f32,
    pub pan: f32,
    /// Slice position 0..4.
    pub slice: f32,
}

pub fn perf_of(p: &Pose, low: i32, range_oct: i32, bright_set: f32, tilt_depth: f32, map: i32) -> Perf {
    let roll = (p.roll_deg / 30.0).clamp(-1.0, 1.0);
    let pitch = (p.pitch_deg / 30.0).clamp(-1.0, 1.0);
    let bright = (bright_set * 0.55 + p.open * 0.55).clamp(0.0, 1.0);
    let cutoff = (0.30 + 0.55 * bright + 0.5 * tilt_depth * pitch).clamp(0.05, 1.0);
    let pan = ((p.x_cm / 14.0).clamp(-1.0, 1.0) * 0.45 + roll * tilt_depth * 0.5).clamp(-0.7, 0.7);
    let slice = if map == 1 { (pitch * 0.5 + 0.5) * (NS - 1) as f32 } else { 0.0 };
    Perf { present: p.present, note: low as f32 + 12.0 * range_oct.clamp(1, 5) as f32 * p.height, bright, cutoff, pan, slice }
}

/// A scripted hand for demos, pictures and tests: a slow figure of eight that opens and closes and rolls.
pub fn auto_scene(t: f32, shape: crate::zone_sim::Shape) -> crate::zone_sim::Scene {
    crate::zone_sim::Scene {
        shape,
        pos: [11.0 * (t * 0.55).sin(), 3.5 * (t * 1.1).sin(), 25.0 + 8.0 * (t * 0.37 + 1.0).sin()],
        roll: 0.45 * (t * 0.6 + 0.5).sin(),
        pitch: 0.35 * (t * 0.43).cos(),
        yaw: 0.2 * (t * 0.3).sin(),
        open: 0.5 + 0.5 * (t * 0.71).sin(),
    }
}
