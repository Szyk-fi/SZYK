//! Biome's sound and its link to the player: the world (`ecology.rs`) turned into voices.
//!
//! - Grazers (finch, songbird, elder) sing their four-step melody: a sine with five partials whose levels are the creature's
//!   timbre genes.
//! - Hunters are the low end: a heron holds a bass note, a drummer is a thump with a noise tick. Every hunt is a strike
//!   (a sub thump and a burst of noise) on the hunter that made it.
//! - Plants are drones. A grown plant holds a soft note of the scale, a bloom rings a small bell.
//! - Everything is in the key (the root, moved by a fifth with the years) and in the chosen scale, because every note is
//!   `key + SCALES[scale][degree]` and nothing else is pitched.
//! - The season is in the song: spring sings often and a little brighter, summer is dense and full, autumn thins out and
//!   winter is sparse, dark and long.
//!
//! No allocation, locks or panics once built (`Biome::new` allocates the room).

use super::ecology::*;
use super::super::szyk_kit::libm;
use super::super::szyk_kit::math::*;
use super::super::szyk_kit::{Controls, Room};
use crate::util::AtomicF32;

/// How often a creature can sing, in beats.
pub const BEATS: [f32; 6] = [0.5, 1.0, 1.5, 2.0, 3.0, 4.0];
/// The most notes ringing at once. A further step is skipped, so a crowd cannot pile up.
pub const MAX_SINGING: usize = 10;
/// How likely a step is sung, how long a note rings, how loud, how much slower the beat and how much brighter, by season.
const SEASON_SING: [f32; 4] = [0.9, 1.0, 0.72, 0.42];
const SEASON_RING: [f32; 4] = [1.0, 1.2, 0.9, 1.8];
const SEASON_GAIN: [f32; 4] = [0.95, 1.0, 0.85, 0.7];
const SEASON_PACE: [f32; 4] = [1.0, 0.8, 1.1, 1.5];
const SEASON_BRIGHT: [f32; 4] = [0.15, 0.05, -0.05, -0.25];

/// Scope layout (what `publish` writes, what the screen reads).
pub const FIELDS: usize = 12;
pub const PLANT_FIELDS: usize = 6;
pub const RIPPLE_FIELDS: usize = 5;
pub const RIPPLES: usize = 10;
pub const PLANT_AT: usize = SLOTS * FIELDS;
pub const RIPPLE_AT: usize = PLANT_AT + PLANTS * PLANT_FIELDS;
pub const TAIL: usize = RIPPLE_AT + RIPPLES * RIPPLE_FIELDS;

/// Numbers kept per creature and per plant in a saved world, and the whole world's length.
pub const PER_CREATURE: usize = 19;
pub const PER_PLANT: usize = 9;
pub const SAVED: usize = SLOTS * PER_CREATURE + PLANTS * PER_PLANT + 10;

/// What a ripple on the screen is.
pub const R_NOTE: f32 = 1.0;
pub const R_HUNT: f32 = 2.0;
pub const R_BLOOM: f32 = 3.0;
pub const R_BIRTH: f32 = 4.0;
pub const R_MUTANT: f32 = 5.0;
pub const R_FROST: f32 = 6.0;
pub const R_FOUND: f32 = 7.0;

/// The level of partial `h` (1..5) for a timbre: brighter means the high ones fall off less, hollower means the even
/// ones are weaker. The screen draws a creature's body from this same function.
pub fn partial(h: usize, bright: f32, hollow: f32) -> f32 {
    let even = if h % 2 == 0 { 1.0 - 0.85 * hollow } else { 1.0 };
    even / libm::powf(h as f32, 2.2 - 1.7 * bright.clamp(0.0, 1.0))
}

#[derive(Clone, Copy)]
struct Voice {
    until: f32,
    step: u32,
    phase: f32,
    turn: f32,
    level: f32,
    target: f32,
    rise: f32,
    fall: f32,
    /// 0 a sung note, 1 a bass note, 2 a thump.
    kind: u8,
    /// A thump's body (decays from 1) and how far its pitch has dropped.
    hit: f32,
    drop: f32,
    /// A hunt: a sub thump and a noise burst.
    strike: f32,
    sphase: f32,
    noise: u32,
    sounding: f32,
}

