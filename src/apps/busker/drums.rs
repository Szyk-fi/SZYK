//! The drummer: eight grooves, each written out at three strengths (SOFT, MID, FULL), a fill into every part
//! change, played on the Analog Drums app's voices (`analog_drums::dsp::Voice` with `analog_drums::kits::recipe`:
//! the same synthesised kits, nothing sampled).
//!
//! A groove is one 4/4 bar of sixteenths per voice: `X` accent, `x` normal, `o` ghost, `.` rest. SHUFFLE swings
//! its eighths by two thirds (a triplet feel) on top of the Swing setting, which swings the sixteenths.

use crate::apps::analog_drums::dsp::{Rng, Voice};
use crate::apps::analog_drums::kits::{self, Kit};

pub const BD: usize = 0;
pub const SD: usize = 1;
pub const LT: usize = 2;
pub const MT: usize = 3;
pub const HT: usize = 4;
pub const RS: usize = 5;
pub const CP: usize = 6;
pub const CH: usize = 7;
pub const OH: usize = 8;
pub const CY: usize = 9;
pub const RD: usize = 10;
pub const MA: usize = 13;
pub const TB: usize = 15;

type Lane = (usize, &'static str);

pub struct Groove {
    pub name: &'static str,
    /// SOFT, MID, FULL.
    pub levels: [&'static [Lane]; 3],
    /// Eighth-note swing built into the style (0.5 = straight, 0.667 = triplet).
    pub eighth_swing: f32,
}

pub static GROOVES: [Groove; 8] = [
    Groove {
        name: "FOLK",
        levels: [
            &[(BD, "x.......x......."), (RS, "....o.......o..."), (MA, "o.o.o.o.o.o.o.o.")],
            &[(BD, "x.......x.x....."), (SD, "....x.......x..."), (CH, "x.x.x.x.x.x.x.x.")],
            &[(BD, "x.....x.x.x....."), (SD, "....X.......X..."), (CH, "x...x...x...x..."), (OH, "..x...x...x...x."), (TB, "o.x.o.x.o.x.o.x.")],
        ],
        eighth_swing: 0.5,
    },
    Groove {
        name: "ROCK",
        levels: [
            &[(BD, "x.......x......."), (SD, "....o.......o..."), (CH, "x.x.x.x.x.x.x.x.")],
            &[(BD, "x......xx.x....."), (SD, "....X.......X..."), (CH, "x.x.x.x.x.x.x.x.")],
            &[(BD, "x.x....xx.x..x.."), (SD, "....X.......X..o"), (OH, "x.x.x.x.x.x.x.x.")],
        ],
        eighth_swing: 0.5,
    },
    Groove {
        name: "SHUFFLE",
        levels: [
            &[(BD, "x.......x......."), (CH, "x.x.x.x.x.x.x.x.")],
            &[(BD, "x.....x.x......."), (SD, "....X.......X..."), (CH, "x.x.x.x.x.x.x.x.")],
            &[(BD, "x.....x.x.....x."), (SD, "....X.......X.o."), (RD, "X.x.X.x.X.x.X.x."), (CH, "....x.......x...")],
        ],
        eighth_swing: 0.667,
    },
    Groove {
        name: "BOSSA",
        levels: [
            &[(BD, "x..xx..xx..xx..x"), (RS, "x..x..x...x..x..")],
            &[(BD, "x..xx..xx..xx..x"), (RS, "x..x..x...x..x.."), (CH, "x.x.x.x.x.x.x.x.")],
            &[(BD, "x..xx..xx..xx..x"), (RS, "x..x..x...x..x.."), (CH, "xxxxxxxxxxxxxxxx"), (MA, "o.o.o.o.o.o.o.o.")],
        ],
        eighth_swing: 0.5,
    },
    Groove {
        name: "REGGAE",
        levels: [
            &[(BD, "........x......."), (RS, "........x.......")],
            &[(BD, "........x......."), (RS, "........x......."), (CH, "..x...x...x...x.")],
            &[(BD, "x.......x......."), (SD, "........X......."), (CH, "x.x.x.x.x.x.x.x."), (OH, "......x.......x.")],
        ],
        eighth_swing: 0.5,
    },
    Groove {
        name: "TRAIN",
        levels: [
            &[(BD, "x.......x......."), (SD, "o.o.o.o.o.o.o.o.")],
            &[(BD, "x.......x......."), (SD, "o.o.X.o.o.o.X.o.")],
            &[(BD, "x...x...x...x..."), (SD, "ooooXoooooooXooo"), (CH, "x.x.x.x.x.x.x.x.")],
        ],
        eighth_swing: 0.5,
    },
    Groove {
        name: "BALLAD",
        levels: [
            &[(BD, "x.........x....."), (RS, "....o.......o..."), (CH, "x...x...x...x...")],
            &[(BD, "x.........x....."), (SD, "....x.......x..."), (CH, "x.x.x.x.x.x.x.x.")],
            &[(BD, "x.....x...x....."), (SD, "....X.......X..."), (RD, "x.x.x.x.x.x.x.x.")],
        ],
        eighth_swing: 0.5,
    },
    Groove {
        name: "FUNK",
        levels: [
            &[(BD, "x..x......x....."), (SD, "....x.......x..."), (CH, "x.x.x.x.x.x.x.x.")],
            &[(BD, "x..x..x...x..x.."), (SD, "....X..o.o..X..o"), (CH, "xoxoxoxoxoxoxoxo")],
            &[(BD, "x..x..x...xx.x.."), (SD, "....X..o.o..X.oo"), (CH, "xoxoxoxoxoxoxo.."), (OH, "..............x.")],
        ],
        eighth_swing: 0.5,
    },
];

/// Velocity of a pattern character (0: rest).
pub fn vel_of(c: u8) -> f32 {
    match c {
        b'X' => 1.0,
        b'x' => 0.75,
        b'o' => 0.4,
        _ => 0.0,
    }
}

/// The hits of a fill at sixteenth `step` (0..15) of the bar it plays in, as (voice, velocity): sixteenths around
/// the toms from high to low and onto the snare, rising toward the bar line.
pub fn fill_hits(step: usize, from: usize, out: &mut [(usize, f32); 3]) -> usize {
    if step < from {
        return 0;
    }
    let span = (16 - from).max(1) as f32;
    let k = (step - from) as f32 / span;
    let v = 0.55 + 0.45 * k;
    let voice = match ((k * 4.0) as usize).min(3) {
        0 => SD,
        1 => HT,
        2 => MT,
        _ => LT,
    };
    out[0] = (voice, v);
    let mut n = 1;
    if step % 4 == 0 {
        out[n] = (BD, 0.7);
        n += 1;
    }
    n
}

/// Sixteen voices of one kit and the noise they share. Audio thread; plain data.
pub struct Drummer {
    pub voices: [Voice; 16],
    noise: Rng,
    pub kit: Kit,
}

impl Drummer {
    pub fn new() -> Drummer {
        Drummer { voices: std::array::from_fn(|i| Voice::new(0x9E37 + i as u32 * 7919)), noise: Rng::new(0xB05C), kit: Kit::Rhythm8k }
    }

    pub fn hit(&mut self, v: usize, vel: f32, sr: f32) {
        if v >= 16 || vel <= 0.0 {
            return;
        }
        if let Some(c) = kits::chokes(v) {
            self.voices[c].choke(sr);
        }
        let acc = ((vel - 0.8) * 4.0).clamp(0.0, 1.0);
        let rec = kits::recipe(self.kit, v, [0.5, if v == OH { 0.35 } else { 0.5 }, 0.5, 0.5], acc);
        // a fixed, small drift: the analog kits wander a few cents from hit to hit
        self.voices[v].trigger(&rec, vel.min(1.0), 3.0, sr);
    }

    pub fn silence(&mut self) {
        for (i, v) in self.voices.iter_mut().enumerate() {
            *v = Voice::new(0x9E37 + i as u32 * 7919);
        }
    }

    #[inline]
    pub fn tick(&mut self, sr: f32) -> f32 {
        let mut s = 0.0;
        for v in self.voices.iter_mut() {
            if v.active {
                s += v.tick(sr, &mut self.noise);
            }
        }
        s
    }
}
