//! Biome's ecology: who lives, eats, breeds and dies. Pure rules with no sound in them (`engine.rs` turns the living
//! into voices), so it runs the same on the audio thread, in a test and in the stand-alone harness.
//!
//! Three trophic roles share a square:
//! - Plants (moss, fungus) grow with the climate and the season, are grazed, and sprout where creatures die.
//! - Grazers eat the plants, breed when well fed and are the melody voices.
//! - Hunters eat grazers, breed only when there is plenty of prey and are the bass and the percussion.
//!
//! The player is the climate (how much energy the world gets, how fast genes mutate, how many hunters may live), the
//! hand (the stick: feeds, scares, shelters or herds whatever is near it) and the pads (which call or plant a species).
//!
//! Nothing here allocates, locks or panics: every list is a fixed array and every index is kept inside it.

pub const SLOTS: usize = 14;
pub const PLANTS: usize = 6;
/// A melody step that is a rest.
pub const REST: u8 = 15;
/// The scales have ten degrees (two octaves or so).
pub const DEGREES: usize = 10;
/// Most grazers the world will breed by itself; the player may call more, up to the slots.
pub const GRAZER_CAP: usize = 9;
pub const EVENTS: usize = 24;

/// The five scales (semitones above the key, ten degrees each). Every note a creature sings is one of these, above the
/// key, so the whole choir is always in the key and the scale.
pub const SCALES: [[u8; DEGREES]; 5] = [
    [0, 3, 5, 7, 10, 12, 15, 17, 19, 22],
    [0, 2, 4, 7, 9, 12, 14, 16, 19, 21],
    [0, 2, 3, 5, 7, 9, 10, 12, 14, 15],
    [0, 2, 4, 6, 8, 10, 12, 14, 16, 18],
    [0, 2, 3, 7, 8, 12, 14, 15, 19, 20],
];

/// The species: 0 finch (grazer), 1 heron (hunter), 2 moss (plant), then the four that discoveries unlock.
pub const FINCH: u8 = 0;
pub const HERON: u8 = 1;
pub const MOSS: u8 = 2;
pub const SONGBIRD: u8 = 3;
pub const ELDER: u8 = 4;
pub const DRUMMER: u8 = 5;
pub const FUNGUS: u8 = 6;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    Grazer,
    Hunter,
}

pub fn role_of(species: u8) -> Role {
    if species == HERON || species == DRUMMER { Role::Hunter } else { Role::Grazer }
}

/// A small fast generator of its own, so that this file stands alone.
#[derive(Clone, Copy, Debug)]
pub struct Dice(pub u32);

impl Dice {
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = if x == 0 { 0x9E37_79B9 } else { x };
        self.0
    }
    /// 0..1.
    pub fn unit(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }
    /// -1..1.
    pub fn bipolar(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }
}

/// What is inherited.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Genome {
    pub melody: [u8; 4],
    /// An index into the engine's beats table (how often it sings).
    pub pace: u8,
    pub octave: u8,
    pub bright: f32,
    pub hollow: f32,
    pub soft: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Creature {
    pub alive: bool,
    pub species: u8,
    pub genome: Genome,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub energy: f32,
    pub age: f32,
    /// How long it can live, in seconds.
    pub span: f32,
    pub generation: u32,
    pub parent: i32,
    /// The family it belongs to (0..3), passed from the first parent.
    pub lineage: u8,
    /// Seconds since it was born with a mutation (large when it was not).
    pub mutant: f32,
    /// A hunter that has eaten: seconds until it is hungry again.
    pub full: f32,
    /// Dropped in by a note or a pad: it sings its first note at once.
    pub call: bool,
}

pub const NOBODY: Creature = Creature {
    alive: false,
    species: FINCH,
    genome: Genome { melody: [0; 4], pace: 1, octave: 1, bright: 0.5, hollow: 0.5, soft: 0.5 },
    x: 0.5,
    y: 0.5,
    vx: 0.0,
    vy: 0.0,
    energy: 0.0,
    age: 0.0,
    span: 60.0,
    generation: 0,
    parent: -1,
    lineage: 0,
    mutant: 99.0,
    full: 0.0,
    call: false,
};

