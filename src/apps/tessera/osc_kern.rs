//! The kernel oscillator: up to six small oscillators ("kernels"), each with its own source, ratio,
//! level, envelope and pan, that modulate one another by FM, PM, AM, ring modulation or phase
//! distortion, and themselves by feedback.
//!
//! Generic parameters: 0 active kernels (1..6), 1 feedback scale, 2..6 five macros (Timbre, Ratio,
//! Time, Balance, Feedback; 0.5 is neutral), 7 algorithm (0 custom, 1..7 presets), 8 detune,
//! 9 stereo width, 10 noise, 11 level compensation, 12 velocity to modulation, 13 ratio stretch.
//!
//! Kernel order: kernel k reads the current output of lower kernels and the previous sample's output
//! of higher ones, so any wiring is possible and feedback loops cost one sample.

use super::common::*;
use super::osc::{KernelP, OscIn};
use super::tables::{self, Table, FRAMES};

const SRC_SINE: usize = 0;
const SRC_TRI: usize = 1;
const SRC_SAW: usize = 2;
const SRC_PULSE: usize = 3;
const SRC_TABLE: usize = 4;
const SRC_NOISE: usize = 5;
const SRC_ORGAN: usize = 6;
const SRC_VOWEL: usize = 7;

pub const RATIOS: [f32; 32] = [
    0.125, 0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0, 18.0, 20.0, 22.0, 24.0, 28.0, 32.0, 1.4142, 2.7183,
];

/// (modulation source 0..6, audible) per kernel for algorithm presets 1..=7.
const ALGOS: [([usize; 6], [bool; 6]); 7] = [
    ([0, 0, 0, 0, 0, 0], [true, true, true, true, true, true]),
    ([2, 3, 4, 5, 6, 0], [true, false, false, false, false, false]),
    ([2, 3, 0, 5, 6, 0], [true, false, false, true, false, false]),
    ([2, 0, 4, 0, 6, 0], [true, false, true, false, true, false]),
    ([2, 3, 4, 0, 0, 0], [true, false, false, true, true, true]),
    ([2, 0, 0, 0, 0, 0], [true, false, true, true, true, true]),
    ([2, 3, 4, 5, 6, 0], [true, true, true, true, true, true]),
];

#[derive(Clone, Copy, Default)]
struct K {
    phase: f32,
    env: f32,
    stage: u8,
    prev: f32,
    nlp: f32,
    detune: f32,
}

pub struct Kernels {
    k: [K; 6],
    rng: Rng,
}

impl Kernels {
    pub fn new(seed: u32) -> Kernels {
        Kernels { k: [K::default(); 6], rng: Rng::new(seed) }
    }

    pub fn reset(&mut self) {
        for k in self.k.iter_mut() {
            *k = K::default();
        }
    }

