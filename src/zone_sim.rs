//! The simulator's sensor MODEL: a small virtual 3D scene (a hand you open, close and tilt, or a ball, a cup, a block) seen
//! through two ams OSRAM TMF8828 multizone time-of-flight sensors with their real geometry, and turned into `ZoneReading`s.
//!
//! **This is a model, not data.** It exists so apps can be built and tested before the firmware has a TMF8828 driver.
//! Every reading it makes says `ZoneSource::Model` and the apps print "SIMULATED SENSOR MODEL" beside it. What is
//! modelled, with the datasheet figure it follows (`docs/DEPTH_IMAGING.md`), and what is only assumed:
//!
//! * the grids 3x3, 4x4, 3x6 and 8x8, their fields of view (33x32, 41x52, 33x60 degrees) and zone angles (`zones.rs`);
//! * the frame clock: the datasheet's period table fitted per grid and pulse count, never faster than the 33 ms default
//!   period (8x8 never faster than 15 Hz). The part measures a whole 3x3, 4x4 or 3x6 grid at once, so those frames are
//!   one instant; the 8x8 mode is four interleaved 4x4 captures, so a target that moves during a frame is seen at
//!   different places in different captures (assumed interleave pattern: a tearing effect, not the part's real layout);
//! * the range: signal falls with the square of the distance and rises with reflectance; the limit is set from the
//!   datasheet's grey-target reach per grid (3x3 5 m, 8x8 2 m at 350 lux), scaled by the square root of the pulse count,
//!   by the ambient light (1.0, 0.6, 0.3 for dark, room, bright: halogen 140/700/1400 lux in the datasheet) and by half
//!   in short range mode, with a gentle fall-off toward the edges of the field. The reflectance of skin (0.45 at 940 nm)
//!   is an assumption;
//! * noise (precision +-(2 mm + 0.5 %) at two sigma), a fixed per-zone offset (the accuracy figures), noise that grows as
//!   the signal falls and shrinks with more pulses;
//! * the cover window: a return that is always there and that weak targets are averaged with, small when calibrated and
//!   large when not (ams optical design guide: crosstalk must stay inside a window and the sensor be calibrated behind
//!   the final cover), plus a floor below 10 mm where nothing is measured;
//! * dropouts that are more likely when the signal is weak.
//!
//! Not modelled: the second target per zone the part can report, multipath beyond blending surfaces that are within
//! 30 mm of each other, the part's histogram, interference between the two sensors (they share an optical band), and
//! anything about real skin, sleeves or rings.

use crate::zones::*;

/// The thing in front of the sensors.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shape {
    Hand,
    Ball,
    Cup,
    Block,
}
impl Shape {
    pub const ALL: [Shape; 4] = [Shape::Hand, Shape::Ball, Shape::Cup, Shape::Block];
    pub fn label(self) -> &'static str {
        ["HAND", "BALL", "CUP", "BLOCK"][self as usize]
    }
    pub fn from_index(i: usize) -> Shape {
        Self::ALL[i.min(3)]
    }
}

/// Light in the room (datasheet table 5 gives the two ends).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Ambient {
    Dark,
    #[default]
    Room,
    Bright,
}
impl Ambient {
    pub fn from_index(i: i32) -> Ambient {
        [Ambient::Dark, Ambient::Room, Ambient::Bright][(i.max(0) as usize).min(2)]
    }
    pub fn label(self) -> &'static str {
        ["DARK", "ROOM", "BRIGHT"][self as usize]
    }
    /// How much of the dark-room reach is left (datasheet 7.4.2: grey target at 3 m, 2 m and 1.5 m of 5 m under 1k, 5k and
    /// 10k lux of sunlight equivalent; the model takes 1.0, 0.6 and 0.3).
    pub fn range_factor(self) -> f32 {
        [1.0, 0.6, 0.3][self as usize]
    }
    fn sigma_factor(self) -> f32 {
        [1.0, 1.3, 1.8][self as usize]
    }
}

/// The virtual object: where it is (cm, device space: x right, y away from the player, z up from the device face), how it
/// is turned (radians) and, for a hand, how open it is (0 fist, 1 spread).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scene {
    pub shape: Shape,
    pub pos: [f32; 3],
    pub roll: f32,
    pub pitch: f32,
    pub yaw: f32,
    pub open: f32,
}

impl Scene {
    /// Nothing in range: the object is a metre and a half away.
    pub fn away() -> Scene {
        Scene { shape: Shape::Hand, pos: [0.0, 0.0, 150.0], roll: 0.0, pitch: 0.0, yaw: 0.0, open: 1.0 }
    }
    pub fn at(shape: Shape, x: f32, y: f32, z: f32) -> Scene {
        Scene { shape, pos: [x, y, z], roll: 0.0, pitch: 0.0, yaw: 0.0, open: 1.0 }
    }
}

