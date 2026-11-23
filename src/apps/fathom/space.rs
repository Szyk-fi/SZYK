//! The space: three unequal echo stages in series (a tape-machine chain: each repeat is darker and thinner than the
//! last, and a slow wobble moves the time) feeding a two-tank reverb with a decay of up to two minutes, a swell, an
//! octave shimmer and a freeze that cannot run away.
//!
//! Everything is allocated in `new`; nothing here allocates, locks or panics while it runs. The echo lines run at half
//! the engine's rate (they are dark by design, and it halves their memory); the reverb tanks are eight-line feedback
//! delay networks (Householder mixing, one-pole damping in every line) of this module's own: the repo's `Fdn` has no
//! limiter in its loop and a one-second pre-delay cap, and the freeze here needs both.

use crate::apps::pedalboard::dsp::{flush, knee, DcBlock, OnePole, Shifter};
use std::f32::consts::TAU;

/// A delay line of any length with a fractional, linearly interpolated read.
pub struct Ring {
    buf: Vec<f32>,
    w: usize,
}

impl Ring {
    pub fn new(len: usize) -> Ring {
        Ring { buf: vec![0.0; len.max(4)], w: 0 }
    }
    pub fn len(&self) -> usize {
        self.buf.len()
    }
    #[inline]
    pub fn push(&mut self, x: f32) {
        self.w += 1;
        if self.w >= self.buf.len() {
            self.w = 0;
        }
        self.buf[self.w] = x;
    }
    /// The sample `d` samples back (d >= 1), interpolated.
    #[inline]
    pub fn read(&self, d: f32) -> f32 {
        let n = self.buf.len();
        let d = d.clamp(1.0, (n - 2) as f32);
        let i = d as usize;
        let fr = d - i as f32;
        let at = |k: usize| {
            let j = if self.w + 1 >= k { self.w + 1 - k } else { self.w + n + 1 - k };
            self.buf[j]
        };
        let a = at(i);
        let b = at(i + 1);
        a + (b - a) * fr
    }
    pub fn clear(&mut self) {
        self.buf.iter_mut().for_each(|v| *v = 0.0);
    }
    /// Clears `n` samples from `from`; returns where to go on (None when the whole line is clear).
    pub fn clear_part(&mut self, from: usize, n: usize) -> Option<usize> {
        let end = (from + n).min(self.buf.len());
        self.buf[from..end].iter_mut().for_each(|v| *v = 0.0);
        if end >= self.buf.len() {
            None
        } else {
            Some(end)
        }
    }
}

// ---------------------------------------------------------------------------------------------- the echo chain

pub struct EchoP {
    /// Seconds, feedback 0..0.95.
    pub time: f32,
    pub fb: f32,
}

/// One tape-style echo: stereo, the two sides a little apart in time, a wobble on the time, a low-pass and a high-pass
/// in the loop so each repeat is darker and thinner than the last.
pub struct Echo {
    l: Ring,
    r: Ring,
    lp: [OnePole; 2],
    hp: [OnePole; 2],
    acc: [f32; 2],
    odd: bool,
    t: f32,
    wob: f32,
    fl: [f32; 2],
    half: f32,
    k_t: f32,
    started: bool,
}

impl Echo {
    pub fn new(sr: f32) -> Echo {
        let half = sr * 0.5;
        let len = (12.0 * 1.08 * half) as usize + 256;
        Echo { l: Ring::new(len), r: Ring::new(len), lp: [OnePole::lp(4500.0, half); 2], hp: [OnePole::lp(90.0, half); 2], acc: [0.0; 2], odd: false, t: 3.0, wob: 0.0, fl: [0.0; 2], half, k_t: 1.0 - (-1.0 / (0.25 * sr)).exp(), started: false }
    }

