//! Phrase's musical building blocks, all pure functions of their inputs (no clocks, no globals): a seeded random
//! source, scale ladders, chords and progressions, meters and the step grid, rhythm makers (Euclidean, cellular
//! automata, Game of Life, L-systems), a Markov chain and the drum kits. Everything is deterministic from a seed, so a
//! pattern can be reproduced and shared as a handful of numbers.

use crate::app::music_scales as ms;

/// Ticks in a quarter note. 96 divides by 2, 3, 4, 6, 8, 12, 16, 24, 32, 48: halves, triplets and 32nd notes land on whole ticks.
pub const PPQ: u32 = 96;
pub const MAX_BARS: u32 = 16;
pub const MAX_NOTES: usize = 3072;
pub const LANES: usize = 4;
pub const LANE_NAMES: [&str; LANES] = ["LEAD", "BASS", "CHORDS", "DRUMS"];

// ---------------------------------------------------------------------------------------------- random

/// SplitMix64: tiny, fast, and the same on every machine, which is the whole point of a seed.
#[derive(Clone, Debug)]
pub struct Rng(pub u64);

/// Mixes two numbers into one well-spread number (a layer seed from the pattern seed, a bar seed from a layer seed).
pub fn mix(a: u64, b: u64) -> u64 {
    let mut z = a ^ b.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(mix(seed, 0x51ED_270B))
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// 0 to just under 1.
    pub fn f(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    /// 0 to `n` - 1 (0 when `n` is 0).
    pub fn below(&mut self, n: u32) -> u32 {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as u32
        }
    }
    pub fn chance(&mut self, p: f32) -> bool {
        self.f() < p
    }
    /// -1 to 1.
    pub fn sym(&mut self) -> f32 {
        self.f() * 2.0 - 1.0
    }
    pub fn pick<T: Copy>(&mut self, xs: &[T]) -> T {
        xs[self.below(xs.len() as u32) as usize]
    }
    /// An index chosen with the given weights (an all-zero list picks the first).
    pub fn weighted(&mut self, w: &[f32]) -> usize {
        let total: f32 = w.iter().map(|x| x.max(0.0)).sum();
        if total <= 0.0 {
            return 0;
        }
        let mut r = self.f() * total;
        for (i, x) in w.iter().enumerate() {
            r -= x.max(0.0);
            if r < 0.0 {
                return i;
            }
        }
        w.len() - 1
    }
}

// ---------------------------------------------------------------------------------------------- meters and the step grid

/// Time signatures offered: numerator over denominator.
pub const METERS: [(u32, u32); 12] = [(4, 4), (3, 4), (2, 4), (5, 4), (6, 4), (7, 4), (3, 8), (5, 8), (6, 8), (7, 8), (9, 8), (12, 8)];
pub const METER_NAMES: [&str; 12] = ["4/4", "3/4", "2/4", "5/4", "6/4", "7/4", "3/8", "5/8", "6/8", "7/8", "9/8", "12/8"];

/// Step resolutions: name and ticks. Triplets are 32, 16 and 8 ticks.
pub const RES: [(&str, u32); 7] = [("1/4", 96), ("1/8", 48), ("1/16", 24), ("1/32", 12), ("1/8T", 32), ("1/16T", 16), ("1/32T", 8)];

/// Lengths: 1 NOTE (one step), 1 BEAT, HALF BAR, then whole bars.
pub const LEN_NAMES: [&str; 11] = ["1 NOTE", "1 BEAT", "1/2 BAR", "1 BAR", "2 BARS", "3 BARS", "4 BARS", "6 BARS", "8 BARS", "12 BARS", "16 BARS"];
const LEN_BARS: [u32; 11] = [0, 0, 0, 1, 2, 3, 4, 6, 8, 12, 16];

pub fn bar_ticks(meter: usize) -> u32 {
    let (n, d) = METERS[meter.min(METERS.len() - 1)];
    n * (4 * PPQ / d)
}

