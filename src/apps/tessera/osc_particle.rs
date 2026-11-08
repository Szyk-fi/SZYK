//! The particle oscillator: plays the built-in samples (`samples.rs`) as a one-shot or looped
//! sampler, or scatters them as up to eight overlapping grains.
//!
//! Generic parameters: 0 source, 1 mode (one-shot, loop, granular), 2 start, 3 end, 4 grain size,
//! 5 density, 6 grain position, 7 position spread, 8 pitch spread, 9 reverse probability, 10 window,
//! 11 pan spread, 12 pitch tracking, 13 simultaneous grains (1..8).

use super::common::*;
use super::osc::OscIn;
use super::samples::{self, Sample, SRC_RATE};

#[derive(Clone, Copy, Default)]
struct Grain {
    active: bool,
    pos: f32,
    rate: f32,
    age: f32,
    len: f32,
    gl: f32,
    gr: f32,
}

pub struct Particle {
    pos: f32,
    playing: bool,
    grains: [Grain; 8],
    spawn: f32,
    rng: Rng,
    source: usize,
}

fn window(kind: usize, u: f32) -> f32 {
    match kind {
        0 => 0.5 - 0.5 * (TAU * u).cos(),
        1 => 1.0 - (2.0 * u - 1.0).abs(),
        2 => {
            // Tukey with a quarter-length fade each side
            let e = 0.25;
            if u < e { 0.5 - 0.5 * (PI * u / e).cos() } else if u > 1.0 - e { 0.5 - 0.5 * (PI * (1.0 - u) / e).cos() } else { 1.0 }
        }
        _ => (1.0 - u).powi(2) * (u * 24.0).min(1.0),
    }
}

impl Particle {
    pub fn new(seed: u32) -> Particle {
        Particle { pos: 0.0, playing: false, grains: [Grain::default(); 8], spawn: 0.0, rng: Rng::new(seed), source: 0 }
    }

    pub fn reset(&mut self) {
        self.playing = false;
        for g in self.grains.iter_mut() {
            g.active = false;
        }
    }