const QUIET: Voice = Voice { until: 0.0, step: 0, phase: 0.0, turn: 0.0, level: 0.0, target: 0.0, rise: 0.01, fall: 0.999, kind: 0, hit: 0.0, drop: 0.0, strike: 0.0, sphase: 0.0, noise: 0x1234_5679, sounding: 0.0 };

#[derive(Clone, Copy)]
struct Drone {
    phase: f32,
    turn: f32,
    level: f32,
}

#[derive(Clone, Copy)]
struct Ripple {
    x: f32,
    y: f32,
    age: f32,
    kind: f32,
    lineage: f32,
}

/// What the app tells the engine each block besides the surface.
#[derive(Clone, Copy)]
pub struct Settings {
    pub root: f32,
    /// 0..1: how long a year is (two minutes to twenty).
    pub year: f32,
    pub space: f32,
    pub bpm: f32,
    pub running: bool,
    pub climate: f32,
    pub mutation: f32,
    pub hunters: f32,
    pub scale: usize,
    pub hand_mode: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self { root: 45.0, year: 0.4, space: 0.6, bpm: 120.0, running: true, climate: 0.5, mutation: 0.3, hunters: 0.5, scale: 0, hand_mode: FEED }
    }
}

pub struct Biome {
    sr: f32,
    rng: Rng,
    pub world: World,
    voices: [Voice; SLOTS],
    drones: [Drone; PLANTS],
    ripples: [Ripple; RIPPLES],
    next_ripple: usize,
    room: Room,
    root: f32,
    key: f32,
    beat: f32,
    running: bool,
    /// Pads that went down since the last block (bit per pad), and the pads as last seen.
    pending: u16,
    pad_down: u16,
    gain: f32,
    // The bell (a bloom, a discovery) and the frost's boom.
    bell: f32,
    bell_phase: f32,
    bell_turn: f32,
    boom: f32,
    boom_phase: f32,
    space: f32,
    years_seen: u32,
    /// The last discovery (0 none, else which + 1) and seconds since.
    pub found: u8,
    pub found_age: f32,
    /// Seconds since the last hunt, for the screen.
    pub hunt_age: f32,
    pub seed_code: u32,
    /// Tests only: record every pitched note started, as (semitones above the key, species or 255 for a bell), when `record` is on
    /// (off for the audits, so the audio path stays free of allocation).
    #[cfg(test)]
    pub record: bool,
    #[cfg(test)]
    pub played: Vec<(f32, u8)>,
}

fn world_seed(code: u32) -> u32 {
    code.wrapping_mul(2_654_435_761).wrapping_add(0x9E37_79B9) | 1
}

impl Biome {
    /// Not for the audio thread: it allocates the room.
    pub fn new(sr: f32, seed: u32) -> Self {
        let mut b = Self {
            sr,
            rng: Rng(seed.wrapping_mul(2_246_822_519) | 1),
            world: World::new(world_seed(seed)),
            voices: [QUIET; SLOTS],
            drones: [Drone { phase: 0.0, turn: 0.0, level: 0.0 }; PLANTS],
            ripples: [Ripple { x: 0.5, y: 0.5, age: 9.0, kind: 0.0, lineage: 0.0 }; RIPPLES],
            next_ripple: 0,
            room: Room::new(sr),
            root: 45.0,
            key: 45.0,
            beat: 0.5,
            running: true,
            pending: 0,
            pad_down: 0,
            gain: 0.6,
            bell: 0.0,
            bell_phase: 0.0,
            bell_turn: 0.0,
            boom: 0.0,
            boom_phase: 0.0,
            space: 0.6,
            years_seen: 0,
            found: 0,
            found_age: 99.0,
            hunt_age: 99.0,
            seed_code: 0,
            #[cfg(test)]
            record: false,
            #[cfg(test)]
            played: Vec::new(),
        };
        b.seed_voices();
        b
    }

    fn seed_voices(&mut self) {
        for i in 0..SLOTS {
            self.voices[i].noise = (i as u32 + 1).wrapping_mul(0x9E37_79B1) | 1;
            if self.world.creatures[i].alive {
                self.voices[i].until = 0.3 * self.rng.bipolar().abs();
            }
        }
    }