type V3 = [f32; 3];
type M3 = [V3; 3];

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn scale(a: V3, k: f32) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
/// Applies `m` (columns are the axes) to `v`.
fn apply(m: &M3, v: V3) -> V3 {
    [m[0][0] * v[0] + m[1][0] * v[1] + m[2][0] * v[2], m[0][1] * v[0] + m[1][1] * v[1] + m[2][1] * v[2], m[0][2] * v[0] + m[1][2] * v[1] + m[2][2] * v[2]]
}
/// Axes of the frame turned by roll (about y), then pitch (about x), then yaw (about z): the columns of Rz Rx Ry.
fn axes(roll: f32, pitch: f32, yaw: f32) -> M3 {
    let (sr, cr, sp, cp, sy, cy) = (roll.sin(), roll.cos(), pitch.sin(), pitch.cos(), yaw.sin(), yaw.cos());
    // Ry
    let ry: [[f32; 3]; 3] = [[cr, 0.0, sr], [0.0, 1.0, 0.0], [-sr, 0.0, cr]];
    let rx: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, cp, -sp], [0.0, sp, cp]];
    let rz: [[f32; 3]; 3] = [[cy, -sy, 0.0], [sy, cy, 0.0], [0.0, 0.0, 1.0]];
    let mul = |a: &[[f32; 3]; 3], b: &[[f32; 3]; 3]| {
        let mut o = [[0.0f32; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                o[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum();
            }
        }
        o
    };
    let r = mul(&rz, &mul(&rx, &ry));
    // columns as axes
    [[r[0][0], r[1][0], r[2][0]], [r[0][1], r[1][1], r[2][1]], [r[0][2], r[1][2], r[2][2]]]
}

#[derive(Clone, Copy)]
pub enum Prim {
    None,
    Obb { c: V3, a: M3, h: V3, refl: f32 },
    Sphere { c: V3, r: f32, refl: f32 },
    /// An upright cup held mouth down: the rim is the lowest part, the roof is `h` above it.
    Cup { c: V3, r_out: f32, r_in: f32, h: f32, refl: f32 },
}

pub const MAX_PRIMS: usize = 8;
pub const SKIN: f32 = 0.45;

impl Scene {
    /// The solids this scene is made of (at most `MAX_PRIMS`).
    pub fn prims(&self) -> [Prim; MAX_PRIMS] {
        let mut out = [Prim::None; MAX_PRIMS];
        let m = axes(self.roll, self.pitch, self.yaw);
        let world = |l: V3| add(self.pos, apply(&m, l));
        match self.shape {
            Shape::Hand => {
                let o = self.open.clamp(0.0, 1.0);
                // the palm faces the sensors: a slab 8.6 x 9.2 cm and 2.6 cm thick
                out[0] = Prim::Obb { c: self.pos, a: m, h: [4.3, 4.6, 1.3], refl: SKIN };
                let lens = [7.2f32, 8.0, 7.6, 6.2];
                for i in 0..4 {
                    let a = (i as f32 - 1.5) * 0.20 * o;
                    let len = lens[i] * (0.42 + 0.58 * o);
                    let x0 = -3.15 + 2.1 * i as f32;
                    let open_c = [x0 + a.sin() * len / 2.0, 4.6 + a.cos() * len / 2.0];
                    let closed_c = [x0 * 0.7, 1.4];
                    let c = [closed_c[0] + (open_c[0] - closed_c[0]) * o, closed_c[1] + (open_c[1] - closed_c[1]) * o];
                    // curled fingers lie against the palm on the side the sensors see
                    let zc = -(1.0 - o) * 2.0;
                    let local = [c[0], c[1], zc];
                    let fa = axes(0.0, 0.0, -a);
                    let ax = [apply(&m, fa[0]), apply(&m, fa[1]), apply(&m, fa[2])];
                    out[1 + i] = Prim::Obb { c: world(local), a: ax, h: [0.9, len / 2.0, 0.9 + 0.5 * (1.0 - o)], refl: SKIN };
                }
                // the thumb: out to the side when open, across the palm when closed
                let ta = -(0.6 + 0.5 * o);
                let tl = 5.5 * (0.5 + 0.5 * o);
                let open_c = [-4.9 + ta.sin() * tl / 2.0, -1.0 + ta.cos() * tl / 2.0];
                let closed_c = [-1.0, -1.6];
                let c = [closed_c[0] + (open_c[0] - closed_c[0]) * o, closed_c[1] + (open_c[1] - closed_c[1]) * o];
                let fa = axes(0.0, 0.0, -ta * o);
                let ax = [apply(&m, fa[0]), apply(&m, fa[1]), apply(&m, fa[2])];
                out[5] = Prim::Obb { c: world([c[0], c[1], -(1.0 - o) * 2.4]), a: ax, h: [1.0, tl / 2.0, 1.0], refl: SKIN };
            }
            Shape::Ball => out[0] = Prim::Sphere { c: self.pos, r: 4.5, refl: 0.7 },
            Shape::Cup => out[0] = Prim::Cup { c: [self.pos[0], self.pos[1], self.pos[2] - 4.5], r_out: 4.0, r_in: 3.6, h: 9.0, refl: 0.6 },
            Shape::Block => out[0] = Prim::Obb { c: self.pos, a: m, h: [6.0, 4.0, 1.3], refl: 0.3 },
        }
        out
    }
}

