use super::*;

#[derive(Clone, Copy, Default)]
pub(super) struct Modal {
    modes: [Resonator; MODES],
    amp: [f32; MODES],
    n: usize,
    pub(super) left: u32,
    len: u32,
    noise: f32,
    norm: f32,
}

impl Modal {
    pub(super) fn new(hit: Hit, ratios: [f32; MODES], rate: f32, rng: &mut Rng) -> Self {
        let mut md = Self::default();
        let m = hit.material;
        let size = hit.size;
        let f0 = hit.frequency * 2_f32.powf(-(size - 0.5) * 1.5);
        let k = 0.4 + 1.4 * (1.0 - m);
        let base = (0.06 + 3.2 * m.powf(1.5)) * (0.4 + 1.2 * size) * (1.0 - 0.92 * hit.damp);
        let pos = 0.13 + 0.12 * rng.uni() * (0.3 + hit.grit);
        for (i, ratio) in ratios.iter().copied().enumerate() {
            let jit = 1.0 + hit.grit * 0.035 * rng.bi() * (i as f32).min(3.0);
            let f = f0 * ratio * jit;
            if f >= rate * 0.45 {
                break;
            }
            let t60 = (base * (ratios[0] / ratio).powf(k)).max(0.01);
            md.modes[i].set(f, t60, rate);
            md.amp[i] =
                (0.35 + 0.65 * (PI * (i + 1) as f32 * pos).sin().abs()) / (1.0 + 0.3 * i as f32);
            md.n += 1;
        }
        md.n = md.n.max(1);
        md.norm = 0.75 / md.amp[..md.n].iter().sum::<f32>().max(1.0);
        let hard = (0.25 + 0.55 * m + 0.2 * hit.velocity).clamp(0.0, 1.0);
        md.len = ((0.0004 + 0.0056 * (1.0 - hard)) * rate).max(2.0) as u32;
        md.left = md.len;
        md.noise = 0.25 * hit.grit;
        md
    }

    pub(super) fn tick(&mut self, rng: &mut Rng, velocity: f32) -> f32 {
        let mut x = 0.0;
        if self.left > 0 {
            let k = (self.len - self.left) as f32 + 0.5;
            x = (PI * k / self.len as f32).sin() * PI / (2.0 * self.len as f32);
            x *= 1.0 + self.noise * rng.bi();
            self.left -= 1;
        }
        let mut s = 0.0;
        for i in 0..self.n {
            s += self.modes[i].tick(x * self.amp[i]);
        }
        s * velocity * self.norm
    }
}

#[derive(Clone, Copy)]
pub(super) struct Thump {
    phase: f32,
    f0: f32,
    depth: f32,
    pdec: f32,
    pe: f32,
    amp: f32,
    adec: f32,
    drive: f32,
    pub(super) click: u32,
    clickv: f32,
}

impl Thump {
    pub(super) fn new(hit: Hit, rate: f32) -> Self {
        Self {
            phase: 0.0,
            f0: hit.frequency,
            depth: 1.0 + 15.0 * hit.material,
            pdec: decay_gain(0.003 + 0.08 * (1.0 - hit.damp), rate),
            pe: 1.0,
            amp: 1.0,
            adec: decay_gain(0.08 + 1.4 * hit.size, rate),
            drive: 1.0 + 6.0 * hit.grit,
            click: (0.0015 * rate) as u32,
            clickv: 0.15 + 0.6 * hit.grit,
        }
    }

    pub(super) fn tick(&mut self, rng: &mut Rng, velocity: f32, rate: f32) -> f32 {
        let f = self.f0 * (1.0 + self.depth * self.pe);
        self.pe = fz(self.pe * self.pdec);
        self.phase = (self.phase + f / rate).fract();
        let mut s = sin_cyc(self.phase) * self.amp;
        self.amp = fz(self.amp * self.adec);
        if self.click > 0 {
            self.click -= 1;
            s += rng.bi() * self.clickv;
        }
        (s * self.drive).tanh() / self.drive.tanh() * velocity * 0.9
    }
}

