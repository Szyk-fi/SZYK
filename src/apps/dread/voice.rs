//! One DREAD voice: two unison oscillator banks (up to 16 detuned copies each: saw, pulse, wavetable morph or an FM
//! pair), a sub with an octave stack, coloured noise, a formant "choir", a comb resonator for metallic drones, then
//! the ladder filter, an optional formant or comb second filter and the amplifier. A voice renders a block of up to
//! `BS` frames into a stereo pair; everything it needs per block is in `VoiceCtl`.
#![allow(dead_code)]

use super::dsp::*;
use std::f32::consts::TAU;

pub const BS: usize = 16;
pub const MAX_UNISON: usize = 16;

#[derive(Clone, Copy, Default)]
pub struct OscCtl {
    /// 0 saw, 1 pulse, 2 table, 3 fm
    pub wave: usize,
    pub level: f32,
    pub n: usize,
    /// frequency of the centre copy in Hz
    pub f: f32,
    pub det: f32,
    pub spread: f32,
    pub table: f32,
    pub pw: f32,
    /// FM index in radians (already limited to what the sample rate can hold)
    pub fm_idx: f32,
    pub fm_ratio: f32,
}

#[derive(Clone, Copy, Default)]
pub struct VoiceCtl {
    pub a: OscCtl,
    pub b: OscCtl,
    pub sub_level: f32,
    pub sub_oct: f32,
    pub sub_f: f32,
    pub noise_level: f32,
    pub noise_color: f32,
    pub choir_level: f32,
    pub choir_f: f32,
    pub choir: FormantCoef,
    pub metal_level: f32,
    pub metal_fb: f32,
    pub metal_tone: f32,
    pub metal_delay: f32,
    pub filt_mode: usize,
    pub lad: LadderCoef,
    pub f2_mode: usize,
    pub f2_mix: f32,
    pub f2_form: FormantCoef,
    pub comb_delay: f32,
    pub comb_fb: f32,
    pub amp0: f32,
    pub amp1: f32,
}

#[derive(Clone)]
struct OscState {
    ph: [f32; MAX_UNISON],
    mph: [f32; MAX_UNISON],
}

pub struct Voice {
    pub active: bool,
    pub gate: bool,
    pub note: u8,
    pub vel: f32,
    pub rand: f32,
    pub age: u32,
    pub pitch: f32,
    pub target: f32,
    pub env: [Env; 3],
    pub lfo: Lfo,
    pub drift: f32,
    drift_to: f32,
    drift_t: f32,
    osc: [OscState; 2],
    jitter: [f32; MAX_UNISON],
    sub_ph: [f32; 2],
    noise: Noise,
    choir_ph: [f32; 2],
    vib: f32,
    formant: Formant,
    metal: Delay,
    metal_lp: f32,
    burst: f32,
    lad: [Ladder; 2],
    f2f: [Formant; 2],
    comb: [Delay; 2],
    comb_lp: [f32; 2],
    rng: Rng,
}

impl Voice {
    pub fn new(seed: u32) -> Voice {
        let mut rng = Rng::new(seed);
        let jitter = std::array::from_fn(|_| rng.bi());
        Voice {
            active: false,
            gate: false,
            note: 60,
            vel: 0.8,
            rand: 0.0,
            age: 0,
            pitch: 60.0,
            target: 60.0,
            env: [Env::new(); 3],
            lfo: Lfo::new(seed ^ 0x77),
            drift: 0.0,
            drift_to: 0.0,
            drift_t: 0.0,
            osc: [OscState { ph: [0.0; MAX_UNISON], mph: [0.0; MAX_UNISON] }, OscState { ph: [0.0; MAX_UNISON], mph: [0.0; MAX_UNISON] }],
            jitter,
            sub_ph: [0.0; 2],
            noise: Noise::new(seed ^ 0x1234),
            choir_ph: [0.0; 2],
            vib: 0.0,
            formant: Formant::default(),
            metal: Delay::new(4096),
            metal_lp: 0.0,
            burst: 0.0,
            lad: [Ladder::default(); 2],
            f2f: [Formant::default(); 2],
            comb: [Delay::new(4096), Delay::new(4096)],
            comb_lp: [0.0; 2],
            rng,
        }
    }

