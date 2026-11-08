//! The built-in sample bank: sounds synthesised in code (no recording is shipped) that the Particle
//! oscillator plays, and the Resonator and Kernels use as exciters. Every sample is mono at 48 kHz
//! with a root note and a loop region whose end is cross-faded into its start.

use std::sync::OnceLock;

pub const SRC_RATE: f32 = 48_000.0;

pub struct Sample {
    pub name: &'static str,
    pub data: Vec<f32>,
    /// MIDI note the sample sounds at.
    pub root: f32,
    pub loop_start: usize,
    pub loop_end: usize,
}

struct Rng(u32);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / 8_388_608.0 - 1.0
    }
}

const TAU: f32 = std::f32::consts::TAU;

fn hz(note: f32) -> f32 {
    440.0 * 2.0f32.powf((note - 69.0) / 12.0)
}

/// A two-pole band-pass resonator (constant 0 dB peak gain).
struct Bp {
    a1: f32,
    a2: f32,
    g: f32,
    y1: f32,
    y2: f32,
}
impl Bp {
    fn new(f: f32, bw: f32) -> Bp {
        let r = (-std::f32::consts::PI * bw / SRC_RATE).exp();
        let a1 = -2.0 * r * (TAU * f / SRC_RATE).cos();
        Bp { a1, a2: r * r, g: 1.0 - r, y1: 0.0, y2: 0.0 }
    }
    fn run(&mut self, x: f32) -> f32 {
        let y = self.g * x - self.a1 * self.y1 - self.a2 * self.y2;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

struct Lp(f32, f32);
impl Lp {
    fn run(&mut self, x: f32, c: f32) -> f32 {
        self.1 += c * (x - self.1);
        self.1
    }
}

fn normalise(d: &mut [f32], peak: f32) {
    let p = d.iter().fold(0.0f32, |p, v| p.max(v.abs())).max(1e-9);
    for v in d.iter_mut() {
        *v *= peak / p;
    }
}

/// Make [start, end) loop seamlessly by cross-fading the tail into the audio before `start`.
fn loopify(d: &mut [f32], start: usize, end: usize, xf: usize) {
    let xf = xf.min(start);
    for i in 0..xf {
        let t = i as f32 / xf as f32;
        let a = d[end - xf + i];
        let b = d[start - xf + i];
        d[end - xf + i] = a * (1.0 - t) + b * t;
    }
}

fn fade_edges(d: &mut [f32], n: usize) {
    let len = d.len();
    for i in 0..n.min(len) {
        let g = i as f32 / n as f32;
        d[i] *= g;
        d[len - 1 - i] *= g;
    }
}

fn vowel(f0: f32, formants: &[(f32, f32)], len: usize, vib: f32, seed: u32) -> Vec<f32> {
    let mut rng = Rng(seed);
    let mut res: Vec<Bp> = formants.iter().map(|&(f, bw)| Bp::new(f, bw)).collect();
    let mut phase = 0.0f32;
    let mut out = vec![0.0; len];
    for (i, o) in out.iter_mut().enumerate() {
        let t = i as f32 / SRC_RATE;
        let f = f0 * (1.0 + vib * (TAU * 5.2 * t).sin());
        phase += f / SRC_RATE;
        if phase >= 1.0 {
            phase -= 1.0;
        }
        // Glottal-ish pulse: a ramp that falls fast, plus a little breath.
        let g = (1.0 - phase).powi(2) - 0.33 + 0.02 * rng.next();
        let mut y = 0.0;
        for (k, r) in res.iter_mut().enumerate() {
            y += r.run(g) * [1.0, 0.7, 0.45, 0.3][k.min(3)];
        }
        *o = y;
    }
    out
}

fn additive(partials: &[(f32, f32, f32)], f0: f32, len: usize) -> Vec<f32> {
    // (ratio, amplitude, decay seconds; 0 = sustained)
    let mut out = vec![0.0f32; len];
    for &(r, a, dec) in partials {
        let f = f0 * r;
        if f >= SRC_RATE * 0.45 {
            continue;
        }
        let w = TAU * f / SRC_RATE;
        let (mut s, mut c) = (0.0f32, 1.0f32);
        let (ws, wc) = (w.sin(), w.cos());
        let k = if dec > 0.0 { (-1.0 / (dec * SRC_RATE)).exp() } else { 1.0 };
        let mut env = a;
        for o in out.iter_mut() {
            *o += s * env;
            let ns = s * wc + c * ws;
            c = c * wc - s * ws;
            s = ns;
            env *= k;
        }
    }
    out
}

fn build_all() -> Vec<Sample> {
    let n = (SRC_RATE * 2.5) as usize;
    let mut v = Vec::new();
    let mut push = |name: &'static str, mut data: Vec<f32>, root: f32, looped: bool, peak: f32| {
        normalise(&mut data, peak);
        let len = data.len();
        let (ls, le) = if looped { (len / 5, len - len / 10) } else { (0, len) };
        if looped {
            loopify(&mut data, ls, le, (SRC_RATE * 0.08) as usize);
        }
        fade_edges(&mut data, 48);
        v.push(Sample { name, data, root, loop_start: ls, loop_end: le });
    };

    let f48 = hz(48.0);
    // 0 Vox Ah, 1 Vox Oo
    push("Vox Ah", vowel(f48, &[(800.0, 90.0), (1150.0, 110.0), (2900.0, 170.0), (3500.0, 250.0)], n, 0.006, 11), 48.0, true, 0.9);
    push("Vox Oo", vowel(f48, &[(325.0, 60.0), (700.0, 90.0), (2530.0, 170.0), (3300.0, 250.0)], n, 0.006, 12), 48.0, true, 0.9);
    // 2 Choir: three detuned vowels
    {
        let a = vowel(f48 * 0.995, &[(800.0, 90.0), (1150.0, 110.0), (2900.0, 170.0)], n, 0.008, 21);
        let b = vowel(f48 * 1.004, &[(450.0, 80.0), (800.0, 90.0), (2830.0, 170.0)], n, 0.007, 22);
        let c = vowel(f48 * 1.0, &[(400.0, 70.0), (1600.0, 110.0), (2700.0, 170.0)], n, 0.009, 23);
        let d: Vec<f32> = (0..n).map(|i| a[i] + b[i] + c[i]).collect();
        push("Choir", d, 48.0, true, 0.9);
    }
    // 3 Bell: FM, inharmonic ratio
    {
        let f = hz(60.0);
        let len = (SRC_RATE * 3.0) as usize;
        let d: Vec<f32> = (0..len)
            .map(|i| {
                let t = i as f32 / SRC_RATE;
                let idx = 3.2 * (-t * 1.6).exp();
                let m = (TAU * f * 3.5 * t).sin();
                (TAU * f * t + idx * m).sin() * (-t * 1.1).exp() + 0.3 * (TAU * f * 2.0 * t).sin() * (-t * 2.4).exp()
            })
            .collect();
        push("Bell", d, 60.0, false, 0.9);
    }
    // 4 Glass Harp: shimmering sines
    {
        let f = hz(60.0);
        let parts: Vec<(f32, f32, f32)> = (1..=9).map(|h| (h as f32 + 0.0013 * (h * h) as f32, 1.0 / (h as f32).powf(0.9), 0.0)).collect();
        let mut d = additive(&parts, f, n);
        for (i, s) in d.iter_mut().enumerate() {
            *s *= 0.8 + 0.2 * (TAU * 4.0 * i as f32 / SRC_RATE).sin();
        }
        push("Glass Harp", d, 60.0, true, 0.9);
    }
    // 5 Pluck: Karplus-Strong
    {
        let f = hz(48.0);
        let len = (SRC_RATE * 2.8) as usize;
        let dl = (SRC_RATE / f).round() as usize;
        let mut rng = Rng(77);
        let mut buf: Vec<f32> = (0..dl).map(|_| rng.next()).collect();
        let mut d = vec![0.0f32; len];
        let mut idx = 0;
        for o in d.iter_mut() {
            let a = buf[idx];
            let b = buf[(idx + 1) % dl];
            let y = 0.4985 * (a + b);
            buf[idx] = y;
            *o = a;
            idx = (idx + 1) % dl;
        }
        push("Pluck", d, 48.0, false, 0.9);
    }
    // 6 Marimba: modal bar
    {
        let f = hz(60.0);
        let parts = [(1.0, 1.0, 1.2), (3.98, 0.45, 0.35), (9.9, 0.22, 0.12), (17.0, 0.08, 0.06)];
        push("Marimba", additive(&parts, f, (SRC_RATE * 2.0) as usize), 60.0, false, 0.9);
    }
    // 7 Noise burst
    {
        let mut rng = Rng(5);
        let len = (SRC_RATE * 0.9) as usize;
        let mut hp = 0.0f32;
        let d: Vec<f32> = (0..len)
            .map(|i| {
                let t = i as f32 / SRC_RATE;
                let x = rng.next();
                let y = x - hp;
                hp += 0.3 * y;
                y * (-t * 7.0).exp()
            })
            .collect();
        push("Noise Burst", d, 60.0, false, 0.9);
    }
    // 8 Breath
    {
        let mut rng = Rng(8);
        let mut r1 = Bp::new(hz(60.0), 60.0);
        let mut lp = Lp(0.0, 0.0);
        let d: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f32 / SRC_RATE;
                let x = rng.next();
                lp.run(x, 0.4) * 0.5 + 6.0 * r1.run(x) * (0.7 + 0.3 * (TAU * 0.6 * t).sin())
            })
            .collect();
        push("Breath", d, 60.0, true, 0.9);
    }
    // 9 Saw strings: detuned saws
    {
        let f = f48;
        let mut lp = Lp(0.0, 0.0);
        let det = [0.994, 0.998, 1.0, 1.003, 1.007];
        let mut ph = [0.1f32, 0.3, 0.5, 0.7, 0.9];
        let d: Vec<f32> = (0..n)
            .map(|_| {
                let mut s = 0.0;
                for k in 0..5 {
                    ph[k] += f * det[k] / SRC_RATE;
                    if ph[k] >= 1.0 {
                        ph[k] -= 1.0;
                    }
                    s += 2.0 * ph[k] - 1.0;
                }
                lp.run(s, 0.18)
            })
            .collect();
        push("Saw Strings", d, 48.0, true, 0.9);
    }
    // 10 Pipe organ
    {
        let parts = [(1.0, 1.0, 0.0), (2.0, 0.7, 0.0), (3.0, 0.5, 0.0), (4.0, 0.4, 0.0), (6.0, 0.25, 0.0), (8.0, 0.2, 0.0)];
        push("Pipe Organ", additive(&parts, f48, n), 48.0, true, 0.9);
    }
    // 11 Piano hit: stiff string partials
    {
        let f = hz(60.0);
        let parts: Vec<(f32, f32, f32)> = (1..=16)
            .map(|h| {
                let r = h as f32 * (1.0 + 0.0004 * (h * h) as f32).sqrt();
                (r, 1.0 / (h as f32).powf(1.2), 2.4 / (1.0 + 0.35 * h as f32))
            })
            .collect();
        let mut d = additive(&parts, f, (SRC_RATE * 3.0) as usize);
        let mut rng = Rng(9);
        for (i, s) in d.iter_mut().enumerate().take(900) {
            *s += rng.next() * 0.15 * (1.0 - i as f32 / 900.0);
        }
        push("Piano Hit", d, 60.0, false, 0.9);
    }
    // 12 Metal hit
    {
        let f = hz(60.0);
        let parts = [(1.0, 1.0, 1.6), (2.76, 0.8, 1.2), (5.4, 0.7, 0.9), (8.93, 0.55, 0.7), (11.3, 0.4, 0.5), (13.4, 0.3, 0.4), (18.6, 0.2, 0.3)];
        push("Metal Hit", additive(&parts, f, (SRC_RATE * 2.2) as usize), 60.0, false, 0.9);
    }
    // 13 Whisper
    {
        let mut rng = Rng(13);
        let mut res = [Bp::new(700.0, 200.0), Bp::new(1800.0, 300.0), Bp::new(3000.0, 400.0)];
        let d: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f32 / SRC_RATE;
                let x = rng.next();
                if i % 4800 == 0 {
                    let k = ((t * 1.7).sin() * 0.5 + 0.5) as f32;
                    res[0] = Bp::new(300.0 + 600.0 * k, 160.0);
                    res[1] = Bp::new(900.0 + 1400.0 * (1.0 - k), 260.0);
                }
                (res[0].run(x) + res[1].run(x) * 0.7 + res[2].run(x) * 0.4) * (0.7 + 0.3 * (TAU * 1.3 * t).sin())
            })
            .collect();
        push("Whisper", d, 60.0, true, 0.9);
    }
    // 14 Brass swell
    {
        let f = f48;
        let mut lp = Lp(0.0, 0.0);
        let mut ph = 0.0f32;
        let d: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f32 / SRC_RATE;
                ph += f * (1.0 + 0.004 * (TAU * 5.0 * t).sin()) / SRC_RATE;
                if ph >= 1.0 {
                    ph -= 1.0;
                }
                let cutoff = 0.04 + 0.2 * (1.0 - (-t * 3.0).exp());
                lp.run(2.0 * ph - 1.0, cutoff)
            })
            .collect();
        push("Brass Swell", d, 48.0, true, 0.9);
    }
    // 15 Dust
    {
        let mut rng = Rng(15);
        let mut r = Bp::new(hz(72.0), 120.0);
        let d: Vec<f32> = (0..n)
            .map(|_| {
                let x = if rng.next().abs() > 0.9985 { rng.next() * 3.0 } else { 0.0 };
                x + 4.0 * r.run(x)
            })
            .collect();
        push("Dust", d, 72.0, true, 0.9);
    }
    v
}