impl Creature {
    pub fn role(&self) -> Role {
        role_of(self.species)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Plant {
    pub alive: bool,
    pub species: u8,
    pub x: f32,
    pub y: f32,
    /// 0..1: how grown it is. It sounds as a drone once it is.
    pub size: f32,
    pub age: f32,
    pub span: f32,
    /// Which degree of the scale it drones on.
    pub degree: u8,
    pub bloomed: bool,
}

pub const NO_PLANT: Plant = Plant { alive: false, species: MOSS, x: 0.5, y: 0.5, size: 0.0, age: 0.0, span: 300.0, degree: 0, bloomed: false };

/// What happened in a step, for the engine (a hunt is a sound) and the screen (a bloom is a picture).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Event {
    Born { slot: u8, called: bool, mutant: bool },
    Died { slot: u8, eaten: bool },
    Hunt { hunter: u8, prey: u8 },
    Sprout { plant: u8 },
    Bloom { plant: u8 },
    /// A discovery: 0 first hunt, 1 first bloom, 2 recovery, 3 a long line.
    Found { which: u8 },
    /// A pad of a species that is not yet unlocked.
    Locked { which: u8 },
    Frost,
}

/// What the hand (the stick) does to what is near it.
pub const FEED: u8 = 0;
pub const SCARE: u8 = 1;
pub const SHELTER: u8 = 2;
pub const HERD: u8 = 3;

pub struct World {
    pub dice: Dice,
    pub creatures: [Creature; SLOTS],
    pub plants: [Plant; PLANTS],
    /// 0..1 round the year, 0 the first day of spring.
    pub season: f32,
    pub years: u32,
    pub born: u32,
    pub died: u32,
    pub eaten: u32,
    pub mutations: u32,
    /// Bits of the species unlocked: 1 songbird, 2 fungus, 4 drummer, 8 elder.
    pub unlocked: u8,
    /// The recovery discovery: the grazers were all but gone (set), then came back.
    pub was_low: bool,
    // The player's settings.
    pub running: bool,
    pub held: bool,
    pub frost: bool,
    /// 0..1 energy the world gives; 0..1 chance that a gene mutates; seconds a year lasts; 0..1 hunting pressure.
    pub climate: f32,
    pub mutation: f32,
    pub year_secs: f32,
    pub hunters: f32,
    pub scale: usize,
    /// The hand: where, how hard (0 off) and what it does.
    pub hand_x: f32,
    pub hand_y: f32,
    pub hand: f32,
    pub hand_mode: u8,
    /// Slots whose voice is still sounding (the engine says): not reused yet.
    pub busy: [bool; SLOTS],
    arrivals: f32,
    hunter_arrivals: f32,
    plant_arrivals: f32,
    events: [Option<Event>; EVENTS],
    n_events: usize,
}

fn dist2(ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    (ax - bx) * (ax - bx) + (ay - by) * (ay - by)
}

impl World {
    pub fn new(seed: u32) -> Self {
        let mut w = Self {
            dice: Dice(seed | 1),
            creatures: [NOBODY; SLOTS],
            plants: [NO_PLANT; PLANTS],
            season: 0.0,
            years: 0,
            born: 0,
            died: 0,
            eaten: 0,
            mutations: 0,
            unlocked: 0,
            was_low: false,
            running: true,
            held: false,
            frost: false,
            climate: 0.5,
            mutation: 0.3,
            year_secs: 300.0,
            hunters: 0.5,
            scale: 0,
            hand_x: 0.5,
            hand_y: 0.5,
            hand: 0.0,
            hand_mode: FEED,
            busy: [false; SLOTS],
            arrivals: 0.0,
            hunter_arrivals: 0.0,
            plant_arrivals: 0.0,
            events: [None; EVENTS],
            n_events: 0,
        };
        w.populate();
        w
    }

    /// Five grazers, a hunter and two plants: the world a seed starts from.
    pub fn populate(&mut self) {
        self.creatures = [NOBODY; SLOTS];
        self.plants = [NO_PLANT; PLANTS];
        for _ in 0..5 {
            self.arrive(FINCH);
        }
        self.arrive(HERON);
        for _ in 0..2 {
            let (x, y) = (0.15 + 0.7 * self.dice.unit(), 0.15 + 0.7 * self.dice.unit());
            self.sprout(x, y, MOSS, 0.45);
        }
        self.n_events = 0;
        self.born = 0;
        self.died = 0;
    }

    fn push(&mut self, e: Event) {
        if self.n_events < EVENTS {
            self.events[self.n_events] = Some(e);
            self.n_events += 1;
        }
    }

    /// Everything that happened since the last call, oldest first. `out` is filled from the front; returns how many.
    pub fn take_events(&mut self, out: &mut [Option<Event>; EVENTS]) -> usize {
        let n = self.n_events;
        *out = self.events;
        self.n_events = 0;
        n
    }

    pub fn alive(&self) -> usize {
        self.creatures.iter().filter(|c| c.alive).count()
    }

    pub fn count(&self, role: Role) -> usize {
        self.creatures.iter().filter(|c| c.alive && c.role() == role).count()
    }

    pub fn plants_alive(&self) -> usize {
        self.plants.iter().filter(|p| p.alive).count()
    }

    /// How many hunters the world will breed or let wander in: none at 0, four at full.
    pub fn hunter_cap(&self) -> usize {
        (4.0 * self.hunters.clamp(0.0, 1.0)).ceil() as usize
    }

