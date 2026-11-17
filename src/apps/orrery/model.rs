//! ORRERY's rules, with no sound and no screen: the ratio set and when rings realign, the sounds, a ring's pattern, the
//! Euclidean (maximally even) fill, the evolve engine (a musically constrained mutation of the patterns), the key
//! helpers for the tuned voices, and the whole state with its parameter and JSON forms.
//!
//! Everything here is plain arrays and integers: no allocation in the functions the audio thread calls (`evolve_once`,
//! `Draw`, `euclid`, `max_run`, `note_of`), so the engine can run the evolve rules itself.

use serde_json::{json, Value};

pub const RINGS: usize = 6;
pub const STEPS: usize = 16;
pub const N_SOUNDS: usize = 12;
pub const N_RATIOS: usize = 12;
/// The Key row: 0 follows the song key, then C major, C minor, C# major ... B minor.
pub const N_KEYS: usize = 25;
pub const MOMENTS: usize = 4;
pub const MIN_BPM: u32 = 40;
pub const MAX_BPM: u32 = 220;
pub const DEFAULT_BPM: u32 = 110;
pub const DEFAULT_VOLUME: u8 = 80;
/// The evolve amount the SNAP's EVOLVE key and the "evolve on" gesture switch to.
pub const EVOLVE_ON: u8 = 45;

/// A ring's speed against the main tempo as p : q. 1 : 1 is sixteenth notes (a ring turns once a bar of four beats);
/// 3 : 4 turns at three quarters of that, so its steps are a third of a beat long against the main ring's quarter.
/// Slowest to fastest, so a step up is always a faster ring.
pub const RATIOS: [(u32, u32); N_RATIOS] = [(1, 4), (1, 2), (2, 3), (3, 4), (1, 1), (5, 4), (4, 3), (3, 2), (7, 4), (2, 1), (5, 2), (3, 1)];
pub const RATIO_ONE: usize = 4;

pub fn ratio_name(i: usize) -> String {
    let (p, q) = RATIOS[i.min(N_RATIOS - 1)];
    format!("{p}:{q}")
}

/// Steps a ring plays in one beat: 4 p / q.
pub fn steps_per_beat(i: usize) -> f64 {
    let (p, q) = RATIOS[i.min(N_RATIOS - 1)];
    4.0 * p as f64 / q as f64
}

pub fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}
pub fn lcm(a: u64, b: u64) -> u64 {
    if a == 0 || b == 0 {
        0
    } else {
        a / gcd(a, b) * b
    }
}

/// Beats one revolution (16 steps) of a ring with ratio index `i` takes, as a fraction in lowest terms: 4 q / p.
pub fn revolution_beats(i: usize) -> (u64, u64) {
    let (p, q) = RATIOS[i.min(N_RATIOS - 1)];
    let (n, d) = (4 * q as u64, p as u64);
    let g = gcd(n, d);
    (n / g, d / g)
}

/// The beat (exact, as a fraction) at which every ring in `ratios` is back at its top at the same moment: the least
/// common multiple of fractions, lcm of the numerators over the gcd of the denominators.
pub fn realign_beats(ratios: &[usize]) -> (u64, u64) {
    let mut n = 1u64;
    let mut d = 0u64;
    for &i in ratios {
        let (a, b) = revolution_beats(i);
        n = lcm(n, a);
        d = gcd(d, b);
    }
    (n, d.max(1))
}

// ------------------------------------------------------------------------------------------------ patterns

pub const fn steps_mask(s: &[u8]) -> u16 {
    let mut m = 0u16;
    let mut i = 0;
    while i < s.len() {
        m |= 1u16 << (s[i] as u16 & 15);
        i += 1;
    }
    m
}

/// `k` hits spread as evenly as 16 steps allow (the Euclidean rhythm; the Bresenham form, which is Bjorklund's pattern
/// up to a rotation). Step 0 is always a hit when `k` is at least 1.
pub fn euclid(k: u32) -> u16 {
    let k = k.min(16);
    let mut m = 0u16;
    for s in 0..16u32 {
        if (s * k) % 16 < k {
            m |= 1 << s;
        }
    }
    m
}

pub fn rotl(m: u16, by: i32) -> u16 {
    m.rotate_left(by.rem_euclid(16) as u32)
}

/// The longest run of consecutive hits, counting round the end of the ring.
pub fn max_run(m: u16) -> u32 {
    if m == 0 {
        return 0;
    }
    if m == 0xFFFF {
        return 16;
    }
    let z = (!m).trailing_zeros();
    let r = m.rotate_right(z + 1);
    let (mut best, mut cur) = (0u32, 0u32);
    for b in 0..16 {
        if r >> b & 1 == 1 {
            cur += 1;
            best = best.max(cur);
        } else {
            cur = 0;
        }
    }
    best
}