    /// A new world from a seed code (0 is the time-seeded one the app opened with, so it keeps the world it has).
    pub fn reseed(&mut self, code: u32) {
        if code == self.seed_code {
            return;
        }
        self.seed_code = code;
        if code == 0 {
            return;
        }
        let (scale, hunters, climate, mutation, year, hand_mode) = (self.world.scale, self.world.hunters, self.world.climate, self.world.mutation, self.world.year_secs, self.world.hand_mode);
        self.world = World::new(world_seed(code));
        self.world.scale = scale;
        self.world.hunters = hunters;
        self.world.climate = climate;
        self.world.mutation = mutation;
        self.world.year_secs = year;
        self.world.hand_mode = hand_mode;
        self.rng = Rng(world_seed(code ^ 0x55AA) | 1);
        self.years_seen = 0;
        self.key = self.root;
        self.seed_voices();
    }

    pub fn set_rate(&mut self, sr: f32) {
        self.sr = sr;
        self.room.set_rate(sr);
    }

    pub fn set(&mut self, s: &Settings) {
        // The key keeps whatever fifths the years have moved it by, over the new root.
        self.key += s.root - self.root;
        self.root = s.root;
        self.space = s.space;
        self.beat = 60.0 / s.bpm.clamp(30.0, 300.0);
        self.running = s.running;
        let w = &mut self.world;
        w.running = s.running;
        w.climate = s.climate.clamp(0.0, 1.0);
        w.mutation = s.mutation.clamp(0.0, 1.0);
        w.hunters = s.hunters.clamp(0.0, 1.0);
        w.scale = s.scale.min(SCALES.len() - 1);
        w.hand_mode = s.hand_mode.min(HERD);
        w.year_secs = 120.0 * libm::powf(10.0, s.year.clamp(0.0, 1.0));
    }

    /// The surface: the pads (a press plants or calls a species), the stick (the hand), L1 (hold the world) and a click
    /// (a frost).
    pub fn set_controls(&mut self, c: &Controls) {
        let mut down = 0u16;
        for (i, p) in c.pads.iter().enumerate() {
            if *p > 0.1 {
                down |= 1 << i;
            }
        }
        self.pending |= down & !self.pad_down;
        self.pad_down = down;
        let (jx, jy) = (clamp(c.joy_x, -1.0, 1.0), clamp(c.joy_y, -1.0, 1.0));
        let mag = libm::sqrtf(jx * jx + jy * jy);
        self.world.hand = if mag > 0.12 { (0.25 + 0.9 * (mag - 0.12)).min(1.0) } else { 0.0 };
        self.world.hand_x = 0.5 + 0.47 * jx;
        self.world.hand_y = 0.5 + 0.47 * jy;
        self.world.held = c.l1;
        if c.r1 {
            self.world.frost = true;
        }
    }

    /// A note from outside (a note number, already moved by V/Oct): a newcomer grazer whose melody starts on the scale step
    /// nearest that note, singing at once. Everything else about it follows from how far the note is above the key, so
    /// the same note always brings the same creature.
    pub fn newcomer(&mut self, note: f32, vel: f32) {
        let rel = note - self.key;
        let above = rel.rem_euclid(24.0);
        let scale = SCALES[self.world.scale.min(SCALES.len() - 1)];
        let step = (0..DEGREES).min_by(|a, b| fabs(scale[*a] as f32 - above).partial_cmp(&fabs(scale[*b] as f32 - above)).unwrap_or(core::cmp::Ordering::Equal)).unwrap_or(0) as u8;
        let mut dice = Rng(((rel + 1000.5) as u32).wrapping_mul(2_654_435_761) | 1);
        let mut unit = || 0.5 + 0.5 * dice.bipolar();
        let mut melody = [step; 4];
        for m in melody.iter_mut().skip(1) {
            *m = if unit() < 0.25 { REST } else { (unit() * DEGREES as f32) as u8 % DEGREES as u8 };
        }
        self.world.repair(&mut melody);
        let genome = Genome { melody, pace: (unit() * 6.0) as u8 % 6, octave: (rel / 12.0).floor().clamp(0.0, 2.0) as u8, bright: unit(), hollow: unit(), soft: 0.4 * unit() };
        self.world.add(FINCH, genome, 0.6 + 0.5 * vel.clamp(0.0, 1.0));
    }

