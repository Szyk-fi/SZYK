//! Encore's shared effects: the echo and the reverb every lane can send to, and the limiter on the app's output.
//! Every buffer is made when the engine is built; nothing here allocates afterwards.
//!
//! * Echo: two delay lines that feed each other (left, right, left...), a low-pass and a high-pass in the loop so
//!   repeats get darker and thinner, the time in beats. A change of time is slewed, so it bends instead of clicking.
//! * Reverb: two all-pass diffusers into a four-line feedback delay network with a Hadamard mix (orthogonal, so the
//!   loop gain is exactly the feedback number) and a low-pass in each line. Line lengths are mutually prime numbers
//!   of samples around 30 to 44 ms times the size. It is a plain room, not a model of one.
//! * Limiter: the gain follows `ceiling / envelope`, where the envelope jumps to a peak at once and falls back over
//!   80 ms. Because the envelope is never under the sample it scales, the output cannot pass the ceiling. An instant
//!   attack distorts a hard peak a little; that is the price of having no look-ahead delay on a live instrument.

use std::f32::consts::TAU;

/// The longest sample rate the buffers are sized for.
const MAX_SR: f32 = 96_000.0;

pub struct Echo {
    buf: [Box<[f32]>; 2],
    w: usize,
    /// The delay now, in samples (slewed toward the target).
    d: f32,
    lp: [f32; 2],
    hp: [f32; 2],
    /// Coefficients for the rate in use (`prepare`).
    k: [f32; 3],
}

impl Echo {
    pub fn new() -> Echo {
        let n = (MAX_SR * 2.5) as usize;
        Echo { buf: [vec![0.0; n].into_boxed_slice(), vec![0.0; n].into_boxed_slice()], w: 0, d: 12_000.0, lp: [0.0; 2], hp: [0.0; 2], k: [0.0; 3] }
    }

    fn tap(&self, ch: usize, d: f32) -> f32 {
        let n = self.buf[ch].len();
        let pos = self.w as f32 + n as f32 - d;
        let i = pos.floor();
        let f = pos - i;
        let i = i as usize;
        self.buf[ch][i % n] * (1.0 - f) + self.buf[ch][(i + 1) % n] * f
    }

    /// Call once per block, before `run`.
    pub fn prepare(&mut self, sr: f32) {
        self.k = [1.0 - (-1.0 / (0.08 * sr)).exp(), 1.0 - (-TAU * 4200.0 / sr).exp(), 1.0 - (-TAU * 160.0 / sr).exp()];
    }

    /// One sample in, a stereo sample out. `delay` in samples, `fb` 0..0.9.
    #[inline]
    pub fn run(&mut self, x: f32, delay: f32, fb: f32) -> (f32, f32) {
        let n = self.buf[0].len();
        let target = delay.clamp(64.0, n as f32 - 8.0);
        self.d += (target - self.d) * self.k[0];
        let (l, r) = (self.tap(0, self.d), self.tap(1, self.d));
        let (a_lp, a_hp) = (self.k[1], self.k[2]);
        let mut back = [r * fb, l * fb];
        for c in 0..2 {
            self.lp[c] += a_lp * (back[c] - self.lp[c]);
            self.hp[c] += a_hp * (self.lp[c] - self.hp[c]);
            back[c] = self.lp[c] - self.hp[c];
        }
        self.buf[0][self.w] = x + back[0];
        self.buf[1][self.w] = back[1];
        self.w = (self.w + 1) % n;
        (l, r)
    }

    pub fn clear(&mut self) {
        for b in self.buf.iter_mut() {
            b.fill(0.0);
        }
        self.lp = [0.0; 2];
        self.hp = [0.0; 2];
    }
}

struct Line {
    buf: Box<[f32]>,
    w: usize,
}

