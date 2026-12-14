use super::*;

impl Extra {
    pub(in crate::foundry::voice) fn prepare(&mut self, hit: Hit, sr: f32, rng: &mut Rng) {
        let m = hit.material;
        let size = hit.size;
        let damp = hit.damp;
        let grit = hit.grit;
        let freq = hit.frequency;
        let vel = hit.velocity;
        let nyq = sr * 0.45;
        self.eng = match hit.source {
            Source::String => {
                let mut s = KString {
                    kind: if m < 0.34 {
                        0
                    } else if m < 0.67 {
                        1
                    } else {
                        2
                    },
                    amount: grit,
                    ..KString::default()
                };
                let f0 = freq * 2f32.powf(-(size - 0.5));
                s.len = (sr / f0).clamp(4.0, (BUF - 4) as f32);
                let t60 = (0.25 + 4.0 * size) * (1.0 - 0.9 * damp);
                s.g = 10f32.powf(-3.0 / (t60 * f0));
                s.b = 0.15 + 0.35 * damp;
                if s.kind == 0 {
                    let a = -(0.25 + 0.5 * grit);
                    s.ap = [
                        Ap1 {
                            a,
                            ..Ap1::default()
                        },
                        Ap1 {
                            a,
                            ..Ap1::default()
                        },
                    ];
                }
                s.th = 0.12 * vel.max(0.2) * (1.0 - 0.7 * grit);
                s.rbp.set(2600.0 + 1800.0 * rng.uni(), 6.0, sr);
                // pluck: low-passed noise over one period, brighter when harder, then its mean taken out (no DC)
                let n = s.len.ceil() as usize + 1;
                let c = 0.15 + 0.8 * vel;
                let mut lp = 0.0;
                let mut mean = 0.0;
                for value in &mut self.buf[..n] {
                    lp += (rng.bi() - lp) * c;
                    *value = lp * vel;
                    mean += lp * vel;
                }
                mean /= n as f32;
                for value in &mut self.buf[..n] {
                    *value -= mean;
                }
                self.buf[n..].fill(0.0);
                s.w = n & (BUF - 1);
                Kind::Str(s)
            }
            Source::Dust => {
                let rate = 20.0 * 2_f32.powf(m * 7.0) * (0.6 + 0.6 * vel);
                let mut d = Dust {
                    win: ((0.03 + 1.6 * size * size) * sr) as u32,
                    period: sr / rate,
                    fade: 1.0 + 5.0 * damp,
                    chaos: grit,
                    base: freq,
                    q: 3.0 + 9.0 * (1.0 - grit),
                    ..Dust::default()
                };
                d.bp.set(freq, d.q, sr);
                Kind::Dust(d)
            }
            Source::Metal => {
                let mut mt = Metal::default();
                // carriers at inharmonic ratios; the modulators sit at RATIO times the carrier
                let car = [1.0f32, 1.483, 2.137];
                let mr = 1.0 + std::f32::consts::SQRT_2 * (0.5 + 1.5 * m);
                for (i, ratio) in car.iter().copied().enumerate() {
                    let jit = 1.0 + 0.01 * grit * rng.bi();
                    mt.inc[2 * i] = (freq * ratio * jit / sr).min(0.45);
                    mt.inc[2 * i + 1] = (freq * ratio * mr * jit / sr).min(0.45);
                    mt.ph[2 * i] = 0.0;
                    mt.ph[2 * i + 1] = rng.uni();
                }
                mt.beta = 0.6 * grit;
                mt.index = 1.0 + 5.0 * vel;
                mt.idec = decay_gain(0.03 + 0.4 * size, sr);
                mt.amp = 1.0;
                mt.adec = decay_gain((0.12 + 3.0 * size) * (1.0 - 0.9 * damp), sr);
                Kind::Metal(mt)
            }
            Source::Friction => {
                let mut f = Friction {
                    kind: if m < 0.34 {
                        0
                    } else if m < 0.67 {
                        1
                    } else {
                        2
                    },
                    grit,
                    ..Friction::default()
                };
                f.dur = ((0.08 + 1.4 * size) * sr) as u32;
                match f.kind {
                    0 => {
                        let f1 = (freq * 1.5).clamp(150.0, 3500.0);
                        f.f1.set(f1, 4.0 + 6.0 * (1.0 - grit), sr);
                        f.f2.set((f1 * (2.4 + grit)).min(nyq), 5.0, sr);
                        f.att = 1.0 / ((0.004 + 0.15 * size) * sr);
                        f.dec = decay_gain((0.05 + 1.0 * size) * (1.0 - 0.85 * damp), sr);
                    }
                    1 => {
                        // ridges at a quarter of the pitch, through a comb at the pitch
                        f.rate = (freq / 4.0).clamp(15.0, 800.0) * (0.5 + vel);
                        f.d = (sr / freq).clamp(2.0, (BUF - 4) as f32);
                        f.fb = 0.88 * (1.0 - 0.5 * damp);
                        f.tone.set((freq * 6.0).min(nyq), 0.7, sr);
                        self.buf.fill(0.0);
                    }
                    _ => {
                        // slips per second at full speed
                        f.rate = (6.0 + 140.0 * ((m - 0.67) / 0.33).clamp(0.0, 1.0)) * (0.5 + vel);
                        f.body[0].set(freq, 0.04 + 0.3 * (1.0 - damp), sr);
                        f.body[1].set((freq * 2.73).min(nyq), 0.03 + 0.15 * (1.0 - damp), sr);
                    }
                }
                f.sign = 1.0;
                Kind::Fric(f)
            }
            Source::Spring => {
                let mut sp = Spring {
                    can: m >= 0.5,
                    ..Spring::default()
                };
                let t60 = (0.3 + 3.0 * size) * (1.0 - 0.9 * damp);
                if sp.can {
                    sp.d1 = (sr / freq).clamp(4.0, (BUF2 / 2 - 4) as f32 / 1.47);
                    sp.d2 = sp.d1 * (1.37 + 0.1 * grit);
                    sp.drive = 1.0 + 3.0 * grit;
                } else {
                    // 25 to 70 ms, nudged by the pitch
                    let d = (0.025 + 0.045 * size) * (174.61 / freq).clamp(0.5, 2.0);
                    sp.d1 = (d * sr).clamp(8.0, (BUF - 4) as f32);
                    sp.d2 = 0.0;
                    let a = 0.55 + 0.2 * grit;
                    sp.ap.fill(Ap1 {
                        a,
                        ..Ap1::default()
                    });
                    sp.drive = 1.0;
                }
                sp.g = 10f32.powf(-3.0 * sp.d1 / (t60 * sr));
                sp.lpc = 1.0 - (-2.0 * PI * (500.0 + 6000.0 * (1.0 - damp)) / sr).exp();
                sp.burst = (0.002 * sr) as u32;
                sp.wait = sp.d1.max(sp.d2) as u32 + sp.burst + 2;
                self.buf.fill(0.0);
                self.buf2.fill(0.0);
                Kind::Spring(sp)
            }
            Source::Glitch => {
                let mut g = Glitch {
                    wave: ((m * 4.0) as u8).min(3),
                    ..Glitch::default()
                };
                g.slice = (((0.004 + 0.08 * size) * sr) as u32).clamp(16, BUF as u32 - 1);
                g.reps = 1 + (damp * 7.0).round() as u32;
                g.inc = freq / sr;
                g.hold = 1 + (grit * grit * 24.0) as u32;
                g.q = 2f32.powf(15.0 - 12.0 * grit);
                g.lvl = 1.0;
                Kind::Glitch(g)
            }
            _ => Kind::Off,
        };
    }
}