    pub fn key(&self) -> f32 {
        self.key
    }

    pub fn alive(&self) -> usize {
        self.world.alive()
    }

    fn ripple(&mut self, x: f32, y: f32, kind: f32, lineage: u8) {
        self.ripples[self.next_ripple] = Ripple { x, y, age: 0.0, kind, lineage: lineage as f32 };
        self.next_ripple = (self.next_ripple + 1) % RIPPLES;
    }

    fn note_of(&self, degree: u8) -> f32 {
        self.key + SCALES[self.world.scale.min(SCALES.len() - 1)][(degree as usize) % DEGREES] as f32
    }

    /// How many notes are ringing now (never above `MAX_SINGING`).
    pub fn singing(&self) -> usize {
        self.voices.iter().filter(|v| v.level > 0.02 || v.target > 0.0 || v.hit > 0.08).count()
    }

    fn handle_events(&mut self, _dt: f32) {
        let mut events = [None; EVENTS];
        let n = self.world.take_events(&mut events);
        for e in events.iter().take(n).flatten() {
            match *e {
                Event::Born { slot, called, mutant } => {
                    let c = self.world.creatures[slot as usize % SLOTS];
                    let v = &mut self.voices[slot as usize % SLOTS];
                    v.step = 0;
                    v.until = if called { 0.0 } else { 0.4 * self.rng.bipolar().abs() * self.beat };
                    self.ripple(c.x, c.y, if mutant { R_MUTANT } else { R_BIRTH }, c.lineage);
                }
                Event::Died { .. } => {}
                Event::Hunt { hunter, prey } => {
                    let h = self.world.creatures[hunter as usize % SLOTS];
                    let p = self.world.creatures[prey as usize % SLOTS];
                    let v = &mut self.voices[hunter as usize % SLOTS];
                    v.strike = 1.0;
                    v.sphase = 0.0;
                    self.hunt_age = 0.0;
                    self.ripple(p.x, p.y, R_HUNT, h.lineage);
                }
                Event::Sprout { .. } => {}
                Event::Bloom { plant } => {
                    let p = self.world.plants[plant as usize % PLANTS];
                    let note = self.note_of(p.degree) + 24.0;
                    self.ring_bell(note);
                    self.ripple(p.x, p.y, R_BLOOM, 0);
                }
                Event::Found { which } => {
                    self.found = which + 1;
                    self.found_age = 0.0;
                    let note = self.note_of(4 + which) + 24.0;
                    self.ring_bell(note);
                    self.ripple(0.5, 0.5, R_FOUND, 0);
                }
                Event::Locked { .. } => {}
                Event::Frost => {
                    self.boom = 1.0;
                    self.boom_phase = 0.0;
                    self.ripple(0.5, 0.5, R_FROST, 0);
                }
            }
        }
    }

    fn ring_bell(&mut self, note: f32) {
        self.bell = 1.0;
        self.bell_turn = mtof(note).min(self.sr * 0.08) / self.sr;
        #[cfg(test)]
        if self.record {
            self.played.push((note - self.key, 255));
        }
    }

    /// Each year the key moves up a fifth or down one, kept within a tritone of the root.
    fn turn_key(&mut self) {
        while self.years_seen < self.world.years {
            self.years_seen += 1;
            let up = 0.5 + 0.5 * self.rng.bipolar() < 0.6;
            self.key += if up { 7.0 } else { -7.0 };
            while self.key > self.root + 6.0 {
                self.key -= 12.0;
            }
            while self.key < self.root - 6.0 {
                self.key += 12.0;
            }
        }
    }