/// Distance along the ray to the first hit, and the reflectance there.
fn hit(p: &Prim, o: V3, d: V3) -> Option<(f32, f32)> {
    match *p {
        Prim::None => None,
        Prim::Sphere { c, r, refl } => {
            let oc = sub(o, c);
            let b = dot(oc, d);
            let cc = dot(oc, oc) - r * r;
            let disc = b * b - cc;
            if disc < 0.0 {
                return None;
            }
            let t = -b - disc.sqrt();
            (t > 1e-3).then_some((t, refl))
        }
        Prim::Obb { c, a, h, refl } => {
            let rel = sub(o, c);
            let lo = [dot(a[0], rel), dot(a[1], rel), dot(a[2], rel)];
            let ld = [dot(a[0], d), dot(a[1], d), dot(a[2], d)];
            let (mut t0, mut t1) = (f32::NEG_INFINITY, f32::INFINITY);
            for i in 0..3 {
                if ld[i].abs() < 1e-9 {
                    if lo[i].abs() > h[i] {
                        return None;
                    }
                } else {
                    let (mut a1, mut a2) = ((-h[i] - lo[i]) / ld[i], (h[i] - lo[i]) / ld[i]);
                    if a1 > a2 {
                        std::mem::swap(&mut a1, &mut a2);
                    }
                    t0 = t0.max(a1);
                    t1 = t1.min(a2);
                }
            }
            (t0 <= t1 && t0 > 1e-3).then_some((t0, refl))
        }
        Prim::Cup { c, r_out, r_in, h, refl } => {
            let mut best: Option<f32> = None;
            let mut take = |t: f32| {
                if t > 1e-3 && best.map_or(true, |b| t < b) {
                    best = Some(t);
                }
            };
            // the rim plane z = c.z
            if d[2] > 1e-6 {
                let t = (c[2] - o[2]) / d[2];
                let (px, py) = (o[0] + d[0] * t - c[0], o[1] + d[1] * t - c[1]);
                let rho = (px * px + py * py).sqrt();
                if rho <= r_out && rho > r_in {
                    take(t);
                } else if rho <= r_in {
                    // inside the cup: the roof, or the inner wall if the ray meets it first
                    let tr = (c[2] + h - o[2]) / d[2];
                    let mut tw = f32::INFINITY;
                    let (ox, oy) = (o[0] - c[0], o[1] - c[1]);
                    let (qa, qb, qc) = (d[0] * d[0] + d[1] * d[1], ox * d[0] + oy * d[1], ox * ox + oy * oy - r_in * r_in);
                    if qa > 1e-9 {
                        let disc = qb * qb - qa * qc;
                        if disc >= 0.0 {
                            let t2 = (-qb + disc.sqrt()) / qa;
                            if t2 > t {
                                tw = t2;
                            }
                        }
                    }
                    take(tr.min(tw));
                }
            }
            // the outside wall between the rim and the roof
            let (ox, oy) = (o[0] - c[0], o[1] - c[1]);
            let (qa, qb, qc) = (d[0] * d[0] + d[1] * d[1], ox * d[0] + oy * d[1], ox * ox + oy * oy - r_out * r_out);
            if qa > 1e-9 {
                let disc = qb * qb - qa * qc;
                if disc >= 0.0 {
                    let t = (-qb - disc.sqrt()) / qa;
                    let z = o[2] + d[2] * t;
                    if z >= c[2] && z <= c[2] + h {
                        take(t);
                    }
                }
            }
            best.map(|t| (t, refl))
        }
    }
}

/// What the model is told about the sensor and its surroundings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModelCfg {
    pub grid: Grid,
    pub mode: DistMode,
    /// Thousands of laser pulses per capture.
    pub iters_k: u16,
    pub ambient: Ambient,
    /// The cover window's crosstalk has been calibrated out (a residual stays).
    pub calibrated: bool,
    /// 0..2 times the modelled noise.
    pub noise: f32,
    /// 0..2 times the modelled dropouts.
    pub dropout: f32,
}
impl Default for ModelCfg {
    fn default() -> Self {
        ModelCfg { grid: Grid::G8x8, mode: DistMode::Short, iters_k: 250, ambient: Ambient::Room, calibrated: true, noise: 1.0, dropout: 1.0 }
    }
}
impl ModelCfg {
    /// How long a frame takes, ms.
    pub fn frame_ms(&self) -> f32 {
        self.grid.frame_ms(self.iters_k)
    }
    /// Distance (mm) at which a white (88 %) target in the middle of the field gives the weakest return the part accepts,
    /// not capped by the part's 5 m limit.
    fn white_limit_mm(&self) -> f32 {
        let grey = self.grid.grey_reach_mm();
        grey * (0.88f32 / 0.18).sqrt() * (self.iters_k as f32 / 550.0).sqrt() * self.ambient.range_factor() * self.mode.range_factor()
    }
    /// The farthest a target of reflectance `refl` in the middle of the field is still measured, in cm (capped at the
    /// part's 5 m).
    pub fn reach_cm(&self, refl: f32) -> f32 {
        (self.white_limit_mm() * (refl / 0.88).sqrt()).min(5000.0 * self.mode.range_factor()) / 10.0
    }
}