    pub fn render(&mut self, i: &OscIn, l: &mut [f32], r: &mut [f32]) {
        let bank = samples::bank();
        let src_i = ((i.p[0] * (bank.len() - 1) as f32) + 0.5) as usize;
        let smp: &Sample = &bank[src_i];
        let len = smp.data.len() as f32;
        let mode = ((i.p[1] * 2.0) + 0.5) as usize;
        let mut s0 = i.p[2] * len;
        let mut s1 = i.p[3] * len;
        if s1 < s0 + 64.0 {
            s1 = (s0 + 64.0).min(len - 4.0);
            s0 = (s1 - 64.0).max(0.0);
        }
        let root_hz = note_hz(smp.root);
        let ratio = (i.freq / root_hz).powf(i.p[12]) * (SRC_RATE / i.sr);
        let n = l.len();
        if i.trigger {
            self.source = src_i;
            self.pos = s0;
            self.playing = true;
            self.spawn = 0.0;
            if mode == 2 {
                for g in self.grains.iter_mut() {
                    g.active = false;
                }
            }
        }
        if mode < 2 {
            let default_region = i.p[2] < 0.002 && i.p[3] > 0.998;
            let (ls, le) = if default_region && smp.loop_start > 0 { (smp.loop_start as f32, smp.loop_end as f32) } else { (s0, s1) };
            for s in 0..n {
                if !self.playing {
                    break;
                }
                let y = smp.read(self.pos);
                l[s] += y;
                r[s] += y;
                self.pos += ratio;
                if mode == 1 {
                    if self.pos >= le {
                        self.pos = ls + (self.pos - le);
                    }
                } else if self.pos >= s1 {
                    self.playing = false;
                }
            }
            return;
        }
        // ---- granular
        let size = exp_map(i.p[4], 0.005, 0.5);
        let dens = exp_map(i.p[5], 1.0, 200.0);
        let maxg = ((i.p[13] * 7.0) + 0.5) as usize + 1;
        let wkind = ((i.p[10] * 3.0) + 0.5) as usize;
        let gain = 1.0 / (dens * size).max(1.0).sqrt();
        let interval = i.sr / dens;
        let region = s1 - s0;
        for s in 0..n {
            self.spawn -= 1.0;
            if self.spawn <= 0.0 {
                self.spawn += interval;
                let active = self.grains.iter().filter(|g| g.active).count();
                if active < maxg {
                    if let Some(slot) = self.grains.iter().position(|g| !g.active) {
                        let spread = i.p[7] * region * self.rng.next();
                        let ps = (s0 + i.p[6] * region + spread).clamp(s0, s1 - 2.0);
                        let semis = i.p[8] * 12.0 * self.rng.next();
                        let mut rate = ratio * st_ratio(semis);
                        if self.rng.uni() < i.p[9] {
                            rate = -rate;
                        }
                        let pan = i.p[11] * self.rng.next();
                        self.grains[slot] = Grain { active: true, pos: ps, rate, age: 0.0, len: (size * i.sr).max(32.0), gl: (0.5 - 0.5 * pan).sqrt(), gr: (0.5 + 0.5 * pan).sqrt() };
                    }
                }
            }
            let (mut yl, mut yr) = (0.0, 0.0);
            for g in self.grains.iter_mut().filter(|g| g.active) {
                let u = g.age / g.len;
                let y = smp.read(g.pos) * window(wkind, u) * gain;
                yl += y * g.gl;
                yr += y * g.gr;
                g.pos += g.rate;
                g.age += 1.0;
                if g.age >= g.len || g.pos < 0.0 || g.pos >= len - 3.0 {
                    g.active = false;
                }
            }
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
    fn the_sampler_tracks_pitch() {
        // Sample 10 is the pipe organ (root C3 = 48): played at 220 Hz its fundamental is 220.
        let mut o = Osc::new(1);
        let mut inp = base_in(220.0);
        inp.p[0] = 10.0 / 15.0;
        inp.p[1] = 0.5; // loop
        inp.p[2] = 0.0;
        inp.p[3] = 1.0;
        inp.p[12] = 1.0;
        let x = run(&mut o, MODEL_PARTICLE, &mut inp, 1200);
        let f = peak_hz(&x, 48000.0);
        assert!((f - 220.0).abs() < 4.0, "{f}");
        assert!(rms(&x[4000..]) > 0.05);
    }

    #[test]
    fn a_one_shot_ends_and_goes_silent() {
        let mut o = Osc::new(1);
        let mut inp = base_in(130.0);
        inp.p[0] = 7.0 / 15.0; // noise burst, 0.9 s
        inp.p[1] = 0.0;
        inp.p[2] = 0.0;
        inp.p[3] = 1.0;
        inp.p[12] = 0.0;
        let x = run(&mut o, MODEL_PARTICLE, &mut inp, 4000);
        assert!(rms(&x[..2000]) > 0.02);
        assert!(rms(&x[x.len() - 4000..]) < 1e-4);
    }

    #[test]
    fn granular_mode_is_sustained_and_denser_means_more_overlap() {
        let level = |dens: f32| {
            let mut o = Osc::new(5);
            let mut inp = base_in(220.0);
            inp.p[0] = 0.0;
            inp.p[1] = 1.0;
            inp.p[3] = 1.0;
            inp.p[4] = 0.5;
            inp.p[5] = dens;
            inp.p[13] = 1.0;
            let x = run(&mut o, MODEL_PARTICLE, &mut inp, 3000);
            rms(&x[8000..])
        };
        let (a, b) = (level(0.3), level(0.9));
        assert!(a > 0.01 && b > 0.01, "{a} {b}");
        assert!(b < a * 3.0, "gain compensation keeps density from running away: {a} {b}");
    }
}