    /// How well the ecosystem is doing, 0..1: every role present (grazers, hunters, grown plants) and in proportion.
    pub fn health(&self) -> f32 {
        let g = self.count(Role::Grazer) as f32;
        let h = self.count(Role::Hunter) as f32;
        let p = self.plants.iter().filter(|p| p.alive && p.size > 0.2).count() as f32;
        let hunters_wanted = if self.hunter_cap() == 0 { 0.0 } else { 1.0 };
        let presence = 0.35 * (g / 5.0).min(1.0) + 0.25 * hunters_wanted * (h / 2.0).min(1.0) + 0.25 * (p / 3.0).min(1.0) + 0.25 * (1.0 - hunters_wanted);
        let balance = if hunters_wanted > 0.0 { 1.0 - ((g - (2.0 + 2.5 * h)).abs() / 6.0).min(1.0) } else { 1.0 - ((g - 6.0).abs() / 6.0).min(1.0) };
        (presence + 0.15 * balance).clamp(0.0, 1.0)
    }

    /// How fertile the year is now: most at midsummer, least (but not nothing) at midwinter.
    pub fn fertility(&self) -> f32 {
        0.575 + 0.425 * (core::f32::consts::TAU * (self.season - 0.125)).sin()
    }

    /// 0 spring, 1 summer, 2 autumn, 3 winter.
    pub fn quarter(&self) -> usize {
        ((self.season * 4.0) as usize).min(3)
    }

    /// How readily hunters hunt: sluggish in winter, keen in autumn.
    fn keen(&self) -> f32 {
        [0.9, 1.0, 1.35, 0.55][self.quarter()] * (0.4 + 0.9 * self.hunters.clamp(0.0, 1.0))
    }

    fn free_slot(&self) -> Option<usize> {
        (0..SLOTS).find(|i| !self.creatures[*i].alive && !self.busy[*i])
    }

    fn free_plant(&self) -> Option<usize> {
        (0..PLANTS).find(|i| !self.plants[*i].alive)
    }

    fn weakest(&self, role: Role) -> Option<usize> {
        (0..SLOTS).filter(|i| self.creatures[*i].alive && self.creatures[*i].role() == role).fold(None, |w: Option<usize>, i| match w {
            Some(q) if self.creatures[q].energy <= self.creatures[i].energy => Some(q),
            _ => Some(i),
        })
    }

    fn random_melody(&mut self, start: Option<u8>) -> [u8; 4] {
        let mut m = [0u8; 4];
        for (k, s) in m.iter_mut().enumerate() {
            *s = match (k, start) {
                (0, Some(d)) => d.min(DEGREES as u8 - 1),
                _ if self.dice.unit() < 0.25 => REST,
                _ => (self.dice.unit() * DEGREES as f32) as u8 % DEGREES as u8,
            };
        }
        if m.iter().all(|s| *s == REST) {
            m[0] = 0;
        }
        self.repair(&mut m);
        m
    }

    /// No two sung steps in a row a semitone apart (the scales that have semitones would clash there): the later one
    /// repeats the earlier. Rests keep the melody apart, so they are not compared across.
    pub fn repair(&self, m: &mut [u8; 4]) {
        let scale = &SCALES[self.scale.min(4)];
        let clash = |a: u8, b: u8| {
            if a == REST || b == REST {
                return false;
            }
            let d = (scale[a as usize % DEGREES] as i32 - scale[b as usize % DEGREES] as i32).rem_euclid(12);
            d == 1 || d == 11
        };
        for k in 0..3 {
            if clash(m[k], m[k + 1]) {
                m[k + 1] = m[k];
            }
        }
        // The melody goes round: its last step and its first are neighbours too. A rest between them keeps them apart.
        if clash(m[3], m[0]) {
            m[3] = REST;
        }
    }

    fn genome_for(&mut self, species: u8, start: Option<u8>) -> Genome {
        let melody = self.random_melody(start);
        let (u1, u2, u3, u4) = (self.dice.unit(), self.dice.unit(), self.dice.unit(), self.dice.unit());
        match species {
            HERON => Genome { melody, pace: 2 + (u1 * 3.0) as u8 % 3, octave: 0, bright: 0.1 + 0.4 * u2, hollow: 0.2 * u3, soft: 0.1 * u4 },
            DRUMMER => Genome { melody, pace: 0 + (u1 * 3.0) as u8 % 3, octave: 0, bright: 0.5 + 0.4 * u2, hollow: 0.5 + 0.5 * u3, soft: 0.0 },
            SONGBIRD => Genome { melody, pace: (u1 * 3.0) as u8 % 3, octave: 2, bright: 0.7 + 0.3 * u2, hollow: 0.3 * u3, soft: 0.4 * u4 },
            ELDER => Genome { melody, pace: 3 + (u1 * 3.0) as u8 % 3, octave: 0, bright: 0.2 * u2, hollow: 0.6 * u3, soft: 0.6 + 0.4 * u4 },
            _ => Genome { melody, pace: (u1 * 6.0) as u8 % 6, octave: (u2 * 3.0) as u8 % 3, bright: u3, hollow: u4, soft: self.dice.unit() },
        }
    }