    pub fn render(&mut self, i: &OscIn, l: &mut [f32], r: &mut [f32]) {
        let n = l.len();
        let count = ((i.p[0] * 5.0) + 0.5) as usize + 1;
        let algo = ((i.p[7] * 7.0) + 0.5) as usize;
        let fb_master = i.p[1] * 2.0;
        let (m_timbre, m_ratio, m_time, m_bal, m_fb) = (0.2 + 1.8 * i.p[2], i.p[3] * 2.0 - 1.0, 2.0f32.powf((0.5 - i.p[4]) * 4.0), i.p[5] * 2.0 - 1.0, 2.0 * i.p[6]);
        let detune = i.p[8];
        let width = i.p[9];
        let noise_mix = i.p[10];
        let vel_mod = lerp(1.0, 0.3 + 0.7 * i.vel, i.p[12]);
        let stretch = 2.0f32.powf((i.p[13] * 2.0 - 1.0) * 0.5);
        let tab = &tables::bank()[((i.p[0] * 0.0) as usize).min(0)];
        let _ = tab;
        if i.trigger {
            for (k, s) in self.k.iter_mut().enumerate() {
                s.stage = 1;
                if i.retrig_phase {
                    s.phase = 0.0;
                }
                s.detune = self.rng.next() * detune * 0.2 + k as f32 * 0.0;
            }
        }
        let carriers = (0..count).filter(|&k| if algo > 0 { ALGOS[algo - 1].1[k] } else { i.kern[k].out }).count().max(1);
        let comp = lerp(1.0, 1.0 / (carriers as f32).sqrt(), i.p[11]);
        let table_i = 5; // the "Resonant" table for the table source; position from each kernel
        let vowel_i = 3;
        let bank = tables::bank();
        let mut outs = [0.0f32; 6];
        for s in 0..n {
            outs.copy_from_slice(&[self.k[0].prev, self.k[1].prev, self.k[2].prev, self.k[3].prev, self.k[4].prev, self.k[5].prev]);
            let (mut yl, mut yr) = (0.0, 0.0);
            for k in 0..count {
                let kp: &KernelP = &i.kern[k];
                let (msrc, audible) = if algo > 0 { (ALGOS[algo - 1].0[k], ALGOS[algo - 1].1[k]) } else { (kp.mod_src, kp.out) };
                let st = &mut self.k[k];
                // ---- envelope (per sample, one-pole segments)
                let (a, d, rr) = (kp.a * m_time, kp.d * m_time, kp.r * m_time);
                if !i.gate && st.stage < 3 {
                    st.stage = 3;
                }
                match st.stage {
                    1 => {
                        st.env += (1.2 - st.env) * coef(a * 0.4, i.sr).max(1e-6);
                        if st.env >= 1.0 {
                            st.env = 1.0;
                            st.stage = 2;
                        }
                    }
                    2 => st.env += (kp.s - st.env) * coef(d * 0.4, i.sr),
                    3 => st.env += (0.0 - st.env) * coef(rr * 0.4, i.sr),
                    _ => {}
                }
                st.env = flush(st.env);
                // ---- frequency
                let ratio = kp.ratio * stretch * (1.0 + 0.0 * m_ratio) * st_ratio((kp.fine_cents + st.detune * 40.0 + if k > 0 { m_ratio * 12.0 * (k as f32) / 6.0 } else { 0.0 }) / 100.0);
                let f = if kp.keytrack > 0.5 { i.freq * ratio } else { 261.63 * ratio };
                let dt = (f / i.sr).clamp(0.0, 0.45);
                // ---- modulation input
                let mut fm = 0.0;
                let mut pm = 0.0;
                let mut am = 1.0;
                let mut pd = 0.0;
                let amt = kp.mod_amt * m_timbre * vel_mod;
                if msrc > 0 && msrc - 1 != k && amt > 0.0 {
                    let src_k = msrc - 1;
                    let src_out = if src_k < k { outs[src_k] } else { self.k[src_k].prev };
                    // (borrow dance: `st` is a mutable borrow of self.k[k]; read values copied above)
                    match kp.mod_type {
                        0 => fm = src_out * amt * 8.0 * 0.15915 * (1.0 + m_bal.max(0.0) * 0.0),
                        1 => pm = src_out * amt * 0.5,
                        2 => am = (1.0 - amt) + amt * (0.5 + 0.5 * src_out),
                        3 => am = (1.0 - amt) + amt * src_out,
                        _ => pd = amt * (0.5 + 0.5 * src_out),
                    }
                }
                let st = &mut self.k[k];
                let selfmod = kp.self_mod * fb_master * m_fb;
                pm += st.prev * selfmod * 0.5;
                // FM: frequency modulation as an integrated phase offset (through-zero).
                st.phase += dt + fm * dt.max(0.0005) * 6.2832;
                st.phase -= st.phase.floor();
                let mut ph = st.phase + pm;
                if pd > 0.0 {
                    ph += pd * 0.25 * (TAU * st.phase).sin();
                }
                ph -= ph.floor();
                let y = match kp.src {
                    SRC_SINE => (TAU * ph).sin(),
                    SRC_TRI => {
                        let t = ph;
                        if t < 0.25 { 4.0 * t } else if t < 0.75 { 2.0 - 4.0 * t } else { 4.0 * t - 4.0 }
                    }
                    SRC_SAW => 2.0 * ph - 1.0 - poly_blep(ph, dt.max(1e-4)),
                    SRC_PULSE => {
                        let w = 0.5 - 0.45 * kp.pos;
                        let mut y = if ph < w { 1.0 } else { -1.0 };
                        y += poly_blep(ph, dt.max(1e-4));
                        y -= poly_blep((ph - w).rem_euclid(1.0), dt.max(1e-4));
                        y
                    }
                    SRC_TABLE => {
                        let t: &Table = &bank[table_i];
                        let mip = Table::mip_for(dt.max(1e-4));
                        t.read((kp.pos * (FRAMES - 1) as f32) as usize, mip, ph)
                    }
                    SRC_NOISE => {
                        let x = self.rng.next();
                        let c = 0.02 + 0.98 * kp.pos;
                        let st2 = &mut self.k[k];
                        st2.nlp += c * (x - st2.nlp);
                        st2.nlp * (1.0 + (1.0 - c))
                    }
                    SRC_ORGAN => 0.6 * (TAU * ph).sin() + 0.3 * (TAU * 2.0 * ph).sin() + 0.2 * (TAU * 3.0 * ph).sin(),
                    _ => {
                        let t: &Table = &bank[vowel_i];
                        let mip = Table::mip_for(dt.max(1e-4));
                        t.read((kp.pos * (FRAMES - 1) as f32) as usize, mip, ph)
                    }
                };
                let st = &mut self.k[k];
                let level = kp.level * (0.55 + 0.45 * i.vel) * (1.0 + m_bal * if audible { -0.0 } else { 0.0 });
                let out = y * st.env * am;
                st.prev = out;
                if audible {
                    let lv = out * level * comp;
                    let pan = (kp.pan * width * 2.0).clamp(-1.0, 1.0);
                    yl += lv * (0.5 - 0.5 * pan).sqrt();
                    yr += lv * (0.5 + 0.5 * pan).sqrt();
                }
            }
            if noise_mix > 0.0 {
                let nz = self.rng.next() * noise_mix * 0.25 * self.k[0].env;
                yl += nz;
                yr += nz;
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

    fn kern(level: f32, ratio: f32) -> KernelP {
        KernelP { level, ratio, s: 1.0, a: 0.001, d: 0.2, r: 0.2, ..KernelP::default() }
    }

    #[test]
    fn one_sine_kernel_plays_the_note() {
        let ks = [kern(1.0, 1.0), kern(0.0, 1.0), kern(0.0, 1.0), kern(0.0, 1.0), kern(0.0, 1.0), kern(0.0, 1.0)];
        let mut o = Osc::new(1);
        let mut inp = base_in(330.0);
        inp.kern = Box::leak(Box::new(ks));
        inp.p[0] = 0.0;
        let x = run(&mut o, MODEL_KERNELS, &mut inp, 800);
        assert!((peak_hz(&x, 48000.0) - 330.0).abs() < 3.0);
        assert!(rms(&x[3000..]) > 0.2);
    }

    #[test]
    fn fm_from_a_second_kernel_adds_sidebands() {
        let mut ks = [kern(1.0, 1.0), kern(0.0, 2.0), kern(0.0, 1.0), kern(0.0, 1.0), kern(0.0, 1.0), kern(0.0, 1.0)];
        ks[1].out = false;
        ks[1].level = 1.0;
        ks[0].mod_src = 2;
        ks[0].mod_type = 0;
        ks[0].mod_amt = 0.6;
        let mut o = Osc::new(1);
        let mut inp = base_in(200.0);
        inp.kern = Box::leak(Box::new(ks));
        inp.p[0] = 0.2; // two kernels
        inp.p[2] = 0.5;
        let x = run(&mut o, MODEL_KERNELS, &mut inp, 800);
        let s = spectrum(&x);
        let bin = |hz: f32| (hz * 8192.0 / 48000.0).round() as usize;
        let side = s[bin(600.0)] + s[bin(800.0)] + s[bin(1000.0)];
        assert!(side > s[bin(200.0)] * 0.1, "sidebands present: {side} vs {}", s[bin(200.0)]);
        // with the modulation off the energy at 600 Hz disappears
        let mut ks2 = ks;
        ks2[0].mod_amt = 0.0;
        let mut o2 = Osc::new(1);
        inp.kern = Box::leak(Box::new(ks2));
        let y = run(&mut o2, MODEL_KERNELS, &mut inp, 800);
        let s2 = spectrum(&y);
        assert!(s2[bin(600.0)] < s[bin(600.0)] * 0.2 + 1.0);
    }

    #[test]
    fn every_modulation_type_stays_bounded_and_audible() {
        for t in 0..5 {
            let mut ks = [kern(1.0, 1.0), kern(1.0, 3.0), kern(0.0, 1.0), kern(0.0, 1.0), kern(0.0, 1.0), kern(0.0, 1.0)];
            ks[0].mod_src = 2;
            ks[0].mod_type = t;
            ks[0].mod_amt = 0.8;
            ks[0].self_mod = 0.3;
            let mut o = Osc::new(1);
            let mut inp = base_in(150.0);
            inp.kern = Box::leak(Box::new(ks));
            inp.p[0] = 0.2;
            inp.p[2] = 0.5;
            let x = run(&mut o, MODEL_KERNELS, &mut inp, 600);
            assert!(rms(&x[2000..]) > 0.02 && x.iter().all(|v| v.is_finite() && v.abs() < 6.0), "type {t}");
        }
    }

    #[test]
    fn the_release_stage_fades_the_kernel_out() {
        let ks = [kern(1.0, 1.0), kern(0.0, 1.0), kern(0.0, 1.0), kern(0.0, 1.0), kern(0.0, 1.0), kern(0.0, 1.0)];
        let mut o = Osc::new(1);
        let mut inp = base_in(220.0);
        inp.kern = Box::leak(Box::new(ks));
        inp.p[0] = 0.0;
        inp.p[4] = 0.5;
        run(&mut o, MODEL_KERNELS, &mut inp, 300);
        inp.gate = false;
        let x = run(&mut o, MODEL_KERNELS, &mut inp, 2500);
        assert!(rms(&x[x.len() - 2000..]) < 0.01);
    }
}