/// Where the beat groups of a bar start (ticks from the bar line): the strong places a drummer and a bassist agree on.
pub fn groups(meter: usize) -> Vec<u32> {
    let (n, d) = METERS[meter.min(METERS.len() - 1)];
    let lens: &[u32] = match (n, d) {
        (2, 4) => &[1, 1],
        (3, 4) => &[1, 1, 1],
        (4, 4) => &[1, 1, 1, 1],
        (5, 4) => &[3, 2],
        (6, 4) => &[3, 3],
        (7, 4) => &[4, 3],
        (3, 8) => &[3],
        (5, 8) => &[3, 2],
        (6, 8) => &[3, 3],
        (7, 8) => &[2, 2, 3],
        (9, 8) => &[3, 3, 3],
        _ => &[3, 3, 3, 3],
    };
    let u = 4 * PPQ / d;
    let mut at = 0;
    let mut out = Vec::new();
    for l in lens {
        out.push(at);
        at += l * u;
    }
    out
}

/// The pulse inside a bar: a quarter in x/4, an eighth in x/8.
pub fn unit(meter: usize) -> u32 {
    4 * PPQ / METERS[meter.min(METERS.len() - 1)].1
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub meter: usize,
    /// The bar as the pattern counts it (shorter than the meter's bar for 1 NOTE, 1 BEAT and 1/2 BAR).
    pub bar: u32,
    pub full_bar: u32,
    pub step: u32,
    /// Steps in a bar.
    pub spb: u32,
    pub bars: u32,
    /// Pattern length in ticks.
    pub len: u32,
}

impl Grid {
    pub fn new(len_i: usize, meter: usize, res: usize) -> Grid {
        let meter = meter.min(METERS.len() - 1);
        let step = RES[res.min(RES.len() - 1)].1;
        let full = bar_ticks(meter);
        let li = len_i.min(LEN_NAMES.len() - 1);
        let (bar, bars, len) = match li {
            0 => (step, 1, step),
            1 => {
                let l = (PPQ.min(full) / step).max(1) * step;
                (l, 1, l)
            }
            2 => {
                let l = ((full / 2) / step).max(1) * step;
                (l, 1, l)
            }
            _ => (full, LEN_BARS[li], full * LEN_BARS[li]),
        };
        Grid { meter, bar, full_bar: full, step, spb: (bar / step).max(1), bars, len }
    }
    pub fn total_steps(&self) -> u32 {
        self.bars * self.spb
    }
    pub fn bar_start(&self, b: u32) -> u32 {
        b * self.bar
    }
    /// Which bar a tick is in.
    pub fn bar_of(&self, t: u32) -> u32 {
        (t / self.bar.max(1)).min(self.bars.saturating_sub(1))
    }
    /// The class of a tick inside its bar: 0 bar line, 1 a beat group's start, 2 a pulse, 3 half a pulse, 4 a quarter pulse, 5 anything else.
    pub fn class_of(&self, t: u32) -> u8 {
        let x = t % self.bar.max(1);
        if x == 0 {
            return 0;
        }
        if groups(self.meter).contains(&x) {
            return 1;
        }
        let u = unit(self.meter);
        if x % u == 0 {
            2
        } else if x % (u / 2) == 0 {
            3
        } else if x % (u / 4).max(1) == 0 {
            4
        } else {
            5
        }
    }
}

// ---------------------------------------------------------------------------------------------- scale ladders

/// Every note of a scale on the MIDI keyboard, in order: moving by scale steps is moving along the ladder.
#[derive(Clone, Debug)]
pub struct Ladder {
    pub notes: Vec<i32>,
    pub root: i32,
    pub scale: usize,
}

impl Ladder {
    pub fn new(scale: usize, root: i32) -> Ladder {
        let iv = ms::intervals(scale);
        let notes = (0..128).filter(|n| iv.contains(&((n - root).rem_euclid(12)))).collect();
        Ladder { notes, root: root.rem_euclid(12), scale }
    }
    pub fn len(&self) -> usize {
        self.notes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.notes.is_empty()
    }
    /// The index of the nearest ladder note (a tie goes down).
    pub fn near(&self, midi: i32) -> usize {
        if self.notes.is_empty() {
            return 0;
        }
        let i = self.notes.partition_point(|n| *n < midi);
        if i == 0 {
            return 0;
        }
        if i >= self.notes.len() {
            return self.notes.len() - 1;
        }
        if midi - self.notes[i - 1] <= self.notes[i] - midi {
            i - 1
        } else {
            i
        }
    }
    pub fn at(&self, i: i32) -> i32 {
        if self.notes.is_empty() {
            return 60;
        }
        self.notes[i.clamp(0, self.notes.len() as i32 - 1) as usize]
    }
    pub fn snap(&self, midi: i32) -> i32 {
        self.at(self.near(midi) as i32)
    }
    /// `k` scale steps from the note nearest `midi`.
    pub fn step(&self, midi: i32, k: i32) -> i32 {
        self.at(self.near(midi) as i32 + k)
    }
    pub fn contains(&self, midi: i32) -> bool {
        self.notes.binary_search(&midi).is_ok()
    }
    /// How many notes of the scale in one octave.
    pub fn per_octave(&self) -> usize {
        ms::intervals(self.scale).len()
    }
}

