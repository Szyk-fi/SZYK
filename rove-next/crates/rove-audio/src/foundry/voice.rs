//! Foundry source port from src/apps/foundry/sources.rs.
//! Source formulas and constants retained; validation and ownership adapted.
use std::f32::consts::PI;
mod extra;
mod models;
use extra::Extra;
use models::{Modal, Thump};

pub const MAX_SECONDS: f32 = 12.0;
const MODES: usize = 8;
const SILENT: f32 = 2e-5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    Bar,
    Plate,
    Bowl,
    Skin,
    #[default]
    Thump,
    String,
    Dust,
    Metal,
    Friction,
    Spring,
    Glitch,
}

impl Source {
    pub fn from_index(value: usize) -> Option<Self> {
        [
            Self::Bar,
            Self::Plate,
            Self::Bowl,
            Self::Skin,
            Self::Thump,
            Self::String,
            Self::Dust,
            Self::Metal,
            Self::Friction,
            Self::Spring,
            Self::Glitch,
        ]
        .get(value)
        .copied()
    }

    pub fn base_hz(self) -> f32 {
        match self {
            Self::Bar => 523.25,
            Self::Plate => 329.63,
            Self::Bowl => 220.0,
            Self::Skin => 130.81,
            Self::Thump => 49.0,
            Self::String => 110.0,
            Self::Dust => 1200.0,
            Self::Metal => 293.66,
            Self::Friction => 392.0,
            Self::Spring => 174.61,
            Self::Glitch => 587.33,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub source: Source,
    pub frequency: f32,
    pub velocity: f32,
    pub material: f32,
    pub size: f32,
    pub damp: f32,
    pub grit: f32,
    pub seed: u32,
}

impl Hit {
    fn valid(self, rate: u32) -> bool {
        (8000..=192000).contains(&rate)
            && (20.0..=rate as f32 * 0.45).contains(&self.frequency)
            && [
                self.velocity,
                self.material,
                self.size,
                self.damp,
                self.grit,
            ]
            .iter()
            .all(|v| (0.0..=1.0).contains(v))
    }
}

#[derive(Clone, Copy, Default)]
struct Rng(u32);

impl Rng {
    fn new(seed: u32) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9).wrapping_add(0x7F4A_7C15) | 1)
    }

    fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    fn uni(&mut self) -> f32 {
        (self.next() >> 8) as f32 / (1_u32 << 24) as f32
    }

    fn bi(&mut self) -> f32 {
        self.uni() * 2.0 - 1.0
    }
}

fn fz(x: f32) -> f32 {
    (x + 1e-18) - 1e-18
}

fn decay_gain(t60: f32, rate: f32) -> f32 {
    (-6.907_755 / (t60.max(1e-4) * rate)).exp()
}

fn sin_cyc(x: f32) -> f32 {
    let x = x - x.floor();
    let t = if x < 0.5 { 2.0 * x } else { 2.0 * x - 2.0 };
    let y = 4.0 * t * (1.0 - t.abs());
    0.225 * (y * y.abs() - y) + y
}

/// Original shape ratios; Thump has no modal bank.
pub fn mode_ratios(source: Source) -> Option<[f32; MODES]> {
    Some(match source {
        Source::Bar => {
            let x = [
                4.730_04_f32,
                7.853_20,
                10.995_61,
                14.137_17,
                17.278_76,
                20.420_35,
                23.561_94,
                26.703_54,
            ];
            std::array::from_fn(|i| (x[i] / x[0]).powi(2))
        }
        Source::Plate => {
            // Fixed insertion sort of the lowest rectangular plate modes.
            let mut v = [0.0_f32; 25];
            for i in 0..25 {
                let (m, n) = (i / 5 + 1, i % 5 + 1);
                let x = (m * m) as f32 + (n * n) as f32 / 2.0;
                let mut j = i;
                while j > 0 && v[j - 1] > x {
                    v[j] = v[j - 1];
                    j -= 1;
                }
                v[j] = x;
            }
            std::array::from_fn(|i| v[i] / v[0])
        }
        Source::Bowl => {
            let f = |n: f32| n * (n * n - 1.0) / (n * n + 1.0).sqrt();
            std::array::from_fn(|i| f(i as f32 + 2.0) / f(2.0))
        }
        Source::Skin => [1.0, 1.5933, 2.1355, 2.2954, 2.6531, 2.9173, 3.1554, 3.5001],
        _ => return None,
    })
}

