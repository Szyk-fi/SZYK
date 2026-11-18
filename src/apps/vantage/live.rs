//! What the picture knows each frame (`Live`: the numbers the audio thread publishes, plus the settings) and what it
//! remembers (`Visuals`: the history of both hands, the phosphor of the radar, the aurora's particles).
//!
//! Honesty about the sensors: each of the two depth sensors gives ONE range reading (a number, no bearing, no zones).
//! Every "scan", "cloud" and "terrain" here is that number drawn over time (a history), or its field of view drawn at the
//! measured range. Nothing in any view is a measured shape. docs/VANTAGE.md says so too.

use super::engine::NV;
use super::model::*;
use super::ui::*;
use crate::apps::pedalboard::canvas::Canvas;

/// Frames of history kept for each hand (about 6 seconds at 60 a second).
pub const HIST: usize = 360;
/// The radar's arm: revolutions per second.
pub const SWEEP_REV_S: f32 = 0.42;
/// The beams as the radar draws them (radians from straight up, clockwise): fanned out for legibility; the real sensors
/// look the same way.
pub const BEAM_AT: [f32; 2] = [-0.62, 0.62];
/// A typical time-of-flight sensor's field of view, half angle (13.5 degrees).
pub const BEAM_HALF: f32 = 0.236;

