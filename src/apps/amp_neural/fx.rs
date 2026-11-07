//! Post effects: a ping-pong delay and an 8-line feedback-delay-network reverb. All buffers are allocated for the
//! largest sample rate the device offers (96 kHz) when the processor is built; nothing allocates while running.

use super::dsp::{corner, OnePole};

/// The highest device rate the buffers are sized for.
pub const MAX_RATE: f32 = 96_000.0;
const DELAY_SECONDS: f32 = 1.25;

pub struct Delay {
    l: Vec<f32>,
    r: Vec<f32>,
    w: usize,
    mask: usize,
    t: f32,
    lp: [OnePole; 2],
    hp: [OnePole; 2],
}

impl Delay {
    pub fn new() -> Self {
        let size = ((MAX_RATE * DELAY_SECONDS) as usize + 4).next_power_of_two();
        Delay { l: vec![0.0; size], r: vec![0.0; size], w: 0, mask: size - 1, t: 0.25 * 48_000.0, lp: Default::default(), hp: Default::default() }
    }

    #[inline]
    fn tap(buf: &[f32], mask: usize, w: usize, t: f32) -> f32 {
        let pos = t.max(1.0);
        let i = pos as usize;
        let fr = pos - i as f32;
        let a = buf[w.wrapping_sub(i) & mask];
        let b = buf[w.wrapping_sub(i + 1) & mask];
        a + (b - a) * fr
    }

    /// `time` in samples (smoothed here), `fb` feedback 0..0.95, `tone` low-pass corner in Hz. Returns (left, right) wet.
    #[inline]
    pub fn run(&mut self, x: f32, time: f32, fb: f32, tone: f32, rate: f32) -> (f32, f32) {
        let limit = (self.mask as f32) - 8.0;
        self.t += (time.min(limit) - self.t) * 0.0008;
        let tl = Self::tap(&self.l, self.mask, self.w, self.t);
        let tr = Self::tap(&self.r, self.mask, self.w, self.t);
        let a = corner(tone, rate);
        let ah = corner(90.0, rate);
        let fl = self.hp[0].hp(self.lp[0].lp(tl, a), ah);
        let fr = self.hp[1].hp(self.lp[1].lp(tr, a), ah);
        self.l[self.w] = x + fb * fr;
        self.r[self.w] = fb * fl;
        self.w = (self.w + 1) & self.mask;
        (tl, tr)
    }

    pub fn clear(&mut self) {
        self.l.fill(0.0);
        self.r.fill(0.0);
    }
}

const BASE: [f32; 8] = [1109.0, 1373.0, 1637.0, 1949.0, 2287.0, 2663.0, 3109.0, 3517.0];
const DIFF: [f32; 2] = [142.0, 107.0];
const LINE_CAP: usize = 8192;

pub struct Reverb {
    lines: Vec<Vec<f32>>,
    w: [usize; 8],
    len: [f32; 8],
    damp: [OnePole; 8],
    gain: [f32; 8],
    ap: [Vec<f32>; 2],
    ap_w: [usize; 2],
    ap_len: [usize; 2],
    pre: Vec<f32>,
    pre_w: usize,
    lfo: [f32; 8],
    rate_scale: f32,
    rate: f32,
}

impl Reverb {
    pub fn new() -> Self {
        Reverb {
            lines: (0..8).map(|_| vec![0.0; LINE_CAP]).collect(),
            w: [0; 8],
            len: BASE,
            damp: Default::default(),
            gain: [0.8; 8],
            ap: [vec![0.0; 1024], vec![0.0; 1024]],
            ap_w: [0; 2],
            ap_len: [142, 107],
            pre: vec![0.0; (MAX_RATE * 0.12) as usize + 8],
            pre_w: 0,
            lfo: [0.0, 0.7, 1.4, 2.1, 2.8, 3.5, 4.2, 4.9],
            rate_scale: 1.0,
            rate: 48_000.0,
        }
    }

    /// Recompute the sample-rate dependent lengths and the per-line gain for a reverb time `t60` (seconds).
    pub fn tune(&mut self, rate: f32, t60: f32) {
        if (rate - self.rate).abs() > 1.0 {
            self.rate = rate;
            self.rate_scale = rate / 44_100.0;
            for i in 0..8 {
                self.len[i] = (BASE[i] * self.rate_scale).min((LINE_CAP - 40) as f32);
            }
            for i in 0..2 {
                self.ap_len[i] = ((DIFF[i] * self.rate_scale) as usize).min(1000);
            }
        }
        for i in 0..8 {
            self.gain[i] = 10f32.powf(-3.0 * self.len[i] / (rate * t60.max(0.1)));
        }
    }