    fn span_of(&mut self, species: u8) -> f32 {
        let u = self.dice.unit();
        match species {
            ELDER => 220.0 + 120.0 * u,
            HERON | DRUMMER => 130.0 + 90.0 * u,
            _ => 70.0 + 90.0 * u,
        }
    }

    /// A newcomer from outside, no parents.
    pub fn arrive(&mut self, species: u8) -> Option<usize> {
        let slot = self.free_slot()?;
        let genome = self.genome_for(species, None);
        let (x, y) = (0.1 + 0.8 * self.dice.unit(), 0.1 + 0.8 * self.dice.unit());
        let span = self.span_of(species);
        let lineage = (self.dice.next_u32() >> 20) as u8 % 4;
        self.creatures[slot] = Creature { alive: true, species, genome, x, y, energy: if role_of(species) == Role::Hunter { 0.9 } else { 0.7 }, span, lineage, ..NOBODY };
        self.push(Event::Born { slot: slot as u8, called: false, mutant: false });
        Some(slot)
    }

    pub fn sprout(&mut self, x: f32, y: f32, species: u8, size: f32) -> Option<usize> {
        let slot = self.free_plant()?;
        let degree = (self.dice.next_u32() >> 16) as u8 % 5;
        let span = 240.0 + 160.0 * self.dice.unit();
        self.plants[slot] = Plant { alive: true, species, x: x.clamp(0.04, 0.96), y: y.clamp(0.04, 0.96), size, age: 0.0, span, degree, bloomed: false };
        self.push(Event::Sprout { plant: slot as u8 });
        Some(slot)
    }

    /// A child of `a` and `b`: every gene from one parent or the other, then each mutated with the Mutation probability
    /// (a melody step moves one degree or becomes a rest, the pace and octave move one place, the timbre genes shift a
    /// little). The melody is repaired so it never has a clashing step. Returns the genome and whether anything mutated.
    pub fn child(&mut self, a: &Genome, b: &Genome) -> (Genome, bool) {
        let mut g = *a;
        for k in 0..4 {
            if self.dice.unit() < 0.5 {
                g.melody[k] = b.melody[k];
            }
        }
        if self.dice.unit() < 0.5 { g.pace = b.pace }
        if self.dice.unit() < 0.5 { g.octave = b.octave }
        if self.dice.unit() < 0.5 { g.bright = b.bright }
        if self.dice.unit() < 0.5 { g.hollow = b.hollow }
        if self.dice.unit() < 0.5 { g.soft = b.soft }
        // Spring air is restless: mutation is half again as likely then.
        let p = self.mutation * 0.5 * if self.quarter() == 0 { 1.5 } else { 1.0 };
        let before = g;
        for k in 0..4 {
            if self.dice.unit() < p {
                g.melody[k] = match g.melody[k] {
                    REST => (self.dice.unit() * DEGREES as f32) as u8 % DEGREES as u8,
                    _ if self.dice.unit() < 0.2 => REST,
                    m => (m as i32 + if self.dice.unit() < 0.5 { -1 } else { 1 }).clamp(0, DEGREES as i32 - 1) as u8,
                };
            }
        }
        if g.melody.iter().all(|m| *m == REST) {
            g.melody[0] = 0;
        }
        if self.dice.unit() < p { g.pace = (g.pace as i32 + if self.dice.unit() < 0.5 { -1 } else { 1 }).clamp(0, 5) as u8 }
        if self.dice.unit() < p { g.octave = (g.octave as i32 + if self.dice.unit() < 0.5 { -1 } else { 1 }).clamp(0, 2) as u8 }
        if self.dice.unit() < p { g.bright = (g.bright + 0.25 * self.dice.bipolar()).clamp(0.0, 1.0) }
        if self.dice.unit() < p { g.hollow = (g.hollow + 0.25 * self.dice.bipolar()).clamp(0.0, 1.0) }
        if self.dice.unit() < p { g.soft = (g.soft + 0.25 * self.dice.bipolar()).clamp(0.0, 1.0) }
        let mut m = g.melody;
        self.repair(&mut m);
        g.melody = m;
        (g, g != before)
    }