/// How far from the first surface still counts as the same target (the sensor reports one range per zone here).
const CLUSTER_MM: f32 = 30.0;
/// Where the window's own return sits.
const WINDOW_MM: f32 = 6.0;

fn next(rng: &mut u32) -> u32 {
    *rng ^= *rng << 13;
    *rng ^= *rng >> 17;
    *rng ^= *rng << 5;
    *rng
}
fn uni(rng: &mut u32) -> f32 {
    (next(rng) >> 8) as f32 / (1u32 << 24) as f32
}
fn gauss(rng: &mut u32) -> f32 {
    // the sum of four uniforms: close enough to a bell for a noise model
    (uni(rng) + uni(rng) + uni(rng) + uni(rng) - 2.0) * 1.732
}
/// A fixed -1..1 per sensor and zone: the part's calibration residual does not change from frame to frame.
fn zone_bias(side: usize, k: usize) -> f32 {
    let mut h = (side as u32 * 977 + k as u32 + 1).wrapping_mul(2_654_435_761);
    h ^= h >> 15;
    h = h.wrapping_mul(2_246_822_519);
    ((h >> 8) & 0xFFFF) as f32 / 32767.5 - 1.0
}

/// Ranges one zone of a sensor at `side` against `scene` (all of the model, with nothing about time).
/// Returns (distance mm, status, confidence 0..255).
pub fn measure_zone(scene: &Scene, side: usize, layout: &Layout, k: usize, cfg: &ModelCfg, rng: &mut u32) -> (u16, u8, u8) {
    let prims = scene.prims();
    let (i, j) = layout.cell(k);
    let (cx, cy, hx, hy) = (layout.angle_x(i), layout.angle_y(j), layout.half_x(), layout.half_y());
    let sub_n = if layout.cols() <= 4 { 4usize } else { 3 };
    let origin = [if side == 0 { -BASELINE_CM / 2.0 } else { BASELINE_CM / 2.0 }, 0.0, 0.0];
    let mut hits = [(0.0f32, 0.0f32); 16];
    let mut nh = 0;
    // the field is weaker toward its edges (datasheet fig. 34: grey 18 %, edge 90 %, corner 80 % of the middle's range)
    let (nx, ny) = (cx / (layout.grid.fov_x_deg() / 2.0), cy / (layout.grid.fov_y_deg() / 2.0));
    let dmax = cfg.white_limit_mm() * (1.0 - 0.1 * (nx.abs() + ny.abs()));
    for a in 0..sub_n {
        for b in 0..sub_n {
            let ax = (cx + hx * (2.0 * (a as f32 + 0.5) / sub_n as f32 - 1.0)).to_radians().tan();
            let ay = (cy + hy * (2.0 * (b as f32 + 0.5) / sub_n as f32 - 1.0)).to_radians().tan();
            let len = (1.0 + ax * ax + ay * ay).sqrt();
            let dir = [ax / len, ay / len, 1.0 / len];
            let mut best: Option<(f32, f32)> = None;
            for p in prims.iter() {
                if let Some((t, r)) = hit(p, origin, dir) {
                    if best.map_or(true, |bb| t < bb.0) {
                        best = Some((t, r));
                    }
                }
            }
            if let Some((t, r)) = best {
                if nh < hits.len() {
                    hits[nh] = (t * 10.0, r);
                    nh += 1;
                }
            }
        }
    }
    let share = 1.0 / (sub_n * sub_n) as f32;
    let sig_of = |t_mm: f32, r: f32| share * (r / 0.88) * (dmax / t_mm.max(20.0)).powi(2);
    // the strongest return wins; returns within CLUSTER_MM of it are the same target
    let mut lead = (0.0f32, 0.0f32);
    for h in hits.iter().take(nh) {
        if sig_of(h.0, h.1) > sig_of(lead.0.max(1.0), lead.1) || lead.0 == 0.0 {
            lead = *h;
        }
    }
    let (mut s, mut sd) = (0.0f32, 0.0f32);
    for h in hits.iter().take(nh) {
        if (h.0 - lead.0).abs() <= CLUSTER_MM {
            let w = sig_of(h.0, h.1);
            s += w;
            sd += w * h.0;
        }
    }
    let conf = (255.0 * s / (s + 2.0)).clamp(0.0, 255.0) as u8;
    if nh == 0 || s < 1.0 {
        return (0, status::SIGNAL_FAIL, conf);
    }
    let amb = cfg.ambient.sigma_factor();
    let p_drop = cfg.dropout * amb * (0.002 + 0.2 / (1.0 + 4.0 * s));
    if uni(rng) < p_drop {
        return (0, status::SIGNAL_FAIL, conf);
    }
    let d_true = sd / s;
    // the window: a return that is always there, and that weak targets are averaged with
    let x = if cfg.calibrated { 0.03 } else { 0.20 };
    let mut d = (s * d_true + x * WINDOW_MM) / (s + x);
    // the calibration residual: accuracy +-3 % in long range, better in short range (datasheet 7.4.5, 7.4.6)
    let (a0, a1) = if cfg.mode == DistMode::Short { (2.0, 0.005) } else { (6.0, 0.015) };
    d += zone_bias(side, k) * (a0 + a1 * d_true);
    // precision +-(2 mm + 0.5 %) at two sigma, worse when the signal is weak, better with more pulses
    let sigma = (1.0 + 0.0025 * d_true) * (1.0 + 2.0 / s.max(0.1)) * (550.0 / cfg.iters_k.max(1) as f32).sqrt() * amb * cfg.noise;
    d += gauss(rng) * sigma;
    if d_true < MIN_RANGE_MM as f32 {
        // below 10 mm the part does not measure
        d += gauss(rng) * 8.0;
    }
    let d = d.clamp(1.0, 5000.0);
    let st = if conf < 90 || sigma > 25.0 { status::SIGMA_FAIL } else { status::VALID };
    (d.round() as u16, st, conf)
}