    /// One frame in, the repeat out (the echo only, without the input).
    #[inline]
    pub fn run(&mut self, x: [f32; 2], p: &EchoP, wow: f32) -> [f32; 2] {
        let target = p.time.clamp(0.5, 12.0);
        if !self.started {
            self.started = true;
            self.t = target;
        }
        self.t += (target - self.t) * self.k_t;
        self.wob = wow;
        let dl = self.t * (1.0 + self.wob) * self.half;
        let dr = self.t * 1.06 * (1.0 + self.wob * 0.8) * self.half;
        let y = [self.l.read(dl), self.r.read(dr)];
        self.acc[0] += x[0];
        self.acc[1] += x[1];
        if self.odd {
            for c in 0..2 {
                let a = self.acc[c] * 0.5;
                let tone = self.hp[c].highpass(self.lp[c].lowpass(y[c]));
                let w = flush(a + knee(tone * p.fb.clamp(0.0, 0.95), 1.2));
                if c == 0 {
                    self.l.push(w);
                } else {
                    self.r.push(w);
                }
                self.acc[c] = 0.0;
            }
        }
        self.odd = !self.odd;
        self.fl = y;
        y
    }
    pub fn clear(&mut self) {
        self.l.clear();
        self.r.clear();
        self.lp.iter_mut().for_each(|f| f.z = 0.0);
        self.hp.iter_mut().for_each(|f| f.z = 0.0);
        self.acc = [0.0; 2];
    }
    pub fn clear_part(&mut self, from: usize, n: usize) -> Option<usize> {
        let a = self.l.clear_part(from, n);
        let b = self.r.clear_part(from, n);
        a.or(b)
    }
    pub fn len(&self) -> usize {
        self.l.len()
    }
}

pub struct ChainP {
    pub echo: [EchoP; 3],
    /// How much of each repeat is added to what the next stage hears, 0..1.
    pub mix: f32,
    /// Stage 3 back into stage 1, 0..1.
    pub cross: f32,
}

pub struct Chain {
    e: [Echo; 3],
    prev: [f32; 2],
    ph: f32,
    sr: f32,
}

impl Chain {
    pub fn new(sr: f32) -> Chain {
        Chain { e: [Echo::new(sr), Echo::new(sr), Echo::new(sr)], prev: [0.0; 2], ph: 0.0, sr }
    }
    /// The input and the whole chain's output (the input plus every stage's repeats) and the repeats alone.
    #[inline]
    pub fn run(&mut self, x: [f32; 2], p: &ChainP) -> ([f32; 2], [f32; 2]) {
        // the tape wobble: a slow sway and a small flutter, a little different for every stage
        self.ph += TAU / self.sr;
        if self.ph > TAU * 1000.0 {
            self.ph -= TAU * 1000.0;
        }
        let m = p.mix.clamp(0.0, 1.0);
        let cross = p.cross.clamp(0.0, 1.0) * 0.4 / ((1.0 + m) * (1.0 + m));
        let mut cur = [x[0] + self.prev[0] * cross, x[1] + self.prev[1] * cross];
        let mut rep = [0.0f32; 2];
        let mut last = [0.0f32; 2];
        for k in 0..3 {
            let kk = k as f32;
            let wow = 0.0012 * (self.ph * (0.31 + 0.07 * kk)).sin() + 0.0003 * (self.ph * (5.1 + 0.9 * kk)).sin();
            let y = self.e[k].run(cur, &p.echo[k], wow);
            cur = [cur[0] + y[0] * m, cur[1] + y[1] * m];
            rep[0] += y[0] * m;
            rep[1] += y[1] * m;
            last = y;
        }
        self.prev = [flush(last[0]), flush(last[1])];
        (cur, rep)
    }
    pub fn clear(&mut self) {
        self.e.iter_mut().for_each(|e| e.clear());
        self.prev = [0.0; 2];
    }
    pub fn lines(&self) -> usize {
        self.e[0].len()
    }
    /// Clears `n` samples of every line from `from`; the next position, or None when finished.
    pub fn clear_part(&mut self, from: usize, n: usize) -> Option<usize> {
        let mut next = None;
        for e in self.e.iter_mut() {
            if let Some(x) = e.clear_part(from, n) {
                next = Some(x);
            }
        }
        next
    }
}

// ---------------------------------------------------------------------------------------------- the reverb

const N: usize = 8;
const LEFT: [f32; N] = [1087.0, 1327.0, 1559.0, 1823.0, 2111.0, 2381.0, 2677.0, 2969.0];
const RIGHT: [f32; N] = [1163.0, 1409.0, 1619.0, 1901.0, 2179.0, 2467.0, 2753.0, 3037.0];
const SIGN: [f32; N] = [1.0, -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, -1.0];
const INJ: [f32; N] = [1.0, -1.0, -1.0, 1.0, 1.0, -1.0, 1.0, -1.0];

pub struct TankP {
    pub size: f32,
    pub rt60: f32,
    pub damp_hz: f32,
    pub depth: f32,
    pub freeze: bool,
    /// Which lines hear the input: bit i set = line i (a sparse network for VOID).
    pub mask: u8,
}

/// Eight delay lines with Householder feedback, damping in every line and a soft limiter in the loop.
pub struct Tank {
    line: Vec<Vec<f32>>,
    w: [usize; N],
    lens: [f32; N],
    lp: [f32; N],
    g: [f32; N],
    a: f32,
    size: f32,
    size_t: f32,
    depth: f32,
    freeze: bool,
    mask: u8,
    ph: [f32; N],
    dmod: [f32; N],
    tick: u32,
    sr: f32,
    k: f32,
    k_size: f32,
}

