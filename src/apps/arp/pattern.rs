//! Patterns: the factory set, and the saved form of a user's own (one JSON file each).
use super::engine::{Kind, Lanes, PStep, RStep, MAX_STEPS};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug)]
pub struct Named {
    pub name: String,
    pub lanes: Lanes,
    pub user: bool,
}

#[derive(Serialize, Deserialize)]
struct SavedStep {
    /// 0 on, 1 rest, 2 skip.
    k: u8,
    #[serde(default)]
    tie: bool,
    v: u8,
    g: u8,
    r: u8,
    p: u8,
}

#[derive(Serialize, Deserialize)]
struct SavedPitch {
    pick: u8,
    semi: i8,
}

#[derive(Serialize, Deserialize)]
pub struct Saved {
    pub name: String,
    rlen: u8,
    plen: u8,
    steps: Vec<SavedStep>,
    pitch: Vec<SavedPitch>,
}

impl Saved {
    pub fn of(name: &str, l: &Lanes) -> Saved {
        Saved {
            name: name.to_string(),
            rlen: l.rlen,
            plen: l.plen,
            steps: l.r.iter().map(|s| SavedStep { k: s.kind as u8, tie: s.tie, v: s.vel, g: s.gate, r: s.ratchet, p: s.prob }).collect(),
            pitch: l.p.iter().map(|s| SavedPitch { pick: s.pick, semi: s.semi }).collect(),
        }
    }

    pub fn lanes(&self) -> Lanes {
        let mut l = Lanes::init();
        l.rlen = self.rlen;
        l.plen = self.plen;
        for (d, s) in l.r.iter_mut().zip(&self.steps) {
            *d = RStep { kind: match s.k { 1 => Kind::Rest, 2 => Kind::Skip, _ => Kind::On }, tie: s.tie, vel: s.v, gate: s.g, ratchet: s.r, prob: s.p };
        }
        for (d, s) in l.p.iter_mut().zip(&self.pitch) {
            *d = PStep { pick: s.pick, semi: s.semi };
        }
        l.sanitize();
        l
    }
}

fn base(rlen: u8) -> Lanes {
    let mut l = Lanes::init();
    l.rlen = rlen;
    l
}

fn mask(l: &mut Lanes, pattern: &str) {
    let steps: Vec<char> = pattern.chars().filter(|c| !c.is_whitespace()).collect();
    l.rlen = steps.len().clamp(1, MAX_STEPS) as u8;
    for (i, c) in steps.iter().enumerate().take(MAX_STEPS) {
        l.r[i].kind = if *c == 'x' || *c == 'X' || *c == 't' { Kind::On } else if *c == 's' { Kind::Skip } else { Kind::Rest };
        l.r[i].tie = *c == 't';
        if *c == 'X' {
            l.r[i].vel = 124;
        }
    }
}

/// The patterns that ship with the app.
pub fn factory() -> Vec<Named> {
    let mut v: Vec<(&str, Lanes)> = Vec::new();
    v.push(("Straight", base(16)));
    let mut l = base(16);
    mask(&mut l, "..X. ..x. ..X. ..x.");
    v.push(("Offbeat", l));
    let mut l = base(16);
    mask(&mut l, "X.xx X.xx X.xx X.xx");
    v.push(("Gallop", l));
    let mut l = base(16);
    mask(&mut l, "Xxx. xx.x Xxx. x.xx");
    for i in [3usize, 9, 13] {
        l.r[i].ratchet = 2;
    }
    v.push(("Trance gate", l));
    let mut l = base(16);
    for (i, s) in l.r.iter_mut().enumerate().take(16) {
        s.prob = [100, 60, 80, 40][i % 4];
    }
    l.r[0].prob = 100;
    v.push(("Chance 4", l));
    let mut l = base(16);
    mask(&mut l, "Xxxx Xxxx Xxxx Xxxx");
    for (i, s) in l.r.iter_mut().enumerate().take(16) {
        s.gate = if i % 2 == 0 { 40 } else { 100 };
    }
    v.push(("Short long", l));
    let mut l = base(16);
    mask(&mut l, "tXtx tXtx tXtx tXt.");
    v.push(("Tie flow", l));
    let mut l = base(8);
    mask(&mut l, "Xxxx Xxrr");
    for i in 6..8 {
        l.r[i].kind = Kind::On;
        l.r[i].ratchet = 3;
    }
    l.r[3].ratchet = 2;
    v.push(("Ratchet fill", l));
    let mut l = base(16);
    l.plen = 5;
    for (i, s) in [0i8, 7, 12, 7, 0].iter().enumerate() {
        l.p[i].semi = *s;
    }
    v.push(("Poly 16 vs 5", l));
    let mut l = base(12);
    l.plen = 8;
    for (i, s) in [0i8, 0, 12, 0, 0, 12, 7, 0].iter().enumerate() {
        l.p[i].semi = *s;
    }
    v.push(("Poly 12 vs 8", l));
    let mut l = base(16);
    mask(&mut l, "XxsX xsxX sxXx sxxX");
    v.push(("Skip 7ths", l));
    let mut l = base(8);
    mask(&mut l, "Xxxx xxxx");
    l.plen = 4;
    for (i, (pick, semi)) in [(1u8, 0i8), (2, 0), (3, 0), (2, 12)].iter().enumerate() {
        l.p[i] = PStep { pick: *pick, semi: *semi };
    }
    v.push(("Chord picks", l));
    v.into_iter().map(|(n, mut lanes)| {
        lanes.sanitize();
        Named { name: n.to_string(), lanes, user: false }
    }).collect()
}