    /// Who starts a note this block. A creature sings its melody round and round, one step every so many beats; a
    /// newcomer that was called sings even while the world is stopped.
    fn start_notes(&mut self, dt: f32) {
        let q = self.world.quarter();
        let fert = self.world.fertility();
        let death_fall = libm::expf(-4.6 / (0.35 * self.sr));
        for i in 0..SLOTS {
            let c = self.world.creatures[i];
            if !c.alive {
                self.voices[i].target = 0.0;
                self.voices[i].fall = death_fall;
                continue;
            }
            if !self.running && !c.call {
                // A stopped world starts nothing new; a note already begun finishes and dies away.
                continue;
            }
            self.voices[i].until -= dt;
            if self.voices[i].until > 0.0 {
                continue;
            }
            let period = BEATS[c.genome.pace as usize % 6] * self.beat * SEASON_PACE[q];
            let v = &mut self.voices[i];
            v.until = if v.until < -period { period } else { v.until + period };
            let degree = c.genome.melody[(v.step % 4) as usize];
            v.step = v.step.wrapping_add(1);
            self.world.creatures[i].call = false;
            let sing = c.call || 0.5 + 0.5 * self.rng.bipolar() < SEASON_SING[q];
            if degree == REST || !sing || self.singing() >= MAX_SINGING {
                continue;
            }
            let sr = self.sr;
            let lift = 12.0 * c.genome.octave as f32;
            let kind = match c.species {
                HERON => 1,
                DRUMMER => 2,
                _ => 0,
            };
            let note = self.note_of(degree) + if kind == 0 { lift } else { 0.0 };
            let v = &mut self.voices[i];
            v.kind = kind;
            if kind != 2 {
                v.hit = 0.0;
            }
            v.turn = mtof(note).min(sr * 0.08) / sr;
            match kind {
                0 => {
                    v.target = (0.25 + 0.45 * clamp(c.energy, 0.0, 1.2)) * SEASON_GAIN[q];
                    v.rise = 1.0 - libm::expf(-1.0 / ((0.004 + 0.25 * c.genome.soft * c.genome.soft) * sr));
                    // A note rings for most of its step, longer in winter.
                    let ring = period * (0.7 + 1.3 * (1.0 - fert)) * SEASON_RING[q] / SEASON_PACE[q];
                    v.fall = libm::expf(-4.6 / (ring * sr));
                    self.ripple(c.x, c.y, R_NOTE, c.lineage);
                }
                1 => {
                    v.target = (0.3 + 0.3 * clamp(c.energy, 0.0, 1.2)) * SEASON_GAIN[q];
                    v.rise = 1.0 - libm::expf(-1.0 / (0.012 * sr));
                    let ring = period * 0.9 * SEASON_RING[q] / SEASON_PACE[q];
                    v.fall = libm::expf(-4.6 / (ring * sr));
                }
                _ => {
                    v.hit = 0.6 + 0.4 * clamp(c.energy, 0.0, 1.0);
                    v.drop = 1.0;
                    v.fall = libm::expf(-1.0 / ((0.07 + 0.2 * (1.0 - c.genome.bright)) * sr));
                    v.phase = 0.0;
                }
            }
            #[cfg(test)]
            if self.record {
                self.played.push((note - self.key, c.species));
            }
        }
    }