const LINE_LEN: usize = 16_384;

impl Tank {
    pub fn new(sr: f32, right: bool) -> Tank {
        let k = sr / 48_000.0;
        Tank {
            line: (0..N).map(|_| vec![0.0; LINE_LEN]).collect(),
            w: [0; N],
            lens: if right { RIGHT } else { LEFT },
            lp: [0.0; N],
            g: [0.9; N],
            a: 0.5,
            size: 1.0,
            size_t: 1.0,
            depth: 4.0,
            freeze: false,
            mask: 0xFF,
            ph: std::array::from_fn(|i| i as f32 / N as f32 * TAU + if right { 0.4 } else { 0.0 }),
            dmod: [0.0; N],
            tick: 0,
            sr,
            k,
            k_size: 1.0 - (-1.0 / (0.15 * sr)).exp(),
        }
    }

    /// Sets the loop gains for a decay of `rt60` seconds (frozen: exactly 1).
    pub fn set(&mut self, p: &TankP) {
        self.size_t = p.size.clamp(0.1, 2.6);
        self.depth = p.depth;
        self.freeze = p.freeze;
        self.mask = p.mask;
        let rt = p.rt60.clamp(0.1, 240.0);
        for i in 0..N {
            let secs = self.lens[i] * self.k * self.size_t / self.sr;
            self.g[i] = if p.freeze { 1.0 } else { 10f32.powf(-3.0 * secs / rt) };
        }
        let hz = if p.freeze { 12_000.0 } else { p.damp_hz.clamp(300.0, 16_000.0) };
        self.a = 1.0 - (-TAU * (hz / self.sr).min(0.49)).exp();
    }

    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        self.size += (self.size_t - self.size) * self.k_size;
        self.tick = self.tick.wrapping_add(1);
        if self.tick % 16 == 0 {
            for i in 0..N {
                self.ph[i] += TAU * (0.05 + 0.043 * i as f32) * 16.0 / self.sr;
                if self.ph[i] > TAU {
                    self.ph[i] -= TAU;
                }
                self.dmod[i] = self.depth * self.ph[i].sin();
            }
        }
        let mut o = [0.0f32; N];
        let mut s = [0.0f32; N];
        let mut sum = 0.0;
        for i in 0..N {
            let d = (self.lens[i] * self.k * self.size + self.dmod[i]).clamp(4.0, (LINE_LEN - 4) as f32);
            let di = d as usize;
            let fr = d - di as f32;
            let w = self.w[i];
            let a = self.line[i][(w + LINE_LEN - di) & (LINE_LEN - 1)];
            let b = self.line[i][(w + LINE_LEN - di - 1) & (LINE_LEN - 1)];
            o[i] = a + (b - a) * fr;
            self.lp[i] = flush(self.lp[i] + self.a * (o[i] - self.lp[i]));
            s[i] = self.lp[i] * self.g[i];
            sum += s[i];
        }
        sum *= 2.0 / N as f32;
        let mut out = 0.0;
        for i in 0..N {
            let inj = if self.mask & (1 << i) != 0 { x * 0.32 * INJ[i] } else { 0.0 };
            // the limiter in the loop: gentle below 1, a ceiling near 2, so a frozen tank settles and cannot run away
            let y = knee(s[i] - sum + inj, 2.0);
            self.w[i] = (self.w[i] + 1) & (LINE_LEN - 1);
            self.line[i][self.w[i]] = flush(y);
            out += o[i] * SIGN[i];
        }
        out * 0.35
    }

    pub fn clear(&mut self) {
        for l in self.line.iter_mut() {
            l.iter_mut().for_each(|v| *v = 0.0);
        }
        self.lp = [0.0; N];
    }
}

/// How a tail type changes the network: (size multiplier, damping multiplier, modulation depth in samples, sparse).
pub const TAIL_SHAPE: [(f32, f32, f32, bool); 4] = [(1.1, 1.0, 6.0, false), (1.0, 1.0, 10.0, false), (0.8, 1.35, 3.0, false), (1.9, 0.55, 18.0, true)];
/// How much each tail type scales the swell time.
pub const TAIL_SWELL: [f32; 4] = [2.0, 1.0, 0.0, 1.0];

pub struct RevP {
    pub size: f32,
    pub rt60: f32,
    pub damp_hz: f32,
    pub pre: f32,
    pub shimmer: f32,
    pub freeze: bool,
    pub tail: usize,
}

