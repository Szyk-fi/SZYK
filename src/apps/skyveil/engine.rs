//! The sky: an additive drone that behaves like the northern lights.
//!
//! No heap use after `new`: every array has its size fixed here, so `render` never allocates, never locks and
//! never panics (indexes are bounded by constants; every float that leaves is checked). The same code is meant
//! to build `no_std` with `libm`, like the other `szyk_kit` engines.
//!
//! What is sounding (61 sine oscillators in all):
//! - 32 CURTAIN COLUMNS (green, the body). Column k sits at x = (k + 0.5) / 32 across the sky and on the k-th of
//!   the pitches of the chosen scale, low on the left and high on the right, so the picture is also a spectrum.
//!   Each column's loudness is the sky field at its x: a steady ARC, folds of light that travel across the sky
//!   (the DRIFT speed), a slow noise of its own, and the PULSATING PATCHES that switch whole areas on and off.
//! - 6 PURPLE oscillators: the lower edge, a low inharmonic beating layer a little under the root.
//! - 6 RED oscillators: slow, steady, glassy high partials taken from the scale (the stable red arc).
//! - 6 RAY voices of two oscillators each: bursts that flare upward in pitch and flicker, only when the activity
//!   is high or a breakup is going on; at the top of the scale (corona) they spread outward across the stereo image.
//! - 2 SUB oscillators (the root and the octave below) and 3 SHIMMER oscillators high up.
//!
//! The one master control is ACTIVITY (0 to 9, like the Kp index): see `form` below for what each range is called.
//! AUTO NIGHT plays a whole night by itself (quiet arc, growth, breakup, recovery with pulsating patches, fade to
//! quiet) with boundaries and wander drawn from the seed, so a seed always gives the same night and no two seeds
//! give the same one.
//!
//! Silent until `start`; `start` fades in from a faint floor (`FLOOR`) over `fade_in` seconds, `stop` fades out.

use super::super::szyk_kit::libm;
use super::super::szyk_kit::math::{clamp, sat, Rng};

pub const NCOL: usize = 32;
pub const NPUR: usize = 6;
pub const NRED: usize = 6;
pub const NRAY: usize = 6;
pub const NPATCH: usize = 4;
const NSUB: usize = 2;
const NSHIM: usize = 3;
const O_COL: usize = 0;
const O_PUR: usize = O_COL + NCOL;
const O_RED: usize = O_PUR + NPUR;
const O_RAY: usize = O_RED + NRED;
const O_SUB: usize = O_RAY + 2 * NRAY;
const O_SHIM: usize = O_SUB + NSUB;
pub const NOSC: usize = O_SHIM + NSHIM;
/// Samples per control step: everything slow (the field, the patches, the story) moves once per step and the
/// oscillators' amplitudes are ramped linearly across the next one.
pub const CTRL: usize = 32;
const MAXP: usize = 64;
/// The level the drone starts from when it is started (a faint whisper, -30 dB); the very first 50 ms ramp up to it
/// from nothing so that starting does not click.
pub const FLOOR: f32 = 0.03;
const TOUCH_RAMP: f32 = 0.05;
/// Glide time of every pitch when the root, the scale or the second note changes.
const GLIDE: f32 = 2.5;
/// Time constant of the slow dials (drift, pulse, colour, width, level) and of the stereo places of the steady layers.
pub const SETTLE: f32 = 0.4;

pub const SCALES: [&str; 8] = ["Open fifth", "Suspended", "Minor", "Major", "Cluster", "Harmonic", "Whole tone", "Quarter tone"];
const DEGREES: [&[f32]; 8] = [
    &[0.0, 7.0],
    &[0.0, 2.0, 7.0],
    &[0.0, 2.0, 3.0, 7.0, 10.0],
    &[0.0, 2.0, 4.0, 7.0, 11.0],
    &[0.0, 1.0, 2.0, 7.0],
    &[],
    &[0.0, 2.0, 4.0, 6.0, 8.0, 10.0],
    &[0.0, 2.5, 5.5, 7.0, 9.5],
];
/// The optional second note of an interval drone, in semitones above the root (0 = off).
pub const SECONDS: [f32; 7] = [0.0, 3.0, 4.0, 5.0, 7.0, 10.0, 12.0];
pub const SECOND_NAMES: [&str; 7] = ["Off", "Minor 3rd", "Major 3rd", "Fourth", "Fifth", "Minor 7th", "Octave"];
pub const NIGHT_NAMES: [&str; 6] = ["Manual", "Auto 1 min", "Auto 3 min", "Auto 10 min", "Auto 30 min", "Hold"];
const NIGHT_SECONDS: [f32; 4] = [60.0, 180.0, 600.0, 1800.0];
pub const SKY_NAMES: [&str; 3] = ["Off", "Linked", "Mirror"];

