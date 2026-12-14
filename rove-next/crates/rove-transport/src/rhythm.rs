//! Foundry's rhythm: what each lane plays on each step, as a pure function of its settings, the conductor, the
//! seed and where the lane is. The audio thread asks it step by step; the screen asks the same function to draw the
//! cycle that is playing, so what is drawn is what is played.
//!
//! A lane is EUCLID (k hits spread as evenly as possible over n steps, Toussaint 2005; the Bresenham form below
//! gives the same necklaces as Bjorklund's algorithm up to rotation), CHANCE (each step plays with a probability) or
//! TEXTURE (no steps: a cloud of strikes, handled by the engine). Lanes have their own lengths, so they drift
//! against each other (polymeter). Every choice that looks random is a hash of (seed, lane, step, cycle): the same
//! seed plays the same piece.
//!
//! Two sets of rhythm settings per lane, A and B; MORPH chooses per step which of the two decides (each step has a
//! fixed threshold, so turning MORPH up hands steps from A to B one at a time, and the hand-over stays put).

pub const MODES: [&str; 3] = ["EUCLID", "CHANCE", "TEXTURE"];
pub const M_EUCLID: u8 = 0;
pub const M_CHANCE: u8 = 1;
pub const M_TEXTURE: u8 = 2;
pub const MAX_STEPS: usize = 32;

/// One side (A or B) of a lane's rhythm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gen {
    pub steps: u8,
    pub hits: u8,
    pub rot: u8,
    /// EUCLID: the chance each hit plays. CHANCE: the chance each step plays.
    pub chance: f32,
    pub accent: f32,
    pub ratchet: f32,
    /// Lay back: every hit late by up to half a step.
    pub nudge: f32,
    /// Random lateness per hit, up to a quarter step.
    pub human: f32,
}
impl Default for Gen {
    fn default() -> Gen {
        Gen {
            steps: 16,
            hits: 4,
            rot: 0,
            chance: 1.0,
            accent: 0.25,
            ratchet: 0.0,
            nudge: 0.0,
            human: 0.1,
        }
    }
}

impl Gen {
    pub fn new(steps: u8, hits: u8, rot: u8) -> Gen {
        Gen {
            steps,
            hits,
            rot,
            ..Gen::default()
        }
    }
    pub fn sane(mut self) -> Gen {
        self.steps = self.steps.clamp(1, MAX_STEPS as u8);
        self.hits = self.hits.min(self.steps);
        self.rot %= self.steps;
        for v in [
            &mut self.chance,
            &mut self.accent,
            &mut self.ratchet,
            &mut self.nudge,
            &mut self.human,
        ] {
            *v = if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
        self
    }
}

/// The three conductor macros that move every lane at once (each 0..1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cond {
    /// 0.5 leaves every lane as written; below thins, above fills.
    pub density: f32,
    /// How much of each cycle is rolled again (0: every cycle the same).
    pub chaos: f32,
    /// More accents and ratchets above 0.3.
    pub tension: f32,
}

impl Default for Cond {
    fn default() -> Cond {
        Cond {
            density: 0.5,
            chaos: 0.2,
            tension: 0.3,
        }
    }
}

/// What a step plays.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StepHit {
    pub hit: bool,
    pub accent: bool,
    /// 1 = a single strike, 2..4 = a ratchet.
    pub ratchet: u8,
    pub vel: f32,
    /// How late, as a fraction of a step (0..0.75).
    pub delay: f32,
}