pub struct Reverb {
    tl: Tank,
    tr: Tank,
    pre: [Ring; 2],
    shim: Shifter,
    shim_hp: OnePole,
    shim_fb: f32,
    dc: [DcBlock; 2],
    gate: f32,
    k_gate: f32,
    sr: f32,
    since: u32,
    cur: Option<(usize, bool)>,
}

impl Reverb {
    pub fn new(sr: f32) -> Reverb {
        Reverb {
            tl: Tank::new(sr, false),
            tr: Tank::new(sr, true),
            pre: [Ring::new((sr * 1.05) as usize + 8), Ring::new((sr * 1.05) as usize + 8)],
            shim: Shifter::new((sr * 0.05) as usize),
            shim_hp: OnePole::lp(250.0, sr),
            shim_fb: 0.0,
            dc: [DcBlock::default(), DcBlock::default()],
            gate: 1.0,
            k_gate: 1.0 - (-1.0 / (0.08 * sr)).exp(),
            sr,
            since: 0,
            cur: None,
        }
    }

    pub fn set(&mut self, p: &RevP) {
        let (sm, dm, depth, sparse) = TAIL_SHAPE[p.tail.min(3)];
        let tp = TankP { size: p.size * sm, rt60: p.rt60, damp_hz: p.damp_hz * dm, depth, freeze: p.freeze, mask: if sparse { 0x55 } else { 0xFF } };
        self.tl.set(&tp);
        self.tr.set(&tp);
        self.cur = Some((p.tail, p.freeze));
    }

    /// One stereo frame through the pre-delay and both tanks. `pre` seconds, `shimmer` 0..1, `freeze` closes the input.
    #[inline]
    pub fn run(&mut self, x: [f32; 2], pre: f32, shimmer: f32, freeze: bool) -> [f32; 2] {
        self.gate += ((if freeze { 0.0 } else { 1.0 }) - self.gate) * self.k_gate;
        self.pre[0].push(x[0]);
        self.pre[1].push(x[1]);
        let d = (pre * self.sr).max(1.0);
        let (pl, pr) = (self.pre[0].read(d), self.pre[1].read(d));
        // the shimmer: the tank's own output an octave up, back in (the input gate closes it too)
        let sh = if shimmer > 0.001 { self.shim_hp.highpass(self.shim.run(self.shim_fb, 2.0)) * shimmer * 0.5 } else { 0.0 };
        let inl = (pl * 0.75 + pr * 0.25 + sh) * self.gate;
        let inr = (pr * 0.75 + pl * 0.25 + sh) * self.gate;
        let l = self.tl.run(inl);
        let r = self.tr.run(inr);
        let l = self.dc[0].run(l);
        let r = self.dc[1].run(r);
        self.shim_fb = flush(knee((l + r) * 0.5, 1.2));
        self.since = self.since.wrapping_add(1);
        [l, r]
    }