/// The `n`th set bit of `m` (0 based).
fn nth_bit(m: u16, n: u32) -> u32 {
    let mut left = n;
    for b in 0..16u32 {
        if m >> b & 1 == 1 {
            if left == 0 {
                return b;
            }
            left -= 1;
        }
    }
    0
}

// ------------------------------------------------------------------------------------------------ sounds

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sound {
    Kick,
    Snare,
    Clap,
    Hat,
    Shaker,
    Tom,
    Clave,
    Conga,
    Bell,
    Bass,
    Marimba,
    Log,
}
pub const SOUNDS: [Sound; N_SOUNDS] = [Sound::Kick, Sound::Snare, Sound::Clap, Sound::Hat, Sound::Shaker, Sound::Tom, Sound::Clave, Sound::Conga, Sound::Bell, Sound::Bass, Sound::Marimba, Sound::Log];

impl Sound {
    pub fn index(self) -> usize {
        self as usize
    }
    pub fn from_index(i: usize) -> Sound {
        SOUNDS[i.min(N_SOUNDS - 1)]
    }
    pub fn name(self) -> &'static str {
        ["KICK", "SNARE", "CLAP", "HAT", "SHAKER", "TOM", "CLAVE", "CONGA", "BELL", "BASS", "MARIMBA", "LOG DRUM"][self as usize]
    }
    /// Sounds that follow the key (the kick sits on the key's tonic, the rest play its scale).
    pub fn tuned(self) -> bool {
        matches!(self, Sound::Kick | Sound::Tom | Sound::Conga | Sound::Bell | Sound::Bass | Sound::Marimba | Sound::Log)
    }
    /// Steps evolve never removes, moves or rotates away: the backbeat. (Only while the ring really has a hit there.)
    pub fn anchors(self) -> u16 {
        match self {
            Sound::Kick | Sound::Bass => 0x0001,
            Sound::Snare | Sound::Clap => 0x1010,
            _ => 0,
        }
    }
    /// The most hits evolve grows a ring to.
    pub fn max_hits(self) -> u32 {
        match self {
            Sound::Hat | Sound::Shaker => 12,
            Sound::Kick | Sound::Snare | Sound::Clap | Sound::Bass => 8,
            _ => 9,
        }
    }
    /// Voices a ring of this sound can have sounding at once.
    pub fn poly(self) -> usize {
        match self {
            Sound::Bass => 1,
            Sound::Bell | Sound::Marimba | Sound::Shaker => 3,
            _ => 2,
        }
    }
}

// ------------------------------------------------------------------------------------------------ one ring

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ring {
    pub on: bool,
    /// Frozen: evolve leaves the ring alone.
    pub lock: bool,
    pub sound: u8,
    pub ratio: u8,
    /// Bit s is a hit on step s (step 0 at the top, turning clockwise).
    pub mask: u16,
    /// Bit s: that hit is accented (only hits can be).
    pub accent: u16,
    /// Percent chance a hit that is not on an anchor plays.
    pub chance: u8,
    /// The ring's loudness, percent.
    pub mix: u8,
    /// A tuned ring's starting scale degree (0 to 7).
    pub degree: u8,
}

impl Ring {
    pub const OFF: Ring = Ring { on: false, lock: false, sound: 0, ratio: RATIO_ONE as u8, mask: 0, accent: 0, chance: 100, mix: 80, degree: 0 };

    pub fn sound(&self) -> Sound {
        Sound::from_index(self.sound as usize)
    }
    pub fn hits(&self) -> u32 {
        self.mask.count_ones()
    }
    pub fn cfg(&self) -> u32 {
        (self.on as u32) | (self.lock as u32) << 1 | (self.sound.min(11) as u32) << 2 | (self.ratio.min(11) as u32) << 6 | (self.chance.min(100) as u32) << 10 | (self.mix.min(100) as u32) << 17 | (self.degree.min(7) as u32) << 24
    }
    pub fn pat(&self) -> u32 {
        (self.accent as u32 & self.mask as u32) << 16 | self.mask as u32
    }
    pub fn from_bits(cfg: u32, pat: u32) -> Ring {
        let mask = (pat & 0xFFFF) as u16;
        Ring {
            on: cfg & 1 == 1,
            lock: cfg >> 1 & 1 == 1,
            sound: ((cfg >> 2 & 15) as u8).min(11),
            ratio: ((cfg >> 6 & 15) as u8).min(11),
            chance: ((cfg >> 10 & 127) as u8).min(100),
            mix: ((cfg >> 17 & 127) as u8).min(100),
            degree: (cfg >> 24 & 7) as u8,
            mask,
            accent: ((pat >> 16) as u16) & mask,
        }
    }
    pub fn sanitise(&mut self) {
        self.sound = self.sound.min(11);
        self.ratio = self.ratio.min(11);
        self.chance = self.chance.min(100);
        self.mix = self.mix.min(100);
        self.degree = self.degree.min(7);
        self.accent &= self.mask;
    }
}