#[derive(Clone, Copy, Default)]
struct Resonator {
    b1: f32,
    b2: f32,
    g: f32,
    y1: f32,
    y2: f32,
}

impl Resonator {
    fn set(&mut self, frequency: f32, t60: f32, rate: f32) {
        let w = 2.0 * PI * (frequency / rate).clamp(0.0, 0.49);
        let r = decay_gain(t60, rate);
        self.b1 = 2.0 * r * w.cos();
        self.b2 = -r * r;
        self.g = w.sin();
    }

    fn tick(&mut self, x: f32) -> f32 {
        let y = self.b1 * self.y1 + self.b2 * self.y2 + self.g * x;
        self.y2 = self.y1;
        self.y1 = fz(y);
        y
    }
}

#[derive(Clone, Copy, Default)]
enum Engine {
    #[default]
    Off,
    Modal(Modal),
    Thump(Thump),
    Extra,
}

/// Voice owns reusable delay storage allocated off the callback.
#[derive(Default)]
pub struct Voice {
    engine: Engine,
    extra: Extra,
    rng: Rng,
    rate: f32,
    velocity: f32,
    age: u32,
    level: f32,
    level_fall: f32,
    max_age: u32,
    fade: f32,
    fade_step: f32,
}

impl Voice {
    pub fn active(&self) -> bool {
        !matches!(self.engine, Engine::Off)
    }

    pub fn level(&self) -> f32 {
        if self.active() {
            self.level
        } else {
            0.0
        }
    }

    pub fn stop(&mut self) {
        self.engine = Engine::Off;
    }

    pub fn trigger(&mut self, hit: Hit, rate: u32) -> bool {
        if !hit.valid(rate) {
            return false;
        }
        let rate = rate as f32;
        let mut rng = Rng::new(hit.seed);
        self.engine = match mode_ratios(hit.source) {
            Some(ratios) => Engine::Modal(Modal::new(hit, ratios, rate, &mut rng)),
            None if hit.source == Source::Thump => Engine::Thump(Thump::new(hit, rate)),
            None => {
                self.extra.prepare(hit, rate, &mut rng);
                Engine::Extra
            }
        };
        self.rng = rng;
        self.rate = rate;
        self.velocity = hit.velocity;
        self.age = 0;
        self.level = 0.0;
        self.level_fall = (-1.0 / (0.02 * rate)).exp();
        self.max_age = (MAX_SECONDS * rate) as u32;
        self.fade = 1.0;
        self.fade_step = 1.0 / (0.05 * rate);
        true
    }

    pub fn tick(&mut self) -> f32 {
        let y = match &mut self.engine {
            Engine::Off => return 0.0,
            Engine::Modal(md) => md.tick(&mut self.rng, self.velocity),
            Engine::Thump(t) => t.tick(&mut self.rng, self.velocity, self.rate),
            Engine::Extra => self.extra.tick(self.rate, self.velocity, &mut self.rng),
        };
        let y = if y.is_finite() { y } else { 0.0 };
        self.age = self.age.saturating_add(1);
        let a = y.abs();
        self.level = if a > self.level {
            a
        } else {
            self.level * self.level_fall
        };
        let mut out = y;
        if self.age > self.max_age {
            self.fade -= self.fade_step;
            if self.fade <= 0.0 {
                self.stop();
                return 0.0;
            }
            out *= self.fade;
        }
        let quiet = match self.engine {
            Engine::Modal(md) => md.left == 0,
            Engine::Thump(t) => t.click == 0,
            Engine::Extra => self.extra.quiet_for_good(),
            Engine::Off => true,
        };
        if self.age > (0.03 * self.rate) as u32 && self.level < SILENT && quiet {
            self.stop();
        }
        out
    }
}
