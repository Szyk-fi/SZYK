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
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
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
        Gen { steps: 16, hits: 4, rot: 0, chance: 1.0, accent: 0.25, ratchet: 0.0, nudge: 0.0, human: 0.1 }
    }
}

impl Gen {
    pub fn new(steps: u8, hits: u8, rot: u8) -> Gen {
        Gen { steps, hits, rot, ..Gen::default() }
    }
    pub fn sane(mut self) -> Gen {
        self.steps = self.steps.clamp(1, MAX_STEPS as u8);
        self.hits = self.hits.min(self.steps);
        self.rot %= self.steps;
        for v in [&mut self.chance, &mut self.accent, &mut self.ratchet, &mut self.nudge, &mut self.human] {
            *v = if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 };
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
        Cond { density: 0.5, chaos: 0.2, tension: 0.3 }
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
    if n == 0 || k == 0 {
        return false;
    }
    let k = k.min(n);
    let i = (s + rot) % n;
    (i * k) % n < k
}

/// The hit count after the density macro: up to half the length more or fewer.
pub fn dense_hits(g: &Gen, c: &Cond) -> usize {
    let n = g.steps.max(1) as f32;
    let k = g.hits as f32 + (c.density - 0.5) * n;
    k.round().clamp(0.0, n) as usize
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
pub fn side_step(g: &Gen, c: &Cond, mode: u8, seed: u32, lane: usize, side: u64, pos: u64) -> StepHit {
    let g = g.sane();
    let n = g.steps as u64;
    let s = (pos % n) as usize;
    let cycle = pos / n;
    let (seed, lane) = (seed as u64, lane as u64 + side * 16);
    // a CHAOS share of the steps is rolled afresh every cycle; the rest repeat
    let roll = if unit(&[seed, lane, s as u64, cycle, K_REROLL]) < c.chaos { cycle + 1 } else { 0 };
    let hit = match mode {
        M_EUCLID => {
            // with chaos the necklace may also turn, a different amount each cycle
            let turn = if unit(&[seed, lane, cycle, K_ROT]) < c.chaos * 0.5 { (hash(seed ^ lane ^ cycle << 8) % n) as usize } else { 0 };
            euclid(n as usize, dense_hits(&g, c), g.rot as usize + turn, s) && unit(&[seed, lane, s as u64, roll, K_PLAY]) < g.chance
        }
        M_CHANCE => {
            let p = (g.chance * 2f32.powf((c.density - 0.5) * 3.0)).clamp(0.0, 1.0);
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
    let ratchet = if unit(&[seed, lane, s as u64, roll, K_RAT]) < rat_p { 2 + (hash(seed ^ lane << 4 ^ s as u64 ^ roll << 12 ^ K_RATN) % 3) as u8 } else { 1 };
    let human = (g.human + c.chaos * 0.2).min(1.0);
    let delay = (g.nudge * 0.5 + human * 0.25 * unit(&[seed, lane, s as u64, cycle, K_HUM])).clamp(0.0, 0.75);
    let v = unit(&[seed, lane, s as u64, cycle, K_VEL]);
    let vel = if accent { 0.95 + 0.05 * v } else { 0.55 + 0.2 * v * (0.3 + human) };
    StepHit { hit, accent, ratchet, vel, delay }
}

/// A lane's length as it is heard: the side that decides most of the steps.
pub fn lane_len(a: &Gen, b: &Gen, morph: f32) -> usize {
    (if morph < 0.5 { a.steps } else { b.steps }).clamp(1, MAX_STEPS as u8) as usize
}

/// What the lane plays at `pos`: A or B by the step's own threshold, then a recorded hit on top.
#[allow(clippy::too_many_arguments)]
pub fn lane_step(a: &Gen, b: &Gen, morph: f32, c: &Cond, mode: u8, seed: u32, lane: usize, pos: u64, rec: u32, rec_acc: u32) -> StepHit {
    if mode == M_TEXTURE {
        return StepHit::default();
    }
    let len = lane_len(a, b, morph) as u64;
    let s = (pos % len) as u32;
    let use_b = unit(&[seed as u64, lane as u64, s as u64, K_MORPH]) < morph;
    let mut h = if use_b { side_step(b, c, mode, seed, lane, 1, pos) } else { side_step(a, c, mode, seed, lane, 0, pos) };
    if s < 32 && rec >> s & 1 == 1 {
        let acc = rec_acc >> s & 1 == 1;
        if !h.hit {
            h = StepHit { hit: true, accent: acc, ratchet: 1, vel: if acc { 1.0 } else { 0.7 }, delay: 0.0 };
        } else if acc {
            h.accent = true;
            h.vel = h.vel.max(0.95);
        }
    }
    h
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
            0 => g.rot = ((g.rot as i32 + sgn(k) * (1 + (u(k + 20) * 3.0) as i32)).rem_euclid(g.steps as i32)) as u8,
            1 => g.hits = (g.hits as i32 + sgn(k)).clamp(1, g.steps as i32) as u8,
            2 => g.chance = (g.chance + sgn(k) as f32 * 0.15).clamp(0.2, 1.0),
            3 => g.accent = (g.accent + sgn(k) as f32 * 0.15).clamp(0.0, 1.0),
            4 => g.ratchet = (g.ratchet + sgn(k) as f32 * 0.1).clamp(0.0, 0.6),
            5 => g.human = (g.human + sgn(k) as f32 * 0.1).clamp(0.0, 1.0),
            6 if u(k + 40) < 0.3 => g.steps = (g.steps as i32 + sgn(k)).clamp(3, MAX_STEPS as i32) as u8,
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
            g.hits = if g.hits > 1 { g.hits - 1 } else { (g.hits + 1).min(g.steps) };
        }
    }
    g
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn euclid_spreads_k_hits_over_n_steps() {
        for n in 1..=32 {
            for k in 0..=n {
                let hits: Vec<usize> = (0..n).filter(|s| euclid(n, k, 0, *s)).collect();
                assert_eq!(hits.len(), k, "E({k},{n})");
                // as even as possible: gaps differ by at most one
                if k > 1 {
                    let gaps: Vec<usize> = (0..k).map(|i| (hits[(i + 1) % k] + n - hits[i]) % n).collect();
                    let (lo, hi) = (gaps.iter().min().unwrap(), gaps.iter().max().unwrap());
                    assert!(hi - lo <= 1, "E({k},{n}) gaps {gaps:?}");
                }
            }
        }
        // the tresillo E(3,8): gaps 3, 3, 2 in some rotation (Toussaint's x..x..x.)
        let t: String = (0..8).map(|s| if euclid(8, 3, 0, s) { 'x' } else { '.' }).collect();
        let twice = format!("{t}{t}");
        assert!(twice.contains("x..x..x.x"), "{t}");
    }

    #[test]
    fn with_no_chaos_every_cycle_is_the_same_and_with_chaos_they_vary() {
        let g = Gen { steps: 12, hits: 5, chance: 0.7, ..Gen::default() };
        let calm = Cond { chaos: 0.0, ..Cond::default() };
        let row = |c: &Cond, cyc: u64| (0..12).map(|s| side_step(&g, c, M_EUCLID, 1, 0, 0, cyc * 12 + s).hit).collect::<Vec<_>>();
        assert_eq!(row(&calm, 0), row(&calm, 5));
        let wild = Cond { chaos: 1.0, ..Cond::default() };
        assert!((1..8).any(|c| row(&wild, c) != row(&wild, 0)));
    }

    #[test]
    fn density_thins_and_fills() {
        let g = Gen { steps: 16, hits: 6, chance: 1.0, ..Gen::default() };
        let count = |d: f32| (0..16).filter(|s| side_step(&g, &Cond { density: d, chaos: 0.0, tension: 0.3 }, M_EUCLID, 3, 1, 0, *s).hit).count();
        assert_eq!(count(0.5), 6);
        assert!(count(0.0) < 6 && count(1.0) > 6);
        let c = |d: f32| (0..400).filter(|s| side_step(&Gen { chance: 0.4, ..g }, &Cond { density: d, chaos: 0.0, tension: 0.3 }, M_CHANCE, 3, 1, 0, *s).hit).count();
        assert!(c(0.1) < c(0.5) && c(0.5) < c(0.9));
    }

    #[test]
    fn morph_hands_steps_from_a_to_b_and_ends_on_b() {
        let a = Gen { steps: 16, hits: 4, chance: 1.0, human: 0.0, ..Gen::default() };
        let b = Gen { steps: 16, hits: 11, chance: 1.0, human: 0.0, ..Gen::default() };
        let c = Cond { chaos: 0.0, ..Cond::default() };
        let n = |m: f32| (0..16).filter(|s| lane_step(&a, &b, m, &c, M_EUCLID, 9, 2, *s, 0, 0).hit).count();
        assert_eq!(n(0.0), 4);
        assert_eq!(n(1.0), 11);
        let mid = n(0.5);
        assert!((3..=12).contains(&mid));
    }

    #[test]
    fn recorded_hits_always_play_and_textures_have_no_steps() {
        let a = Gen { hits: 0, ..Gen::default() };
        let c = Cond::default();
        let h = lane_step(&a, &a, 0.0, &c, M_EUCLID, 1, 0, 3, 1 << 3, 0);
        assert!(h.hit);
        assert!(!lane_step(&a, &a, 0.0, &c, M_TEXTURE, 1, 0, 3, 1 << 3, 0).hit);
    }

    #[test]
    fn mutate_changes_something_and_stays_in_range() {
        let g = Gen::default();
        let mut moved = 0;
        for r in 0..50 {
            let m = mutate(&g, r);
            assert_eq!(m, m.sane());
            if m != g {
                moved += 1;
            }
        }
        assert!(moved >= 45);
    }
}