/// What a new ring is made of.
pub struct Starter {
    pub sound: Sound,
    pub ratio: u8,
    pub steps: &'static [u8],
    pub accents: &'static [u8],
    pub degree: u8,
    pub mix: u8,
}

/// The order rings are added in: kick, backbeat, offbeat hat, then three that cross the bar (3 : 4 clave, 5 : 4
/// marimba, 7 : 4 bell), each a pattern that sounds right against the ones before it.
pub const PLAN: [Starter; RINGS] = [
    Starter { sound: Sound::Kick, ratio: 4, steps: &[0, 4, 8, 12], accents: &[0], degree: 0, mix: 90 },
    Starter { sound: Sound::Snare, ratio: 4, steps: &[4, 12], accents: &[12], degree: 0, mix: 70 },
    Starter { sound: Sound::Hat, ratio: 4, steps: &[2, 6, 10, 14], accents: &[10], degree: 0, mix: 60 },
    Starter { sound: Sound::Clave, ratio: 3, steps: &[0, 3, 6, 10, 13], accents: &[0], degree: 0, mix: 60 },
    Starter { sound: Sound::Marimba, ratio: 5, steps: &[0, 6, 11], accents: &[0], degree: 0, mix: 55 },
    Starter { sound: Sound::Bell, ratio: 8, steps: &[0, 9], accents: &[0], degree: 2, mix: 45 },
];

/// Sixteen first kick patterns, one per pad: the pad you press on an empty orrery picks the groove. Every one has the
/// downbeat.
pub const KICK_STARTS: [&[u8]; 16] = [
    &[0, 4, 8, 12],
    &[0, 8],
    &[0, 6, 8, 14],
    &[0, 3, 8, 11],
    &[0, 4, 8, 11, 14],
    &[0, 3, 10],
    &[0, 5, 8, 13],
    &[0, 2, 8, 10],
    &[0, 4, 10, 14],
    &[0, 6, 10],
    &[0, 3, 7, 10, 14],
    &[0, 4, 7, 12],
    &[0, 8, 11],
    &[0, 2, 8, 11],
    &[0, 5, 10],
    &[0, 4, 8, 12, 15],
];

pub fn ring_from(s: &Starter) -> Ring {
    Ring { on: true, lock: false, sound: s.sound.index() as u8, ratio: s.ratio, mask: steps_mask(s.steps), accent: steps_mask(s.accents), chance: 100, mix: s.mix, degree: s.degree }
}
/// The ring that `PLAN` puts in slot `k`.
pub fn starter_ring(k: usize) -> Ring {
    ring_from(&PLAN[k.min(RINGS - 1)])
}
/// The first ring of an empty orrery, with the groove pad `pad` stands for.
pub fn kick_start(pad: usize) -> Ring {
    let mut r = starter_ring(0);
    r.mask = steps_mask(KICK_STARTS[pad.min(15)]);
    r.accent = 1;
    r
}

// ------------------------------------------------------------------------------------------------ keys and pitch

pub const MAJOR: [i32; 7] = [0, 2, 4, 5, 7, 9, 11];
pub const MINOR: [i32; 7] = [0, 2, 3, 5, 7, 8, 10];

/// (tonic, minor) of a Key row position. 0 follows the song key (C major while that is off).
pub fn key_of(idx: u8) -> (u8, bool) {
    if idx == 0 {
        return match crate::song_key::follow() {
            Some((t, m)) => ((t.rem_euclid(12)) as u8, m),
            None => (0, false),
        };
    }
    let i = (idx as usize - 1).min(23);
    ((i / 2) as u8, i % 2 == 1)
}

pub fn key_name(idx: u8) -> String {
    let (t, m) = key_of(idx);
    let n = crate::app::music_scales::ROOT_NAMES[t as usize % 12].to_uppercase();
    let body = format!("{n} {}", if m { "MIN" } else { "MAJ" });
    if idx == 0 {
        format!("SONG {body}")
    } else {
        body
    }
}

/// A scale degree (may be negative or above 6) in the key, as a note number above `base`.
pub fn scale_note(base: i32, tonic: u8, minor: bool, degree: i32) -> i32 {
    let iv = if minor { MINOR } else { MAJOR };
    base + tonic as i32 + 12 * degree.div_euclid(7) + iv[degree.rem_euclid(7) as usize]
}

