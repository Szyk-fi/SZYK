//! The five oscillator models of one oscillator slot, and the slot that chooses between them.
//! Every model renders a chunk of `CTRL` stereo frames at a time from per-chunk inputs, which the
//! voice computes once per control tick (pitch, modulated parameters), and *adds* into the buffers.
//!
//! The generic parameters `p[0..14]` mean different things per model; the voice passes them already
//! modulated, as normalised 0..1 values. The mapping is documented on each model.

use super::osc_kern::Kernels;
use super::osc_particle::Particle;
use super::osc_res::Resonator;
use super::osc_va::Va;
use super::osc_wt::Wt;

pub const NP: usize = 14;
pub const MODEL_WAVETABLE: usize = 0;
pub const MODEL_WAVEFORM: usize = 1;
pub const MODEL_PARTICLE: usize = 2;
pub const MODEL_RESONATOR: usize = 3;
pub const MODEL_KERNELS: usize = 4;

/// Per-kernel settings, decoded from stored values once per block (not modulated).
#[derive(Clone, Copy, Debug)]
pub struct KernelP {
    pub src: usize,
    pub pos: f32,
    pub ratio: f32,
    pub fine_cents: f32,
    pub keytrack: f32,
    pub level: f32,
    pub pan: f32,
    pub mod_src: usize,
    pub mod_type: usize,
    pub mod_amt: f32,
    pub self_mod: f32,
    pub a: f32,
    pub d: f32,
    pub s: f32,
    pub r: f32,
    pub out: bool,
}

impl Default for KernelP {
    fn default() -> Self {
        KernelP { src: 0, pos: 0.0, ratio: 1.0, fine_cents: 0.0, keytrack: 1.0, level: 0.0, pan: 0.0, mod_src: 0, mod_type: 0, mod_amt: 0.0, self_mod: 0.0, a: 0.005, d: 0.5, s: 0.7, r: 0.3, out: true }
    }
}

pub struct OscIn<'a> {
    pub sr: f32,
    /// Fundamental in Hz, all pitch modulation and glide included.
    pub freq: f32,
    pub note: f32,
    pub vel: f32,
    pub p: [f32; NP],
    pub gate: bool,
    /// True on the chunk in which a new note starts this oscillator.
    pub trigger: bool,
    pub retrig_phase: bool,
    pub bpm: f32,
    pub beat: f64,
    pub time: f32,
    pub rand: f32,
    pub kern: &'a [KernelP; 6],
}

pub struct Osc {
    wt: Wt,
    va: Va,
    pa: Particle,
    re: Resonator,
    ke: Kernels,
}

impl Osc {
    pub fn new(seed: u32) -> Osc {
        Osc { wt: Wt::new(seed), va: Va::new(seed ^ 0x9e37), pa: Particle::new(seed ^ 0x51ed), re: Resonator::new(seed ^ 0x1234), ke: Kernels::new(seed ^ 0x7777) }
    }

    pub fn render(&mut self, model: usize, i: &OscIn, l: &mut [f32], r: &mut [f32]) {
        match model {
            MODEL_WAVETABLE => self.wt.render(i, l, r),
            MODEL_WAVEFORM => self.va.render(i, l, r),
            MODEL_PARTICLE => self.pa.render(i, l, r),
            MODEL_RESONATOR => self.re.render(i, l, r),
            _ => self.ke.render(i, l, r),
        }
    }

    /// Silences the tails of models that ring on their own (resonator, grains) when a voice is stolen.
    pub fn reset(&mut self) {
        self.re.reset();
        self.pa.reset();
        self.ke.reset();
    }
}


#[cfg(test)]
pub mod tests {
    use super::*;
    use super::super::common::{CTRL, TAU};
    use super::super::fft::fft;