static BANK: OnceLock<Vec<Sample>> = OnceLock::new();

pub fn bank() -> &'static [Sample] {
    BANK.get_or_init(build_all)
}

pub const SAMPLE_COUNT: usize = 16;

impl Sample {
    /// Cubic-interpolated read at a fractional position (clamped to the data).
    #[inline]
    pub fn read(&self, pos: f32) -> f32 {
        let n = self.data.len();
        if pos < 0.0 || pos >= (n - 2) as f32 {
            return 0.0;
        }
        let i = pos as usize;
        let t = pos - i as f32;
        let y0 = self.data[i.saturating_sub(1)];
        let y1 = self.data[i];
        let y2 = self.data[i + 1];
        let y3 = self.data[(i + 2).min(n - 1)];
        let c1 = 0.5 * (y2 - y0);
        let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
        let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
        ((c3 * t + c2) * t + c1) * t + y1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bank_has_sixteen_audible_finite_samples_with_valid_loops() {
        let b = bank();
        assert_eq!(b.len(), SAMPLE_COUNT);
        for s in b {
            assert!(s.data.iter().all(|v| v.is_finite()), "{}", s.name);
            let e: f32 = s.data.iter().map(|v| v * v).sum::<f32>() / s.data.len() as f32;
            assert!(e > 1e-4, "{} is audible ({e})", s.name);
            assert!(s.loop_start < s.loop_end && s.loop_end <= s.data.len(), "{}", s.name);
            assert!(s.data.iter().all(|v| v.abs() <= 1.2), "{}", s.name);
        }
    }

    #[test]
    fn a_looped_sample_has_no_jump_at_its_loop_point() {
        for s in bank().iter().filter(|s| s.loop_start > 0) {
            let a = s.data[s.loop_end - 1];
            let b = s.data[s.loop_start];
            let step = (s.data[s.loop_start + 1] - s.data[s.loop_start]).abs();
            assert!((a - b).abs() < 0.25 + step * 2.0, "{}: {a} -> {b}", s.name);
        }
    }
}