    /// A pad: `row` 0 the rare species (by column), 1 plant moss, 2 call a heron, 3 call a finch; `col` 0..3. The newcomer
    /// is put where the hand is (or near the middle with the stick at rest). Returns whether anything was placed.
    pub fn call(&mut self, row: usize, col: usize) -> bool {
        let (x, y) = if self.hand > 0.05 { (self.hand_x, self.hand_y) } else { (0.5 + 0.15 * self.dice.bipolar(), 0.5 + 0.15 * self.dice.bipolar()) };
        let col = col.min(3);
        match row {
            0 => {
                let (species, bit) = [(SONGBIRD, 1u8), (FUNGUS, 2), (DRUMMER, 4), (ELDER, 8)][col];
                if self.unlocked & bit == 0 {
                    self.push(Event::Locked { which: col as u8 });
                    return false;
                }
                if species == FUNGUS { self.plant_at(x, y, FUNGUS, col) } else { self.place(species, x, y, col) }
            }
            1 => self.plant_at(x, y, MOSS, col),
            2 => self.place(HERON, x, y, col),
            _ => self.place(FINCH, x, y, col),
        }
    }

    fn plant_at(&mut self, x: f32, y: f32, species: u8, col: usize) -> bool {
        let slot = match self.free_plant() {
            Some(s) => s,
            // All six are down: the smallest makes way.
            None => (0..PLANTS).fold(0, |q, i| if self.plants[i].size < self.plants[q].size { i } else { q }),
        };
        self.plants[slot] = NO_PLANT;
        let size = if species == FUNGUS { 0.3 } else { 0.18 };
        self.plants[slot] = Plant { alive: true, species, x: x.clamp(0.04, 0.96), y: y.clamp(0.04, 0.96), size, age: 0.0, span: 240.0 + 160.0 * self.dice.unit(), degree: [0u8, 4, 2, 5][col.min(3)], bloomed: false };
        self.push(Event::Sprout { plant: slot as u8 });
        true
    }

    fn place(&mut self, species: u8, x: f32, y: f32, col: usize) -> bool {
        let role = role_of(species);
        let slot = match self.free_slot() {
            Some(s) => s,
            None => match self.weakest(role).or_else(|| self.weakest(if role == Role::Grazer { Role::Hunter } else { Role::Grazer })) {
                Some(s) => s,
                None => return false,
            },
        };
        let start = [0u8, 2, 4, 6][col.min(3)];
        let genome = self.genome_for(species, Some(start));
        let span = self.span_of(species);
        let lineage = (self.dice.next_u32() >> 20) as u8 % 4;
        let energy = if role == Role::Hunter { 0.9 } else { 0.8 };
        self.creatures[slot] = Creature { alive: true, species, genome, x: x.clamp(0.03, 0.97), y: y.clamp(0.03, 0.97), energy, span, lineage, call: true, ..NOBODY };
        self.push(Event::Born { slot: slot as u8, called: true, mutant: false });
        true
    }


    /// A creature made by something outside the rules (a routed note): put into a free slot, or the weakest one's.
    pub fn add(&mut self, species: u8, genome: Genome, energy: f32) -> Option<usize> {
        let role = role_of(species);
        let slot = self.free_slot().or_else(|| self.weakest(role))?;
        let (x, y) = (0.1 + 0.8 * self.dice.unit(), 0.1 + 0.8 * self.dice.unit());
        let span = self.span_of(species);
        let lineage = (self.dice.next_u32() >> 20) as u8 % 4;
        self.creatures[slot] = Creature { alive: true, species, genome, x, y, energy, span, lineage, call: true, ..NOBODY };
        self.push(Event::Born { slot: slot as u8, called: true, mutant: false });
        Some(slot)
    }

    /// A seed where something died: it sprouts if there is room and the season allows.
    fn seed_from(&mut self, x: f32, y: f32) {
        let chance = [0.7, 0.8, 0.45, 0.1][self.quarter()] * (0.4 + 0.6 * self.climate);
        if self.dice.unit() < chance {
            let (dx, dy) = (0.03 * self.dice.bipolar(), 0.03 * self.dice.bipolar());
            let species = if self.unlocked & 2 != 0 && self.dice.unit() < 0.4 { FUNGUS } else { MOSS };
            self.sprout(x + dx, y + dy, species, 0.06);
        }
    }

    fn kill(&mut self, i: usize, eaten: bool) {
        let c = self.creatures[i];
        if !c.alive {
            return;
        }
        self.creatures[i].alive = false;
        self.died += 1;
        self.push(Event::Died { slot: i as u8, eaten });
        self.seed_from(c.x, c.y);
    }