/// A 64-bit mix (splitmix64's finaliser).
pub fn hash(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// A hash of several keys as 0..1.
pub fn unit(keys: &[u64]) -> f32 {
    let mut h = 0x51_7c_c1_b7_27_22_0a_95u64;
    for k in keys {
        h = hash(h ^ k);
    }
    (h >> 40) as f32 / (1u64 << 24) as f32
}

/// The Euclidean (Bresenham) necklace: is step `s` of `n` a hit, with `k` hits, rotated by `rot`.
pub fn euclid(n: usize, k: usize, rot: usize, s: usize) -> bool {
    if n == 0 || n > MAX_STEPS || k == 0 {
        return false;
    }
    let k = k.min(n);
    let i = (s % n + rot % n) % n;
    (i * k) % n < k
}

/// The hit count after the density macro: up to half the length more or fewer.
fn dense_hits(g: &Gen, c: &Cond) -> usize {
    let n = g.steps.max(1) as f32;
    let k = g.hits as f32 + (c.density - 0.5) * n;
    (k.clamp(0.0, n) + 0.5) as usize
}

const K_REROLL: u64 = 1;
const K_ROT: u64 = 2;
const K_PLAY: u64 = 3;
const K_ACC: u64 = 4;
const K_RAT: u64 = 5;
const K_RATN: u64 = 6;
const K_HUM: u64 = 7;
const K_VEL: u64 = 8;
const K_MORPH: u64 = 9;

/// What one side plays at position `pos` (the lane's step count since the start).
fn side_step(g: &Gen, c: &Cond, mode: u8, seed: u32, lane: usize, side: u64, pos: u64) -> StepHit {
    let g = g.sane();
    let n = g.steps as u64;
    let s = (pos % n) as usize;
    let cycle = pos / n;
    let (seed, lane) = (
        seed as u64,
        (lane as u64).wrapping_add(side.wrapping_mul(16)),
    );
    // a CHAOS share of the steps is rolled afresh every cycle; the rest repeat
    let roll = if unit(&[seed, lane, s as u64, cycle, K_REROLL]) < c.chaos {
        cycle.saturating_add(1)
    } else {
        0
    };
    let hit = match mode {
        M_EUCLID => {
            // with chaos the necklace may also turn, a different amount each cycle
            let turn = if unit(&[seed, lane, cycle, K_ROT]) < c.chaos * 0.5 {
                (hash(seed ^ lane ^ cycle << 8) % n) as usize
            } else {
                0
            };
            euclid(n as usize, dense_hits(&g, c), g.rot as usize + turn, s)
                && unit(&[seed, lane, s as u64, roll, K_PLAY]) < g.chance
        }
        M_CHANCE => {
            let p = (g.chance * density_scale(c.density)).clamp(0.0, 1.0);
            unit(&[seed, lane, s as u64, roll, K_PLAY]) < p
        }
        _ => false,
    };
    if !hit {
        return StepHit::default();
    }
    let acc_p = (g.accent + (c.tension - 0.3) * 0.8).clamp(0.0, 1.0);
    let accent = unit(&[seed, lane, s as u64, roll, K_ACC]) < acc_p;
    let rat_p = (g.ratchet + (c.tension - 0.5).max(0.0) * 0.6).clamp(0.0, 1.0);
    let ratchet = if unit(&[seed, lane, s as u64, roll, K_RAT]) < rat_p {
        2 + (hash(seed ^ lane << 4 ^ s as u64 ^ roll << 12 ^ K_RATN) % 3) as u8
    } else {
        1
    };
    let human = (g.human + c.chaos * 0.2).min(1.0);
    let delay = (g.nudge * 0.5 + human * 0.25 * unit(&[seed, lane, s as u64, cycle, K_HUM]))
        .clamp(0.0, 0.75);
    let v = unit(&[seed, lane, s as u64, cycle, K_VEL]);
    let vel = if accent {
        0.95 + 0.05 * v
    } else {
        0.55 + 0.2 * v * (0.3 + human)
    };
    StepHit {
        hit,
        accent,
        ratchet,
        vel,
        delay,
    }
}

/// A lane's length as it is heard: the side that decides most of the steps.
fn lane_len(a: &Gen, b: &Gen, morph: f32) -> usize {
    (if morph < 0.5 { a.steps } else { b.steps }).clamp(1, MAX_STEPS as u8) as usize
}

/// Independent A/B configurations and recorded overlays for one lane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rhythm {
    pub a: Gen,
    pub b: Gen,
    pub mode: u8,
    pub recorded: u32,
    pub recorded_accents: u32,
}