    pub fn render(&mut self, out: &mut [f32], channels: usize) {
        let channels = channels.max(1);
        let frames = out.len() / channels;
        let dt = frames as f32 / self.sr;
        for i in 0..SLOTS {
            self.world.busy[i] = self.voices[i].level > 0.002 || self.voices[i].hit > 0.01;
        }
        // Pads that went down: each calls or plants its species where the hand is.
        let pending = self.pending;
        self.pending = 0;
        for i in 0..16 {
            if pending & (1 << i) != 0 {
                self.world.call(i / 4, i % 4);
            }
        }
        // The world steps in pieces of at most a quarter second, so a long block cannot skip a hunt.
        let mut left = dt;
        while left > 0.0 {
            let d = left.min(0.25);
            self.world.step(d);
            left -= d;
        }
        self.turn_key();
        self.handle_events(dt);
        self.start_notes(dt);
        let q = self.world.quarter();
        let fert = self.world.fertility();
        self.found_age += dt;
        self.hunt_age += dt;
        for r in self.ripples.iter_mut() {
            r.age += dt / 2.2;
        }
        // The plants' drones: a grown plant holds a soft note of the scale; its pitch follows the key.
        let mut drone_goal = [0.0f32; PLANTS];
        for (i, p) in self.world.plants.iter().enumerate() {
            let note = self.key + SCALES[self.world.scale.min(SCALES.len() - 1)][(p.degree as usize) % 5] as f32 - 12.0;
            self.drones[i].turn += (mtof(note).min(self.sr * 0.08) / self.sr - self.drones[i].turn) * 0.01;
            if p.alive && p.size > 0.22 && self.running {
                drone_goal[i] = (p.size - 0.2) * 0.2 * SEASON_GAIN[q] * (0.5 + 0.5 * fert);
            }
        }
        self.room.set_tail(1.2 + 4.5 * self.space * (1.2 - fert));
        let wet = 0.15 + 0.5 * self.space;
        let crowd_gain = 1.0 / libm::sqrtf(1.0 + (self.alive() as f32 + 0.5 * self.world.plants_alive() as f32) / 3.0);
        let bright = SEASON_BRIGHT[q];
        let levels: [[f32; 5]; SLOTS] = core::array::from_fn(|i| {
            let g = &self.world.creatures[i].genome;
            core::array::from_fn(|h| partial(h + 1, g.bright + bright, g.hollow))
        });
        let strike_fall = libm::expf(-1.0 / (0.12 * self.sr));
        let boom_fall = libm::expf(-1.0 / (0.9 * self.sr));
        let bell_fall = libm::expf(-1.0 / (0.7 * self.sr));
        let drop_fall = libm::expf(-1.0 / (0.03 * self.sr));
        let sub_turn = mtof(self.key - 12.0).min(self.sr * 0.08) / self.sr;
        let pans: [f32; SLOTS] = core::array::from_fn(|i| clamp(self.world.creatures[i].x, 0.0, 1.0));
        for frame in out.chunks_mut(channels) {
            let (mut l, mut r) = (0.0f32, 0.0f32);
            for i in 0..SLOTS {
                let v = &mut self.voices[i];
                if v.level < 0.0002 && v.target == 0.0 && v.hit < 0.0005 && v.strike < 0.0005 {
                    v.level = 0.0;
                    v.hit = 0.0;
                    v.strike = 0.0;
                    continue;
                }
                let mut s = 0.0;
                if v.kind != 2 {
                    if v.target > 0.0 {
                        v.level += (v.target - v.level) * v.rise;
                        if v.level > 0.9 * v.target {
                            v.target = 0.0;
                        }
                    } else {
                        v.level *= v.fall;
                    }
                    v.phase = wrap01(v.phase + v.turn);
                    if v.kind == 0 {
                        for (h, level) in levels[i].iter().enumerate() {
                            s += level * sin01(wrap01(v.phase * (h + 1) as f32));
                        }
                        s *= v.level * 0.5;
                    } else {
                        s = (sin01(v.phase) + 0.35 * sin01(wrap01(v.phase * 2.0))) * v.level * 0.6;
                    }
                } else if v.hit > 0.0005 {
                    v.drop *= drop_fall;
                    v.phase = wrap01(v.phase + v.turn * (1.0 + 3.0 * v.drop));
                    v.noise ^= v.noise << 13;
                    v.noise ^= v.noise >> 17;
                    v.noise ^= v.noise << 5;
                    let n = (v.noise >> 8) as f32 / 8_388_608.0 - 1.0;
                    s = (sin01(v.phase) * 0.8 + n * 0.3 * v.drop) * v.hit;
                    v.hit *= v.fall;
                }
                if v.strike > 0.0005 {
                    v.sphase = wrap01(v.sphase + sub_turn * (1.0 + 1.5 * v.strike * v.strike));
                    v.noise ^= v.noise << 13;
                    v.noise ^= v.noise >> 17;
                    v.noise ^= v.noise << 5;
                    let n = (v.noise >> 8) as f32 / 8_388_608.0 - 1.0;
                    s += (sin01(v.sphase) * 0.7 + n * 0.35 * v.strike * v.strike) * v.strike * 0.8;
                    v.strike *= strike_fall;
                }
                let pan = pans[i];
                l += s * (1.0 - pan);
                r += s * pan;
            }
            // The drones, the bell and the frost's boom sit in the middle.
            let mut mid = 0.0;
            for (i, d) in self.drones.iter_mut().enumerate() {
                d.level += (drone_goal[i] - d.level) * 0.0004;
                if d.level > 0.0001 {
                    d.phase = wrap01(d.phase + d.turn);
                    mid += (sin01(d.phase) + 0.3 * sin01(wrap01(d.phase * 2.0))) * d.level;
                }
            }
            if self.bell > 0.0005 {
                self.bell_phase = wrap01(self.bell_phase + self.bell_turn);
                mid += (sin01(self.bell_phase) + 0.4 * sin01(wrap01(self.bell_phase * 2.76))) * self.bell * 0.12;
                self.bell *= bell_fall;
            }
            if self.boom > 0.0005 {
                self.boom_phase = wrap01(self.boom_phase + sub_turn * 0.5);
                mid += sin01(self.boom_phase) * self.boom * self.boom * 0.4;
                self.boom *= boom_fall;
            }
            l += mid;
            r += mid;
            self.gain += (crowd_gain - self.gain) * 0.0002;
            let (l, r) = (l * self.gain, r * self.gain);
            let (wl, wr) = self.room.step(l, r);
            let (l, r) = (sat(l + wl * wet), sat(r + wr * wet));
            if channels == 1 {
                frame[0] = (l + r) * 0.5;
            } else {
                for (ch, o) in frame.iter_mut().enumerate() {
                    *o = if ch % 2 == 0 { l } else { r };
                }
            }
        }
        for v in self.voices.iter_mut() {
            v.sounding = v.level.max(v.hit).max(v.strike);
            if !(v.level.is_finite() && v.phase.is_finite() && v.hit.is_finite() && v.strike.is_finite()) {
                *v = QUIET;
            }
        }
        for c in self.world.creatures.iter_mut() {
            if !(c.x.is_finite() && c.y.is_finite() && c.energy.is_finite()) {
                *c = NOBODY;
            }
        }
        if !(self.bell.is_finite() && self.boom.is_finite() && self.gain.is_finite()) {
            self.bell = 0.0;
            self.boom = 0.0;
            self.gain = 0.5;
        }
    }