const CONTOUR: [i32; 16] = [0, 2, 4, 2, 1, 3, 5, 3, 0, 2, 4, 6, 5, 3, 2, 1];
const BASSLINE: [i32; 16] = [0, 0, 0, 4, 0, 0, 4, 0, 0, 0, 0, 2, 0, 0, 4, 3];

/// The note (MIDI) a tuned sound plays on `step`: always inside the key's scale. The kick plays the tonic.
pub fn note_of(sound: Sound, step: usize, degree: u8, tonic: u8, minor: bool) -> u8 {
    let s = step & 15;
    let d = degree as i32;
    let n = match sound {
        Sound::Kick => 36 + tonic as i32 - if tonic >= 6 { 12 } else { 0 },
        Sound::Bass => scale_note(36, tonic, minor, BASSLINE[s] + d),
        Sound::Tom => scale_note(48, tonic, minor, CONTOUR[s] + d),
        Sound::Log => scale_note(48, tonic, minor, BASSLINE[s] + CONTOUR[(s + 3) & 15] / 2 + d),
        Sound::Conga => scale_note(60, tonic, minor, CONTOUR[s] + d),
        Sound::Marimba => scale_note(60, tonic, minor, CONTOUR[s] + d),
        Sound::Bell => scale_note(72, tonic, minor, CONTOUR[(s + 5) & 15] + d),
        _ => 60,
    };
    n.clamp(12, 108) as u8
}

/// True when `note` belongs to the scale of (tonic, minor).
pub fn in_scale(note: u8, tonic: u8, minor: bool) -> bool {
    let pc = (note as i32 - tonic as i32).rem_euclid(12);
    (if minor { MINOR } else { MAJOR }).contains(&pc)
}

// ------------------------------------------------------------------------------------------------ evolve