impl Line {
    fn new(max: usize) -> Line {
        Line { buf: vec![0.0; max.max(8)].into_boxed_slice(), w: 0 }
    }
    #[inline]
    fn read(&self, d: usize) -> f32 {
        let n = self.buf.len();
        self.buf[(self.w + n - d.clamp(1, n - 1)) % n]
    }
    #[inline]
    fn write(&mut self, x: f32) {
        self.buf[self.w] = x;
        self.w = (self.w + 1) % self.buf.len();
    }
}

/// Line lengths at 48 kHz and size 1 (mutually prime).
const FDN: [f32; 4] = [1423.0, 1777.0, 1973.0, 2099.0];
const DIFF: [f32; 2] = [241.0, 557.0];

pub struct Reverb {
    lines: [Line; 4],
    diff: [Line; 2],
    damp: [f32; 4],
    /// Set by `prepare`: the feedback, the damping coefficient, the line and diffuser lengths in samples.
    g: f32,
    a_damp: f32,
    len: [usize; 4],
    dlen: [usize; 2],
}

impl Reverb {
    pub fn new() -> Reverb {
        let k = MAX_SR / 48_000.0 * 1.6;
        Reverb { lines: std::array::from_fn(|i| Line::new((FDN[i] * k) as usize + 8)), diff: std::array::from_fn(|i| Line::new((DIFF[i] * MAX_SR / 48_000.0) as usize + 8)), damp: [0.0; 4], g: 0.5, a_damp: 0.5, len: [64; 4], dlen: [32; 2] }
    }

    /// Call once per block, before `run`. `size` 0..1 sets both the room's length and how long it rings.
    pub fn prepare(&mut self, size: f32, sr: f32) {
        let size = size.clamp(0.0, 1.0);
        let scale = sr / 48_000.0;
        let stretch = 0.6 + size;
        // the feedback that gives a decay time of 0.4 s to 4.5 s for the mean line length
        let rt = 0.4 + 4.1 * size * size;
        let mean = 1818.0 * stretch / 48_000.0;
        self.g = 10f32.powf(-3.0 * mean / rt).min(0.985);
        self.a_damp = 1.0 - (-TAU * (2500.0 + 5000.0 * (1.0 - size)) / sr).exp();
        self.len = std::array::from_fn(|i| (FDN[i] * stretch * scale) as usize);
        self.dlen = std::array::from_fn(|i| (DIFF[i] * scale) as usize);
    }

    /// One sample in, a stereo sample out.
    #[inline]
    pub fn run(&mut self, x: f32) -> (f32, f32) {
        let mut v = x;
        for (i, d) in self.diff.iter_mut().enumerate() {
            let delayed = d.read(self.dlen[i]);
            let w = v + delayed * 0.6;
            d.write(w);
            v = delayed - w * 0.6;
        }
        let (g, a_damp) = (self.g, self.a_damp);
        let mut o = [0.0f32; 4];
        for i in 0..4 {
            let r = self.lines[i].read(self.len[i]);
            self.damp[i] += a_damp * (r - self.damp[i]);
            o[i] = self.damp[i];
        }
        // Hadamard, scaled to be orthogonal
        let (a, b, c, d) = (o[0] + o[1], o[0] - o[1], o[2] + o[3], o[2] - o[3]);
        let m = [(a + c) * 0.5, (b + d) * 0.5, (a - c) * 0.5, (b - d) * 0.5];
        for i in 0..4 {
            self.lines[i].write(v * 0.5 + m[i] * g);
        }
        (o[0] - o[2], o[1] - o[3])
    }

    pub fn clear(&mut self) {
        for l in self.lines.iter_mut().chain(self.diff.iter_mut()) {
            l.buf.fill(0.0);
        }
        self.damp = [0.0; 4];
    }
}

pub struct Limiter {
    env: f32,
    rel: f32,
}

