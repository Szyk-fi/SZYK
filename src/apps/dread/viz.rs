//! DREAD's visualiser: the only colour on screen. Five views of the real output (read from the engine's ring of the
//! last samples): a mirrored spectrum, a phosphor oscilloscope, a stereo phase scope, an audio-driven spiral and a
//! particle field. All of it is drawn in one neon hue family (deep crimson, hot rose, magenta, a pale core); the chrome
//! around it is black, white and grey only.
#![allow(dead_code)]

use super::dsp::*;
use super::engine::*;
use crate::apps::pedalboard::canvas::*;
use std::f32::consts::TAU;

pub const MODES: [&str; 5] = ["SPECTRUM", "SCOPE", "PHASE", "SPIRAL", "PARTICLES"];
pub const BANDS: usize = 64;
const FFT_N: usize = 2048;
const NP: usize = 320;

/// The neon ramp: 0 is the dark end of the hue family, 1 the saturated body, above 1 the pale hot core.
pub fn neon(t: f32) -> u32 {
    let t = t.clamp(0.0, 1.35);
    const STOPS: [(f32, u32); 5] = [(0.0, 0x000000), (0.18, 0x7A0A3A), (0.55, 0xFF2A6D), (0.95, 0xFF4DEB), (1.35, 0xFFD6F6)];
    for w in STOPS.windows(2) {
        if t <= w[1].0 {
            let k = (t - w[0].0) / (w[1].0 - w[0].0);
            return mix(w[0].1, w[1].1, k);
        }
    }
    STOPS[4].1
}

/// True when a colour belongs to the neon family (hue between rose-red and magenta, saturated): used by the tests
/// that check nothing else on screen carries colour.
pub fn is_neon_family(c: u32) -> bool {
    let (r, g, b) = ((c >> 16) & 255, (c >> 8) & 255, c & 255);
    r >= g && b >= g && r + b > 3 * g.max(1)
}

#[derive(Clone, Copy, Default)]
struct Particle {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    life: f32,
    heat: f32,
}

pub struct Viz {
    fft: Fft,
    re: Vec<f32>,
    im: Vec<f32>,
    db: Vec<f32>,
    mono: Vec<f32>,
    l: Vec<f32>,
    r: Vec<f32>,
    pub level: [f32; BANDS],
    pub peak: [f32; BANDS],
    prev: [f32; BANDS],
    pub energy: [f32; 3],
    pub flux: f32,
    pub rms: f32,
    trail: Vec<f32>,
    trail_dim: (i32, i32),
    parts: Vec<Particle>,
    spawn: u32,
    angle: f32,
    pub age: f32,
}

impl Viz {
    pub fn new() -> Viz {
        Viz {
            fft: Fft::new(FFT_N),
            re: vec![0.0; FFT_N],
            im: vec![0.0; FFT_N],
            db: vec![0.0; FFT_N / 2],
            mono: vec![0.0; FFT_N],
            l: vec![0.0; 1024],
            r: vec![0.0; 1024],
            level: [0.0; BANDS],
            peak: [0.0; BANDS],
            prev: [0.0; BANDS],
            energy: [0.0; 3],
            flux: 0.0,
            rms: 0.0,
            trail: vec![0.0; 800 * 480],
            trail_dim: (0, 0),
            parts: vec![Particle::default(); NP],
            spawn: 1,
            angle: 0.0,
            age: 0.0,
        }
    }