/// A small deterministic generator (splitmix64), seeded by the seed, the evolve event and a salt: the same seed and
/// the same history always give the same draws.
#[derive(Clone, Copy)]
pub struct Draw(u64);
impl Draw {
    pub fn new(seed: u32, n: u32, salt: u32) -> Draw {
        let mut d = Draw(((seed as u64) << 32 | n as u64) ^ (salt as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        d.next();
        d
    }
    pub fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^= z >> 31;
        (z >> 32) as u32
    }
    pub fn below(&mut self, n: u32) -> u32 {
        if n == 0 {
            0
        } else {
            (((self.next() as u64) * n as u64) >> 32) as u32
        }
    }
    pub fn unit(&mut self) -> f32 {
        (self.next() >> 8) as f32 / 16_777_216.0
    }
}

/// The chance roll of a ring's `n`th played step: the same for the same seed.
pub fn roll(seed: u32, ring: usize, n: u32) -> f32 {
    Draw::new(seed, n, 100 + ring as u32).unit()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Move {
    Shift,
    Add,
    Remove,
    Accent,
    Euclid,
    Rotate,
    Nest,
    Ratio,
}
pub const MOVES: [Move; 8] = [Move::Shift, Move::Add, Move::Remove, Move::Accent, Move::Euclid, Move::Rotate, Move::Nest, Move::Ratio];
impl Move {
    pub fn name(self) -> &'static str {
        ["SHIFT", "ADD", "REMOVE", "ACCENT", "EUCLID", "ROTATE", "NEST", "RATIO"][self as usize]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Change {
    pub ring: usize,
    pub kind: Move,
}

/// Other rings at the same speed that already hit `step`.
fn coincident(rings: &[Ring; RINGS], me: usize, step: u32) -> u32 {
    let mut n = 0;
    for (i, o) in rings.iter().enumerate() {
        if i != me && o.on && o.ratio == rings[me].ratio && o.mask >> step & 1 == 1 {
            n += 1;
        }
    }
    n
}

/// Whether `after` is an acceptable evolution of `before` for a ring of `sound`: the anchors it had are still there,
/// it is neither empty nor over-full, and no run of hits is longer than the pattern already allowed (three at least).
pub fn acceptable(sound: Sound, before: u16, after: u16) -> bool {
    if after == before {
        return false;
    }
    let prot = sound.anchors() & before;
    if after & prot != prot {
        return false;
    }
    let n = after.count_ones();
    let was = before.count_ones();
    if n < 1.max(prot.count_ones()) {
        return false;
    }
    if n > sound.max_hits() && n > was {
        return false;
    }
    max_run(after) <= max_run(before).max(3)
}

fn pick(w: &[f32], d: &mut Draw) -> usize {
    let total: f32 = w.iter().sum();
    if total <= 0.0 {
        return 0;
    }
    let mut x = d.unit() * total;
    for (i, v) in w.iter().enumerate() {
        if x < *v {
            return i;
        }
        x -= *v;
    }
    w.len() - 1
}

/// One musically constrained mutation. `amount` is the evolve amount (0 to 1), `drift` steers towards fuller (+1) or
/// sparser (-1) patterns. Picks a ring that is on and not frozen, then a move (weighted by the amount), and applies it
/// only if the result is acceptable; a rejected move is retried a few times. Returns what changed.
///
/// What it keeps: anchors (the kick's downbeat, the snare's 2 and 4) stay; hit counts stay between 1 and the sound's
/// maximum; no run of hits grows beyond three (or beyond what the pattern had); a hit is never added where two other
/// rings at the same speed already hit; accents only sit on hits. A ratio move only changes the field: the engine
/// applies it when that ring is next at its top.
pub fn evolve_once(rings: &mut [Ring; RINGS], amount: f32, drift: f32, d: &mut Draw) -> Option<Change> {
    let a = amount.clamp(0.0, 1.0);
    let dr = drift.clamp(-1.0, 1.0);
    let eligible = |r: &Ring| r.on && !r.lock;
    let count = rings.iter().filter(|r| eligible(*r)).count() as u32;
    if count == 0 {
        return None;
    }
    let pulse = rings.iter().position(|r| r.on);
    let mut which = d.below(count);
    let mut ring = 0;
    for (i, r) in rings.iter().enumerate() {
        if eligible(r) {
            if which == 0 {
                ring = i;
                break;
            }
            which -= 1;
        }
    }
    let weights = [4.0, 2.5 * (1.0 + dr) + 0.1, 2.5 * (1.0 - dr) + 0.1, 2.0, 0.6 + 2.4 * a, 2.0 * a * a, 2.5 * a * a, if a > 0.7 { (a - 0.7) * 10.0 } else { 0.0 }];
    for _ in 0..6 {
        let kind = MOVES[pick(&weights, d)];
        let before = rings[ring];
        let snd = before.sound();
        let m = before.mask;
        let prot = snd.anchors() & m;
        let movable = m & !prot;
        match kind {
            Move::Shift => {
                if movable == 0 {
                    continue;
                }
                let h = nth_bit(movable, d.below(movable.count_ones()));
                let step = 1 + d.below(2) as i32;
                let dest = (h as i32 + if d.below(2) == 0 { step } else { -step }).rem_euclid(16) as u32;
                if m >> dest & 1 == 1 || coincident(rings, ring, dest) >= 2 {
                    continue;
                }
                let new = (m & !(1 << h)) | (1 << dest);
                if acceptable(snd, m, new) {
                    let acc = if before.accent >> h & 1 == 1 { (before.accent & !(1 << h)) | (1 << dest) } else { before.accent };
                    rings[ring].mask = new;
                    rings[ring].accent = acc & new;
                    return Some(Change { ring, kind });
                }
            }
            Move::Add => {
                let mut w = [0.0f32; 16];
                for s in 0..16u32 {
                    if m >> s & 1 == 0 && coincident(rings, ring, s) < 2 {
                        w[s as usize] = if s % 4 == 2 {
                            2.2
                        } else if s % 2 == 1 {
                            1.6
                        } else {
                            0.8
                        };
                    }
                }
                if w.iter().sum::<f32>() <= 0.0 {
                    continue;
                }
                let s = pick(&w, d) as u32;
                let new = m | (1 << s);
                if acceptable(snd, m, new) {
                    rings[ring].mask = new;
                    return Some(Change { ring, kind });
                }
            }
            Move::Remove => {
                if movable == 0 {
                    continue;
                }
                let mut w = [0.0f32; 16];
                for s in 0..16usize {
                    if movable >> s & 1 == 1 {
                        w[s] = if s % 2 == 1 { 2.0 } else { 1.0 };
                    }
                }
                let s = pick(&w, d) as u32;
                let new = m & !(1 << s);
                if acceptable(snd, m, new) {
                    rings[ring].mask = new;
                    rings[ring].accent &= new;
                    return Some(Change { ring, kind });
                }
            }
            Move::Accent => {
                if m == 0 {
                    continue;
                }
                let mut w = [0.0f32; 16];
                for s in 0..16usize {
                    if m >> s & 1 == 1 {
                        w[s] = if s % 4 == 0 { 2.0 } else { 1.0 };
                    }
                }
                let s = pick(&w, d);
                rings[ring].accent ^= 1 << s;
                rings[ring].accent &= m;
                return Some(Change { ring, kind });
            }
            Move::Euclid => {
                let k = (before.hits() as i32 + d.below(3) as i32 - 1).clamp(1, snd.max_hits() as i32) as u32;
                let e = euclid(k);
                // the rotation of the Euclidean pattern that overlaps the ring best and keeps its anchors
                let mut best = None;
                let mut best_score = -1i32;
                for rot in 0..16 {
                    let t = rotl(e, rot);
                    if t & prot != prot {
                        continue;
                    }
                    let score = (t & m).count_ones() as i32;
                    if score > best_score {
                        best_score = score;
                        best = Some(t);
                    }
                }
                let Some(t) = best else { continue };
                let add = t & !m;
                let rem = m & !t & !prot;
                let n = m.count_ones();
                let new = if add != 0 && rem != 0 {
                    let from = nth_bit(rem, d.below(rem.count_ones()));
                    let to = nth_bit(add, d.below(add.count_ones()));
                    (m & !(1 << from)) | (1 << to)
                } else if add != 0 && n < k {
                    m | (1 << nth_bit(add, d.below(add.count_ones())))
                } else if rem != 0 && n > k {
                    m & !(1 << nth_bit(rem, d.below(rem.count_ones())))
                } else {
                    continue;
                };
                if acceptable(snd, m, new) {
                    rings[ring].mask = new;
                    rings[ring].accent &= new;
                    return Some(Change { ring, kind });
                }
            }
            Move::Rotate => {
                if prot != 0 || m == 0 {
                    continue;
                }
                let by = if d.below(2) == 0 { 1 } else { -1 };
                let new = rotl(m, by);
                if new != m {
                    rings[ring].mask = new;
                    rings[ring].accent = rotl(before.accent, by) & new;
                    return Some(Change { ring, kind });
                }
            }
            Move::Nest => {
                let mut srcs = [0usize; RINGS];
                let mut ns = 0;
                for (i, o) in rings.iter().enumerate() {
                    if i != ring && o.on && o.hits() >= 2 {
                        srcs[ns] = i;
                        ns += 1;
                    }
                }
                if ns == 0 {
                    continue;
                }
                let src = srcs[d.below(ns as u32) as usize];
                // every second hit of the source, turned by a random amount: a thinned echo of it
                let sm = rings[src].mask;
                let mut thin = 0u16;
                let par = d.below(2);
                let mut idx = 0u32;
                for s in 0..16u32 {
                    if sm >> s & 1 == 1 {
                        if idx % 2 == par {
                            thin |= 1 << s;
                        }
                        idx += 1;
                    }
                }
                let cand = rotl(thin, d.below(16) as i32) & !m;
                if cand == 0 {
                    continue;
                }
                let s = nth_bit(cand, d.below(cand.count_ones()));
                if coincident(rings, ring, s) >= 2 {
                    continue;
                }
                let mut new = m | (1 << s);
                if a > 0.8 && d.below(2) == 0 {
                    let rest = cand & !(1 << s);
                    if rest != 0 {
                        let s2 = nth_bit(rest, d.below(rest.count_ones()));
                        if acceptable(snd, m, new | (1 << s2)) {
                            new |= 1 << s2;
                        }
                    }
                }
                if acceptable(snd, m, new) {
                    rings[ring].mask = new;
                    return Some(Change { ring, kind });
                }
            }
            Move::Ratio => {
                if Some(ring) == pulse {
                    continue;
                }
                let r = before.ratio as i32;
                let to = r + if d.below(2) == 0 { 1 } else { -1 };
                if to < 0 || to >= N_RATIOS as i32 || to == r {
                    continue;
                }
                rings[ring].ratio = to as u8;
                return Some(Change { ring, kind });
            }
        }
    }
    None
}

/// How different two sets of rings are: pattern bits that differ plus accent bits that differ.
pub fn distance(a: &[Ring; RINGS], b: &[Ring; RINGS]) -> u32 {
    a.iter().zip(b.iter()).map(|(x, y)| (x.mask ^ y.mask).count_ones() + (x.accent ^ y.accent).count_ones()).sum()
}
pub fn total_hits(a: &[Ring; RINGS]) -> u32 {
    a.iter().filter(|r| r.on).map(|r| r.hits()).sum()
}

// ------------------------------------------------------------------------------------------------ the whole state

/// Everything a copy of the app remembers about the music (not the moments or the screen).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Orrery {
    pub rings: [Ring; RINGS],
    pub bpm: u32,
    /// Evolve amount, percent.
    pub evolve: u8,
    /// -100 (sparser) to +100 (fuller).
    pub drift: i8,
    pub swing: u8,
    pub seed: u16,
    /// 0 follows the song key, 1 to 24 pick one.
    pub key: u8,
    pub volume: u8,
    /// Transport follows the device clock instead of running on its own.
    pub follow: bool,
}

impl Default for Orrery {
    fn default() -> Orrery {
        Orrery { rings: [Ring::OFF; RINGS], bpm: DEFAULT_BPM, evolve: 0, drift: 0, swing: 0, seed: 0, key: 1, volume: DEFAULT_VOLUME, follow: false }
    }
}

fn q(n: f32, k: f32) -> i64 {
    (n.clamp(0.0, 1.0) * k).round() as i64
}

impl Orrery {
    pub fn sanitise(&mut self) {
        for r in self.rings.iter_mut() {
            r.sanitise();
        }
        self.bpm = self.bpm.clamp(MIN_BPM, MAX_BPM);
        self.evolve = self.evolve.min(100);
        self.drift = self.drift.clamp(-100, 100);
        self.swing = self.swing.min(100);
        self.seed = self.seed.min(1023);
        self.key = self.key.min(24);
        self.volume = self.volume.min(100);
    }

    pub fn active(&self) -> usize {
        self.rings.iter().filter(|r| r.on).count()
    }

    /// Every parameter as (label, position 0 to 1): the form the preset sheet, saved patches and the generic preset
    /// backend use. Round-trips exactly through `apply`.
    pub fn params(&self) -> Vec<(String, f32)> {
        let mut v: Vec<(String, f32)> = vec![
            ("Tempo".into(), (self.bpm - MIN_BPM) as f32 / (MAX_BPM - MIN_BPM) as f32),
            ("Evolve".into(), self.evolve as f32 / 100.0),
            ("Drift".into(), (self.drift as f32 + 100.0) / 200.0),
            ("Swing".into(), self.swing as f32 / 100.0),
            ("Seed".into(), self.seed as f32 / 1023.0),
            ("Key".into(), self.key as f32 / 24.0),
            ("Volume".into(), self.volume as f32 / 100.0),
            ("Transport".into(), self.follow as u8 as f32),
        ];
        for (i, r) in self.rings.iter().enumerate() {
            let n = i + 1;
            v.push((format!("R{n} On"), r.on as u8 as f32));
            v.push((format!("R{n} Sound"), r.sound as f32 / 11.0));
            v.push((format!("R{n} Ratio"), r.ratio as f32 / 11.0));
            v.push((format!("R{n} Hits"), r.mask as f32 / 65535.0));
            v.push((format!("R{n} Accent"), r.accent as f32 / 65535.0));
            v.push((format!("R{n} Chance"), r.chance as f32 / 100.0));
            v.push((format!("R{n} Mix"), r.mix as f32 / 100.0));
            v.push((format!("R{n} Note"), r.degree as f32 / 7.0));
            v.push((format!("R{n} Lock"), r.lock as u8 as f32));
        }
        v
    }

    /// Sets what `list` names and nothing else; a label it does not know, or a value that is not finite, is ignored.
    pub fn apply(&mut self, list: &[(String, f32)]) {
        for (label, n) in list {
            if !n.is_finite() {
                continue;
            }
            let n = n.clamp(0.0, 1.0);
            match label.as_str() {
                "Tempo" => self.bpm = (MIN_BPM as i64 + q(n, (MAX_BPM - MIN_BPM) as f32)) as u32,
                "Evolve" => self.evolve = q(n, 100.0) as u8,
                "Drift" => self.drift = (q(n, 200.0) - 100) as i8,
                "Swing" => self.swing = q(n, 100.0) as u8,
                "Seed" => self.seed = q(n, 1023.0) as u16,
                "Key" => self.key = q(n, 24.0) as u8,
                "Volume" => self.volume = q(n, 100.0) as u8,
                "Transport" => self.follow = n >= 0.5,
                _ => {
                    let b = label.as_bytes();
                    if b.len() > 3 && b[0] == b'R' && b[1].is_ascii_digit() && b[2] == b' ' {
                        let r = (b[1] - b'0') as usize;
                        if r >= 1 && r <= RINGS {
                            let ring = &mut self.rings[r - 1];
                            match &label[3..] {
                                "On" => ring.on = n >= 0.5,
                                "Sound" => ring.sound = q(n, 11.0) as u8,
                                "Ratio" => ring.ratio = q(n, 11.0) as u8,
                                "Hits" => ring.mask = q(n, 65535.0) as u16,
                                "Accent" => ring.accent = q(n, 65535.0) as u16,
                                "Chance" => ring.chance = q(n, 100.0) as u8,
                                "Mix" => ring.mix = q(n, 100.0) as u8,
                                "Note" => ring.degree = q(n, 7.0) as u8,
                                "Lock" => ring.lock = n >= 0.5,
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
        self.sanitise();
    }

    pub fn from_params(list: &[(String, f32)]) -> Orrery {
        let mut o = Orrery::default();
        o.apply(list);
        o
    }

    pub fn to_json(&self) -> Value {
        let rings: Vec<Value> = self
            .rings
            .iter()
            .map(|r| json!({"on": r.on, "lock": r.lock, "sound": r.sound, "ratio": r.ratio, "mask": r.mask, "accent": r.accent, "chance": r.chance, "mix": r.mix, "degree": r.degree}))
            .collect();
        json!({"bpm": self.bpm, "evolve": self.evolve, "drift": self.drift, "swing": self.swing, "seed": self.seed, "key": self.key, "volume": self.volume, "follow": self.follow, "rings": rings})
    }

    /// Reads whatever it can; a missing, out-of-range or wrongly typed field takes its default. Never panics.
    pub fn from_json(v: &Value) -> Orrery {
        let mut o = Orrery::default();
        let int = |v: &Value, k: &str| -> Option<i64> { v.get(k).and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f as i64))) };
        let flag = |v: &Value, k: &str| -> Option<bool> { v.get(k).and_then(|x| x.as_bool()) };
        if let Some(x) = int(v, "bpm") {
            o.bpm = x.clamp(MIN_BPM as i64, MAX_BPM as i64) as u32;
        }
        if let Some(x) = int(v, "evolve") {
            o.evolve = x.clamp(0, 100) as u8;
        }
        if let Some(x) = int(v, "drift") {
            o.drift = x.clamp(-100, 100) as i8;
        }
        if let Some(x) = int(v, "swing") {
            o.swing = x.clamp(0, 100) as u8;
        }
        if let Some(x) = int(v, "seed") {
            o.seed = x.clamp(0, 1023) as u16;
        }
        if let Some(x) = int(v, "key") {
            o.key = x.clamp(0, 24) as u8;
        }
        if let Some(x) = int(v, "volume") {
            o.volume = x.clamp(0, 100) as u8;
        }
        if let Some(x) = flag(v, "follow") {
            o.follow = x;
        }
        if let Some(list) = v.get("rings").and_then(|r| r.as_array()) {
            for (i, rv) in list.iter().take(RINGS).enumerate() {
                let r = &mut o.rings[i];
                if let Some(x) = flag(rv, "on") {
                    r.on = x;
                }
                if let Some(x) = flag(rv, "lock") {
                    r.lock = x;
                }
                if let Some(x) = int(rv, "sound") {
                    r.sound = x.clamp(0, 11) as u8;
                }
                if let Some(x) = int(rv, "ratio") {
                    r.ratio = x.clamp(0, 11) as u8;
                }
                if let Some(x) = int(rv, "mask") {
                    r.mask = (x & 0xFFFF) as u16;
                }
                if let Some(x) = int(rv, "accent") {
                    r.accent = (x & 0xFFFF) as u16;
                }
                if let Some(x) = int(rv, "chance") {
                    r.chance = x.clamp(0, 100) as u8;
                }
                if let Some(x) = int(rv, "mix") {
                    r.mix = x.clamp(0, 100) as u8;
                }
                if let Some(x) = int(rv, "degree") {
                    r.degree = x.clamp(0, 7) as u8;
                }
            }
        }
        o.sanitise();
        o
    }
}

/// What is saved for one copy of the app: the music, the four moments, which preset it came from.
#[derive(Clone, Debug, PartialEq)]
pub struct Save {
    pub now: Orrery,
    pub moments: [Option<Orrery>; MOMENTS],
    pub preset: usize,
    pub ring: usize,
}

impl Save {
    pub fn to_text(&self) -> String {
        let moments: Vec<Value> = self.moments.iter().map(|m| m.as_ref().map_or(Value::Null, |o| o.to_json())).collect();
        json!({"version": 1, "now": self.now.to_json(), "moments": moments, "preset": self.preset, "ring": self.ring}).to_string()
    }
    /// None only when the text is not JSON at all or not an object; anything else is read as far as it makes sense.
    pub fn parse(text: &str) -> Option<Save> {
        let v: Value = serde_json::from_str(text).ok()?;
        if !v.is_object() {
            return None;
        }
        let now = v.get("now").map_or_else(Orrery::default, Orrery::from_json);
        let mut moments: [Option<Orrery>; MOMENTS] = [None; MOMENTS];
        if let Some(list) = v.get("moments").and_then(|m| m.as_array()) {
            for (i, m) in list.iter().take(MOMENTS).enumerate() {
                if m.is_object() {
                    moments[i] = Some(Orrery::from_json(m));
                }
            }
        }
        let preset = v.get("preset").and_then(|x| x.as_u64()).unwrap_or(0).min(15 + MOMENTS as u64) as usize;
        let ring = v.get("ring").and_then(|x| x.as_u64()).unwrap_or(0).min(RINGS as u64 - 1) as usize;
        Some(Save { now, moments, preset, ring })
    }
}