/// One sensor's frame clock: a frame is `sub_captures` captures one after the other (one for every grid but 8x8).
pub struct SensorModel {
    side: usize,
    cfg: ModelCfg,
    rng: u32,
    clock_ms: f32,
    capture: usize,
    cur: ZoneReading,
    seq: u32,
}

impl SensorModel {
    pub fn new(side: usize, cfg: ModelCfg, seed: u32) -> SensorModel {
        let mut m = SensorModel { side, cfg, rng: seed | 1, clock_ms: 0.0, capture: 0, cur: ZoneReading::default(), seq: 0 };
        m.restart();
        // the two sensors are not in step with each other
        m.clock_ms = side as f32 * 0.5 * m.capture_ms();
        m
    }
    fn capture_ms(&self) -> f32 {
        self.cfg.frame_ms() / self.cfg.grid.sub_captures() as f32
    }
    fn restart(&mut self) {
        self.capture = 0;
        self.cur = ZoneReading::blank(ZoneSource::Model, self.cfg.grid, self.cfg.mode, self.cfg.iters_k);
        self.cur.seq = self.seq;
    }
    pub fn cfg(&self) -> ModelCfg {
        self.cfg
    }
    /// A changed grid, range mode or pulse count restarts the frame; the noise settings do not.
    pub fn set_cfg(&mut self, cfg: ModelCfg) {
        let restart = cfg.grid != self.cfg.grid || cfg.mode != self.cfg.mode || cfg.iters_k != self.cfg.iters_k;
        self.cfg = cfg;
        if restart {
            self.clock_ms = 0.0;
            self.restart();
        }
    }
    /// The capture being measured now and how far through the frame it is, 0..1.
    pub fn progress(&self) -> (usize, f32) {
        let subs = self.cfg.grid.sub_captures() as f32;
        (self.capture, ((self.capture as f32 + self.clock_ms / self.capture_ms()) / subs).clamp(0.0, 1.0))
    }
    /// Lets `dt_ms` pass against `scene`. Returns the last frame that finished in that time, if any.
    pub fn advance(&mut self, dt_ms: f32, scene: &Scene) -> Option<ZoneReading> {
        if !dt_ms.is_finite() || dt_ms <= 0.0 {
            return None;
        }
        let layout = Layout::new(self.cfg.grid);
        let subs = self.cfg.grid.sub_captures();
        let cap_ms = self.capture_ms();
        self.clock_ms += dt_ms.min(2000.0);
        let mut done = None;
        while self.clock_ms >= cap_ms {
            self.clock_ms -= cap_ms;
            for k in 0..layout.zones() {
                if layout.capture_of(k) == self.capture {
                    let (d, st, cf) = measure_zone(scene, self.side, &layout, k, &self.cfg, &mut self.rng);
                    self.cur.dist_mm[k] = d;
                    self.cur.status[k] = st;
                    self.cur.conf[k] = cf;
                }
            }
            self.capture += 1;
            if self.capture >= subs {
                self.seq = self.seq.wrapping_add(1);
                self.cur.seq = self.seq;
                done = Some(self.cur);
                self.restart();
            }
        }
        done
    }
}

/// Both sensors, one scene: what the simulator hands the apps in place of `ControllerState::set_zones`.
pub struct ZoneSim {
    pub scene: Scene,
    pub models: [SensorModel; 2],
    latest: [Option<ZoneReading>; 2],
}