    /// A voice that was idle starts clean: no filter or resonator memory from its last note, and fresh random phases.
    pub fn wake(&mut self, serial: u32) {
        for o in 0..2 {
            for k in 0..MAX_UNISON {
                let h = hash32(serial.wrapping_mul(131).wrapping_add((o * 32 + k) as u32).wrapping_add(self.age));
                self.osc[o].ph[k] = (h >> 8) as f32 / 16_777_216.0;
                self.osc[o].mph[k] = 0.0;
            }
        }
        self.sub_ph = [0.0; 2];
        self.choir_ph = [0.0, 0.31];
        self.lad = [Ladder::default(); 2];
        self.formant.reset();
        self.f2f = [Formant::default(); 2];
        self.metal.clear();
        self.comb[0].clear();
        self.comb[1].clear();
        self.metal_lp = 0.0;
        self.comb_lp = [0.0; 2];
    }

    pub fn strike(&mut self) {
        self.burst = 1.0;
    }

    /// Slow random walk in cents, scaled by the caller.
    pub fn step_drift(&mut self, dt: f32) -> f32 {
        self.drift_t -= dt;
        if self.drift_t <= 0.0 {
            self.drift_to = self.rng.bi();
            self.drift_t = 0.7 + 1.8 * self.rng.unit();
        }
        self.drift += (self.drift_to - self.drift) * (dt * 1.4).min(1.0);
        self.drift
    }

    fn render_osc(&mut self, w: usize, o: &OscCtl, tb: &Tables, sr: f32, n: usize, sl: &mut [f32; BS], sr_: &mut [f32; BS]) {
        if o.level <= 0.0001 || o.n == 0 {
            return;
        }
        let nu = o.n.min(MAX_UNISON);
        let g = o.level / (nu as f32).sqrt();
        let fmax = o.f * (o.det * 1.05 / 1200.0).exp2();
        let mip = mip_for(fmax, sr);
        let (b0, b1, wt) = match o.wave {
            2 => {
                let pos = o.table.clamp(0.0, 1.0) * (NFRAMES - 1) as f32;
                let f0 = (pos as usize).min(NFRAMES - 2);
                (Tables::base(f0, mip), Tables::base(f0 + 1, mip), pos - f0 as f32)
            }
            _ => (Tables::base(FRAME_SAW, mip), 0, 0.0),
        };
        let width = 0.05 + 0.9 * o.pw.clamp(0.0, 1.0);
        for k in 0..nu {
            let t = if nu == 1 { 0.0 } else { 2.0 * k as f32 / (nu - 1) as f32 - 1.0 };
            let cents = (t + 0.04 * self.jitter[k]) * o.det;
            let inc = o.f * (cents / 1200.0).exp2() / sr;
            let pan = (t * o.spread).clamp(-1.0, 1.0);
            let (wl, wr) = ((0.5 * (1.0 - pan)).sqrt() * g, (0.5 * (1.0 + pan)).sqrt() * g);
            let st = &mut self.osc[w];
            let mut ph = st.ph[k];
            match o.wave {
                0 => {
                    for s in 0..n {
                        ph += inc;
                        if ph >= 1.0 {
                            ph -= 1.0;
                        }
                        let x = tb.read(b0, ph);
                        sl[s] += wl * x;
                        sr_[s] += wr * x;
                    }
                }
                1 => {
                    for s in 0..n {
                        ph += inc;
                        if ph >= 1.0 {
                            ph -= 1.0;
                        }
                        let x = (tb.read(b0, ph) - tb.read(b0, wrap1(ph + width))) * 0.8;
                        sl[s] += wl * x;
                        sr_[s] += wr * x;
                    }
                }
                2 => {
                    for s in 0..n {
                        ph += inc;
                        if ph >= 1.0 {
                            ph -= 1.0;
                        }
                        let a = tb.read(b0, ph);
                        let b = tb.read(b1, ph);
                        let x = a + (b - a) * wt;
                        sl[s] += wl * x;
                        sr_[s] += wr * x;
                    }
                }
                _ => {
                    let minc = inc * o.fm_ratio;
                    let mut mph = st.mph[k];
                    let idx = o.fm_idx * (1.0 / TAU);
                    for s in 0..n {
                        ph += inc;
                        if ph >= 1.0 {
                            ph -= 1.0;
                        }
                        mph += minc;
                        if mph >= 1.0 {
                            mph -= mph.floor();
                        }
                        let m = tb.sin(mph);
                        let x = tb.sin(wrap1(ph + m * idx)) * 0.7;
                        sl[s] += wl * x;
                        sr_[s] += wr * x;
                    }
                    st.mph[k] = mph;
                }
            }
            st.ph[k] = ph;
        }
    }