    /// For the screen: every creature, plant and ripple as numbers (see the layout above).
    pub fn publish(&self, out: &[AtomicF32]) {
        for (i, c) in self.world.creatures.iter().enumerate() {
            let o = &out[i * FIELDS..(i + 1) * FIELDS];
            let fields = [c.x, c.y, c.energy, self.voices[i].sounding, c.generation as f32, c.genome.bright, c.genome.hollow, c.parent as f32, if c.alive { 1.0 } else { 0.0 }, c.species as f32, c.lineage as f32, (1.0 - c.mutant / 8.0).clamp(0.0, 1.0)];
            for (slot, v) in o.iter().zip(fields) {
                slot.set(v);
            }
        }
        for (i, p) in self.world.plants.iter().enumerate() {
            let o = &out[PLANT_AT + i * PLANT_FIELDS..PLANT_AT + (i + 1) * PLANT_FIELDS];
            for (slot, v) in o.iter().zip([p.x, p.y, p.size, if p.alive { 1.0 } else { 0.0 }, p.species as f32, if p.bloomed { 1.0 } else { 0.0 }]) {
                slot.set(v);
            }
        }
        for (i, r) in self.ripples.iter().enumerate() {
            let o = &out[RIPPLE_AT + i * RIPPLE_FIELDS..RIPPLE_AT + (i + 1) * RIPPLE_FIELDS];
            for (slot, v) in o.iter().zip([r.x, r.y, r.age, r.kind, r.lineage]) {
                slot.set(v);
            }
        }
    }

    /// The world as numbers, for the app to keep between sessions. `out` is `SAVED` long.
    pub fn save(&self, out: &[AtomicF32]) {
        let w = &self.world;
        for (i, c) in w.creatures.iter().enumerate() {
            let g = &c.genome;
            let fields = [c.alive as u8 as f32, c.species as f32, c.x, c.y, c.energy, c.age, c.span, c.generation as f32, c.parent as f32, c.lineage as f32, g.melody[0] as f32, g.melody[1] as f32, g.melody[2] as f32, g.melody[3] as f32, g.pace as f32, g.octave as f32, g.bright, g.hollow, g.soft];
            for (slot, v) in out[i * PER_CREATURE..].iter().zip(fields) {
                slot.set(v);
            }
        }
        let base = SLOTS * PER_CREATURE;
        for (i, p) in w.plants.iter().enumerate() {
            let fields = [p.alive as u8 as f32, p.species as f32, p.x, p.y, p.size, p.age, p.span, p.degree as f32, p.bloomed as u8 as f32];
            for (slot, v) in out[base + i * PER_PLANT..].iter().zip(fields) {
                slot.set(v);
            }
        }
        let tail = [w.season, self.key - self.root, w.years as f32, w.born as f32, w.died as f32, w.eaten as f32, w.mutations as f32, w.unlocked as f32, w.was_low as u8 as f32, self.seed_code as f32];
        for (slot, v) in out[base + PLANTS * PER_PLANT..].iter().zip(tail) {
            slot.set(v);
        }
    }