    /// `pre` pre-delay in samples; `damp_hz` the corner of the high-frequency damping in the loop.
    #[inline]
    pub fn run(&mut self, x: f32, pre: usize, damp_hz: f32, phase: &mut f32) -> (f32, f32) {
        // pre-delay
        let pn = self.pre.len();
        self.pre[self.pre_w] = x;
        let pi = (self.pre_w + pn - pre.min(pn - 1)) % pn;
        self.pre_w = (self.pre_w + 1) % pn;
        let mut s = self.pre[pi];
        // input diffusion: two Schroeder all-passes
        for k in 0..2 {
            let n = self.ap_len[k].max(1);
            let d = self.ap[k][(self.ap_w[k] + 1024 - n) % 1024];
            let v = s + 0.6 * d;
            self.ap[k][self.ap_w[k]] = v;
            self.ap_w[k] = (self.ap_w[k] + 1) % 1024;
            s = d - 0.6 * v;
        }
        *phase += 1.0 / self.rate;
        let a = corner(damp_hz, self.rate);
        let mut v = [0.0f32; 8];
        for i in 0..8 {
            let m = 6.0 * (std::f32::consts::TAU * (0.31 + 0.07 * i as f32) * *phase + self.lfo[i]).sin();
            let pos = self.len[i] + m;
            let ip = pos as usize;
            let fr = pos - ip as f32;
            let line = &self.lines[i];
            let p = self.w[i];
            let x0 = line[(p + LINE_CAP - ip) % LINE_CAP];
            let x1 = line[(p + LINE_CAP - ip - 1) % LINE_CAP];
            let o = x0 + (x1 - x0) * fr;
            v[i] = self.damp[i].lp(o, a) * self.gain[i];
        }
        // Hadamard mixing (orthogonal, so the loop only loses energy through the gains)
        let mut h = v;
        let mut step = 1;
        while step < 8 {
            let mut i = 0;
            while i < 8 {
                for j in i..i + step {
                    let (p, q) = (h[j], h[j + step]);
                    h[j] = p + q;
                    h[j + step] = p - q;
                }
                i += step * 2;
            }
            step *= 2;
        }
        let norm = 1.0 / 8f32.sqrt();
        let (mut l, mut r) = (0.0, 0.0);
        for i in 0..8 {
            let sign = if i % 2 == 0 { 1.0 } else { -1.0 };
            self.lines[i][self.w[i]] = s * 0.35 * sign + h[i] * norm;
            self.w[i] = (self.w[i] + 1) % LINE_CAP;
            if i % 2 == 0 {
                l += v[i] * if i % 4 == 0 { 1.0 } else { -1.0 };
            } else {
                r += v[i] * if i % 4 == 1 { 1.0 } else { -1.0 };
            }
        }
        (l * 0.5, r * 0.5)
    }

    pub fn clear(&mut self) {
        for l in self.lines.iter_mut() {
            l.fill(0.0);
        }
        for a in self.ap.iter_mut() {
            a.fill(0.0);
        }
        self.pre.fill(0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_delay_echoes_at_the_set_time_and_each_echo_is_the_feedback_quieter() {
        let sr = 48_000.0;
        let mut d = Delay::new();
        let time = 0.1 * sr;
        let mut out = Vec::new();
        for n in 0..(sr as usize) {
            let (l, r) = d.run(if n == 0 { 1.0 } else { 0.0 }, time, 0.5, 20_000.0, sr);
            out.push((l, r));
        }
        // the delay time glides from its 0.25 s start to 0.1 s; judge the echoes after it settled
        let mut d = Delay::new();
        d.t = time;
        let mut out2 = Vec::new();
        for n in 0..(sr as usize) {
            out2.push(d.run(if n == 0 { 1.0 } else { 0.0 }, time, 0.5, 20_000.0, sr));
        }
        let peak = |a: usize, b: usize| (a..b).map(|i| out2[i].0.abs().max(out2[i].1.abs())).fold(0.0, f32::max);
        let e1 = peak((time as usize) - 40, (time as usize) + 40);
        let e2 = peak(2 * (time as usize) - 80, 2 * (time as usize) + 80);
        let e3 = peak(3 * (time as usize) - 120, 3 * (time as usize) + 120);
        assert!(e1 > 0.5, "first echo {e1}");
        assert!(e2 < e1 * 0.75 && e2 > e1 * 0.25, "second echo {e2} against {e1}");
        assert!(e3 < e2, "third {e3}");
        // ping-pong: the first echo is on the left, the second on the right
        assert!(out2[time as usize].0.abs() > out2[time as usize].1.abs() * 5.0);
        assert!(out.len() == out2.len());
    }

    #[test]
    fn the_reverb_rings_out_for_about_the_set_time_and_is_stereo() {
        let sr = 48_000.0;
        let mut rv = Reverb::new();
        rv.tune(sr, 2.0);
        let mut ph = 0.0;
        let mut e = Vec::new();
        let (mut sl, mut sr_) = (0.0f64, 0.0f64);
        for n in 0..(4.0 * sr) as usize {
            let (l, r) = rv.run(if n == 0 { 1.0 } else { 0.0 }, 0, 8000.0, &mut ph);
            e.push(l * l + r * r);
            sl += (l * l) as f64;
            sr_ += (r * r) as f64;
        }
        let window = |a: f32, b: f32| e[(a * sr) as usize..(b * sr) as usize].iter().sum::<f32>();
        let early = window(0.1, 0.3);
        let late = window(1.9, 2.1);
        let ratio_db = 10.0 * (late / early).log10();
        // 2 s of T60 is -60 dB per 2 s: the tail near 2 s sits some 50 to 90 dB under the early part
        assert!((-100.0..-35.0).contains(&ratio_db), "tail ratio {ratio_db} dB");
        assert!(window(3.5, 4.0) < window(1.0, 1.5) * 0.01);
        assert!((sl / sr_).log10().abs() < 0.5, "left/right energy balance {}", sl / sr_);
        assert!(e.iter().all(|v| v.is_finite()));
    }
}