    /// Reads the engine's last samples and refreshes the spectrum, band energies and onset flux. Call once a frame.
    pub fn update(&mut self, sh: &Shared, dt: f32, sr: f32) {
        self.age += dt;
        sh.scope_mono(&mut self.mono);
        sh.scope_stereo(&mut self.l, &mut self.r);
        self.rms = (self.mono[FFT_N - 512..].iter().map(|x| x * x).sum::<f32>() / 512.0).sqrt();
        spectrum_db(&self.fft, &self.mono, &mut self.re, &mut self.im, &mut self.db);
        let bin_hz = sr / FFT_N as f32;
        let mut flux = 0.0;
        for b in 0..BANDS {
            let lo = 30.0 * (600.0f32).powf(b as f32 / BANDS as f32);
            let hi = 30.0 * (600.0f32).powf((b + 1) as f32 / BANDS as f32);
            let (i0, i1) = (((lo / bin_hz) as usize).max(1), ((hi / bin_hz).ceil() as usize).max(2).min(FFT_N / 2 - 1));
            let mut best = -120.0f32;
            for i in i0..=i1.max(i0) {
                best = best.max(self.db[i.min(FFT_N / 2 - 1)]);
            }
            // a gentle tilt so the highs are not always drowned by the lows, as on any analyser
            let tilt = (b as f32 / BANDS as f32) * 14.0;
            let v = ((best + tilt + 78.0) / 66.0).clamp(0.0, 1.0);
            let old = self.level[b];
            self.level[b] = if v > old { v } else { old * 0.86 + v * 0.14 };
            self.peak[b] = if self.level[b] > self.peak[b] { self.level[b] } else { (self.peak[b] - dt * 0.35).max(self.level[b]) };
            flux += (v - self.prev[b]).max(0.0);
            self.prev[b] = v;
        }
        self.flux = self.flux * 0.5 + flux * 0.5;
        let avg = |a: usize, b: usize| self.level[a..b].iter().sum::<f32>() / (b - a) as f32;
        self.energy = [avg(0, 20), avg(20, 44), avg(44, BANDS)];
    }

    fn clear_trail(&mut self, w: i32, h: i32) {
        if self.trail_dim != (w, h) {
            self.trail_dim = (w, h);
            self.trail[..(w * h) as usize].fill(0.0);
        }
    }

    #[inline]
    fn add(&mut self, x: i32, y: i32, a: f32) {
        let (w, h) = self.trail_dim;
        if x >= 0 && y >= 0 && x < w && y < h {
            let t = &mut self.trail[(y * w + x) as usize];
            *t = (*t + a).min(1.6);
        }
    }