    /// Put a saved world back. Not a number out of place is trusted: anything not finite refuses the whole world,
    /// everything else is brought into its range. The creatures come back where they were. False (and nothing changed)
    /// if `numbers` is not a world.
    pub fn load(&mut self, numbers: &[f32]) -> bool {
        if numbers.len() != SAVED || numbers.iter().any(|v| !v.is_finite()) || !numbers.chunks(PER_CREATURE).take(SLOTS).any(|c| c[0] > 0.5) {
            return false;
        }
        let step = |v: f32| if v as u8 == REST || v >= REST as f32 { REST } else { (v.max(0.0) as u8).min(DEGREES as u8 - 1) };
        let mut creatures = [NOBODY; SLOTS];
        for (i, f) in numbers.chunks(PER_CREATURE).take(SLOTS).enumerate() {
            let mut melody = [step(f[10]), step(f[11]), step(f[12]), step(f[13])];
            if melody.iter().all(|m| *m == REST) {
                melody[0] = 0;
            }
            let species = f[1].max(0.0) as u8;
            let species = if matches!(species, FINCH | HERON | SONGBIRD | ELDER | DRUMMER) { species } else { FINCH };
            let genome = Genome { melody, pace: (f[14].max(0.0) as u8).min(5), octave: (f[15].max(0.0) as u8).min(2), bright: clamp(f[16], 0.0, 1.0), hollow: clamp(f[17], 0.0, 1.0), soft: clamp(f[18], 0.0, 1.0) };
            let span = clamp(f[6], 30.0, 400.0);
            creatures[i] = Creature { alive: f[0] > 0.5, species, genome, x: clamp(f[2], 0.02, 0.98), y: clamp(f[3], 0.02, 0.98), energy: clamp(f[4], 0.05, 1.5), age: clamp(f[5], 0.0, span), span, generation: f[7].max(0.0) as u32, parent: if (0.0..SLOTS as f32).contains(&f[8]) { f[8] as i32 } else { -1 }, lineage: (f[9].max(0.0) as u8).min(3), ..NOBODY };
        }
        let base = SLOTS * PER_CREATURE;
        let mut plants = [NO_PLANT; PLANTS];
        for (i, f) in numbers[base..].chunks(PER_PLANT).take(PLANTS).enumerate() {
            let species = if f[1] as u8 == FUNGUS { FUNGUS } else { MOSS };
            plants[i] = Plant { alive: f[0] > 0.5, species, x: clamp(f[2], 0.04, 0.96), y: clamp(f[3], 0.04, 0.96), size: clamp(f[4], 0.0, 1.0), age: clamp(f[5], 0.0, 600.0), span: clamp(f[6], 60.0, 600.0), degree: (f[7].max(0.0) as u8).min(4), bloomed: f[8] > 0.5 };
        }
        let tail = &numbers[base + PLANTS * PER_PLANT..];
        self.world.creatures = creatures;
        self.world.plants = plants;
        self.world.season = wrap01(tail[0]);
        self.key = self.root + clamp(tail[1].round(), -12.0, 12.0);
        self.world.years = tail[2].max(0.0) as u32;
        self.years_seen = self.world.years;
        self.world.born = tail[3].max(0.0) as u32;
        self.world.died = tail[4].max(0.0) as u32;
        self.world.eaten = tail[5].max(0.0) as u32;
        self.world.mutations = tail[6].max(0.0) as u32;
        self.world.unlocked = (tail[7].max(0.0) as u8) & 15;
        self.world.was_low = tail[8] > 0.5;
        self.seed_code = tail[9].max(0.0) as u32;
        self.voices = [QUIET; SLOTS];
        self.seed_voices();
        true
    }
}
