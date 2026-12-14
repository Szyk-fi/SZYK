//! Remaining Foundry sources, ported from the legacy sources.rs.
use super::{decay_gain, fz, sin_cyc, Hit, Resonator, Rng, Source, PI};
mod prepare;
mod tick;

const BUF: usize = 8192;
const BUF2: usize = 4096;

#[derive(Clone, Copy, Default, Debug)]
struct Svf {
    ic1: f32,
    ic2: f32,
    a1: f32,
    a2: f32,
    a3: f32,
    k: f32,
}

impl Svf {
    pub fn set(&mut self, fc: f32, q: f32, sr: f32) {
        let g = (PI * (fc / sr).clamp(1e-5, 0.49)).tan();
        self.k = 1.0 / q.max(0.05);
        self.a1 = 1.0 / (1.0 + g * (g + self.k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
    }
    /// (low, band, high)
    #[inline]
    pub fn tick(&mut self, v0: f32) -> (f32, f32, f32) {
        let v3 = v0 - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = fz(2.0 * v1 - self.ic1);
        self.ic2 = fz(2.0 * v2 - self.ic2);
        (v2, v1, v0 - self.k * v1 - v2)
    }
}

/// First-order allpass `(a + z^-1) / (1 + a z^-1)`.
#[derive(Clone, Copy, Default, Debug)]
struct Ap1 {
    pub a: f32,
    z: f32,
}

impl Ap1 {
    #[inline]
    pub fn tick(&mut self, x: f32) -> f32 {
        let y = self.a * x + self.z;
        self.z = fz(x - self.a * y);
        y
    }
}

/// Reads a circular buffer `d` samples behind `w` (fractional, linear).
#[inline]
fn tap(buf: &[f32], w: usize, d: f32) -> f32 {
    // every delay buffer here is a power of two long, so a mask wraps it (an integer divide per tap cost
    // a third of the whole engine with a lane of springs)
    let n = buf.len();
    debug_assert!(n.is_power_of_two());
    let mask = n - 1;
    let d = d.clamp(1.0, (n - 2) as f32);
    let i = d as usize;
    let f = d - i as f32;
    let a = buf[(w + n - i) & mask];
    let b = buf[(w + n - i - 1) & mask];
    a + (b - a) * f
}

// ------------------------------------------------------------------------------------------------ mode ratios

#[derive(Clone, Copy, Default)]
struct KString {
    len: f32,
    w: usize,
    g: f32,
    b: f32,
    prev: f32,
    kind: u8,
    amount: f32,
    th: f32,
    ap: [Ap1; 2],
    rattle: f32,
    rbp: Svf,
}

#[derive(Clone, Copy, Default)]
struct Dust {
    t: u32,
    win: u32,
    period: f32,
    next: f32,
    fade: f32,
    chaos: f32,
    base: f32,
    q: f32,
    bp: Svf,
}

#[derive(Clone, Copy, Default)]
struct Metal {
    ph: [f32; 6],
    inc: [f32; 6],
    fb: [f32; 3],
    beta: f32,
    index: f32,
    idec: f32,
    amp: f32,
    adec: f32,
}

#[derive(Clone, Copy, Default)]
struct Friction {
    kind: u8,
    t: u32,
    dur: u32,
    att: f32,
    dec: f32,
    env: f32,
    f1: Svf,
    f2: Svf,
    // scrape and stick-slip
    rate: f32,
    acc: f32,
    sign: f32,
    w: usize,
    d: f32,
    fb: f32,
    body: [Resonator; 2],
    grit: f32,
    tone: Svf,
}

#[derive(Clone, Copy, Default)]
struct Spring {
    can: bool,
    w: usize,
    d1: f32,
    d2: f32,
    g: f32,
    lp: [f32; 2],
    lpc: f32,
    ap: [Ap1; 8],
    burst: u32,
    /// Samples until the first trip down the delay comes back: the voice must not count as silent before it.
    wait: u32,
    drive: f32,
    hp: f32,
}

#[derive(Clone, Copy, Default)]
struct Glitch {
    wave: u8,
    t: u32,
    slice: u32,
    reps: u32,
    ph: f32,
    inc: f32,
    hold: u32,
    held: f32,
    hcount: u32,
    q: f32,
    lvl: f32,
}


#[derive(Clone, Copy, Default)]
enum Kind {
    #[default]
    Off,
    Str(KString),
    Dust(Dust),
    Metal(Metal),
    Fric(Friction),
    Spring(Spring),
    Glitch(Glitch),
}

pub(super) struct Extra {
    eng: Kind,
    buf: Box<[f32]>,
    buf2: Box<[f32]>,
}

impl Default for Extra {
    fn default() -> Self {
        Self {
            eng: Kind::Off,
            buf: vec![0.0; BUF].into_boxed_slice(),
            buf2: vec![0.0; BUF2].into_boxed_slice(),
        }
    }
}

impl Extra {
    pub(super) fn quiet_for_good(&self) -> bool {
        match self.eng {
            Kind::Dust(d) => d.t >= d.win,
            Kind::Fric(f) => {
                if f.kind == 0 {
                    f.t as f32 * f.att >= 1.0
                } else {
                    f.t >= f.dur
                }
            }
            Kind::Glitch(g) => g.t >= g.slice * g.reps,
            Kind::Spring(sp) => sp.burst == 0 && sp.wait == 0,
            _ => true,
        }
    }
}