impl Default for Rhythm {
    fn default() -> Self {
        Self {
            a: Gen::default(),
            b: Gen::default(),
            mode: M_EUCLID,
            recorded: 0,
            recorded_accents: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Context {
    pub conductor: Cond,
    pub morph: f32,
    pub seed: u32,
}

impl Default for Context {
    fn default() -> Self {
        Self {
            conductor: Cond::default(),
            morph: 0.0,
            seed: 0,
        }
    }
}

impl Context {
    pub fn valid(self) -> bool {
        [
            self.morph,
            self.conductor.density,
            self.conductor.chaos,
            self.conductor.tension,
        ]
        .iter()
        .all(|v| (0.0..=1.0).contains(v))
    }
}

impl Rhythm {
    pub fn valid(self) -> bool {
        self.mode <= M_TEXTURE
            && self.a == self.a.sane()
            && self.b == self.b.sane()
            && self.recorded_accents & !self.recorded == 0
    }

    pub fn length(self, morph: f32) -> usize {
        lane_len(&self.a, &self.b, morph)
    }

    /// The same pure function may be called by the screen and audio scheduler.
    pub fn step(self, ctx: Context, lane: usize, pos: u64) -> Option<StepHit> {
        if !self.valid() || !ctx.valid() || lane >= 8 {
            return None;
        }
        if self.mode == M_TEXTURE {
            return Some(StepHit::default());
        }
        let s = (pos % self.length(ctx.morph) as u64) as u32;
        let use_b = unit(&[u64::from(ctx.seed), lane as u64, u64::from(s), K_MORPH]) < ctx.morph;
        let (g, side) = if use_b { (&self.b, 1) } else { (&self.a, 0) };
        let mut h = side_step(g, &ctx.conductor, self.mode, ctx.seed, lane, side, pos);
        if self.recorded >> s & 1 == 1 {
            let acc = self.recorded_accents >> s & 1 == 1;
            if !h.hit {
                h = StepHit {
                    hit: true,
                    accent: acc,
                    ratchet: 1,
                    vel: if acc { 1.0 } else { 0.7 },
                    delay: 0.0,
                };
            } else if acc {
                h.accent = true;
                h.vel = h.vel.max(0.95);
            }
        }
        Some(h)
    }
}

/// no_std exponential on the only required domain [-1.5, 1.5].
/// Taylor expansion in f64; the 14th omitted term is below 1e-10 here.
fn density_scale(density: f32) -> f32 {
    let x = f64::from(density - 0.5) * 3.0 * core::f64::consts::LN_2;
    let mut term = 1.0;
    let mut sum = term;
    for n in 1..14 {
        term *= x / f64::from(n);
        sum += term;
    }
    sum as f32
}

/// A small random change to one side: a few of its settings nudged. `r` is any number (the mutation count).
pub fn mutate(g: &Gen, r: u64) -> Gen {
    let mut g = g.sane();
    let was = g;
    let u = |k: u64| unit(&[r, k, 0xF0]);
    let sgn = |k: u64| if unit(&[r, k, 0xF1]) < 0.5 { -1i32 } else { 1 };
    let mut changed = 0;
    for k in 0..8u64 {
        if u(k) > 0.45 && changed < 3 {
            continue;
        }
        changed += 1;
        match k {
            0 => {
                g.rot = ((g.rot as i32 + sgn(k) * (1 + (u(k + 20) * 3.0) as i32))
                    .rem_euclid(g.steps as i32)) as u8
            }
            1 => g.hits = (g.hits as i32 + sgn(k)).clamp(1, g.steps as i32) as u8,
            2 => g.chance = (g.chance + sgn(k) as f32 * 0.15).clamp(0.2, 1.0),
            3 => g.accent = (g.accent + sgn(k) as f32 * 0.15).clamp(0.0, 1.0),
            4 => g.ratchet = (g.ratchet + sgn(k) as f32 * 0.1).clamp(0.0, 0.6),
            5 => g.human = (g.human + sgn(k) as f32 * 0.1).clamp(0.0, 1.0),
            6 if u(k + 40) < 0.3 => {
                g.steps = (g.steps as i32 + sgn(k)).clamp(3, MAX_STEPS as i32) as u8
            }
            _ => g.nudge = (g.nudge + sgn(k) as f32 * 0.05).clamp(0.0, 0.5),
        }
        if changed >= 3 {
            break;
        }
    }
    // every nudge above can land on a limit it already sat at; a mutation that changes nothing reads as a dead button
    let mut g = g.sane();
    if g == was {
        g.rot = ((g.rot as usize + 1) % g.steps as usize) as u8;
        if g == was {
            g.hits = if g.hits > 1 {
                g.hits - 1
            } else {
                (g.hits + 1).min(g.steps)
            };
        }
    }
    g
}