impl Limiter {
    pub fn new() -> Limiter {
        Limiter { env: 0.0, rel: 0.999 }
    }
    /// Call once per block, before `run`.
    pub fn prepare(&mut self, sr: f32) {
        self.rel = (-1.0 / (0.08 * sr.max(1000.0))).exp();
    }
    /// Limits one stereo sample to `ceiling` (linear, 0..1). Returns the gain it used.
    #[inline]
    pub fn run(&mut self, l: &mut f32, r: &mut f32, ceiling: f32) -> f32 {
        if !l.is_finite() {
            *l = 0.0;
        }
        if !r.is_finite() {
            *r = 0.0;
        }
        let ceiling = ceiling.clamp(0.05, 1.0);
        let peak = l.abs().max(r.abs());
        self.env = peak.max(self.env * self.rel);
        let g = if self.env > ceiling { ceiling / self.env } else { 1.0 };
        *l = (*l * g).clamp(-ceiling, ceiling);
        *r = (*r * g).clamp(-ceiling, ceiling);
        g
    }
}

/// The count-in click: a short sine, higher on the first beat of the bar.
pub struct Click {
    t: f32,
    hz: f32,
    ph: f32,
}

impl Click {
    pub fn new() -> Click {
        Click { t: -1.0, hz: 1000.0, ph: 0.0 }
    }
    pub fn strike(&mut self, downbeat: bool) {
        self.t = 0.0;
        self.ph = 0.0;
        self.hz = if downbeat { 1760.0 } else { 880.0 };
    }
    #[inline]
    pub fn run(&mut self, sr: f32) -> f32 {
        if self.t < 0.0 {
            return 0.0;
        }
        self.ph = (self.ph + self.hz / sr) % 1.0;
        let s = (TAU * self.ph).sin() * (-self.t / 0.012).exp() * (self.t / 0.0005).min(1.0) * 0.25;
        self.t += 1.0 / sr;
        if self.t > 0.08 {
            self.t = -1.0;
        }
        s
    }
}

/// The FLUX pad's effect pairs: what X and Y move.
pub const FLUX_PAIRS: [(&str, &str, &str); 4] = [("FILTER", "CUTOFF", "RESONANCE"), ("ECHO", "TIME", "FEEDBACK"), ("CRUSH", "RATE", "DRIVE"), ("STUTTER", "LENGTH", "PITCH")];
/// The stutter's lengths in beats, from X = 0 to X = 1.
pub const STUTTER_BEATS: [f32; 4] = [1.0, 0.5, 0.25, 0.125];

/// One channel of the FLUX pad's effect (a lane has one, the band's output two). It is switched in and out with a
/// 5 ms crossfade, so touching and letting go never clicks.
///
/// * FILTER: the same two-pole low-pass as the lane's tone, with resonance (Q 0.7 to 10).
/// * ECHO: one delay line, 30 to 600 ms, feedback up to 0.92.
/// * CRUSH: sample-and-hold to a lower rate (down to 1/41 of the rate), then a `tanh` drive.
/// * STUTTER: the last beat, half, quarter or eighth of a beat before the touch, repeated; Y plays it back between
///   half and double speed (an octave down to an octave up). 3 ms fades at the ends of the repeated piece.
pub struct Flux {
    buf: Box<[f32]>,
    w: usize,
    echo: Box<[f32]>,
    ew: usize,
    ed: f32,
    svf: crate::apps::voice_kit::Tpt,
    coef: crate::apps::voice_kit::Coef,
    held: f32,
    count: f32,
    mix: f32,
    engaged: bool,
    start: usize,
    pos: f32,
    // set by `prepare`
    pair: usize,
    on: bool,
    k_mix: f32,
    k_slew: f32,
    p: [f32; 4],
    fade: f32,
    /// The echo line holds sound (it is emptied once the effect is fully out).
    dirty: bool,
}