    /// One step of life, `dt` seconds long.
    pub fn step(&mut self, dt: f32) {
        if !self.running {
            return;
        }
        if self.frost {
            // The weaker half does not see the morning, and what grows is cut back.
            self.frost = false;
            self.push(Event::Frost);
            let mut order: [usize; SLOTS] = core::array::from_fn(|i| i);
            order.sort_unstable_by(|a, b| self.creatures[*a].energy.partial_cmp(&self.creatures[*b].energy).unwrap_or(core::cmp::Ordering::Equal));
            let mut left = self.alive() / 2;
            for i in order {
                if left > 0 && self.creatures[i].alive {
                    self.kill(i, false);
                    left -= 1;
                }
            }
            for p in self.plants.iter_mut() {
                p.size *= 0.5;
            }
        }
        if self.held {
            return;
        }
        self.season += dt / self.year_secs.max(10.0);
        if self.season >= 1.0 {
            self.season -= 1.0;
            self.years += 1;
        }
        let fert = self.fertility();
        let climate = 0.25 + 0.75 * self.climate;
        let snap = self.creatures;
        let grazers = self.count(Role::Grazer);
        let crowd = grazers as f32 / GRAZER_CAP as f32;
        let hand_on = self.hand > 0.05;
        let (hx, hy, hs) = (self.hand_x, self.hand_y, self.hand);

        // --- the plants: they grow, are grazed (below), bloom and die. ---
        for i in 0..PLANTS {
            let mut p = self.plants[i];
            if !p.alive {
                continue;
            }
            let mut grow = 0.07 * climate * (0.15 + 0.85 * fert);
            if hand_on {
                let w = hs * (-dist2(p.x, p.y, hx, hy) / 0.05).exp();
                grow += match self.hand_mode {
                    FEED => 0.10 * w,
                    SHELTER => 0.07 * w,
                    _ => 0.0,
                };
            }
            let rate = if p.species == FUNGUS { 1.3 } else { 1.0 };
            p.size = (p.size + dt * (grow * rate * (1.0 - p.size) + 0.004 * climate)).clamp(0.0, 1.0);
            p.age += dt;
            if p.size >= 0.7 && !p.bloomed {
                p.bloomed = true;
                self.plants[i] = p;
                self.push(Event::Bloom { plant: i as u8 });
                if self.unlocked & 1 == 0 {
                    self.unlocked |= 1;
                    self.push(Event::Found { which: 1 });
                }
            }
            if p.age > p.span || (p.size < 0.02 && p.age > 6.0) {
                p.alive = false;
            }
            self.plants[i] = p;
        }

        // --- the creatures: move, eat, spend, die. ---
        for i in 0..SLOTS {
            if !snap[i].alive || !self.creatures[i].alive {
                continue;
            }
            let me = snap[i];
            let hunter = me.role() == Role::Hunter;
            let (mut fx, mut fy) = (0.25 * self.dice.bipolar(), 0.25 * self.dice.bipolar());
            let mut gain = 0.0f32;
            let mut stress = 0.0f32;
            let mut sheltered = false;
            // The hand.
            if hand_on {
                let d2 = dist2(me.x, me.y, hx, hy);
                let (dx, dy) = (hx - me.x, hy - me.y);
                let d = d2.sqrt() + 0.04;
                match self.hand_mode {
                    FEED => {
                        let w = hs * (-d2 / 0.045).exp();
                        gain += 0.22 * w;
                        fx += dx / d * 0.5 * w;
                        fy += dy / d * 0.5 * w;
                    }
                    SCARE => {
                        let w = hs * (-d2 / 0.08).exp();
                        fx -= dx / d * 3.0 * w;
                        fy -= dy / d * 3.0 * w;
                        stress += 0.02 * w;
                    }
                    SHELTER => {
                        let w = hs * (-d2 / 0.03).exp();
                        if w > 0.25 {
                            sheltered = true;
                        }
                        gain += 0.03 * w;
                    }
                    _ => {
                        // Herd: grazers are drawn to the hand hard, hunters not at all.
                        if !hunter {
                            let w = hs * (-d2 / 0.2).exp();
                            fx += dx / d * 2.4 * w;
                            fy += dy / d * 2.4 * w;
                        }
                    }
                }
            }
            if !hunter {
                // A grazer: toward the nearest grown plant, away from hunters, and it eats where it stands.
                let mut best: Option<(usize, f32)> = None;
                for (pi, p) in self.plants.iter().enumerate() {
                    if p.alive && p.size > 0.12 {
                        let d2 = dist2(me.x, me.y, p.x, p.y);
                        if best.map_or(true, |(_, bd)| d2 < bd) {
                            best = Some((pi, d2));
                        }
                    }
                }
                if let Some((pi, d2)) = best {
                    let p = self.plants[pi];
                    if d2 < 0.2 * 0.2 {
                        let d = d2.sqrt() + 0.05;
                        fx += (p.x - me.x) / d * 0.12;
                        fy += (p.y - me.y) / d * 0.12;
                    }
                    if d2 < 0.12 * 0.12 {
                        gain += 0.6 * p.size;
                        self.plants[pi].size = (p.size - 0.03 * dt).max(0.0);
                    }
                }
                if !sheltered {
                    for h in snap.iter().filter(|c| c.alive && c.role() == Role::Hunter) {
                        let d2 = dist2(me.x, me.y, h.x, h.y);
                        if d2 < 0.22 * 0.22 {
                            let d = d2.sqrt() + 0.03;
                            fx += (me.x - h.x) / d * 0.5;
                            fy += (me.y - h.y) / d * 0.5;
                        }
                    }
                }
            } else {
                // A hunter: after the nearest grazer it can see when it is hungry; otherwise it drifts.
                let hungry = me.energy < 1.3 && me.full <= 0.0 && grazers > 2;
                let keen = self.keen();
                if hungry {
                    let mut best: Option<(usize, f32)> = None;
                    for (j, g) in snap.iter().enumerate() {
                        if g.alive && g.role() == Role::Grazer {
                            let d2 = dist2(me.x, me.y, g.x, g.y);
                            let shelter_here = hand_on && self.hand_mode == SHELTER && hs * (-dist2(g.x, g.y, hx, hy) / 0.03).exp() > 0.25;
                            if !shelter_here && best.map_or(true, |(_, bd)| d2 < bd) {
                                best = Some((j, d2));
                            }
                        }
                    }
                    if let Some((j, d2)) = best {
                        if d2 < (0.28 + 0.2 * keen) * (0.28 + 0.2 * keen) {
                            let d = d2.sqrt() + 0.02;
                            let g = snap[j];
                            fx += (g.x - me.x) / d * (0.8 * keen);
                            fy += (g.y - me.y) / d * (0.8 * keen);
                            if d2 < 0.055 * 0.055 && self.dice.unit() < (1.0 - (-6.0 * keen * dt).exp()) {
                                self.creatures[i].energy = (me.energy + 0.6).min(1.5);
                                self.creatures[i].full = 8.0 / keen.max(0.2);
                                self.eaten += 1;
                                self.kill(j, true);
                                self.push(Event::Hunt { hunter: i as u8, prey: j as u8 });
                                if self.unlocked & 2 == 0 {
                                    self.unlocked |= 2;
                                    self.push(Event::Found { which: 0 });
                                }
                            }
                        }
                    }
                }
                for h in snap.iter().enumerate().filter(|(j, c)| *j != i && c.alive && c.role() == Role::Hunter) {
                    let d2 = dist2(me.x, me.y, h.1.x, h.1.y);
                    if d2 < 0.04 {
                        let d = d2.sqrt().max(0.01);
                        fx += (me.x - h.1.x) / d * 0.3;
                        fy += (me.y - h.1.y) / d * 0.3;
                    }
                }
            }
            // Neighbours of its kind keep a little apart (a grazer from every other grazer).
            if !hunter {
                for (j, other) in snap.iter().enumerate() {
                    if j != i && other.alive && other.role() == Role::Grazer {
                        let d2 = dist2(me.x, me.y, other.x, other.y);
                        if d2 < 0.02 {
                            let d = d2.sqrt().max(0.01);
                            fx += (me.x - other.x) / d * 0.3;
                            fy += (me.y - other.y) / d * 0.3;
                        }
                    }
                }
            }
            fx += (0.1 - me.x).max(0.0) * 8.0 - (me.x - 0.9).max(0.0) * 8.0;
            fy += (0.1 - me.y).max(0.0) * 8.0 - (me.y - 0.9).max(0.0) * 8.0;
            let c = &mut self.creatures[i];
            c.vx = (c.vx + fx * dt) * (1.0 - 1.5 * dt).max(0.0);
            c.vy = (c.vy + fy * dt) * (1.0 - 1.5 * dt).max(0.0);
            c.x = (c.x + c.vx * dt).clamp(0.02, 0.98);
            c.y = (c.y + c.vy * dt).clamp(0.02, 0.98);
            c.age += dt;
            c.mutant += dt;
            c.full = (c.full - dt).max(0.0);
            // Energy: grazers get a little from the climate through the season, shared thinner in a crowd, and the rest
            // from plants; hunters live on what they catch. Both pay for living, more with age.
            let ambient = if hunter { 0.0 } else { self.climate * fert * 0.04 * (1.3 - crowd).max(0.0) };
            let living = if hunter { 0.016 } else { 0.02 } + 0.03 * c.age / c.span;
            let living = if sheltered { living * 0.5 } else { living };
            c.energy = (c.energy + (ambient + gain - living - stress) * dt).min(1.5);
            if c.energy <= 0.0 || c.age > c.span {
                self.kill(i, false);
            }
        }

        // --- births. ---
        let grazers = self.count(Role::Grazer);
        let hunters_now = self.count(Role::Hunter);
        for i in 0..SLOTS {
            let a = self.creatures[i];
            if !a.alive {
                continue;
            }
            if a.role() == Role::Grazer {
                if !(a.energy > 0.95 && fert > 0.3 && self.count(Role::Grazer) < GRAZER_CAP) {
                    continue;
                }
                let mate = (0..SLOTS).find(|j| {
                    let b = &self.creatures[*j];
                    *j != i && b.alive && b.role() == Role::Grazer && b.energy > 0.7 && dist2(a.x, a.y, b.x, b.y) < 0.12
                });
                let (Some(j), Some(slot)) = (mate, self.free_slot()) else { continue };
                let b = self.creatures[j];
                let (genome, mutant) = self.child(&a.genome, &b.genome);
                let span = self.span_of(FINCH);
                self.creatures[i].energy -= 0.45;
                self.creatures[j].energy -= 0.25;
                let species = if a.species == b.species { a.species } else { FINCH };
                self.creatures[slot] = Creature { alive: true, species, genome, x: ((a.x + b.x) * 0.5 + 0.03 * self.dice.bipolar()).clamp(0.02, 0.98), y: ((a.y + b.y) * 0.5 + 0.03 * self.dice.bipolar()).clamp(0.02, 0.98), energy: 0.6, span, generation: a.generation.max(b.generation) + 1, parent: i as i32, lineage: a.lineage, mutant: if mutant { 0.0 } else { 99.0 }, ..NOBODY };
                self.born += 1;
                if mutant {
                    self.mutations += 1;
                }
                self.push(Event::Born { slot: slot as u8, called: false, mutant });
                if self.creatures[slot].generation >= 6 && self.unlocked & 8 == 0 {
                    self.unlocked |= 8;
                    self.push(Event::Found { which: 3 });
                }
            } else if a.energy > 1.25 && hunters_now < self.hunter_cap() && grazers >= 6 && fert > 0.35 {
                // A hunter breeds alone, and only into a world with plenty of prey.
                let Some(slot) = self.free_slot() else { continue };
                let (genome, mutant) = self.child(&a.genome, &a.genome);
                let span = self.span_of(a.species);
                self.creatures[i].energy -= 0.6;
                self.creatures[slot] = Creature { alive: true, species: a.species, genome, x: (a.x + 0.05 * self.dice.bipolar()).clamp(0.02, 0.98), y: (a.y + 0.05 * self.dice.bipolar()).clamp(0.02, 0.98), energy: 0.7, span, generation: a.generation + 1, parent: i as i32, lineage: a.lineage, mutant: if mutant { 0.0 } else { 99.0 }, full: 6.0, ..NOBODY };
                self.born += 1;
                if mutant {
                    self.mutations += 1;
                }
                self.push(Event::Born { slot: slot as u8, called: false, mutant });
            }
        }

        // --- the world is never empty for long, and hunters come back when there is something to hunt. ---
        let grazers = self.count(Role::Grazer);
        let hunters_now = self.count(Role::Hunter);
        if self.alive() == 0 {
            // Nobody left: someone is there at once.
            self.arrivals = 0.0;
            self.arrive(FINCH);
        } else if grazers < 2 {
            self.arrivals += dt;
            if self.arrivals > if grazers == 0 { 1.5 } else { 4.0 } {
                self.arrivals = 0.0;
                self.arrive(FINCH);
            }
        }
        if hunters_now < self.hunter_cap() && grazers >= 5 {
            self.hunter_arrivals += dt;
            if self.hunter_arrivals > 18.0 {
                self.hunter_arrivals = 0.0;
                self.arrive(HERON);
            }
        } else {
            self.hunter_arrivals = 0.0;
        }
        if self.plants_alive() < 2 {
            self.plant_arrivals += dt;
            if self.plant_arrivals > 6.0 {
                self.plant_arrivals = 0.0;
                let (x, y) = (0.1 + 0.8 * self.dice.unit(), 0.1 + 0.8 * self.dice.unit());
                self.sprout(x, y, MOSS, 0.1);
            }
        }
        // A hunter over the limit (the player turned the hunters down) wanders off, the oldest first.
        if hunters_now > self.hunter_cap() && self.dice.unit() < 0.2 * dt {
            let oldest = (0..SLOTS).filter(|i| self.creatures[*i].alive && self.creatures[*i].role() == Role::Hunter).fold(None, |o: Option<usize>, i| match o {
                Some(q) if self.creatures[q].age >= self.creatures[i].age => Some(q),
                _ => Some(i),
            });
            if let Some(i) = oldest {
                self.kill(i, false);
            }
        }
        // Discoveries that need a look at the whole.
        if grazers <= 1 {
            self.was_low = true;
        }
        if self.was_low && grazers >= 5 {
            self.was_low = false;
            if self.unlocked & 4 == 0 {
                self.unlocked |= 4;
                self.push(Event::Found { which: 2 });
            }
        }
    }
}