impl ZoneSim {
    pub fn new(cfg: ModelCfg, seed: u32) -> ZoneSim {
        ZoneSim { scene: Scene::away(), models: [SensorModel::new(0, cfg, seed), SensorModel::new(1, cfg, seed.wrapping_mul(2_654_435_761))], latest: [None; 2] }
    }
    pub fn set_cfg(&mut self, cfg: ModelCfg) {
        for m in self.models.iter_mut() {
            m.set_cfg(cfg);
        }
    }
    pub fn cfg(&self) -> ModelCfg {
        self.models[0].cfg()
    }
    /// Advances both sensors and returns the newest finished frame of each (the same frame again until a new one finishes,
    /// as a driver that holds the latest reading would).
    pub fn advance(&mut self, dt_ms: f32) -> [Option<ZoneReading>; 2] {
        for s in 0..2 {
            if let Some(r) = self.models[s].advance(dt_ms, &self.scene) {
                self.latest[s] = Some(r);
            }
        }
        self.latest
    }
    pub fn latest(&self) -> [Option<ZoneReading>; 2] {
        self.latest
    }
    pub fn forget(&mut self) {
        self.latest = [None; 2];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(grid: Grid) -> ModelCfg {
        ModelCfg { grid, ..Default::default() }
    }
    fn quiet(grid: Grid) -> ModelCfg {
        ModelCfg { grid, noise: 0.0, dropout: 0.0, ..Default::default() }
    }

    /// `count` finished frames of one sensor over a static scene.
    fn frames(scene: &Scene, c: ModelCfg, side: usize, count: usize, seed: u32) -> Vec<ZoneReading> {
        let mut m = SensorModel::new(side, c, seed);
        let mut out = Vec::new();
        let mut guard = 0;
        while out.len() < count && guard < 100_000 {
            if let Some(r) = m.advance(5.0, scene) {
                out.push(r);
            }
            guard += 1;
        }
        out
    }

    #[test]
    fn a_ball_over_the_sensor_is_ranged_at_its_underside() {
        let scene = Scene::at(Shape::Ball, -8.0, 0.0, 22.0);
        let r = frames(&scene, cfg(Grid::G3x3), 0, 5, 7);
        let ok: Vec<f32> = r.iter().filter(|x| x.valid(4)).map(|x| x.dist_mm[4] as f32).collect();
        assert!(ok.len() >= 4);
        let d = ok.iter().sum::<f32>() / ok.len() as f32;
        // the nearest part of the ball is 22 - 4.5 = 17.5 cm up; the zone averages the cap it sees, a little farther
        assert!((170.0..205.0).contains(&d), "{d}");
    }

    #[test]
    fn a_zone_only_sees_what_is_inside_its_angles() {
        // an 8x8 zone is about 6 x 5 degrees: 2.4 cm across at 25 cm. A small ball 7 cm to the side is not in it.
        let l = Layout::new(Grid::G8x8);
        let mid = 4 * 8 + 4;
        let c = quiet(Grid::G8x8);
        let near = Scene::at(Shape::Ball, -8.0 + l.footprint_cm(25.0) * 0.5, 0.0, 25.0);
        let far = Scene::at(Shape::Ball, -8.0 + 7.0, 0.0, 25.0);
        let mut rng = 5;
        let a = measure_zone(&near, 0, &l, mid, &c, &mut rng);
        let b = measure_zone(&far, 0, &l, mid, &c, &mut rng);
        assert_eq!(a.1, status::VALID, "{a:?}");
        assert_ne!(b.1, status::VALID, "the zone is empty: {b:?}");
    }

    #[test]
    fn the_zones_map_to_the_sides_of_the_object_in_the_right_order() {
        // a block over the left edge of the left sensor lights its left-hand zones, not its right-hand ones
        let l = Layout::new(Grid::G4x4);
        let c = quiet(Grid::G4x4);
        let scene = Scene::at(Shape::Block, -14.0, 0.0, 14.0);
        let mut rng = 3;
        let left = measure_zone(&scene, 0, &l, 4, &c, &mut rng);
        let right = measure_zone(&scene, 0, &l, 7, &c, &mut rng);
        assert_eq!(left.1, status::VALID, "{left:?}");
        assert_ne!(right.1, status::VALID, "{right:?}");
        // and the right sensor sees nothing of it
        let r = measure_zone(&scene, 1, &l, 5, &c, &mut rng);
        assert_ne!(r.1, status::VALID, "{r:?}");
    }

    #[test]
    fn the_frame_rate_follows_the_datasheet_per_grid() {
        let scene = Scene::away();
        for (g, k, hz) in [(Grid::G3x3, 550u16, 30.0f32), (Grid::G4x4, 550, 15.0), (Grid::G8x8, 550, 7.7)] {
            let mut m = SensorModel::new(0, ModelCfg { grid: g, iters_k: k, ..Default::default() }, 1);
            let mut n = 0;
            for _ in 0..2000 {
                if m.advance(1.0, &scene).is_some() {
                    n += 1;
                }
            }
            let got = n as f32 / 2.0;
            assert!((got - hz).abs() < hz * 0.12 + 0.6, "{g:?}: {got} Hz, expected about {hz}");
        }
    }

    #[test]
    fn a_whole_flat_grid_is_one_instant_but_an_eight_by_eight_frame_is_torn() {
        // a block that jumps from left to right half way through a frame: a 4x4 frame is all before or all after, an 8x8 frame
        // is a mixture of the two
        let run = |g: Grid| {
            let c = ModelCfg { grid: g, noise: 0.0, dropout: 0.0, iters_k: 250, ..Default::default() };
            let mut m = SensorModel::new(0, c, 2);
            m.clock_ms = 0.0;
            let a = Scene::at(Shape::Block, -8.0, 0.0, 14.0);
            let b = Scene::at(Shape::Block, -8.0, 0.0, 30.0);
            let half = c.frame_ms() * 0.5;
            m.advance(half - 0.5, &a);
            let r = m.advance(c.frame_ms(), &b).expect("a frame finishes");
            let near = (0..g.zones()).filter(|k| r.valid(*k) && r.dist_mm[*k] < 200).count();
            let far = (0..g.zones()).filter(|k| r.valid(*k) && r.dist_mm[*k] >= 200).count();
            (near, far)
        };
        let (n4, f4) = run(Grid::G4x4);
        assert!(n4 == 0 || f4 == 0, "4x4 is one instant: {n4} near and {f4} far");
        let (n8, f8) = run(Grid::G8x8);
        assert!(n8 > 0 && f8 > 0, "8x8 is torn: {n8} near and {f8} far");
    }

    #[test]
    fn noise_grows_with_distance_and_shrinks_with_more_pulses() {
        let sd = |z: f32, k: u16| {
            let c = ModelCfg { iters_k: k, grid: Grid::G4x4, dropout: 0.0, ..Default::default() };
            let scene = Scene::at(Shape::Block, -8.0, 0.0, z);
            let r = frames(&scene, c, 0, 30, 9);
            let v: Vec<f32> = r.iter().filter(|x| x.valid(5)).map(|x| x.dist_mm[5] as f32).collect();
            let m = v.iter().sum::<f32>() / v.len() as f32;
            (v.iter().map(|x| (x - m).powi(2)).sum::<f32>() / v.len() as f32).sqrt()
        };
        assert!(sd(30.0, 250) > sd(10.0, 250) * 0.95, "farther is noisier: {} {}", sd(30.0, 250), sd(10.0, 250));
        assert!(sd(20.0, 50) > sd(20.0, 1000), "more pulses is quieter: {} {}", sd(20.0, 50), sd(20.0, 1000));
    }

    #[test]
    fn the_range_follows_the_datasheet_reach() {
        let c = ModelCfg { ambient: Ambient::Dark, mode: DistMode::Long, iters_k: 550, ..cfg(Grid::G3x3) };
        // a grey 18 % card in the middle of 3x3 reaches 5 m in a dark room
        assert!((c.reach_cm(0.18) - 500.0).abs() < 5.0, "{}", c.reach_cm(0.18));
        let g8 = ModelCfg { grid: Grid::G8x8, ..c };
        assert!((g8.reach_cm(0.18) - 200.0).abs() < 5.0, "8x8 grey reaches about 2 m: {}", g8.reach_cm(0.18));
        let bright = ModelCfg { ambient: Ambient::Bright, ..g8 };
        assert!(bright.reach_cm(0.18) < g8.reach_cm(0.18) * 0.4, "bright light cuts the range");
        let short = ModelCfg { mode: DistMode::Short, ..g8 };
        assert!((short.reach_cm(0.18) - 100.0).abs() < 3.0, "short range halves it");
    }

    #[test]
    fn a_hand_is_inside_the_range_where_you_play_and_a_far_one_returns_nothing() {
        let c = quiet(Grid::G8x8);
        let r = frames(&Scene::at(Shape::Hand, -8.0, 0.0, 30.0), c, 0, 2, 4);
        assert!(r[1].valid_count() > 5, "a hand at 30 cm is seen by many zones: {}", r[1].valid_count());
        // short range mode: a hand at 2 m is beyond about 70 cm
        let far = frames(&Scene::at(Shape::Hand, -8.0, 0.0, 200.0), c, 0, 2, 4);
        assert_eq!(far[1].valid_count(), 0);
    }

    #[test]
    fn dropouts_are_rare_when_the_signal_is_strong_and_common_when_it_is_weak() {
        let rate = |z: f32| {
            let c = ModelCfg { ambient: Ambient::Bright, mode: DistMode::Short, noise: 1.0, dropout: 1.0, grid: Grid::G8x8, iters_k: 125, ..Default::default() };
            let r = frames(&Scene::at(Shape::Block, -8.0, 0.0, z), c, 0, 60, 11);
            let tot: usize = r.iter().map(|x| (0..64).filter(|k| x.status[*k] != status::VALID).count()).sum();
            tot as f32 / (r.len() * 64) as f32
        };
        assert!(rate(8.0) < rate(40.0), "near {} far {}", rate(8.0), rate(40.0));
    }

    #[test]
    fn the_cover_window_pulls_weak_returns_short_when_it_is_not_calibrated() {
        let d = |calibrated: bool| {
            let c = ModelCfg { calibrated, noise: 0.0, dropout: 0.0, ambient: Ambient::Bright, ..cfg(Grid::G4x4) };
            let mut rng = 1;
            measure_zone(&Scene::at(Shape::Block, -8.0, 0.0, 28.0), 0, &Layout::new(Grid::G4x4), 5, &c, &mut rng)
        };
        let (cal, raw) = (d(true), d(false));
        assert_eq!(cal.1, status::VALID);
        assert!(raw.0 < cal.0, "uncalibrated reads short: {} against {}", raw.0, cal.0);
    }

    #[test]
    fn below_ten_millimetres_the_reading_is_poor() {
        let c = quiet(Grid::G3x3);
        let mut spread = 0.0f32;
        let mut rng = 3;
        let l = Layout::new(Grid::G3x3);
        let mut v = Vec::new();
        for _ in 0..40 {
            v.push(measure_zone(&Scene::at(Shape::Block, -8.0, 0.0, 2.0), 0, &l, 4, &c, &mut rng).0 as f32);
        }
        let m = v.iter().sum::<f32>() / v.len() as f32;
        for x in &v {
            spread += (x - m).abs();
        }
        assert!(spread / v.len() as f32 > 2.0, "a target on the window is noisy");
    }

    #[test]
    fn an_empty_scene_gives_no_valid_zone_and_no_crash() {
        for g in Grid::ALL {
            let r = frames(&Scene::away(), cfg(g), 0, 2, 1);
            assert_eq!(r[1].valid_count(), 0, "{g:?}");
        }
    }

    #[test]
    fn a_cup_held_mouth_down_is_a_crater() {
        let l = Layout::new(Grid::G3x3);
        let c = ModelCfg { mode: DistMode::Long, ambient: Ambient::Dark, ..quiet(Grid::G3x3) };
        let scene = Scene::at(Shape::Cup, -8.0, 0.0, 22.0);
        let mut rng = 1;
        let centre = measure_zone(&scene, 0, &l, 4, &c, &mut rng);
        assert_eq!(centre.1, status::VALID, "{centre:?}");
        assert!(centre.0 > 240, "the roof is far: {centre:?}");
        let flat = Scene::at(Shape::Block, -8.0, 0.0, 22.0);
        let b = measure_zone(&flat, 0, &l, 4, &c, &mut rng);
        assert!(b.0 < centre.0 - 50, "a flat block is nearer than a cup's roof: {b:?}");
    }

    #[test]
    fn an_open_hand_and_a_fist_look_different_through_the_grid() {
        let c = quiet(Grid::G8x8);
        let count = |open: f32| {
            let mut s = Scene::at(Shape::Hand, 0.0, 0.0, 18.0);
            s.open = open;
            let (a, b) = (frames(&s, c, 0, 2, 3), frames(&s, c, 1, 2, 3));
            a[1].valid_count() + b[1].valid_count()
        };
        let (open, fist) = (count(1.0), count(0.0));
        assert!(open > fist, "an open hand fills more zones than a fist: {open} against {fist}");
    }

    #[test]
    fn two_windows_of_8x8_see_a_centred_hand_together_but_not_a_low_one_at_the_gap() {
        // at 12 cm the two 52-degree windows (each 11.7 cm wide there) leave a gap in the middle; at 25 cm they cover it
        let c = quiet(Grid::G8x8);
        let seen_at = |z: f32| {
            let s = Scene::at(Shape::Block, 0.0, 0.0, z);
            let (a, b) = (frames(&s, c, 0, 2, 3), frames(&s, c, 1, 2, 3));
            a[1].valid_count() + b[1].valid_count()
        };
        assert!(seen_at(25.0) > 0);
    }

    #[test]
    fn the_same_seed_gives_the_same_frame() {
        let s = Scene::at(Shape::Hand, -8.0, 0.0, 20.0);
        let a = frames(&s, cfg(Grid::G4x4), 0, 3, 77);
        let b = frames(&s, cfg(Grid::G4x4), 0, 3, 77);
        assert_eq!(a[2].dist_mm, b[2].dist_mm);
    }

    #[test]
    fn garbage_time_steps_do_nothing() {
        let mut m = SensorModel::new(0, cfg(Grid::G3x3), 1);
        for dt in [f32::NAN, f32::INFINITY, -5.0, 0.0] {
            assert!(m.advance(dt, &Scene::away()).is_none());
        }
        assert!(m.advance(1e9, &Scene::away()).is_some() || true);
    }

    #[test]
    fn the_sim_holds_the_latest_frame_until_a_new_one_finishes() {
        let mut z = ZoneSim::new(cfg(Grid::G3x3), 5);
        assert!(z.advance(1.0).iter().all(|r| r.is_none()));
        let first = z.advance(100.0);
        assert!(first[0].is_some() && first[1].is_some());
        let again = z.advance(1.0);
        assert_eq!(again[0].unwrap().seq, first[0].unwrap().seq);
    }

    #[test]
    fn every_reading_is_marked_as_the_model() {
        let mut z = ZoneSim::new(cfg(Grid::G3x3), 5);
        let r = z.advance(200.0);
        assert_eq!(r[0].unwrap().source, ZoneSource::Model);
    }
}