/// The numbers one frame of the picture is made from.
#[derive(Clone, Copy)]
pub struct Live {
    /// Zone grids, poses and gestures when there are any (`depth.rs`); `depth.on()` says whether to use them.
    pub depth: super::depth::DepthLive,
    /// Window-normalised closeness per hand, 0..1 (0 when absent).
    pub v: [f32; 2],
    pub present: [bool; 2],
    /// The pitch each hand asks for (semitones).
    pub semis: [f32; 2],
    pub notes: [i32; NV],
    pub amps: [f32; NV],
    pub level: f32,
    pub bands: [f32; 8],
    pub bright: f32,
    pub space: f32,
    pub root: i32,
    pub low: i32,
    pub range: i32,
    pub scale: i32,
    pub mode: i32,
    pub pitch_hand: usize,
    pub touch: [bool; 2],
    pub armed: bool,
    pub latched: bool,
}
impl Default for Live {
    fn default() -> Live {
        Live {
            depth: super::depth::DepthLive::default(),
            v: [0.0; 2],
            present: [false; 2],
            semis: [0.0; 2],
            notes: [-1; NV],
            amps: [0.0; NV],
            level: 0.0,
            bands: [0.0; 8],
            bright: 0.5,
            space: 0.0,
            root: 0,
            low: 48,
            range: 2,
            scale: 7,
            mode: 0,
            pitch_hand: 1,
            touch: [false; 2],
            armed: true,
            latched: false,
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Particle {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub life: f32,
    pub hue: f32,
}

#[derive(Clone, Copy)]
pub struct Ripple {
    pub note: f32,
    pub age: f32,
    pub hue: f32,
}

/// The rows of audio spectrum kept for the terrain (one per `ROW_TICKS` frames).
pub const BAND_ROWS: usize = 64;
pub const ROW_TICKS: usize = 5;

pub struct Visuals {
    pub t: f32,
    pub frame: u32,
    pub view: usize,
    pub sweep: f32,
    pub hist: [Trace<HIST>; 2],
    pub phos: Canvas,
    pub trail: Canvas,
    pub parts: Vec<Particle>,
    pub stars: Vec<[f32; 3]>,
    pub ripples: Vec<Ripple>,
    pub band_hist: [[f32; 8]; BAND_ROWS],
    pub band_head: usize,
    pub last_notes: [i32; NV],
    pub rng: u32,
    /// Seconds a hand has been over a sensor since the app opened (the first-minute hint goes away with it).
    pub engaged: f32,
}

pub const MAX_PARTS: usize = 320;
pub const MAX_RIPPLES: usize = 24;

impl Visuals {
    pub fn new() -> Visuals {
        let mut rng = 0x2F6E_2B1Du32;
        let mut stars = Vec::with_capacity(90);
        for _ in 0..90 {
            let a = frand(&mut rng);
            let b = frand(&mut rng);
            let c = frand(&mut rng);
            stars.push([a * PW as f32, b * PH as f32 * 0.8, 0.3 + 0.7 * c]);
        }
        let mut phos = Canvas::new(PW as usize, PH as usize);
        phos.fill(0x000000);
        let mut trail = Canvas::new(PW as usize, PH as usize);
        trail.fill(0x000000);
        Visuals {
            t: 0.0,
            frame: 0,
            view: 0,
            sweep: 0.0,
            hist: [Trace::new(), Trace::new()],
            phos,
            trail,
            parts: Vec::with_capacity(MAX_PARTS),
            stars,
            ripples: Vec::with_capacity(MAX_RIPPLES),
            band_hist: [[0.0; 8]; BAND_ROWS],
            band_head: 0,
            last_notes: [-1; NV],
            rng,
            engaged: 0.0,
        }
    }

    /// One screen frame of `dt` seconds.
    pub fn update(&mut self, live: &Live, view: usize, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);
        self.t += dt;
        self.frame = self.frame.wrapping_add(1);
        for h in 0..2 {
            self.hist[h].push(if live.present[h] { live.v[h] } else { -1.0 }, live.semis[h]);
        }
        if live.present[0] || live.present[1] || live.touch[0] || live.touch[1] {
            self.engaged += dt;
        }
        if self.frame as usize % ROW_TICKS == 0 {
            self.band_head = (self.band_head + 1) % BAND_ROWS;
            self.band_hist[self.band_head] = live.bands;
        }
        if view != self.view {
            self.view = view;
            self.phos.fill(0x000000);
            self.trail.fill(0x000000);
            self.parts.clear();
        }
        match view {
            0 => super::v_ppi::update(self, live, dt),
            3 => super::v_aurora::update(self, live, dt),
            4 => super::v_rings::update(self, live, dt),
            _ => {}
        }
        self.last_notes = live.notes;
    }

    /// Paints the plot area (below the top bar, above the bottom bar) of view `view` into `c` (already black).
    pub fn paint(&mut self, c: &mut Canvas, live: &Live, bars: &Bars) {
        match self.view {
            0 => super::v_ppi::paint(self, c, live, bars),
            1 => super::v_cloud::paint(self, c, live, bars),
            2 => super::v_terrain::paint(self, c, live, bars),
            3 => super::v_aurora::paint(self, c, live, bars),
            _ => super::v_rings::paint(self, c, live, bars),
        }
        if live.depth.on() {
            let col = if live.depth.source == super::depth::Source::Model { 0xFF4FA3 } else { 0x4DFF8A };
            label(c, &live.depth.caption(), 360, PY + PH - 14, crate::apps::pedalboard::canvas::Fnt::M, col, 0);
        }
        if self.engaged < 1.2 && live.armed {
            let a = (0.55 + 0.45 * (self.t * 2.6).sin()) * (1.0 - self.engaged / 1.2).clamp(0.0, 1.0);
            let col = crate::apps::pedalboard::canvas::mix(0x000000, INK, a);
            label(c, "HOLD A HAND OVER EITHER SENSOR", 360, PY + PH - 40, crate::apps::pedalboard::canvas::Fnt::M, col, 0);
            let col2 = crate::apps::pedalboard::canvas::mix(0x000000, DIM, a);
            label(c, "OR DRAG ON THE LEFT OR RIGHT OF THIS PICTURE", 360, PY + PH - 20, crate::apps::pedalboard::canvas::Fnt::M, col2, 0);
        }
    }

    pub fn rand(&mut self) -> f32 {
        frand(&mut self.rng)
    }
}

/// A uniform number in 0..1 from a xorshift state.
pub fn frand(s: &mut u32) -> f32 {
    if *s == 0 {
        *s = 0x9E37_79B9;
    }
    *s ^= *s << 13;
    *s ^= *s >> 17;
    *s ^= *s << 5;
    (*s >> 8) as f32 / (1u32 << 24) as f32
}

/// Wraps an angle to -PI..PI.
pub fn wrap_pi(a: f32) -> f32 {
    let t = std::f32::consts::TAU;
    let mut x = a % t;
    if x > std::f32::consts::PI {
        x -= t;
    } else if x < -std::f32::consts::PI {
        x += t;
    }
    x
}