/// The scale chords are built on: a five-note or blues scale borrows its seven-note parent, so a triad is a triad.
pub fn chord_scale(scale: usize) -> usize {
    match scale {
        0 => 1,
        6 | 11 => 1,
        7 | 12 => 2,
        s => s,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord {
    pub t: u32,
    pub d: u32,
    /// Degree of the chord scale (0 = tonic).
    pub deg: u8,
    pub seventh: bool,
}

/// The chord's pitch class.
pub fn chord_pc(cl: &Ladder, c: &Chord) -> i32 {
    let iv = ms::intervals(cl.scale);
    (cl.root + iv[c.deg as usize % iv.len()]).rem_euclid(12)
}

/// Root, third, fifth and seventh as MIDI notes with the root nearest `near`.
pub fn chord_tones(cl: &Ladder, c: &Chord, near: i32) -> [i32; 4] {
    let pc = chord_pc(cl, c);
    let mut m = near - (near - pc).rem_euclid(12);
    if near - m > 6 {
        m += 12;
    }
    let i = cl.near(m) as i32;
    [cl.at(i), cl.at(i + 2), cl.at(i + 4), cl.at(i + 6)]
}

/// Progressions as scale degrees of the chord scale, looped. The names are the degrees: the quality follows the scale.
pub const PROGS: [(&str, &[u8]); 16] = [
    ("1-5-6-4", &[0, 4, 5, 3]),
    ("6-4-1-5", &[5, 3, 0, 4]),
    ("1-6-3-7", &[0, 5, 2, 6]),
    ("1-7-6-7", &[0, 6, 5, 6]),
    ("1-4-5-1", &[0, 3, 4, 0]),
    ("1-6-4-5", &[0, 5, 3, 4]),
    ("2-5-1-1", &[1, 4, 0, 0]),
    ("1-4-1-5", &[0, 3, 0, 4]),
    ("1-6-4-5-1-6-2-5", &[0, 5, 3, 4, 0, 5, 1, 4]),
    ("1-3-4-5", &[0, 2, 3, 4]),
    ("1-4-7-3", &[0, 3, 6, 2]),
    ("1-5-4-4", &[0, 4, 3, 3]),
    ("1-1-7-6", &[0, 0, 6, 5]),
    ("6-5-4-5", &[5, 4, 3, 4]),
    ("1-2-3-4", &[0, 1, 2, 3]),
    ("1-3-7-4", &[0, 2, 6, 3]),
];

/// A chord for every span: a preset progression (1 to 16) looped, or a generated one (0) walking the usual pull of the degrees.
pub fn progression(which: usize, n: usize, span: u32, rng: &mut Rng, seventh_p: f32) -> Vec<Chord> {
    let mut degs: Vec<u8> = Vec::with_capacity(n);
    if which == 0 {
        // where each degree likes to go: tonic away, pre-dominant to dominant, dominant home
        const W: [[f32; 7]; 7] = [
            [0.0, 0.8, 0.5, 2.0, 2.5, 2.0, 0.3],
            [0.2, 0.0, 0.2, 0.4, 3.0, 0.3, 1.0],
            [0.3, 0.3, 0.0, 2.0, 0.6, 2.5, 0.2],
            [1.2, 0.8, 0.2, 0.0, 3.0, 0.5, 0.6],
            [3.0, 0.2, 0.3, 1.0, 0.0, 1.8, 0.4],
            [0.5, 1.5, 0.3, 2.5, 1.5, 0.0, 0.3],
            [3.0, 0.1, 0.5, 0.2, 0.8, 0.2, 0.0],
        ];
        let mut cur = 0usize;
        for i in 0..n {
            if i == 0 {
                cur = 0;
            } else if i % 4 == 3 {
                // the last chord of a phrase leans on the dominant or the subdominant
                cur = if rng.chance(0.65) { 4 } else { 3 };
            } else {
                cur = rng.weighted(&W[cur]);
            }
            degs.push(cur as u8);
        }
    } else {
        let p = PROGS[(which - 1).min(PROGS.len() - 1)].1;
        for i in 0..n {
            degs.push(p[i % p.len()]);
        }
    }
    degs.into_iter().enumerate().map(|(i, deg)| Chord { t: i as u32 * span, d: span, deg, seventh: rng.chance(seventh_p) }).collect()
}

// ---------------------------------------------------------------------------------------------- rhythm makers

/// A maximally even rhythm: `k` hits spread over `n` steps, turned `rot` steps. The floor formula gives the same
/// necklace as Bjorklund's algorithm (every gap is as equal as it can be), only turned.
pub fn euclid(k: u32, n: u32, rot: u32) -> Vec<bool> {
    if n == 0 {
        return Vec::new();
    }
    let k = k.min(n);
    (0..n).map(|i| (((i + rot) % n) * k) % n < k).collect()
}

/// An elementary cellular automaton on a ring: `rows` generations of `init.len()` cells.
pub fn ca_rows(rule: u8, init: &[bool], rows: usize) -> Vec<Vec<bool>> {
    let w = init.len();
    let mut out = Vec::with_capacity(rows);
    let mut cur = init.to_vec();
    for _ in 0..rows {
        out.push(cur.clone());
        if w == 0 {
            continue;
        }
        let mut next = vec![false; w];
        for i in 0..w {
            let l = cur[(i + w - 1) % w] as u8;
            let c = cur[i] as u8;
            let r = cur[(i + 1) % w] as u8;
            next[i] = (rule >> (l << 2 | c << 1 | r)) & 1 == 1;
        }
        cur = next;
    }
    out
}

/// One generation of Conway's Game of Life on a torus (`w` x `h`, row-major).
pub fn life_step(g: &[bool], w: usize, h: usize) -> Vec<bool> {
    let mut out = vec![false; w * h];
    if w == 0 || h == 0 || g.len() < w * h {
        return out;
    }
    for y in 0..h {
        for x in 0..w {
            let mut n = 0;
            for dy in [h - 1, 0, 1] {
                for dx in [w - 1, 0, 1] {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    n += g[((y + dy) % h) * w + (x + dx) % w] as u8;
                }
            }
            let alive = g[y * w + x];
            out[y * w + x] = matches!((alive, n), (true, 2) | (true, 3) | (false, 3));
        }
    }
    out
}

/// The rules the AUTOMATON setting picks from (the last choice is Life).
pub const RULES: [u8; 7] = [30, 90, 110, 45, 73, 54, 150];
pub fn rule_name(i: usize) -> String {
    if i >= RULES.len() {
        "LIFE".to_string()
    } else {
        format!("RULE {}", RULES[i])
    }
}

/// An L-system: the axiom rewritten `iters` times (stops growing at `cap` symbols).
pub fn lsystem(axiom: &str, rules: &[(char, &str)], iters: usize, cap: usize) -> String {
    let mut cur = axiom.to_string();
    for _ in 0..iters {
        let mut next = String::new();
        for ch in cur.chars() {
            match rules.iter().find(|(c, _)| *c == ch) {
                Some((_, rep)) => next.push_str(rep),
                None => next.push(ch),
            }
        }
        cur = next;
        if cur.len() >= cap {
            cur.truncate(cap);
            break;
        }
    }
    cur
}

/// Four melodic grammars. U / D one step up / down, L / J a leap up / down, R repeat, S rest.
pub const GRAMMARS: [(&str, &[(char, &str)]); 4] = [
    ("WAVES", &[('A', "UUDRA"), ('U', "UR"), ('D', "DS")]),
    ("TERRACES", &[('A', "ARLA"), ('R', "RUD"), ('L', "LS")]),
    ("CASCADE", &[('A', "DDJAU"), ('J', "DR"), ('U', "US")]),
    ("BRAID", &[('A', "UDAR"), ('D', "DUS"), ('R', "RR")]),
];

// ---------------------------------------------------------------------------------------------- Markov chain

/// A first-order chain over scale degrees (up to 12 of them). The rows are counts, smoothed a little so a chain
/// trained on a short phrase never gets stuck.
#[derive(Clone, Debug)]
pub struct Markov {
    pub m: [[f32; 12]; 12],
    pub n: usize,
}

impl Markov {
    pub fn new(n: usize) -> Markov {
        Markov { m: [[0.0; 12]; 12], n: n.clamp(1, 12) }
    }
    pub fn train(&mut self, seq: &[u8]) {
        for w in seq.windows(2) {
            let (a, b) = (w[0] as usize % self.n, w[1] as usize % self.n);
            self.m[a][b] += 1.0;
        }
    }
    /// The probability row of `from` after smoothing by `alpha` (spread evenly over the states).
    pub fn row(&self, from: usize, alpha: f32) -> [f32; 12] {
        let from = from % self.n;
        let mut r = [0.0f32; 12];
        let total: f32 = self.m[from][..self.n].iter().sum::<f32>() + alpha * self.n as f32;
        if total <= 0.0 {
            for x in r.iter_mut().take(self.n) {
                *x = 1.0 / self.n as f32;
            }
            return r;
        }
        for (b, x) in r.iter_mut().enumerate().take(self.n) {
            *x = (self.m[from][b] + alpha) / total;
        }
        r
    }
    /// The next state; `bias` multiplies the row (chord tones on strong beats).
    pub fn next(&self, rng: &mut Rng, from: usize, alpha: f32, bias: &[f32; 12]) -> usize {
        let r = self.row(from, alpha);
        let w: Vec<f32> = (0..self.n).map(|i| r[i] * bias[i]).collect();
        rng.weighted(&w)
    }
}

/// Short melodic cells per style, as scale degrees: the chain's training text. Original phrases, written for this app.
pub const CORPORA: [&[u8]; 12] = [
    &[0, 4, 2, 6, 4, 0, 2, 5, 3, 0, 4, 1, 5, 2, 0, 4, 6, 3, 0],
    &[0, 0, 2, 0, 4, 2, 0, 0, 3, 2, 0, 4, 4, 2, 3, 0],
    &[0, 0, 0, 3, 0, 0, 4, 3, 0, 0, 0, 2, 3, 0, 0, 5, 4, 3, 0],
    &[0, 2, 4, 2, 5, 4, 2, 0, 4, 2, 0, 5, 3, 2, 0, 3, 2, 4, 0],
    &[0, 2, 3, 2, 0, 0, 4, 3, 2, 0, 2, 4, 3, 2, 0, 0, 5, 4, 2, 0],
    &[0, 0, 0, 2, 0, 3, 2, 0, 0, 0, 4, 3, 0, 2, 0, 0, 5, 3, 2, 0],
    &[0, 2, 0, 4, 3, 0, 2, 3, 4, 2, 0, 0, 5, 4, 3, 2, 0, 2, 3, 0],
    &[0, 0, 4, 0, 3, 0, 2, 0, 0, 4, 3, 2, 0, 0, 5, 0],
    &[0, 2, 4, 5, 4, 2, 4, 5, 6, 5, 4, 2, 0, 2, 4, 2, 0, 4, 5, 4],
    &[0, 2, 4, 4, 2, 0, 1, 2, 4, 5, 4, 2, 0, 2, 1, 0, 2, 4, 2, 0],
    &[0, 2, 4, 2, 0, 2, 4, 5, 4, 2, 4, 2, 0, 1, 2, 0, 4, 2, 0],
    &[0, 0, 3, 0, 5, 3, 0, 0, 6, 5, 3, 0, 3, 5, 0, 0, 4, 3, 0],
];

// ---------------------------------------------------------------------------------------------- drum kits

/// A drum kit: how likely each part is on each class of beat (bar line, group start, pulse, half pulse, quarter pulse, other),
/// and for 4/4 the strings its signature pattern is written in (sixteen steps, `x` a hit, `o` a ghost).
#[derive(Clone, Copy, Debug)]
pub struct Kit {
    pub name: &'static str,
    pub kick: [f32; 6],
    pub snare: [f32; 6],
    pub hat: [f32; 6],
    pub perc: [f32; 6],
    pub k: &'static str,
    pub s: &'static str,
    pub o: &'static str,
    pub p: &'static str,
    /// Snare in other meters: 0 none, 1 on the weak groups, 2 only on the second group.
    pub rule: u8,
    /// How readily extra hits appear as SURPRISE rises.
    pub ghost: f32,
}

pub const KITS: [Kit; 12] = [
    Kit { name: "ROCK", kick: [1.0, 0.35, 0.5, 0.15, 0.03, 0.0], snare: [0.0, 0.0, 0.0, 0.0, 0.05, 0.0], hat: [0.95, 0.9, 0.9, 0.85, 0.12, 0.0], perc: [0.0; 6], k: "x.....x.x.x.....", s: "....x.......x...", o: "", p: "", rule: 1, ghost: 0.5 },
    Kit { name: "HOUSE", kick: [1.0, 1.0, 1.0, 0.03, 0.0, 0.0], snare: [0.0; 6], hat: [0.15, 0.15, 0.15, 0.98, 0.3, 0.0], perc: [0.0, 0.0, 0.05, 0.2, 0.15, 0.0], k: "x...x...x...x...", s: "....x.......x...", o: "..x.......x.....", p: ".o..o..o....o...", rule: 1, ghost: 0.4 },
    Kit { name: "TECHNO", kick: [1.0, 1.0, 1.0, 0.02, 0.0, 0.0], snare: [0.0; 6], hat: [0.4, 0.4, 0.4, 0.9, 0.7, 0.1], perc: [0.0, 0.0, 0.1, 0.35, 0.3, 0.05], k: "x...x...x...x...", s: "....x.......x...", o: "..x...x...x...x.", p: ".x.....x..x....x", rule: 1, ghost: 0.7 },
    Kit { name: "DNB", kick: [1.0, 0.1, 0.1, 0.3, 0.15, 0.0], snare: [0.0, 0.0, 0.0, 0.0, 0.1, 0.0], hat: [0.9, 0.9, 0.9, 0.9, 0.4, 0.0], perc: [0.0; 6], k: "x.........x.....", s: "....x.......x...", o: "", p: "", rule: 1, ghost: 0.8 },
    Kit { name: "HIPHOP", kick: [1.0, 0.3, 0.4, 0.3, 0.15, 0.0], snare: [0.0, 0.0, 0.0, 0.0, 0.08, 0.0], hat: [0.9, 0.85, 0.9, 0.9, 0.3, 0.0], perc: [0.0, 0.0, 0.0, 0.1, 0.1, 0.0], k: "x.....x..xx.....", s: "....x.......x...", o: "", p: "", rule: 1, ghost: 0.6 },
    Kit { name: "TRAP", kick: [1.0, 0.1, 0.2, 0.25, 0.12, 0.0], snare: [0.0; 6], hat: [0.95, 0.95, 0.95, 0.95, 0.9, 0.5], perc: [0.0, 0.0, 0.0, 0.1, 0.2, 0.0], k: "x.........x.....", s: "........x.......", o: "..x.......x.....", p: ".......o.......o", rule: 2, ghost: 0.9 },
    Kit { name: "FUNK", kick: [1.0, 0.3, 0.35, 0.4, 0.3, 0.0], snare: [0.0, 0.0, 0.0, 0.0, 0.25, 0.0], hat: [0.95, 0.9, 0.9, 0.9, 0.6, 0.0], perc: [0.0, 0.0, 0.05, 0.1, 0.15, 0.0], k: "x..x..x...x.x...", s: "....x..o.o..x..o", o: "", p: "", rule: 1, ghost: 0.9 },
    Kit { name: "DUB", kick: [0.9, 0.15, 0.4, 0.05, 0.0, 0.0], snare: [0.0; 6], hat: [0.5, 0.4, 0.5, 0.9, 0.1, 0.0], perc: [0.0, 0.0, 0.0, 0.1, 0.1, 0.0], k: "........x.......", s: "........x.......", o: "", p: "", rule: 2, ghost: 0.3 },
    Kit { name: "SYNTH", kick: [1.0, 0.2, 0.3, 0.1, 0.0, 0.0], snare: [0.0; 6], hat: [0.95, 0.9, 0.9, 0.9, 0.1, 0.0], perc: [0.0; 6], k: "x.......x.x.....", s: "....x.......x...", o: "", p: "", rule: 1, ghost: 0.4 },
    Kit { name: "POP", kick: [1.0, 0.3, 0.5, 0.2, 0.05, 0.0], snare: [0.0; 6], hat: [0.95, 0.9, 0.9, 0.85, 0.1, 0.0], perc: [0.0, 0.0, 0.0, 0.05, 0.05, 0.0], k: "x.......x.x.....", s: "....x.......x...", o: "", p: "", rule: 1, ghost: 0.4 },
    Kit { name: "WALTZ", kick: [1.0, 0.25, 0.1, 0.0, 0.0, 0.0], snare: [0.0, 0.9, 0.0, 0.0, 0.0, 0.0], hat: [0.0, 0.2, 0.3, 0.8, 0.1, 0.0], perc: [0.0; 6], k: "", s: "", o: "", p: "", rule: 1, ghost: 0.3 },
    Kit { name: "AMBIENT", kick: [0.7, 0.1, 0.05, 0.0, 0.0, 0.0], snare: [0.0; 6], hat: [0.1, 0.1, 0.12, 0.25, 0.05, 0.0], perc: [0.0, 0.05, 0.1, 0.2, 0.1, 0.0], k: "", s: "", o: "", p: "", rule: 0, ghost: 0.3 },
];

/// General MIDI drum notes used: kick, rim, snare, clap, closed hat, open hat, low tom, mid tom.
pub const KICK: u8 = 36;
pub const RIM: u8 = 37;
pub const SNARE: u8 = 38;
pub const CLAP: u8 = 39;
pub const HAT: u8 = 42;
pub const OPEN: u8 = 46;
pub const TOM_LO: u8 = 45;
pub const TOM_MID: u8 = 50;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rng_is_deterministic_and_spread() {
        let mut a = Rng::new(7);
        let mut b = Rng::new(7);
        let xs: Vec<u64> = (0..50).map(|_| a.next()).collect();
        let ys: Vec<u64> = (0..50).map(|_| b.next()).collect();
        assert_eq!(xs, ys);
        let mut c = Rng::new(8);
        assert_ne!(xs[0], c.next());
        let mut r = Rng::new(1);
        let m: f32 = (0..20000).map(|_| r.f()).sum::<f32>() / 20000.0;
        assert!((m - 0.5).abs() < 0.02, "mean {m}");
        let mut hits = [0u32; 7];
        for _ in 0..7000 {
            hits[r.below(7) as usize] += 1;
        }
        assert!(hits.iter().all(|h| (800..1200).contains(h)), "{hits:?}");
    }

    #[test]
    fn euclid_has_k_hits_and_even_gaps() {
        for n in 1..=32u32 {
            for k in 0..=n {
                for rot in [0, 3] {
                    let e = euclid(k, n, rot);
                    assert_eq!(e.len(), n as usize);
                    assert_eq!(e.iter().filter(|x| **x).count(), k as usize, "E({k},{n})");
                    if k >= 2 {
                        let at: Vec<usize> = (0..e.len()).filter(|i| e[*i]).collect();
                        let mut gaps: Vec<usize> = at.windows(2).map(|w| w[1] - w[0]).collect();
                        gaps.push(e.len() - at[at.len() - 1] + at[0]);
                        let (lo, hi) = (gaps.iter().min().unwrap(), gaps.iter().max().unwrap());
                        assert!(hi - lo <= 1, "E({k},{n}) gaps {gaps:?}");
                    }
                }
            }
        }
        // the textbook tresillo: three over eight is x..x..x. up to a turn
        let e: Vec<u8> = euclid(3, 8, 0).iter().map(|b| *b as u8).collect();
        assert_eq!(e, vec![1, 0, 0, 1, 0, 0, 1, 0]);
    }

    #[test]
    fn rule_30_and_90_match_their_published_first_rows() {
        let mut init = vec![false; 15];
        init[7] = true;
        let s = |v: &Vec<bool>| v.iter().map(|b| if *b { '#' } else { '.' }).collect::<String>();
        let r30 = ca_rows(30, &init, 4);
        assert_eq!(s(&r30[1]), "......###......");
        assert_eq!(s(&r30[2]), ".....##..#.....");
        let r90 = ca_rows(90, &init, 3);
        assert_eq!(s(&r90[1]), "......#.#......");
        assert_eq!(s(&r90[2]), ".....#...#.....");
    }

    #[test]
    fn life_blinker_oscillates_and_block_is_still() {
        let (w, h) = (6, 6);
        let mut g = vec![false; w * h];
        for x in 1..4 {
            g[2 * w + x] = true;
        }
        let g1 = life_step(&g, w, h);
        assert!(g1[w + 2] && g1[2 * w + 2] && g1[3 * w + 2] && g1.iter().filter(|x| **x).count() == 3);
        assert_eq!(life_step(&g1, w, h), g);
        let mut b = vec![false; w * h];
        for (x, y) in [(1, 1), (2, 1), (1, 2), (2, 2)] {
            b[y * w + x] = true;
        }
        assert_eq!(life_step(&b, w, h), b);
    }

    #[test]
    fn lsystem_rewrites_and_caps() {
        assert_eq!(lsystem("A", &[('A', "AB"), ('B', "A")], 4, 1000), "ABAABABA");
        assert!(lsystem("A", &[('A', "AA")], 30, 100).len() <= 100);
    }

    #[test]
    fn markov_learns_its_text_and_never_sticks() {
        let mut m = Markov::new(7);
        m.train(&[0, 1, 2, 0, 1, 2, 0, 1, 2]);
        let mut rng = Rng::new(3);
        let bias = [1.0; 12];
        let mut hits = 0;
        for _ in 0..200 {
            if m.next(&mut rng, 0, 0.02, &bias) == 1 {
                hits += 1;
            }
        }
        assert!(hits > 170, "after 0 comes 1: {hits}");
        assert!(m.next(&mut rng, 5, 0.02, &bias) < 7, "a state never seen still has somewhere to go");
        let row = m.row(0, 0.02);
        assert!((row[..7].iter().sum::<f32>() - 1.0).abs() < 1e-4);
    }

    #[test]
    fn grid_lengths_cover_one_step_to_sixteen_bars_at_every_resolution_and_meter() {
        for meter in 0..METERS.len() {
            for res in 0..RES.len() {
                for len in 0..LEN_NAMES.len() {
                    let g = Grid::new(len, meter, res);
                    assert!(g.len >= g.step && g.step == RES[res].1);
                    if len == 0 {
                        assert_eq!(g.len, g.step);
                    }
                    if len == 10 {
                        assert_eq!(g.len, 16 * bar_ticks(meter));
                    }
                    assert!(g.len <= 16 * 672);
                    for t in [0, g.len / 2, g.len - 1] {
                        assert!(g.class_of(t) <= 5 && g.bar_of(t) < g.bars.max(1));
                    }
                }
            }
        }
        assert_eq!(bar_ticks(0), 384);
        assert_eq!(bar_ticks(9), 336);
        assert_eq!(groups(9), vec![0, 96, 192]);
    }

    #[test]
    fn ladder_snaps_and_steps_in_the_scale() {
        let l = Ladder::new(1, 0);
        assert!(l.contains(60) && !l.contains(61));
        assert_eq!(l.snap(61), 60);
        assert_eq!(l.step(60, 1), 62);
        assert_eq!(l.step(60, -1), 59);
        assert_eq!(l.step(60, 7), 72);
        let p = Ladder::new(7, 9);
        assert_eq!(p.step(57, 1), 60);
        assert_eq!(p.per_octave(), 5);
    }

    #[test]
    fn chords_are_stacked_scale_thirds() {
        let cl = Ladder::new(chord_scale(1), 0);
        let c = Chord { t: 0, d: 384, deg: 0, seventh: false };
        assert_eq!(chord_tones(&cl, &c, 48)[..3], [48, 52, 55]);
        let g = Chord { t: 0, d: 384, deg: 4, seventh: true };
        assert_eq!(chord_tones(&cl, &g, 48), [43, 47, 50, 53]);
        assert_eq!(chord_scale(7), 2);
        let am = Ladder::new(chord_scale(7), 9);
        assert_eq!(chord_tones(&am, &Chord { t: 0, d: 1, deg: 0, seventh: false }, 57)[..3], [57, 60, 64]);
    }

    #[test]
    fn progressions_loop_and_generated_ones_start_on_the_tonic() {
        let mut r = Rng::new(5);
        let p = progression(1, 8, 384, &mut r, 0.0);
        assert_eq!(p.iter().map(|c| c.deg).collect::<Vec<_>>(), vec![0, 4, 5, 3, 0, 4, 5, 3]);
        assert_eq!(p[3].t, 3 * 384);
        for seed in 0..30 {
            let g = progression(0, 8, 384, &mut Rng::new(seed), 0.3);
            assert_eq!(g[0].deg, 0);
            assert!(g.iter().all(|c| c.deg < 7));
        }
    }
}
