//! The two return effects every track can send to: a Freeverb-style reverb
//! (Jezar's 8 combs and 4 all-passes per side, the classic public-domain
//! design) and a tempo-synced ping-pong delay. Buffers are allocated once,
//! sized for 96 kHz, so `process` never allocates.

const COMBS: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const ALLPASS: [usize; 4] = [556, 441, 341, 225];
const SPREAD: usize = 23;
/// Buffers are made for this rate; at lower rates only the front is used.
const MAX_RATE: f32 = 96_000.0;

struct Comb {
    buf: Vec<f32>,
    len: usize,
    i: usize,
    store: f32,
}

impl Comb {
    fn new(tuning: usize) -> Self {
        let cap = (tuning as f32 * MAX_RATE / 44_100.0).ceil() as usize + 1;
        Comb { buf: vec![0.0; cap], len: tuning, i: 0, store: 0.0 }
    }
    fn set_rate(&mut self, tuning: usize, sr: f32) {
        self.len = ((tuning as f32 * sr / 44_100.0) as usize).clamp(8, self.buf.len());
        if self.i >= self.len {
            self.i = 0;
        }
    }
    #[inline]
    fn tick(&mut self, x: f32, feedback: f32, damp: f32) -> f32 {
        let out = self.buf[self.i];
        self.store = out * (1.0 - damp) + self.store * damp;
        self.buf[self.i] = x + self.store * feedback;
        self.i += 1;
        if self.i >= self.len {
            self.i = 0;
        }
        out
    }
}

struct Allpass {
    buf: Vec<f32>,
    len: usize,
    i: usize,
}

impl Allpass {
    fn new(tuning: usize) -> Self {
        let cap = (tuning as f32 * MAX_RATE / 44_100.0).ceil() as usize + 1;
        Allpass { buf: vec![0.0; cap], len: tuning, i: 0 }
    }
    fn set_rate(&mut self, tuning: usize, sr: f32) {
        self.len = ((tuning as f32 * sr / 44_100.0) as usize).clamp(8, self.buf.len());
        if self.i >= self.len {
            self.i = 0;
        }
    }
    #[inline]
    fn tick(&mut self, x: f32) -> f32 {
        let b = self.buf[self.i];
        let out = b - x;
        self.buf[self.i] = x + b * 0.5;
        self.i += 1;
        if self.i >= self.len {
            self.i = 0;
        }
        out
    }
}

pub struct Reverb {
    comb: [[Comb; 8]; 2],
    allpass: [[Allpass; 4]; 2],
    rate: f32,
}

impl Reverb {
    pub fn new() -> Self {
        Reverb {
            comb: std::array::from_fn(|side| std::array::from_fn(|i| Comb::new(COMBS[i] + side * SPREAD))),
            allpass: std::array::from_fn(|side| std::array::from_fn(|i| Allpass::new(ALLPASS[i] + side * SPREAD))),
            rate: 0.0,
        }
    }
    pub fn clear(&mut self) {
        for side in 0..2 {
            for c in &mut self.comb[side] {
                c.buf.fill(0.0);
                c.store = 0.0;
            }
            for a in &mut self.allpass[side] {
                a.buf.fill(0.0);
            }
        }
    }
    fn tune(&mut self, sr: f32) {
        if (self.rate - sr).abs() < 1.0 {
            return;
        }
        self.rate = sr;
        for side in 0..2 {
            for i in 0..8 {
                self.comb[side][i].set_rate(COMBS[i] + side * SPREAD, sr);
            }
            for i in 0..4 {
                self.allpass[side][i].set_rate(ALLPASS[i] + side * SPREAD, sr);
            }
        }
    }
    /// Mono in, stereo out (wet only). `size` 0..1 is the room.
    #[inline]
    pub fn tick(&mut self, x: f32, size: f32, sr: f32) -> (f32, f32) {
        self.tune(sr);
        let feedback = 0.7 + 0.28 * size.clamp(0.0, 1.0);
        let damp = 0.25;
        let input = x * 0.015;
        let mut out = [0.0f32; 2];
        for side in 0..2 {
            let mut acc = 0.0;
            for c in &mut self.comb[side] {
                acc += c.tick(input, feedback, damp);
            }
            for a in &mut self.allpass[side] {
                acc = a.tick(acc);
            }
            out[side] = acc;
        }
        (out[0] * 3.0, out[1] * 3.0)
    }
}

pub struct Delay {
    l: Vec<f32>,
    r: Vec<f32>,
    w: usize,
    lp: [f32; 2],
}

impl Delay {
    /// Longest delay in seconds.
    pub const MAX_SECS: f32 = 2.0;
    pub fn new() -> Self {
        let n = (MAX_RATE * Self::MAX_SECS) as usize + 2;
        Delay { l: vec![0.0; n], r: vec![0.0; n], w: 0, lp: [0.0; 2] }
    }
    pub fn clear(&mut self) {
        self.l.fill(0.0);
        self.r.fill(0.0);
        self.lp = [0.0; 2];
    }
    /// Mono in, ping-pong stereo out (wet only). `secs` is the delay time.
    #[inline]
    pub fn tick(&mut self, x: f32, secs: f32, feedback: f32, sr: f32) -> (f32, f32) {
        let n = self.l.len();
        let d = ((secs.clamp(0.01, Self::MAX_SECS) * sr) as usize).clamp(1, n - 1);
        let rp = (self.w + n - d) % n;
        let (dl, dr) = (self.l[rp], self.r[rp]);
        // The feedback is darkened a little each pass, like a tape echo.
        self.lp[0] += (dl - self.lp[0]) * 0.45;
        self.lp[1] += (dr - self.lp[1]) * 0.45;
        let fb = feedback.clamp(0.0, 0.95);
        self.l[self.w] = x + self.lp[1] * fb;
        self.r[self.w] = self.lp[0] * fb;
        self.w = (self.w + 1) % n;
        (dl, dr)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reverb_rings_after_an_impulse_and_dies_away() {
        let mut r = Reverb::new();
        let mut energy_early = 0.0f32;
        let mut energy_late = 0.0f32;
        for i in 0..96_000 {
            let (l, rr) = r.tick(if i == 0 { 1.0 } else { 0.0 }, 0.5, 48_000.0);
            if (2000..30_000).contains(&i) {
                energy_early += l * l + rr * rr;
            }
            if i >= 90_000 {
                energy_late += l * l + rr * rr;
            }
        }
        assert!(energy_early > 1e-6, "a tail follows the hit");
        assert!(energy_late < energy_early, "and it decays");
        r.clear();
        let (l, rr) = r.tick(0.0, 0.5, 48_000.0);
        assert_eq!((l, rr), (0.0, 0.0));
    }

    #[test]
    fn the_delay_repeats_at_the_set_time_and_ping_pongs() {
        let mut d = Delay::new();
        let sr = 48_000.0;
        let t = 0.1; // 4800 samples
        let mut first = None;
        let mut right_echo = 0.0f32;
        for i in 0..20_000usize {
            let (l, r) = d.tick(if i == 0 { 1.0 } else { 0.0 }, t, 0.5, sr);
            if l > 0.5 && first.is_none() {
                first = Some(i);
            }
            if i > 9000 && i < 10_500 {
                right_echo = right_echo.max(r.abs());
            }
        }
        assert_eq!(first, Some(4800));
        assert!(right_echo > 0.05, "the second repeat lands on the other side");
    }
}
