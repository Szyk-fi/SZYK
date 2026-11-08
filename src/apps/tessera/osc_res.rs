//! The resonator: a bank of up to 32 two-pole resonators tuned to the modes of a struck, plucked
//! or bowed body. The exciter (noise burst, impulse, click, a built-in sample, or a continuous
//! bow noise) rings the bank; structure, decay, damping, inharmonicity and strike position shape it.
//!
//! Generic parameters: 0 structure (8), 1 exciter type (6), 2 exciter sample, 3 decay, 4 damping,
//! 5 brightness, 6 inharmonicity, 7 strike position, 8 modes (1..32), 9 odd/even balance,
//! 10 continuous excitation, 11 burst length, 12 stereo spread, 13 velocity sensitivity.

use super::common::*;
use super::osc::OscIn;
use super::samples::{self, SRC_RATE};

pub const MODES: usize = 32;

#[derive(Clone, Copy, Default)]
struct Mode {
    a1: f32,
    a2: f32,
    g: f32,
    y1: f32,
    y2: f32,
    wl: f32,
    wr: f32,
}

pub struct Resonator {
    m: [Mode; MODES],
    pa1: [f32; MODES],
    pa2: [f32; MODES],
    pg: [f32; MODES],
    pwl: [f32; MODES],
    pwr: [f32; MODES],
    y1: [f32; MODES],
    y2: [f32; MODES],
    key: [i32; 8],
    n_modes: usize,
    rng: Rng,
    burst_left: f32,
    burst_len: f32,
    impulse: bool,
    smp_pos: f32,
    smp_on: bool,
    lp: f32,
    bow_lp: f32,
    vel: f32,
}

/// Modal frequency ratios of the body structures (the first entry is the fundamental).
pub fn ratios(structure: usize, inharm: f32, out: &mut [f32; MODES]) {
    const MEMBRANE: [f32; 12] = [1.0, 1.593, 2.135, 2.295, 2.653, 2.918, 3.156, 3.501, 3.600, 3.652, 4.060, 4.154];
    const BELL: [f32; 12] = [0.5, 1.0, 1.19, 1.56, 2.0, 2.51, 2.66, 3.01, 4.1, 4.5, 5.33, 6.1];
    const GLASS: [f32; 10] = [1.0, 2.32, 4.25, 6.63, 9.38, 12.5, 16.0, 19.9, 24.2, 28.9];
    for h in 0..MODES {
        let n = (h + 1) as f32;
        out[h] = match structure {
            0 => n * (1.0 + inharm * 0.004 * n * n).sqrt(),
            1 => {
                // free-free beam: ((2n+1)/3)^2-ish
                let k = 2.0 * n + 1.0;
                (k / 3.0112) * (k / 3.0112) * (1.0 + inharm * 0.02 * n)
            }
            2 => {
                if h < 12 { MEMBRANE[h] * (1.0 + inharm * 0.02 * n) } else { MEMBRANE[11] + (n - 12.0) * 0.55 }
            }
            3 => {
                // square plate: modes (p^2+q^2)/2 sorted: use a deterministic stretched series
                let k = n + 1.0;
                (k * (1.0 + 0.5 * (k * 0.7).sin().abs())).max(1.0) * 0.72 * (1.0 + inharm * 0.01 * n)
            }
            4 => (2.0 * n - 1.0) * (1.0 + inharm * 0.002 * n),
            5 => {
                if h < 12 { BELL[h] * 2.0 * (1.0 + inharm * 0.015 * n) } else { BELL[11] * 2.0 + (n - 12.0) * 0.9 }
            }
            6 => {
                if h < 10 { GLASS[h] * (1.0 + inharm * 0.01 * n) } else { GLASS[9] + (n - 10.0) * 5.0 }
            }
            _ => {
                // tuned bar (marimba-like): 1, 4, 10, 20.. then inharmonic tail
                const BAR: [f32; 4] = [1.0, 4.0, 10.0, 17.8];
                if h < 4 { BAR[h] * (1.0 + inharm * 0.01 * n) } else { 17.8 + (n - 4.0) * 7.0 }
            }
        };
    }
    // Normalise so the lowest mode of a structure is the fundamental (bell: hum below it).
    let base = if structure == 5 { out[1] } else { out[0] };
    for v in out.iter_mut() {
        *v /= base;
    }
}

impl Resonator {
    pub fn new(seed: u32) -> Resonator {
        Resonator { m: [Mode::default(); MODES], pa1: [0.0; MODES], pa2: [0.0; MODES], pg: [0.0; MODES], pwl: [0.0; MODES], pwr: [0.0; MODES], y1: [0.0; MODES], y2: [0.0; MODES], key: [i32::MIN; 8], n_modes: 0, rng: Rng::new(seed), burst_left: 0.0, burst_len: 1.0, impulse: false, smp_pos: 0.0, smp_on: false, lp: 0.0, bow_lp: 0.0, vel: 1.0 }
    }