impl Flux {
    pub fn new() -> Flux {
        Flux {
            buf: vec![0.0; (MAX_SR * 1.3) as usize].into_boxed_slice(),
            w: 0,
            echo: vec![0.0; (MAX_SR * 0.65) as usize].into_boxed_slice(),
            ew: 0,
            ed: 9600.0,
            svf: Default::default(),
            coef: Default::default(),
            held: 0.0,
            count: 0.0,
            mix: 0.0,
            engaged: false,
            start: 0,
            pos: 0.0,
            pair: 0,
            on: false,
            k_mix: 0.01,
            k_slew: 0.001,
            p: [0.0; 4],
            fade: 144.0,
            dirty: false,
        }
    }

    pub fn idle(&self) -> bool {
        !self.on && self.mix < 1e-4
    }

    /// Call once per block. `x`, `y` 0..1; `beat` = samples in a beat.
    pub fn prepare(&mut self, on: bool, pair: usize, x: f32, y: f32, sr: f32, beat: f32) {
        let (x, y) = (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0));
        self.on = on;
        self.k_mix = 1.0 - (-1.0 / (0.005 * sr)).exp();
        self.k_slew = 1.0 - (-1.0 / (0.06 * sr)).exp();
        self.fade = (0.003 * sr).max(8.0);
        if !on {
            if self.dirty && self.mix < 1e-4 {
                self.echo.fill(0.0);
                self.dirty = false;
            }
            return;
        }
        if pair != self.pair {
            self.pair = pair.min(3);
            self.engaged = false;
        }
        match self.pair {
            0 => self.coef = crate::apps::voice_kit::Coef::new((80.0 * 2f32.powf(x * 7.5)).min(sr * 0.45), 0.7 + y * 9.3, sr),
            1 => self.p = [((0.03 + x * 0.57) * sr).min(self.echo.len() as f32 - 8.0), y * 0.92, 0.0, 0.0],
            2 => self.p = [1.0 + x * x * 40.0, 1.0 + y * 15.0, 0.0, 0.0],
            _ => {
                let len = (beat * STUTTER_BEATS[((x * 4.0) as usize).min(3)]).clamp(self.fade * 4.0, self.buf.len() as f32 - 8.0);
                self.p = [len, 2f32.powf((y - 0.5) * 2.0), 0.0, 0.0];
            }
        }
    }

    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        let n = self.buf.len();
        if !self.engaged {
            self.buf[self.w] = x;
            self.w = (self.w + 1) % n;
        }
        if self.on && !self.engaged {
            self.engaged = true;
            self.start = self.w;
            self.pos = 0.0;
        }
        if !self.on && self.mix < 1e-4 {
            self.engaged = false;
            self.mix = 0.0;
            return x;
        }
        self.mix += (if self.on { 1.0 } else { 0.0 } - self.mix) * self.k_mix;
        let wet = match self.pair {
            0 => self.svf.run(x, &self.coef).0,
            1 => {
                let m = self.echo.len();
                self.ed += (self.p[0] - self.ed) * self.k_slew;
                let pos = self.ew as f32 + m as f32 - self.ed.max(8.0);
                let i = pos as usize;
                let f = pos - i as f32;
                let d = self.echo[i % m] * (1.0 - f) + self.echo[(i + 1) % m] * f;
                self.dirty = true;
                self.echo[self.ew] = x + d * self.p[1];
                self.ew = (self.ew + 1) % m;
                x + d
            }
            2 => {
                self.count += 1.0;
                if self.count >= self.p[0] {
                    self.count -= self.p[0];
                    self.held = x;
                }
                (self.held * self.p[1]).tanh() / self.p[1].sqrt()
            }
            _ => {
                let len = self.p[0];
                let at = self.start as f32 + n as f32 - len + self.pos;
                let i = at as usize;
                let f = at - i as f32;
                let s = self.buf[i % n] * (1.0 - f) + self.buf[(i + 1) % n] * f;
                let edge = (self.pos.min(len - self.pos) / self.fade).clamp(0.0, 1.0);
                self.pos += self.p[1];
                if self.pos >= len {
                    self.pos -= len;
                }
                s * edge
            }
        };
        if !wet.is_finite() {
            self.svf.clear();
            return x;
        }
        x + (wet - x) * self.mix
    }
}