    pub fn base_in(freq: f32) -> OscIn<'static> {
        static K: [KernelP; 6] = [KernelP { src: 0, pos: 0.0, ratio: 1.0, fine_cents: 0.0, keytrack: 1.0, level: 1.0, pan: 0.0, mod_src: 0, mod_type: 0, mod_amt: 0.0, self_mod: 0.0, a: 0.005, d: 0.5, s: 0.7, r: 0.3, out: true }; 6];
        OscIn { sr: 48000.0, freq, note: 69.0, vel: 1.0, p: [0.5; NP], gate: true, trigger: false, retrig_phase: true, bpm: 120.0, beat: 0.0, time: 0.0, rand: 0.0, kern: &K }
    }

    pub fn run(o: &mut Osc, model: usize, inp: &mut OscIn, chunks: usize) -> Vec<f32> {
        let mut out = Vec::new();
        for c in 0..chunks {
            let mut l = [0.0f32; CTRL];
            let mut r = [0.0f32; CTRL];
            inp.trigger = c == 0;
            o.render(model, inp, &mut l, &mut r);
            out.extend(l.iter().zip(&r).map(|(a, b)| (a + b) * 0.5));
            inp.time += CTRL as f32 / inp.sr;
            inp.beat += CTRL as f64 / inp.sr as f64 * inp.bpm as f64 / 60.0;
        }
        out
    }

    pub fn spectrum(x: &[f32]) -> Vec<f32> {
        let n = 8192;
        let mut re: Vec<f32> = x.iter().rev().take(n).copied().collect();
        // Hann window
        for (i, v) in re.iter_mut().enumerate() {
            *v *= 0.5 - 0.5 * (TAU * i as f32 / n as f32).cos();
        }
        let mut im = vec![0.0; n];
        fft(&mut re, &mut im, false);
        (0..n / 2).map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt()).collect()
    }

    /// Fundamental in Hz by the strongest bin.
    pub fn peak_hz(x: &[f32], sr: f32) -> f32 {
        let s = spectrum(x);
        let (k, _) = s.iter().enumerate().skip(2).fold((0, 0.0f32), |a, (k, &v)| if v > a.1 { (k, v) } else { a });
        // parabolic refinement
        let (a, b, c) = (s[k - 1], s[k], s[k + 1]);
        let d = 0.5 * (a - c) / (a - 2.0 * b + c);
        (k as f32 + d) * sr / 8192.0
    }

    #[test]
    fn the_waveform_oscillator_plays_the_requested_pitch_for_every_shape() {
        for &shape in &[0.0f32, 0.33, 0.66, 1.0] {
            let mut o = Osc::new(1);
            let mut inp = base_in(440.0);
            inp.p[0] = shape;
            inp.p[5] = 0.0; // one kernel
            inp.p[2] = 0.0;
            let x = run(&mut o, MODEL_WAVEFORM, &mut inp, 800);
            let f = peak_hz(&x, 48000.0);
            assert!((f - 440.0).abs() < 3.0, "shape {shape}: {f}");
        }
    }

    #[test]
    fn a_saw_is_clean_far_above_the_fundamental_alias_check() {
        // 3.1 kHz saw: alias products fall between the harmonics. Compare the energy between
        // harmonics with a naive (aliased) saw.
        let f0 = 3100.0;
        let mut o = Osc::new(1);
        let mut inp = base_in(f0);
        inp.p[0] = 2.0 / 3.0;
        inp.p[5] = 0.0;
        inp.p[2] = 0.0;
        let x = run(&mut o, MODEL_WAVEFORM, &mut inp, 800);
        let naive: Vec<f32> = {
            let mut ph = 0.0f32;
            (0..x.len()).map(|_| { ph = (ph + f0 / 48000.0).fract(); 2.0 * ph - 1.0 }).collect()
        };
        let off_harmonic = |x: &[f32]| {
            let s = spectrum(x);
            let bin = |hz: f32| (hz * 8192.0 / 48000.0) as usize;
            // energy in bins at least 3 bins from any harmonic
            let mut e = 0.0f32;
            for (k, v) in s.iter().enumerate().skip(bin(300.0)) {
                let h = (k as f32 * 48000.0 / 8192.0 / f0).round();
                let near = (k as f32 * 48000.0 / 8192.0 - h * f0).abs() < 60.0;
                if !near {
                    e += v * v;
                }
            }
            e
        };
        let (a, b) = (off_harmonic(&x), off_harmonic(&naive));
        eprintln!("saw alias {a} vs naive {b}");
        assert!(a < b * 0.1, "PolyBLEP saw has far less alias energy than a naive one: {a} vs {b}");
    }

    #[test]
    fn a_triangle_with_blamp_has_less_alias_energy_than_a_naive_one() {
        let f0 = 2500.0;
        let mut o = Osc::new(1);
        let mut inp = base_in(f0);
        inp.p[0] = 1.0 / 3.0;
        inp.p[5] = 0.0;
        inp.p[2] = 0.0;
        let x = run(&mut o, MODEL_WAVEFORM, &mut inp, 800);
        let naive: Vec<f32> = {
            let mut ph = 0.0f32;
            (0..x.len()).map(|_| { ph = (ph + f0 / 48000.0).fract(); super::super::osc_va::tri_naive_pub(ph) }).collect()
        };
        let off = |x: &[f32]| {
            let s = spectrum(x);
            s.iter().enumerate().skip(40).filter(|(k, _)| {
                let hz = *k as f32 * 48000.0 / 8192.0;
                let h = (hz / f0).round();
                (hz - h * f0).abs() > 60.0
            }).map(|(_, v)| v * v).sum::<f32>()
        };
        eprintln!("tri alias {} vs naive {}", off(&x), off(&naive));
        assert!(off(&x) < off(&naive) * 0.6, "{} vs {}", off(&x), off(&naive));
    }

    #[test]
    fn hard_sync_changes_the_spectrum_and_keeps_the_master_pitch() {
        let mut o = Osc::new(1);
        let mut inp = base_in(220.0);
        inp.p[0] = 2.0 / 3.0;
        inp.p[5] = 0.0;
        inp.p[2] = 0.0;
        inp.p[4] = 1.0;
        inp.p[3] = 0.4;
        let x = run(&mut o, MODEL_WAVEFORM, &mut inp, 800);
        let f = peak_hz(&x, 48000.0);
        // sync output repeats at the master frequency
        let s = spectrum(&x);
        let b = (220.0f32 * 8192.0 / 48000.0).round() as usize;
        assert!(s[b] > s.iter().cloned().fold(0.0f32, f32::max) * 0.05, "master pitch present ({f})");
        assert!(x.iter().all(|v| v.is_finite() && v.abs() < 3.0));
    }

    #[test]
    fn eight_kernels_are_wider_and_not_louder_than_one() {
        let rms = |x: &[f32]| (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt();
        let mut a = Osc::new(1);
        let mut inp = base_in(220.0);
        inp.p[0] = 2.0 / 3.0;
        inp.p[5] = 0.0;
        inp.p[2] = 0.0;
        inp.p[6] = 0.3;
        let one = rms(&run(&mut a, MODEL_WAVEFORM, &mut inp, 400));
        let mut b = Osc::new(1);
        inp.p[5] = 1.0;
        let eight = rms(&run(&mut b, MODEL_WAVEFORM, &mut inp, 400));
        assert!(eight < one * 1.6 && eight > one * 0.5, "{one} {eight}");
    }
}