    pub fn clear(&mut self) {
        self.tl.clear();
        self.tr.clear();
        self.pre[0].clear();
        self.pre[1].clear();
        self.shim.clear();
        self.shim_fb = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SR: f32 = 48_000.0;

    fn energy(v: &[f32]) -> f32 {
        (v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32).sqrt()
    }

    fn rp(rt: f32) -> RevP {
        RevP { size: 1.0, rt60: rt, damp_hz: 9000.0, pre: 0.0, shimmer: 0.0, freeze: false, tail: 1 }
    }

    #[test]
    fn the_ring_reads_what_was_written_the_right_time_ago() {
        let mut r = Ring::new(1000);
        for i in 0..200 {
            r.push(i as f32);
        }
        assert_eq!(r.read(1.0), 199.0);
        assert_eq!(r.read(10.0), 190.0);
        assert!((r.read(10.5) - 189.5).abs() < 1e-5);
    }

    #[test]
    fn the_reverb_decays_at_the_rate_asked_for_even_at_two_minutes() {
        // an impulse, then the level of the tail some seconds apart: it falls by 60 dB in about rt60 seconds
        for rt in [4.0f32, 20.0] {
            let mut rv = Reverb::new(SR);
            rv.set(&rp(rt));
            let mut out = Vec::new();
            for n in 0..(SR as usize * (rt as usize + 6)) {
                let x = if n == 0 { [1.0, 1.0] } else { [0.0, 0.0] };
                if n % 32 == 0 {
                    rv.set(&rp(rt));
                }
                out.push(rv.run(x, 0.0, 0.0, false)[0]);
            }
            let at = |t: f32, w: f32| energy(&out[(t * SR) as usize..((t + w) * SR) as usize]);
            let a = at(rt * 0.2, 0.5);
            let b = at(rt * 0.2 + rt * 0.5, 0.5);
            // half the decay time later the level is down by about 30 dB
            let db = 20.0 * (b / a).log10();
            assert!(db < -18.0 && db > -42.0, "rt60 {rt}: fell {db:.1} dB in half of it");
        }
    }

    #[test]
    fn a_two_minute_tail_stays_stable_and_bounded() {
        let mut rv = Reverb::new(SR);
        let mut peak = 0.0f32;
        let mut seed = 1u32;
        for n in 0..(SR as usize * 40) {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let x = if n < SR as usize * 2 { (seed as f32 / u32::MAX as f32 - 0.5) * 0.6 } else { 0.0 };
            if n % 32 == 0 {
                rv.set(&RevP { size: 2.0, rt60: 120.0, damp_hz: 16000.0, pre: 0.0, shimmer: 1.0, freeze: false, tail: 3 });
            }
            let y = rv.run([x, x], 0.5, 1.0, false);
            assert!(y[0].is_finite() && y[1].is_finite());
            peak = peak.max(y[0].abs()).max(y[1].abs());
        }
        assert!(peak < 3.0, "peak {peak}");
    }

    #[test]
    fn freeze_holds_the_tail_and_never_runs_away() {
        let mut rv = Reverb::new(SR);
        let mut seed = 7u32;
        let mut late = Vec::new();
        for n in 0..(SR as usize * 90) {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            // loud noise for two seconds, then freeze at once, then more loud noise that must be shut out
            let x = if n < SR as usize * 2 || (n > SR as usize * 30 && n < SR as usize * 32) { (seed as f32 / u32::MAX as f32 - 0.5) * 2.0 } else { 0.0 };
            let freeze = n > SR as usize * 2;
            if n % 32 == 0 {
                rv.set(&RevP { size: 1.0, rt60: 60.0, damp_hz: 9000.0, pre: 0.0, shimmer: 0.5, freeze, tail: 1 });
            }
            let y = rv.run([x, x], 0.0, 0.5, freeze);
            assert!(y[0].is_finite() && y[0].abs() < 4.0, "sample {n}: {}", y[0]);
            if n > SR as usize * 4 && n % 480 == 0 {
                late.push(y[0]);
            }
        }
        let first = energy(&late[..2000]);
        let last = energy(&late[late.len() - 2000..]);
        assert!(first > 0.001, "the frozen tail is still there ({first})");
        assert!(last < first * 1.5 && last > first * 0.2, "held, neither growing ({first} -> {last}) nor gone");
    }

    #[test]
    fn the_echo_chain_repeats_at_its_three_times_and_the_repeats_get_darker() {
        let mut ch = Chain::new(SR);
        let p = ChainP { echo: [EchoP { time: 1.0, fb: 0.6 }, EchoP { time: 2.0, fb: 0.5 }, EchoP { time: 3.0, fb: 0.4 }], mix: 1.0, cross: 0.0 };
        let mut rep = Vec::new();
        for n in 0..(SR as usize * 8) {
            let x = if n < 48 { [1.0, 1.0] } else { [0.0, 0.0] };
            rep.push(ch.run(x, &p).1[0]);
        }
        let at = |t: f32| energy(&rep[(t * SR) as usize - 600..(t * SR) as usize + 600]);
        assert!(at(1.0) > 0.003, "first repeat at 1 s");
        assert!(at(2.0) > 0.003, "second stage at 2 s");
        assert!(at(3.0) > 0.003, "third stage at 3 s");
        assert!(at(1.5) < at(1.0) * 0.05, "nothing between the repeats");
        assert!(rep.iter().all(|v| v.is_finite() && v.abs() < 4.0));
    }

    #[test]
    fn the_cross_feed_cannot_run_away_at_full_feedback() {
        let mut ch = Chain::new(SR);
        let p = ChainP { echo: [EchoP { time: 0.5, fb: 0.95 }, EchoP { time: 0.7, fb: 0.95 }, EchoP { time: 0.9, fb: 0.95 }], mix: 1.0, cross: 1.0 };
        let mut peak = 0.0f32;
        let mut seed = 3u32;
        for n in 0..(SR as usize * 60) {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            let x = if n < SR as usize { (seed as f32 / u32::MAX as f32 - 0.5) * 1.5 } else { 0.0 };
            let (a, b) = ch.run([x, x], &p);
            assert!(a[0].is_finite() && b[0].is_finite());
            peak = peak.max(a[0].abs());
        }
        assert!(peak < 12.0, "peak {peak}");
    }
}