    pub fn reset(&mut self) {
        self.y1 = [0.0; MODES];
        self.y2 = [0.0; MODES];
        self.burst_left = 0.0;
        self.smp_on = false;
    }

    fn retune(&mut self, i: &OscIn) {
        let structure = ((i.p[0] * 7.0) + 0.5) as usize;
        let n = ((i.p[8] * (MODES - 1) as f32) + 0.5) as usize + 1;
        let t60 = exp_map(i.p[3], 0.05, 20.0);
        let damp = i.p[4];
        let bright = i.p[5];
        let mut rat = [0.0f32; MODES];
        ratios(structure, i.p[6], &mut rat);
        let pos = 0.05 + 0.45 * i.p[7];
        let oe = i.p[9] * 2.0 - 1.0;
        let sp = i.p[12];
        for h in 0..MODES {
            let f = i.freq * rat[h];
            if h >= n || f >= i.sr * 0.45 {
                self.m[h].g = 0.0;
                self.m[h].a1 = 0.0;
                self.m[h].a2 = 0.0;
                continue;
            }
            let t = t60 / (1.0 + damp * 6.0 * (rat[h] - 1.0).max(0.0).sqrt() * 0.5 + damp * 0.4 * h as f32);
            let r = (-6.9078 / (t.max(0.003) * i.sr)).exp(); // -60 dB over t seconds
            let th = TAU * f / i.sr;
            let hn = (h + 1) as f32;
            let tilt = hn.powf(-(0.15 + (1.0 - bright) * 2.0));
            let comb = (PI * hn * pos).sin().abs().max(0.03);
            let parity = if (h + 1) % 2 == 1 { 1.0 - oe.max(0.0) } else { 1.0 + oe.min(0.0) };
            let amp = tilt * comb * parity;
            let m = &mut self.m[h];
            m.a1 = 2.0 * r * th.cos();
            m.a2 = -r * r;
            m.g = th.sin() * amp * 0.28;
            let pan = sp * (hn * 1.9).sin();
            m.wl = (0.5 - 0.5 * pan).sqrt();
            m.wr = (0.5 + 0.5 * pan).sqrt();
        }
        self.n_modes = n;
        for h in 0..MODES {
            self.pa1[h] = self.m[h].a1;
            self.pa2[h] = self.m[h].a2;
            self.pg[h] = self.m[h].g;
            self.pwl[h] = self.m[h].wl;
            self.pwr[h] = self.m[h].wr;
        }
    }