    fn add_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, a: f32) {
        let n = ((x1 - x0).abs().max((y1 - y0).abs()).ceil() as i32).max(1);
        for i in 0..=n {
            let t = i as f32 / n as f32;
            self.add((x0 + (x1 - x0) * t).round() as i32, (y0 + (y1 - y0) * t).round() as i32, a);
        }
    }

    fn paint_trail(&self, c: &mut Canvas, x: i32, y: i32, w: i32, h: i32) {
        for yy in 0..h {
            for xx in 0..w {
                let v = self.trail[(yy * w + xx) as usize];
                if v > 0.02 {
                    let col = neon(v * 1.05);
                    c.put(x + xx, y + yy, col, (v * 1.4).min(1.0));
                }
            }
        }
    }

    /// Draws mode `mode` into the rectangle. `idle` is true when nothing is sounding (a quiet, dim baseline).
    pub fn draw(&mut self, c: &mut Canvas, x: i32, y: i32, w: i32, h: i32, mode: usize) {
        match mode {
            0 => self.draw_spectrum(c, x, y, w, h),
            1 => self.draw_scope(c, x, y, w, h),
            2 => self.draw_phase(c, x, y, w, h),
            3 => self.draw_spiral(c, x, y, w, h),
            _ => self.draw_particles(c, x, y, w, h),
        }
    }

    fn draw_spectrum(&self, c: &mut Canvas, x: i32, y: i32, w: i32, h: i32) {
        let cy = y + h / 2;
        // faint horizon and level lines in the deepest hue
        for k in 0..=4 {
            let yy = y + k * (h - 1) / 4;
            c.rect(x, yy, w, 1, neon(0.05));
        }
        c.rect(x, cy, w, 1, neon(0.2));
        let bw = (w as f32 / BANDS as f32).max(2.0);
        for b in 0..BANDS {
            let bx = x + (b as f32 * w as f32 / BANDS as f32) as i32;
            let wd = (bw as i32 - 1).max(1);
            let amp = (self.level[b] * (h as f32 * 0.5 - 2.0)) as i32;
            for dy in 0..=amp {
                let t = dy as f32 / (h as f32 * 0.5);
                let col = neon(0.2 + 0.9 * t.max(self.level[b] * 0.5));
                c.rect(bx, cy - dy, wd, 1, col);
                c.rect(bx, cy + dy, wd, 1, mix(col, 0x000000, 0.45));
            }
            let pk = (self.peak[b] * (h as f32 * 0.5 - 2.0)) as i32;
            c.rect(bx, cy - pk - 2, wd, 2, neon(1.3));
            c.rect(bx, cy + pk + 1, wd, 1, neon(0.45));
        }
    }

    fn draw_scope(&mut self, c: &mut Canvas, x: i32, y: i32, w: i32, h: i32) {
        self.clear_trail(w, h);
        for v in self.trail[..(w * h) as usize].iter_mut() {
            *v *= 0.80;
        }
        for k in 1..4 {
            c.rect(x, y + k * h / 4, w, 1, neon(0.04));
        }
        c.rect(x, y + h / 2, w, 1, neon(0.14));
        // find a rising zero crossing near the middle so a steady tone holds still
        let n = 512usize;
        let start = {
            let base = FFT_N - 1024;
            let mut s = base;
            for i in base..FFT_N - n {
                if self.mono[i] <= 0.0 && self.mono[i + 1] > 0.0 {
                    s = i;
                    break;
                }
            }
            s
        };
        let gain = (0.9 / self.mono.iter().fold(0.15f32, |m, v| m.max(v.abs()))).min(4.0);
        let mut prev: Option<(f32, f32)> = None;
        for i in 0..n {
            let px = i as f32 / (n - 1) as f32 * (w - 1) as f32;
            let py = (h as f32 * 0.5) - self.mono[start + i] * gain * (h as f32 * 0.45);
            if let Some((qx, qy)) = prev {
                self.add_line(qx, qy, px, py, 0.55);
            }
            prev = Some((px, py));
        }
        self.paint_trail(c, x, y, w, h);
    }

    fn draw_phase(&mut self, c: &mut Canvas, x: i32, y: i32, w: i32, h: i32) {
        self.clear_trail(w, h);
        for v in self.trail[..(w * h) as usize].iter_mut() {
            *v *= 0.86;
        }
        let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
        let r = (w.min(h) as f32) * 0.46;
        // the goniometer frame: a diamond and its axes
        for k in 0..4 {
            let a = k as f32 * TAU / 4.0;
            let (x0, y0) = (cx + a.cos() * r, cy + a.sin() * r);
            let (x1, y1) = (cx + (a + TAU / 4.0).cos() * r, cy + (a + TAU / 4.0).sin() * r);
            c.line(x as f32 + x0, y as f32 + y0, x as f32 + x1, y as f32 + y1, 1.0, neon(0.08));
        }
        c.rect(x, y + h / 2, w, 1, neon(0.05));
        c.rect(x + w / 2, y, 1, h, neon(0.05));
        let gain = (0.9 / self.l.iter().chain(self.r.iter()).fold(0.12f32, |m, v| m.max(v.abs()))).min(5.0);
        let mut prev: Option<(f32, f32)> = None;
        for i in 512..1024 {
            let (l, rr) = (self.l[i] * gain, self.r[i] * gain);
            // mid on the vertical, side on the horizontal: a mono signal is a vertical line
            let px = cx + (l - rr) * 0.7071 * r;
            let py = cy - (l + rr) * 0.7071 * r;
            if let Some((qx, qy)) = prev {
                self.add_line(qx, qy, px, py, 0.4);
            }
            prev = Some((px, py));
        }
        self.paint_trail(c, x, y, w, h);
    }

    fn draw_spiral(&mut self, c: &mut Canvas, x: i32, y: i32, w: i32, h: i32) {
        self.angle += (0.012 + self.rms * 0.35 + self.energy[0] * 0.03) % TAU;
        self.angle %= TAU;
        let (cx, cy) = (x as f32 + w as f32 * 0.5, y as f32 + h as f32 * 0.5);
        let rmax = (w.min(h) as f32) * 0.47;
        for k in 1..=4 {
            c.ring(cx, cy, rmax * k as f32 / 4.0, 1.0, neon(0.06));
        }
        let turns = 3.2;
        let n = 360;
        let mut prev: Option<(f32, f32, f32)> = None;
        for i in 0..=n {
            let t = i as f32 / n as f32;
            let band = ((t * (BANDS - 1) as f32) as usize).min(BANDS - 1);
            let lv = self.level[band];
            let r0 = rmax * (0.12 + 0.84 * t);
            let r = r0 + lv * rmax * 0.16 * (0.4 + t);
            let a = self.angle + t * TAU * turns;
            let (px, py) = (cx + a.cos() * r, cy + a.sin() * r);
            if let Some((qx, qy, ql)) = prev {
                c.line(qx, qy, px, py, 1.0 + lv * 2.2, neon(0.25 + (lv + ql) * 0.5));
            }
            prev = Some((px, py, lv));
        }
        // the peak caps ride the outer turn as sparks
        for b in (0..BANDS).step_by(2) {
            let t = b as f32 / (BANDS - 1) as f32;
            let a = self.angle + t * TAU * turns;
            let r = rmax * (0.12 + 0.84 * t) + self.peak[b] * rmax * 0.2 * (0.4 + t);
            c.circle(cx + a.cos() * r, cy + a.sin() * r, 1.4, neon(1.2));
        }
    }

    fn rnd(&mut self) -> f32 {
        self.spawn = hash32(self.spawn.wrapping_add(0x9E37));
        (self.spawn >> 8) as f32 / 16_777_216.0
    }

    fn draw_particles(&mut self, c: &mut Canvas, x: i32, y: i32, w: i32, h: i32) {
        let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
        let dt = 1.0 / 60.0;
        let burst = (self.flux * 6.0).min(1.0);
        let mut to_spawn = (burst * 18.0) as usize + usize::from(self.rms > 0.01);
        for i in 0..NP {
            if self.parts[i].life <= 0.0 && to_spawn > 0 {
                to_spawn -= 1;
                let (a, s, d) = (self.rnd() * TAU, self.rnd(), self.rnd());
                let sp = 25.0 + 160.0 * s * (0.3 + self.energy[0] * 1.6 + burst);
                self.parts[i] = Particle { x: cx + a.cos() * 6.0, y: cy + a.sin() * 6.0, vx: a.cos() * sp, vy: a.sin() * sp, life: 1.0 + d * 1.6, heat: 0.4 + self.energy[1] };
            }
        }
        let (sw, sh_) = (self.energy[1] * 3.0, self.energy[2]);
        for i in 0..NP {
            let p = &mut self.parts[i];
            if p.life <= 0.0 {
                continue;
            }
            // a swirl driven by the mids, a pull to the centre that the lows release, and drag
            let (dx, dy) = (p.x - cx, p.y - cy);
            let d = (dx * dx + dy * dy).sqrt().max(1.0);
            p.vx += (-dy / d * sw * 60.0 - dx / d * (14.0 - self.energy[0] * 30.0)) * dt;
            p.vy += (dx / d * sw * 60.0 - dy / d * (14.0 - self.energy[0] * 30.0)) * dt;
            p.vx *= 0.985;
            p.vy *= 0.985;
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.life -= dt * (0.5 + sh_ * 1.5);
            if p.x < 0.0 || p.y < 0.0 || p.x >= w as f32 || p.y >= h as f32 {
                p.life = 0.0;
            }
        }
        for p in self.parts.iter() {
            if p.life <= 0.0 {
                continue;
            }
            let sp = (p.vx * p.vx + p.vy * p.vy).sqrt();
            let t = (0.25 + sp / 160.0 + p.heat * 0.4).min(1.3) * p.life.min(1.0);
            let col = neon(t);
            let (px, py) = (x + p.x as i32, y + p.y as i32);
            let s = if sp > 90.0 { 2 } else { 1 };
            c.rect(px, py, s, s, col);
            if sp > 40.0 {
                c.line(px as f32, py as f32, px as f32 - p.vx * 0.04, py as f32 - p.vy * 0.04, 1.0, mix(col, 0x000000, 0.6));
            }
        }
        c.circle(x as f32 + cx, y as f32 + cy, 2.0 + self.rms * 14.0, neon(0.35 + self.rms * 3.0));
    }
}