#[inline]
fn sine(p: f32) -> f32 {
    // p in [0, 1): the same parabola as `math::sin01` without the floor (phases here are already wrapped).
    let t = 2.0 * p - 1.0;
    let a = if t < 0.0 { -t } else { t };
    let y = 4.0 * t * (1.0 - a);
    let ya = if y < 0.0 { -y } else { y };
    -(0.225 * (y * ya - y) + y)
}
#[inline]
fn wrap(p: f32) -> f32 {
    p - libm::floorf(p)
}
#[inline]
fn sstep(a: f32, b: f32, x: f32) -> f32 {
    let t = clamp((x - a) / (b - a), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
#[inline]
fn uni(r: &mut Rng) -> f32 {
    (r.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
}
#[inline]
fn flush(x: f32) -> f32 {
    if x > -1.0e-18 && x < 1.0e-18 { 0.0 } else { x }
}
#[inline]
fn pow2(x: f32) -> f32 {
    libm::powf(2.0, x)
}
fn inc_of(semi: f32, sr: f32) -> f32 {
    clamp(440.0 * pow2((semi - 69.0) / 12.0) / sr, 0.0, 0.45)
}
/// Equal-power pan, -1..1.
#[inline]
fn pan_gains(p: f32) -> (f32, f32) {
    let q = (clamp(p, -1.0, 1.0) + 1.0) * 0.125;
    (sine(q + 0.25), sine(q))
}

/// What the player and the surroundings ask for, as numbers on their own scales.
#[derive(Clone, Copy)]
pub struct Dials {
    /// 0..9 (already including the stick and the CV input).
    pub activity: f32,
    /// 0..1.
    pub drift: f32,
    /// 0..1.
    pub pulse: f32,
    /// -1 (purple) .. 0 (green) .. 1 (red).
    pub colour: f32,
    /// 0..1.
    pub width: f32,
    /// 0 off, 1 linked, 2 mirror.
    pub sky: u8,
    pub scale: u8,
    pub second: u8,
    /// 0 manual, 1..4 auto night of 1, 3, 10, 30 minutes, 5 hold.
    pub night: u8,
    /// 0..1.5.
    pub level: f32,
    /// The root as a note number (it glides when it changes).
    pub root: f32,
    /// The depth sensors, left and right, 0..1.
    pub hands: [f32; 2],
}

impl Default for Dials {
    fn default() -> Self {
        Self { activity: 2.5, drift: 0.4, pulse: 0.5, colour: 0.0, width: 0.7, sky: 1, scale: 2, second: 0, night: 0, level: 1.0, root: 40.0, hands: [0.0; 2] }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Idle,
    In,
    On,
    Out,
}

/// The five acts of a night.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Quiet,
    Growth,
    Breakup,
    Recovery,
    Fade,
}

pub const PHASE_NAMES: [&str; 5] = ["QUIET ARC", "GROWTH", "BREAKUP", "RECOVERY", "FADE TO QUIET"];

impl Phase {
    pub fn index(self) -> usize {
        self as usize
    }
}

/// What the story asks of the sky at one moment of the night.
#[derive(Clone, Copy, Debug)]
pub struct StoryOut {
    pub phase: Phase,
    /// The activity the night is at (0..9); the breakup's own brightening is added by `b`.
    pub k: f32,
    /// How much the pulsating patches are wanted (0..1): they rise as the breakup dies down.
    pub boost: f32,
    /// The breakup's strength (0..1): it comes up in half a second and goes down over the recovery.
    pub b: f32,
}

/// One night, drawn from a seed. Deterministic: the same seed is the same night.
#[derive(Clone, Copy, Debug)]
pub struct Story {
    /// Where each act ends, as a fraction of the night (Quiet, Growth, Breakup, Recovery; Fade ends at 1).
    pub ends: [f32; 4],
    wf: [f32; 3],
    wp: [f32; 3],
}

impl Story {
    pub fn new(seed: u32) -> Self {
        let mut r = Rng((seed.wrapping_mul(2_654_435_761) ^ 0x9E37_79B9) | 1);
        for _ in 0..4 {
            r.next_u32();
        }
        let q = 0.12 + 0.10 * uni(&mut r);
        let g = q + 0.20 + 0.10 * uni(&mut r);
        let b = g + 0.07 + 0.06 * uni(&mut r);
        let rc = b + 0.24 + 0.10 * uni(&mut r);
        let wf = [3.0 + 5.0 * uni(&mut r), 6.0 + 7.0 * uni(&mut r), 11.0 + 9.0 * uni(&mut r)];
        let wp = [uni(&mut r), uni(&mut r), uni(&mut r)];
        Self { ends: [q, g, b, rc.min(0.93)], wf, wp }
    }

    pub fn phase(&self, u: f32) -> Phase {
        if u < self.ends[0] {
            Phase::Quiet
        } else if u < self.ends[1] {
            Phase::Growth
        } else if u < self.ends[2] {
            Phase::Breakup
        } else if u < self.ends[3] {
            Phase::Recovery
        } else {
            Phase::Fade
        }
    }

    fn wander(&self, u: f32) -> f32 {
        (sine(wrap(self.wf[0] * u + self.wp[0])) + 0.7 * sine(wrap(self.wf[1] * u + self.wp[1])) + 0.4 * sine(wrap(self.wf[2] * u + self.wp[2]))) * (1.0 / 2.1)
    }

    /// The night at fraction `u` (0..1) of `seconds`.
    pub fn eval(&self, u: f32, seconds: f32) -> StoryOut {
        let u = clamp(u, 0.0, 1.0);
        let w = self.wander(u);
        let phase = self.phase(u);
        let [q, g, b, rc] = self.ends;
        let (k, boost, bk) = match phase {
            Phase::Quiet => (0.9 + 0.35 * w, 0.0, 0.0),
            Phase::Growth => {
                let x = (u - q) / (g - q);
                (1.5 + 4.2 * sstep(0.0, 1.0, x) + 0.5 * w, 0.0, 0.0)
            }
            Phase::Breakup => (5.8 + 0.4 * w, 0.0, sstep(0.0, 1.0, (u - g) * seconds / 0.5)),
            Phase::Recovery => {
                let x = (u - b) / (rc - b);
                (5.0 - 2.2 * sstep(0.0, 1.0, x) + 0.4 * w, sstep(0.1, 0.35, x), 1.0 - sstep(0.0, 0.55, x))
            }
            Phase::Fade => {
                let x = (u - rc) / (1.0 - rc);
                (2.8 - 1.9 * sstep(0.0, 1.0, x) + 0.2 * w, 1.0 - sstep(0.0, 0.7, x), 0.0)
            }
        };
        StoryOut { phase, k: clamp(k, 0.0, 9.0), boost, b: bk }
    }
}

#[derive(Clone, Copy)]
struct Patch {
    on: bool,
    t: f32,
    hold: f32,
    /// The envelope before shaping: slews up at 1/1.6 per second and down at 1/1.4 (rise is the slower).
    e: f32,
    cx: f32,
    w: f32,
    v: f32,
    inten: f32,
    f3: f32,
    d3: f32,
    ph3: f32,
    has3: bool,
}

pub const RISE_S: f32 = 1.6;
pub const FALL_S: f32 = 1.4;

impl Patch {
    fn new(r: &mut Rng) -> Self {
        let mut p = Self { on: false, t: 0.0, hold: 0.5 + 8.0 * uni(r), e: 0.0, cx: 0.5, w: 0.2, v: 0.0, inten: 1.0, f3: 3.0, d3: 0.1, ph3: 0.0, has3: false };
        p.fresh(r);
        p
    }
    /// A new patch: its own place, size, drift, strength and (in three of five) the shallow 3 Hz flicker.
    fn fresh(&mut self, r: &mut Rng) {
        self.cx = uni(r);
        // Patch size 10 to 200 km, log-spread: a few percent of the sky up to a third of it.
        self.w = 0.06 * libm::powf(6.0, uni(r));
        // Drift of a few hundred metres to a few km per second: 0.004..0.04 of the sky a second, either way.
        self.v = (0.004 + 0.036 * uni(r)) * if uni(r) < 0.5 { -1.0 } else { 1.0 };
        self.inten = 0.6 + 0.4 * uni(r);
        self.has3 = uni(r) < 0.6;
        self.f3 = 1.5 + 1.8 * uni(r);
        self.d3 = 0.05 + 0.15 * uni(r);
    }
    fn on_time(r: &mut Rng) -> f32 {
        if uni(r) < 0.25 { 0.2 + 0.3 * uni(r) } else { 2.0 + 4.0 * uni(r) }
    }
    fn off_time(r: &mut Rng, rate: f32, on: f32) -> f32 {
        let a = uni(r);
        let b = uni(r);
        let c = uni(r);
        let off = if a < 0.08 { 20.0 + 50.0 * b } else { (0.5 + 11.0 * b * c) / rate };
        // A whole cycle is never shorter than 2.2 s (the quasi-period is 2 to 20 s).
        off.max(2.2 - on)
    }
    fn step(&mut self, dt: f32, rate: f32, r: &mut Rng) {
        self.t += dt;
        if self.t >= self.hold {
            self.t = 0.0;
            if self.on {
                self.on = false;
                let on = self.hold;
                self.hold = Self::off_time(r, rate, on);
            } else {
                self.on = true;
                self.fresh(r);
                self.hold = Self::on_time(r);
            }
        }
        let target = if self.on { 1.0 } else { 0.0 };
        if target > self.e {
            self.e = (self.e + dt / RISE_S).min(target);
        } else {
            self.e = (self.e - dt / FALL_S).max(target);
        }
        self.cx += self.v * dt;
        if self.cx < -0.1 || self.cx > 1.1 {
            self.v = -self.v;
            self.cx = clamp(self.cx, -0.1, 1.1);
        }
        self.ph3 = wrap(self.ph3 + self.f3 * dt);
    }
    /// How lit the patch is now (0..1): the shaped envelope, its strength, and the 3 Hz flicker.
    fn level(&self) -> f32 {
        let s = self.e * self.e * (3.0 - 2.0 * self.e);
        let m3 = if self.has3 { 1.0 - self.d3 * 0.5 * (1.0 - sine(self.ph3)) } else { 1.0 };
        s * self.inten * m3
    }
    fn cover(&self, x: f32) -> f32 {
        let z = (x - self.cx) / self.w;
        libm::expf(-0.5 * z * z)
    }
}

#[derive(Clone, Copy, Default)]
struct Ray {
    on: bool,
    t: f32,
    atk: f32,
    tau: f32,
    s0: f32,
    glide: f32,
    x: f32,
    amp: f32,
    fph: f32,
    frate: f32,
    sgn: f32,
}

/// What the screen draws, all of it the real state of the sound.
#[derive(Clone, Copy)]
pub struct View {
    /// Each column's loudness (0..1, before the loudness normaliser).
    pub col: [f32; NCOL],
    pub purple: f32,
    pub red: f32,
    /// x, strength (0..1), flicker (0..1) of each ray voice.
    pub ray: [[f32; 3]; NRAY],
    /// Centre, width and brightness (0..1) of each pulsating patch.
    pub patch: [[f32; 3]; NPATCH],
    /// The activity the sky is at, with the breakup added (0..9).
    pub k: f32,
    pub b: f32,
    /// How strongly the patches dim the sky between them (0..1).
    pub patch_w: f32,
    /// The night: progress 0..1, or -1 when no night is running.
    pub u: f32,
    pub phase: Option<Phase>,
    pub fade: f32,
    pub root: f32,
    pub on: bool,
}

impl View {
    fn new() -> Self {
        Self { col: [0.0; NCOL], purple: 0.0, red: 0.0, ray: [[0.0; 3]; NRAY], patch: [[0.0; 3]; NPATCH], k: 0.0, b: 0.0, patch_w: 0.0, u: -1.0, phase: None, fade: 0.0, root: 40.0, on: false }
    }
}

/// The name of the form of aurora the sky is in now (the table is in docs/SKYVEIL.md).
pub fn form(k: f32, b: f32, patch_w: f32) -> &'static str {
    if b > 0.35 {
        "BREAKUP"
    } else if patch_w > 0.5 && k < 5.5 {
        "PULSATING PATCHES"
    } else if k < 2.0 {
        "ARC"
    } else if k < 4.5 {
        "BAND"
    } else if k < 7.5 {
        "RAYS"
    } else {
        "CORONA"
    }
}

pub struct Sky {
    sr: f32,
    dt: f32,
    seed: u32,
    rng: Rng,
    pub d: Dials,
    mode: Mode,
    t: f32,
    g: f32,
    g_from: f32,
    touch: f32,
    pub fade_in: f32,
    pub fade_out: f32,
    pos: usize,
    ph: [f32; NOSC],
    inc: [f32; NOSC],
    al: [f32; NOSC],
    ar: [f32; NOSC],
    dl: [f32; NOSC],
    dr: [f32; NOSC],
    semi: [f32; NOSC],
    tgt: [f32; NOSC],
    amp: [f32; NOSC],
    pan: [f32; NOSC],
    detune: [f32; NOSC],
    pitches: [f32; MAXP],
    np: usize,
    key: (i32, u8, u8),
    rt: f32,
    snap: bool,
    fph: [f32; 3],
    arc_ph: f32,
    jit: [f32; 3],
    nz: [f32; NCOL],
    lfo: [f32; NPUR + NRED + NSHIM],
    k_s: f32,
    man_t: f32,
    patches: [Patch; NPATCH],
    rays: [Ray; NRAY],
    hand_prev: f32,
    cooldown: f32,
    story: Story,
    story_t: f32,
    last_len: f32,
    norm: f32,
    hp: [[f32; 2]; 2],
    /// The dials that glide (drift, pulse, colour, width, level) as they are now.
    sm: [f32; 5],
    /// Where each oscillator sits in the stereo image now (the steady layers glide to `pan`, the rays go there at once).
    pan_s: [f32; NOSC],
    pub view: View,
}

impl Sky {
    pub fn new(sr: f32, seed: u32) -> Self {
        let mut rng = Rng(seed.wrapping_mul(0x85EB_CA6B) | 1);
        for _ in 0..8 {
            rng.next_u32();
        }
        let mut ph = [0.0; NOSC];
        let mut detune = [0.0; NOSC];
        let mut nz = [0.0; NCOL];
        for i in 0..NOSC {
            ph[i] = uni(&mut rng);
            detune[i] = uni(&mut rng) * 2.0 - 1.0;
        }
        for v in nz.iter_mut() {
            *v = uni(&mut rng) * 2.0 - 1.0;
        }
        let mut lfo = [0.0; NPUR + NRED + NSHIM];
        for v in lfo.iter_mut() {
            *v = uni(&mut rng);
        }
        let patches = [Patch::new(&mut rng), Patch::new(&mut rng), Patch::new(&mut rng), Patch::new(&mut rng)];
        let fph = [uni(&mut rng), uni(&mut rng), uni(&mut rng)];
        let arc_ph = uni(&mut rng);
        let mut s = Self {
            sr,
            dt: CTRL as f32 / sr,
            seed,
            rng,
            d: Dials::default(),
            mode: Mode::Idle,
            t: 0.0,
            g: 0.0,
            g_from: FLOOR,
            touch: 0.0,
            fade_in: 6.0,
            fade_out: 3.0,
            pos: 0,
            ph,
            inc: [0.0; NOSC],
            al: [0.0; NOSC],
            ar: [0.0; NOSC],
            dl: [0.0; NOSC],
            dr: [0.0; NOSC],
            semi: [60.0; NOSC],
            tgt: [60.0; NOSC],
            amp: [0.0; NOSC],
            pan: [0.0; NOSC],
            detune,
            pitches: [0.0; MAXP],
            np: 1,
            key: (-1, 255, 255),
            rt: 40.0,
            snap: true,
            fph,
            arc_ph,
            jit: [0.0; 3],
            nz,
            lfo,
            k_s: 2.5,
            man_t: -1.0,
            patches,
            rays: [Ray::default(); NRAY],
            hand_prev: 0.0,
            cooldown: 0.0,
            story: Story::new(seed),
            story_t: 0.0,
            last_len: 60.0,
            norm: 1.0,
            hp: [[0.0; 2]; 2],
            sm: [0.4, 0.5, 0.0, 0.7, 1.0],
            pan_s: [0.0; NOSC],
            view: View::new(),
        };
        s.pitches[0] = 40.0;
        s
    }

    pub fn set_rate(&mut self, sr: f32) {
        if sr.is_finite() && sr >= 8000.0 && sr != self.sr {
            self.sr = sr;
            self.dt = CTRL as f32 / sr;
        }
    }

    pub fn seed(&self) -> u32 {
        self.seed
    }

    /// A new seed is a new night (and a new set of patches): applies at once, restarting a running night.
    pub fn reseed(&mut self, seed: u32) {
        if seed != self.seed {
            self.seed = seed;
            self.story = Story::new(seed);
            self.story_t = 0.0;
            self.rng = Rng(seed.wrapping_mul(0x85EB_CA6B) | 1);
            for _ in 0..8 {
                self.rng.next_u32();
            }
            for p in self.patches.iter_mut() {
                *p = Patch::new(&mut self.rng);
            }
        }
    }

    pub fn story(&self) -> &Story {
        &self.story
    }

    pub fn is_idle(&self) -> bool {
        self.mode == Mode::Idle
    }

    /// True from `start` until `stop`.
    pub fn is_on(&self) -> bool {
        matches!(self.mode, Mode::In | Mode::On)
    }

    /// The fade gain now (0 silent .. 1 full).
    pub fn gain(&self) -> f32 {
        self.g
    }

    /// Raise the sky: from silence a faint whisper at `FLOOR` swells to full over `fade_in` seconds; from a fade-out
    /// it swells again from where it was.
    pub fn start(&mut self) {
        match self.mode {
            Mode::Idle => {
                self.g_from = FLOOR;
                self.g = FLOOR;
                self.touch = 0.0;
                self.snap = true;
                self.story_t = 0.0;
                self.man_t = -1.0;
                self.norm = 1.0;
                self.al = [0.0; NOSC];
                self.ar = [0.0; NOSC];
                self.dl = [0.0; NOSC];
                self.dr = [0.0; NOSC];
                self.hp = [[0.0; 2]; 2];
                for r in self.rays.iter_mut() {
                    r.on = false;
                }
                self.t = 0.0;
                self.mode = Mode::In;
            }
            Mode::Out => {
                self.g_from = self.g;
                self.t = 0.0;
                self.mode = Mode::In;
            }
            _ => {}
        }
    }

    pub fn stop(&mut self) {
        match self.mode {
            Mode::In | Mode::On => {
                self.g_from = self.g;
                self.t = 0.0;
                self.mode = Mode::Out;
            }
            _ => {}
        }
    }

    /// A breakup, now: a sudden brightening that adds rays and fast motion and then decays into pulsation.
    pub fn breakup(&mut self) {
        self.man_t = 0.0;
    }

    /// One ray flare (the right hand, a test).
    pub fn flare(&mut self, x: f32) {
        self.spawn_ray(Some(x));
    }

    fn spawn_ray(&mut self, x: Option<f32>) {
        let Some(i) = self.rays.iter().position(|r| !r.on) else { return };
        let r = &mut self.rng;
        let x = x.unwrap_or_else(|| uni(r)).clamp(0.0, 1.0);
        let j = (((0.40 + 0.55 * x) * self.np as f32) as usize).min(self.np.saturating_sub(1));
        let mut s0 = self.pitches[j];
        if s0 + 12.0 > 118.0 {
            s0 -= 12.0;
        }
        self.rays[i] = Ray {
            on: true,
            t: 0.0,
            atk: 0.008 + 0.03 * uni(r),
            tau: 0.25 + 0.6 * uni(r),
            s0,
            glide: 2.0 + 5.0 * uni(r),
            x,
            amp: 0.6 + 0.4 * uni(r),
            fph: uni(r),
            frate: 9.0 + 13.0 * uni(r),
            sgn: if uni(r) < 0.5 { -1.0 } else { 1.0 },
        };
    }

    /// The pitches of the chosen scale on this root (and the second note), ascending, deduplicated, at most 64.
    fn build_pitches(&mut self, root: f32, scale: usize, second: f32) {
        let mut tmp = [0.0f32; 160];
        let mut n = 0usize;
        let roots = [root, root + second];
        let nr = if second > 0.0 { 2 } else { 1 };
        let hi = (root + 66.0).min(112.0);
        let lo = root - 12.0;
        for rr in roots.iter().take(nr) {
            if scale == 5 {
                for h in 1..=36 {
                    let s = *rr + 17.312_34 * libm::logf(h as f32);
                    if s <= hi + 3.0 && n < 160 {
                        tmp[n] = s;
                        n += 1;
                    }
                }
            } else {
                for o in -1..8 {
                    for deg in DEGREES[scale.min(7)] {
                        let s = *rr + *deg + 12.0 * o as f32;
                        if s >= lo && s <= hi && n < 160 {
                            tmp[n] = s;
                            n += 1;
                        }
                    }
                }
            }
        }
        // Insertion sort (n <= 160), then drop pitches closer than a tenth of a semitone.
        for i in 1..n {
            let v = tmp[i];
            let mut j = i;
            while j > 0 && tmp[j - 1] > v {
                tmp[j] = tmp[j - 1];
                j -= 1;
            }
            tmp[j] = v;
        }
        let mut m = 0usize;
        for i in 0..n {
            if m == 0 || tmp[i] - tmp[m - 1] > 0.1 {
                tmp[m] = tmp[i];
                m += 1;
            }
        }
        if m == 0 {
            tmp[0] = root;
            m = 1;
        }
        // More than MAXP: keep every other one (the pitch set stays even across the sky).
        let step = (m + MAXP - 1) / MAXP;
        let mut np = 0;
        let mut i = 0;
        while i < m && np < MAXP {
            self.pitches[np] = tmp[i];
            np += 1;
            i += step;
        }
        self.np = np.max(1);
    }

    fn man_env(&mut self, dt: f32) -> f32 {
        if self.man_t < 0.0 {
            return 0.0;
        }
        self.man_t += dt;
        let t = self.man_t;
        let e = if t < 0.45 { sstep(0.0, 0.45, t) } else if t < 8.45 { 1.0 } else { 1.0 - (t - 8.45) / 25.0 };
        if t > 33.5 {
            self.man_t = -1.0;
            return 0.0;
        }
        clamp(e, 0.0, 1.0)
    }

    fn advance_fade(&mut self) {
        let dt = self.dt;
        match self.mode {
            Mode::Idle => {
                self.g = 0.0;
            }
            Mode::In => {
                self.t += dt;
                let u = self.t / self.fade_in.max(0.05);
                self.g = self.g_from + (1.0 - self.g_from) * sstep(0.0, 1.0, u);
                if u >= 1.0 {
                    self.g = 1.0;
                    self.mode = Mode::On;
                }
            }
            Mode::On => {
                self.g = 1.0;
            }
            Mode::Out => {
                self.t += dt;
                let u = self.t / self.fade_out.max(0.05);
                self.g = self.g_from * (1.0 - sstep(0.0, 1.0, u));
                if u >= 1.0 {
                    self.g = 0.0;
                    self.mode = Mode::Idle;
                    self.al = [0.0; NOSC];
                    self.ar = [0.0; NOSC];
                    self.dl = [0.0; NOSC];
                    self.dr = [0.0; NOSC];
                }
            }
        }
        if self.touch < TOUCH_RAMP {
            self.touch += dt;
        }
    }

    /// Everything slow, once per control step. Sets each oscillator's frequency and the amplitude it ramps to.
    fn control(&mut self) {
        let dt = self.dt;
        self.advance_fade();
        if self.mode == Mode::Idle {
            return;
        }
        let mut d = self.d;
        let sr = self.sr;

        // ---- the slow dials glide: a preset (or any jump of a setting) is heard as a change over about a second,
        // never as a step. ACTIVITY has its own glide below, the pitches theirs, the stereo places theirs. ----
        let a_sm = if self.snap { 1.0 } else { (dt / SETTLE).min(1.0) };
        let want = [d.drift, d.pulse, d.colour, d.width, d.level];
        for (s, w) in self.sm.iter_mut().zip(want.iter()) {
            *s += (*w - *s) * a_sm;
        }
        d.drift = self.sm[0];
        d.pulse = self.sm[1];
        d.colour = self.sm[2];
        d.width = self.sm[3];
        d.level = self.sm[4];

        // ---- the night, the activity and the breakup ----
        let auto = (1..=4).contains(&d.night);
        if auto {
            self.last_len = NIGHT_SECONDS[(d.night - 1) as usize];
            self.story_t += dt;
        }
        let story_on = auto || (d.night == 5 && self.story_t > 0.0);
        let u = clamp(self.story_t / self.last_len, 0.0, 1.0);
        let so = if story_on { Some(self.story.eval(u, self.last_len)) } else { None };
        let (mut k_t, boost, b_story) = match so {
            Some(o) => (o.k, o.boost, o.b),
            None => (d.activity, 0.0, 0.0),
        };
        k_t += d.hands[0] * (9.0 - k_t) * 0.9;
        let b_man = self.man_env(dt);
        let b = b_story.max(b_man);
        if self.snap {
            self.k_s = k_t;
        }
        self.k_s += (k_t - self.k_s) * (dt / 0.8).min(1.0);
        let k = clamp(self.k_s + 0.85 * b * (9.0 - self.k_s), 0.0, 9.0);
        let m_band = sstep(1.5, 4.5, k);
        let w_rays = sstep(4.8, 7.8, k);
        let corona = sstep(8.0, 9.0, k);
        let bell = sstep(1.0, 2.5, k) * (1.0 - sstep(5.0, 7.0, k));
        let depth = 0.35 + 0.65 * d.pulse;
        let patch_w = if d.pulse > 0.0 { clamp(bell.max(boost), 0.0, 1.0) } else { 0.0 };
        let dim = clamp(patch_w * depth, 0.0, 1.0);

        // ---- weights of the three colours ----
        let c = clamp(d.colour, -1.0, 1.0);
        let wg = 1.0 - 0.4 * c.abs();
        let wp = clamp(0.6 - 0.4 * c, 0.1, 1.0);
        let wr = clamp(0.45 + 0.55 * c, 0.12, 1.0);

        // ---- the pitch set and the glides ----
        let root = clamp(d.root, 12.0, 96.0);
        let second = SECONDS[(d.second as usize).min(6)];
        let key = ((root * 10.0) as i32, d.scale.min(7), d.second.min(6));
        if key != self.key {
            self.key = key;
            self.build_pitches(root, key.1 as usize, second);
        }
        if self.snap {
            self.rt = root;
        }
        let ga = 1.0 - libm::expf(-dt / GLIDE);
        self.rt += (root - self.rt) * ga;
        let np = self.np;
        let wide = if d.scale == 7 { 3.0 } else { 1.0 };
        for kk in 0..NCOL {
            let j = (kk * np / NCOL).min(np - 1);
            self.tgt[O_COL + kk] = self.pitches[j] + 0.05 * wide * self.detune[O_COL + kk];
        }
        const PUR_OFF: [f32; NPUR] = [-12.0, -11.92, -6.0, -5.9, 6.0, 5.93];
        for i in 0..NPUR {
            self.tgt[O_PUR + i] = self.rt + PUR_OFF[i];
        }
        const RED_AT: [f32; 3] = [0.55, 0.68, 0.80];
        for i in 0..NRED {
            let j = ((RED_AT[i / 2] * np as f32) as usize).min(np - 1);
            self.tgt[O_RED + i] = self.pitches[j] + if i % 2 == 0 { -0.007 } else { 0.007 };
        }
        self.tgt[O_SUB] = self.rt - 12.0;
        self.tgt[O_SUB + 1] = self.rt - 0.02;
        const SHIM_AT: [usize; NSHIM] = [1, 4, 8];
        for i in 0..NSHIM {
            let j = np.saturating_sub(SHIM_AT[i]).min(np - 1);
            self.tgt[O_SHIM + i] = self.pitches[j] + 0.03 * self.detune[O_SHIM + i];
        }
        for i in (0..O_RAY).chain(O_SUB..NOSC) {
            if self.snap {
                self.semi[i] = self.tgt[i];
            } else {
                self.semi[i] += (self.tgt[i] - self.semi[i]) * ga;
            }
            self.inc[i] = inc_of(self.semi[i], sr);
        }

        // ---- the sky field: an arc, folds that travel, and a noise of each column's own ----
        let kf = 0.25 + 2.0 * libm::powf(k / 9.0, 1.5);
        let speed = 0.3 * libm::powf(30.0, d.drift) * kf;
        const BASE: [f32; 3] = [0.05, -0.08, 0.13];
        for i in 0..3 {
            self.jit[i] += (uni(&mut self.rng) * 2.0 - 1.0 - self.jit[i]) * (dt / 4.0);
            self.fph[i] = wrap(self.fph[i] + (BASE[i] * (1.0 + 0.5 * self.jit[i])) * speed * dt);
        }
        self.arc_ph = wrap(self.arc_ph + 0.004 * dt);
        let pw = 1.0 + 2.5 * m_band + 1.5 * w_rays;
        let slope = (7.0 - 5.5 * k / 9.0 - 4.0 * d.hands[1]).max(0.5);
        let nz_a = (dt / 1.6).min(1.0);
        let mut pb = 0.0f32;
        let pl = [self.patches[0].level(), self.patches[1].level(), self.patches[2].level(), self.patches[3].level()];
        for kk in 0..NCOL {
            let x = (kk as f32 + 0.5) / NCOL as f32;
            self.nz[kk] += (uni(&mut self.rng) * 3.4 - 1.7 - self.nz[kk]) * nz_a;
            let h1 = 0.5 + 0.5 * sine(wrap(1.15 * x + self.fph[0]));
            let h2 = 0.5 + 0.5 * sine(wrap(2.4 * x + self.fph[1]));
            let h3 = 0.5 + 0.5 * sine(wrap(3.7 * x + self.fph[2]));
            let fold = libm::powf(0.45 * h1 + 0.35 * h2 + 0.20 * h3, pw);
            let arc = 0.7 + 0.3 * sine(wrap(0.5 * x + self.arc_ph));
            let br = (arc * (1.0 - 0.6 * m_band) + 1.6 * m_band * fold) * (1.0 + 0.25 * self.nz[kk] * (0.3 + 0.7 * m_band));
            let oct = ((self.semi[O_COL + kk] - self.rt) * (1.0 / 12.0)).max(0.0);
            let tilt = pow2(-slope * oct * (1.0 / 6.0206));
            let a0 = clamp(0.25 + 0.75 * br, 0.0, 1.6) * tilt * wg;
            // The patches: where a patch is lit the column is at full strength, elsewhere it is dimmed by `dim`.
            let mut pe = 0.0f32;
            for (p, l) in self.patches.iter().zip(pl.iter()) {
                pe = pe.max(l * p.cover(x));
            }
            let a = a0 * (1.0 - dim * (1.0 - clamp(pe, 0.0, 1.0)));
            pb += 0.5 * a0 * a0;
            self.amp[O_COL + kk] = a;
            self.view.col[kk] = clamp(a, 0.0, 1.0);
            let sc = wrap(kk as f32 * 0.618_034 + 0.13) * 2.0 - 1.0;
            let p = match d.sky {
                1 => (2.0 * x - 1.0) * 0.95,
                2 => (if kk % 2 == 0 { -1.0 } else { 1.0 }) * (2.0 * x - 1.0).abs() * 0.95,
                _ => sc * 0.45,
            };
            self.pan[O_COL + kk] = p * d.width;
        }

        // ---- purple, red, sub: the steady layers ----
        let mut pur_sum = 0.0;
        for i in 0..NPUR {
            self.lfo[i] = wrap(self.lfo[i] + (0.04 + 0.016 * i as f32) * dt);
            let a = 0.35 * wp * (0.45 + 0.55 * m_band) * (0.6 + 0.4 * (0.5 + 0.5 * sine(self.lfo[i])));
            self.amp[O_PUR + i] = a;
            pb += 0.5 * a * a;
            pur_sum += a;
            let x = 0.05 + 0.05 * i as f32;
            let p = match d.sky {
                1 => (2.0 * x - 1.0) * 0.95,
                2 => (if i % 2 == 0 { -1.0 } else { 1.0 }) * (2.0 * x - 1.0).abs() * 0.95,
                _ => if i % 2 == 0 { -0.3 } else { 0.3 },
            };
            self.pan[O_PUR + i] = p * d.width;
        }
        let mut red_sum = 0.0;
        for i in 0..NRED {
            self.lfo[NPUR + i] = wrap(self.lfo[NPUR + i] + (0.02 + 0.007 * i as f32) * dt);
            let a = 0.38 * wr * (0.45 + 0.55 * sstep(3.0, 9.0, k)) * (0.85 + 0.15 * sine(self.lfo[NPUR + i]));
            self.amp[O_RED + i] = a;
            pb += 0.5 * a * a;
            red_sum += a;
            let x = 0.70 + 0.05 * i as f32;
            let p = match d.sky {
                1 => (2.0 * x - 1.0) * 0.95,
                2 => (if i % 2 == 0 { -1.0 } else { 1.0 }) * (2.0 * x - 1.0).abs() * 0.95,
                _ => if i % 2 == 0 { 0.35 } else { -0.35 },
            };
            self.pan[O_RED + i] = p * d.width;
        }
        self.amp[O_SUB] = 0.5 * wg * (1.0 - 0.2 * m_band);
        self.amp[O_SUB + 1] = 0.35 * wg;
        pb += 0.5 * (self.amp[O_SUB] * self.amp[O_SUB] + self.amp[O_SUB + 1] * self.amp[O_SUB + 1]);
        self.pan[O_SUB] = 0.0;
        self.pan[O_SUB + 1] = 0.0;
        let bed = pb.max(1.0e-6).sqrt();

        // ---- shimmer: high, quiet, wakes with the activity ----
        for i in 0..NSHIM {
            self.lfo[NPUR + NRED + i] = wrap(self.lfo[NPUR + NRED + i] + (0.31 + 0.13 * i as f32) * dt);
            let f = 0.5 + 0.5 * sine(self.lfo[NPUR + NRED + i]);
            self.amp[O_SHIM + i] = 0.12 * bed * sstep(2.0, 9.0, k) * f * f;
            let x = 0.9 - 0.15 * i as f32;
            self.pan[O_SHIM + i] = if d.sky == 0 { (if i % 2 == 0 { 0.4 } else { -0.4 }) * d.width } else { (2.0 * x - 1.0) * 0.95 * d.width };
        }

        // ---- the rays: flares that rise in pitch and flicker ----
        self.cooldown = (self.cooldown - dt).max(0.0);
        let rate = 1.6 * w_rays + 4.0 * corona + 3.0 * b;
        if uni(&mut self.rng) < rate * dt {
            self.spawn_ray(None);
        }
        let h1 = d.hands[1];
        let rise = (h1 - self.hand_prev) / dt;
        self.hand_prev = h1;
        if rise > 3.0 && self.cooldown <= 0.0 {
            self.cooldown = 0.15;
            self.spawn_ray(Some(h1));
        }
        let ray_vol = 1.5 * bed * (0.5 + 0.5 * w_rays.max(b));
        let top_w = 0.5 * (wr + wp);
        let mut ray_view = [[0.0f32; 3]; NRAY];
        for r in 0..NRAY {
            let i0 = O_RAY + 2 * r;
            let ry = &mut self.rays[r];
            if ry.on {
                ry.t += dt;
                ry.fph = wrap(ry.fph + ry.frate * dt);
                let e = if ry.t < ry.atk { ry.t / ry.atk } else { libm::expf(-(ry.t - ry.atk) / ry.tau) };
                if ry.t > ry.atk + 5.0 * ry.tau {
                    ry.on = false;
                }
                let flick = 0.1 + 0.9 * (0.5 + 0.5 * sine(ry.fph));
                let s = ry.s0 + ry.glide * (1.0 - libm::expf(-ry.t / 0.18));
                let a = ry.amp * e * flick;
                let x = ry.x;
                let sgn = ry.sgn;
                let age = ry.t;
                self.inc[i0] = inc_of(s, sr);
                self.inc[i0 + 1] = inc_of(s + 12.03, sr);
                self.amp[i0] = ray_vol * a * wg.max(0.4);
                self.amp[i0 + 1] = ray_vol * a * 0.45 * top_w;
                let p0 = match d.sky {
                    1 => (2.0 * x - 1.0) * 0.95,
                    2 => sgn * (2.0 * x - 1.0).abs() * 0.95,
                    _ => sgn * 0.3,
                };
                // Corona: the burst opens outward across the stereo image as it fades.
                let open = corona * sgn * clamp(age / 0.6, 0.0, 1.0) * 0.6;
                let p = clamp(p0 + open, -1.0, 1.0) * d.width;
                self.pan[i0] = p;
                self.pan[i0 + 1] = p;
                ray_view[r] = [x, clamp(a, 0.0, 1.0), flick];
            } else {
                self.amp[i0] = 0.0;
                self.amp[i0 + 1] = 0.0;
            }
        }

        // ---- the patches ----
        let prate = 0.5 + 1.5 * d.pulse;
        for p in self.patches.iter_mut() {
            p.step(dt, prate, &mut self.rng);
        }

        // ---- loudness: the bed is held at one RMS whatever the activity; the rays come on top of it ----
        let target = (0.085 + 0.045 * k / 9.0) * clamp(d.level, 0.0, 1.5);
        let norm_t = target / bed;
        if self.snap {
            self.norm = norm_t;
        }
        self.norm += (norm_t - self.norm) * 0.02;
        if !self.norm.is_finite() {
            self.norm = 1.0;
        }
        let gain = self.g * self.norm * (if self.touch < TOUCH_RAMP { self.touch / TOUCH_RAMP } else { 1.0 });
        let inv = 1.0 / CTRL as f32;
        let a_pan = if self.snap { 1.0 } else { (dt / SETTLE).min(1.0) };
        for i in 0..NOSC {
            if (O_RAY..O_SUB).contains(&i) {
                self.pan_s[i] = self.pan[i];
            } else {
                self.pan_s[i] += (self.pan[i] - self.pan_s[i]) * a_pan;
            }
            let (gl, gr) = pan_gains(self.pan_s[i]);
            let a = if self.amp[i].is_finite() { self.amp[i] * gain } else { 0.0 };
            let (tl, tr) = (a * gl, a * gr);
            self.dl[i] = flush((tl - self.al[i]) * inv);
            self.dr[i] = flush((tr - self.ar[i]) * inv);
        }
        self.snap = false;

        // ---- what the screen reads ----
        let v = &mut self.view;
        v.purple = clamp(pur_sum / (NPUR as f32 * 0.35), 0.0, 1.0);
        v.red = clamp(red_sum / (NRED as f32 * 0.38), 0.0, 1.0);
        v.ray = ray_view;
        for (i, p) in self.patches.iter().enumerate() {
            v.patch[i] = [p.cx, p.w, p.level()];
        }
        v.k = k;
        v.b = b;
        v.patch_w = dim;
        v.u = if story_on { u } else { -1.0 };
        v.phase = so.map(|o| o.phase);
        v.fade = self.g;
        v.root = self.rt;
        v.on = self.mode == Mode::In || self.mode == Mode::On;
    }

    /// Interleaved. `out.len()` is a multiple of `channels`. Silent (and nearly free) until `start`.
    pub fn render(&mut self, out: &mut [f32], channels: usize) {
        let ch = channels.max(1);
        let frames = out.len() / ch;
        if self.mode == Mode::Idle {
            out.fill(0.0);
            self.view.on = false;
            self.view.fade = 0.0;
            return;
        }
        let mut n = 0;
        while n < frames {
            if self.pos == 0 {
                self.control();
                if self.mode == Mode::Idle {
                    out[n * ch..].fill(0.0);
                    return;
                }
            }
            let run = (CTRL - self.pos).min(frames - n);
            for _ in 0..run {
                let (mut l, mut r) = (0.0f32, 0.0f32);
                for i in 0..NOSC {
                    let s = sine(self.ph[i]);
                    l += s * self.al[i];
                    r += s * self.ar[i];
                    let mut p = self.ph[i] + self.inc[i];
                    if p >= 1.0 {
                        p -= 1.0;
                    }
                    self.ph[i] = p;
                    self.al[i] += self.dl[i];
                    self.ar[i] += self.dr[i];
                }
                // DC block (about 4 Hz), then the soft limiter: |y| <= 1 whatever comes in.
                let (xl, xr) = (l, r);
                l = flush(xl - self.hp[0][0] + 0.9995 * self.hp[0][1]);
                r = flush(xr - self.hp[1][0] + 0.9995 * self.hp[1][1]);
                self.hp[0] = [xl, l];
                self.hp[1] = [xr, r];
                let l = if l.is_finite() { sat(l) } else { 0.0 };
                let r = if r.is_finite() { sat(r) } else { 0.0 };
                let f = &mut out[n * ch..(n + 1) * ch];
                for (c, o) in f.iter_mut().enumerate() {
                    *o = if c % 2 == 0 { l } else { r };
                }
                n += 1;
            }
            self.pos = (self.pos + run) % CTRL;
        }
    }
}

#[cfg(test)]
impl Sky {
    /// Test hook: patch 0 held on with a given 3 Hz flicker, the other three off for good.
    pub(crate) fn pin_patch(&mut self, f3: f32, d3: f32) {
        for (i, p) in self.patches.iter_mut().enumerate() {
            p.hold = 1.0e9;
            p.t = 0.0;
            p.on = i == 0;
            p.e = if i == 0 { 1.0 } else { 0.0 };
            p.inten = 1.0;
            p.has3 = true;
            p.f3 = f3;
            p.d3 = d3;
            p.cx = 0.5;
            p.w = 10.0;
            p.v = 0.0;
        }
    }
    /// The first patch's raw (unshaped) envelope and its state.
    pub(crate) fn patch0(&self) -> (f32, bool) {
        (self.patches[0].e, self.patches[0].on)
    }
    pub(crate) fn pitch_list(&self) -> &[f32] {
        &self.pitches[..self.np]
    }
    pub(crate) fn column_pitch(&self, k: usize) -> f32 {
        self.semi[O_COL + k]
    }
}