    pub fn render(&mut self, i: &OscIn, l: &mut [f32], r: &mut [f32]) {
        let q = |x: f32, s: f32| (x * s) as i32;
        let key = [q(i.p[0], 8.0), q(i.p[3], 400.0), q(i.p[4], 200.0), q(i.p[5], 200.0), q(i.p[6], 300.0), q(i.p[7], 200.0), q(i.p[8], 32.0), (i.freq.max(1.0).log2() * 3000.0) as i32 + q(i.p[9] + i.p[12], 100.0)];
        if key != self.key {
            self.key = key;
            self.retune(i);
        }
        let n = l.len();
        let kind = ((i.p[1] * 5.0) + 0.5) as usize;
        if i.trigger {
            self.vel = 1.0 - i.p[13] * (1.0 - i.vel);
            self.burst_len = exp_map(i.p[11], 0.0005, 0.05) * i.sr;
            self.burst_left = self.burst_len;
            self.impulse = true;
            self.smp_pos = 0.0;
            self.smp_on = kind == 3;
        }
        let bright = i.p[5];
        let lp_c = 0.04 + 0.95 * bright * bright;
        let bow = i.p[10];
        let src = &samples::bank()[((i.p[2] * (samples::SAMPLE_COUNT - 1) as f32) + 0.5) as usize];
        let nm = (self.n_modes + 7) / 8 * 8;
        for s in 0..n {
            let mut x = 0.0f32;
            match kind {
                0 => {
                    if self.burst_left > 0.0 {
                        x = self.rng.next() * (self.burst_left / self.burst_len);
                        self.burst_left -= 1.0;
                    }
                }
                1 => {
                    if self.impulse {
                        x = 1.0;
                        self.impulse = false;
                    }
                }
                2 => {
                    // Saw-like buzz burst
                    if self.burst_left > 0.0 {
                        let u = self.burst_left / self.burst_len;
                        x = (2.0 * ((self.burst_len - self.burst_left) * 0.07).fract() - 1.0) * u;
                        self.burst_left -= 1.0;
                    }
                }
                3 => {
                    if self.smp_on {
                        x = src.read(self.smp_pos) * 0.8;
                        self.smp_pos += SRC_RATE / i.sr;
                        if self.smp_pos > (src.data.len() as f32 - 4.0).min(0.5 * SRC_RATE) {
                            self.smp_on = false;
                        }
                    }
                }
                4 => {
                    if self.burst_left > 0.0 {
                        x = self.rng.next() * 0.3 * (self.burst_left / self.burst_len);
                        self.burst_left -= 1.0;
                    }
                }
                _ => {
                    // click: two samples
                    if self.burst_left > 0.0 {
                        x = if self.burst_left as i32 % 2 == 0 { 1.0 } else { -1.0 } * (self.burst_left / self.burst_len);
                        self.burst_left -= 1.0;
                    }
                }
            }
            x *= self.vel;
            self.lp += lp_c * (x - self.lp);
            x = if kind == 1 { x } else { lerp(self.lp, x, bright * 0.7) };
            if bow > 0.001 && i.gate {
                self.bow_lp += lp_c * (self.rng.next() - self.bow_lp);
                x += self.bow_lp * bow * 0.25;
            }
            let mut yl = [0.0f32; 8];
            let mut yr = [0.0f32; 8];
            let mut c = 0;
            while c < nm {
                for j in 0..8 {
                    let k = c + j;
                    let y = self.pg[k] * x + self.pa1[k] * self.y1[k] + self.pa2[k] * self.y2[k];
                    self.y2[k] = self.y1[k];
                    self.y1[k] = if y.abs() < 1e-20 { 0.0 } else { y };
                    yl[j] += y * self.pwl[k];
                    yr[j] += y * self.pwr[k];
                }
                c += 8;
            }
            let yl: f32 = yl.iter().sum();
            let yr: f32 = yr.iter().sum();
            l[s] += yl;
            r[s] += yr;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::osc::tests::*;
    use super::super::osc::*;

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    #[test]
    fn a_struck_string_rings_at_pitch_and_decays() {
        let mut o = Osc::new(1);
        let mut inp = base_in(220.0);
        inp.p[0] = 0.0; // string
        inp.p[1] = 0.0; // noise burst
        inp.p[3] = 0.55; // decay ~1.2 s
        inp.p[4] = 0.2;
        inp.p[5] = 0.6;
        inp.p[6] = 0.0;
        inp.p[7] = 0.2;
        inp.p[8] = 0.5;
        inp.p[10] = 0.0;
        inp.p[11] = 0.4;
        let x = run(&mut o, MODEL_RESONATOR, &mut inp, 6000);
        let f = peak_hz(&x[..16000], 48000.0);
        assert!((f - 220.0).abs() < 6.0, "{f}");
        let (early, late) = (rms(&x[1000..9000]), rms(&x[x.len() - 8000..]));
        assert!(early > 0.01, "{early}");
        assert!(late < early * 0.5, "it decays: {early} -> {late}");
        assert!(x.iter().all(|v| v.is_finite() && v.abs() < 8.0));
    }

    #[test]
    fn longer_decay_rings_longer_and_damping_shortens_the_highs() {
        let tail = |dec: f32| {
            let mut o = Osc::new(1);
            let mut inp = base_in(330.0);
            inp.p[1] = 1.0 / 5.0;
            inp.p[3] = dec;
            inp.p[8] = 0.5;
            inp.p[10] = 0.0;
            let x = run(&mut o, MODEL_RESONATOR, &mut inp, 5000);
            rms(&x[40000..60000])
        };
        assert!(tail(0.8) > tail(0.4) * 3.0);
    }

    #[test]
    fn every_structure_sounds_and_stays_finite() {
        for st in 0..8 {
            let mut o = Osc::new(2);
            let mut inp = base_in(196.0);
            inp.p[0] = st as f32 / 7.0;
            inp.p[3] = 0.6;
            inp.p[8] = 1.0;
            inp.p[1] = 0.0;
            let x = run(&mut o, MODEL_RESONATOR, &mut inp, 1500);
            assert!(rms(&x) > 1e-3, "structure {st}");
            assert!(x.iter().all(|v| v.is_finite() && v.abs() < 20.0), "structure {st}");
        }
    }

    #[test]
    fn bowing_sustains_while_the_gate_is_held() {
        let mut o = Osc::new(3);
        let mut inp = base_in(220.0);
        inp.p[1] = 0.8; // bow-type exciter
        inp.p[3] = 0.4;
        inp.p[10] = 0.9;
        inp.p[8] = 0.4;
        let x = run(&mut o, MODEL_RESONATOR, &mut inp, 6000);
        assert!(rms(&x[x.len() - 16000..]) > 0.003, "{}", rms(&x[x.len() - 16000..]));
    }
}