    /// Renders `n` (<= BS) frames, adding the voice into `out_l` / `out_r`.
    pub fn render(&mut self, c: &VoiceCtl, tb: &Tables, sr: f32, n: usize, out_l: &mut [f32; BS], out_r: &mut [f32; BS]) {
        let mut sl = [0.0f32; BS];
        let mut sr_ = [0.0f32; BS];
        self.render_osc(0, &c.a, tb, sr, n, &mut sl, &mut sr_);
        self.render_osc(1, &c.b, tb, sr, n, &mut sl, &mut sr_);
        // mono layers
        let mut mono = [0.0f32; BS];
        if c.sub_level > 0.0001 {
            let (i1, i2) = (c.sub_f * 0.5 / sr, c.sub_f * 0.25 / sr);
            for s in 0..n {
                self.sub_ph[0] = wrap1(self.sub_ph[0] + i1);
                self.sub_ph[1] = wrap1(self.sub_ph[1] + i2);
                let x = tb.sin(self.sub_ph[0]) * (1.0 - c.sub_oct) + tb.sin(self.sub_ph[1]) * c.sub_oct;
                mono[s] += x * c.sub_level * 0.9;
            }
        }
        if c.noise_level > 0.0001 {
            for s in 0..n {
                mono[s] += self.noise.tick(c.noise_color) * c.noise_level * 0.5;
            }
        }
        if c.choir_level > 0.0001 {
            let mip = mip_for(c.choir_f * 1.02, sr);
            let base = Tables::base(FRAME_VOICE, mip);
            self.vib = wrap1(self.vib + 5.1 * n as f32 / sr);
            let vib = 1.0 + 0.004 * tb.sin(self.vib);
            let (i1, i2) = (c.choir_f * 1.004 * vib / sr, c.choir_f * 0.996 * vib / sr);
            for s in 0..n {
                self.choir_ph[0] = wrap1(self.choir_ph[0] + i1);
                self.choir_ph[1] = wrap1(self.choir_ph[1] + i2);
                let x = (tb.read(base, self.choir_ph[0]) + tb.read(base, self.choir_ph[1])) * 0.5;
                mono[s] += self.formant.tick(x, &c.choir) * c.choir_level;
            }
        }
        if c.metal_level > 0.0001 {
            let d = c.metal_delay.clamp(2.0, 4000.0);
            let ta = (0.08 + 0.9 * c.metal_tone).clamp(0.05, 1.0);
            for s in 0..n {
                let exc = self.noise.white() * (0.04 + self.burst * 0.9);
                self.burst *= 0.998;
                let fbv = self.metal.read(d);
                self.metal_lp = flush(self.metal_lp + (fbv - self.metal_lp) * ta);
                let y = exc + self.metal_lp * c.metal_fb;
                self.metal.push(flush(tanh_fast(y)));
                mono[s] += y * c.metal_level * (1.2 - c.metal_fb) * 0.5;
            }
        }
        // filters and amp
        let inv = 1.0 / n.max(1) as f32;
        for s in 0..n {
            let g = c.amp0 + (c.amp1 - c.amp0) * s as f32 * inv;
            let mut yl = self.lad[0].tick(sl[s] + mono[s], &c.lad, c.filt_mode);
            let mut yr = self.lad[1].tick(sr_[s] + mono[s], &c.lad, c.filt_mode);
            match c.f2_mode {
                1 => {
                    let fl = self.f2f[0].tick(yl, &c.f2_form);
                    let fr = self.f2f[1].tick(yr, &c.f2_form);
                    yl += (fl - yl) * c.f2_mix;
                    yr += (fr - yr) * c.f2_mix;
                }
                2 => {
                    let d = c.comb_delay.clamp(2.0, 4000.0);
                    let a = 0.55;
                    for (ch, y) in [&mut yl, &mut yr].into_iter().enumerate() {
                        let fbv = self.comb[ch].read(d);
                        self.comb_lp[ch] = flush(self.comb_lp[ch] + (fbv - self.comb_lp[ch]) * a);
                        let w = *y + self.comb_lp[ch] * c.comb_fb;
                        self.comb[ch].push(flush(tanh_fast(w)));
                        *y += (w * (1.0 - c.comb_fb * 0.5) - *y) * c.f2_mix;
                    }
                }
                _ => {}
            }
            out_l[s] += yl * g;
            out_r[s] += yr * g;
        }
    }
}
