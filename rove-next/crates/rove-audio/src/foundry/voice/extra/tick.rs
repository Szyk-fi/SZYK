use super::*;

impl Extra {
    pub(in crate::foundry::voice) fn tick(&mut self, sr: f32, vel: f32, rng: &mut Rng) -> f32 {
        match &mut self.eng {
            Kind::Off => 0.0,
            Kind::Str(s) => {
                let buf = &mut self.buf;
                let y = tap(buf, s.w, s.len);
                let mut v = (1.0 - s.b) * y + s.b * s.prev;
                s.prev = y;
                let mut extra = 0.0;
                match s.kind {
                    0 => {
                        let v0 = s.ap[0].tick(v);
                        v = s.ap[1].tick(v0);
                    }
                    1 => {
                        let a = v.abs();
                        if a > s.th {
                            let over = a - s.th;
                            v = v.signum() * (s.th + over * 0.3) + rng.bi() * over * 1.5 * s.amount;
                        }
                    }
                    _ => {
                        if v.abs() > s.th && rng.uni() < 0.02 * s.amount {
                            s.rattle = 1.0;
                        }
                        s.rattle = fz(s.rattle * 0.996);
                        extra = s.rbp.tick(rng.bi() * s.rattle).1 * 0.5 * s.amount;
                    }
                }
                buf[s.w] = fz(v * s.g);
                s.w = (s.w + 1) & (BUF - 1);
                // a rattling snare or paper on a hot pluck can stack past full scale; it saturates instead, as a buzzing
                // bridge does (tanh is linear at ordinary levels, so the plain string is unchanged in shape)
                (y * 0.75 + extra * 0.6).tanh() * 0.95
            }
            Kind::Dust(d) => {
                let mut imp = 0.0;
                if d.t < d.win {
                    d.next -= 1.0;
                    if d.next <= 0.0 {
                        let u = rng.uni().max(1e-6);
                        // regular (chaos 0) to exponential gaps (Poisson: Geiger counter, crackle)
                        d.next += d.period * ((1.0 - d.chaos) + d.chaos * -u.ln());
                        let dens = (1.0 - d.t as f32 / d.win as f32).powf(d.fade);
                        imp = (0.5 + 0.5 * rng.uni())
                            * dens
                            * if rng.next() & 1 == 0 { 1.0 } else { -1.0 };
                        if d.chaos > 0.05 {
                            let f = (d.base * 2f32.powf(d.chaos * 1.5 * rng.bi()))
                                .clamp(40.0, sr * 0.45);
                            d.bp.set(f, d.q, sr);
                        }
                    }
                }
                d.t = d.t.saturating_add(1);
                let (_, bp, _) = d.bp.tick(imp);
                (bp * 1.2 + imp * 0.25) * vel
            }
            Kind::Metal(mt) => {
                let mut s = 0.0;
                for i in 0..3 {
                    let mi = 2 * i + 1;
                    let mo = sin_cyc(mt.ph[mi] + mt.beta * mt.fb[i]);
                    mt.fb[i] = mo;
                    s += sin_cyc(mt.ph[2 * i] + mt.index * mo * 0.16);
                    mt.ph[2 * i] = (mt.ph[2 * i] + mt.inc[2 * i]).fract();
                    mt.ph[mi] = (mt.ph[mi] + mt.inc[mi]).fract();
                }
                mt.index = fz(mt.index * mt.idec);
                mt.amp = fz(mt.amp * mt.adec);
                s * mt.amp * vel * 0.3
            }
            Kind::Fric(f) => {
                let t = f.t;
                f.t = f.t.saturating_add(1);
                // the gesture: a rise and fall over its length (a hand that speeds up and slows down). The square root
                // gets the hand moving within a few milliseconds, as a stroke does, rather than easing in from rest
                let u = (t as f32 / f.dur.max(1) as f32).min(1.0);
                let gest = if t < f.dur {
                    (PI * u).sin().max(0.0).sqrt()
                } else {
                    0.0
                };
                // friction is driven, not struck: noise through a resonant band, ridges through a comb, slips that fall
                // in step with a body mode all pile up (a squeal) to several times one event's ring. The sum saturates
                // rather than running past full scale. The gains are chosen by test (peak < 1), not by ear.
                let y = match f.kind {
                    0 => {
                        f.env = if (t as f32) * f.att < 1.0 {
                            t as f32 * f.att
                        } else {
                            fz(f.env * f.dec)
                        };
                        let n = rng.bi();
                        let (_, b1, _) = f.f1.tick(n);
                        let (_, b2, _) = f.f2.tick(n);
                        (b1 + 0.6 * b2) * f.env * vel * 0.6
                    }
                    1 => {
                        let mut x = 0.0;
                        f.acc += f.rate * gest.max(0.02) / sr * (1.0 + f.grit * 0.8 * rng.bi());
                        if f.acc >= 1.0 {
                            f.acc -= 1.0;
                            f.sign = -f.sign;
                            x = f.sign * (0.4 + 0.6 * rng.uni()) * gest;
                        }
                        x += rng.bi() * 0.04 * gest * f.grit;
                        let buf = &mut self.buf;
                        let n = BUF;
                        let dl = f.d;
                        let y = tap(buf, f.w, dl);
                        let v = fz(x + y * f.fb);
                        buf[f.w] = v;
                        f.w = (f.w + 1) % n;
                        let (lp, _, _) = f.tone.tick(v);
                        lp * vel * 0.5
                    }
                    _ => {
                        let mut x = 0.0;
                        if t < f.dur {
                            f.acc += f.rate * gest.max(0.05) / sr;
                            // static friction gives way once the stretch passes its (jittered) threshold
                            if f.acc >= 1.0 {
                                let r = rng.uni();
                                x = f.acc.min(2.0) * (0.5 + 0.5 * r) * gest.max(0.2);
                                f.acc *= 0.05 + 0.3 * r * f.grit;
                                f.acc -= f.grit * 0.4 * rng.uni();
                            }
                        }
                        let a = f.body[0].tick(x);
                        let b = f.body[1].tick(x);
                        (a + 0.5 * b) * vel * 0.5
                    }
                };
                y.tanh() * 0.95
            }
            Kind::Spring(sp) => {
                let mut x = 0.0;
                if sp.burst > 0 {
                    sp.burst -= 1;
                    x = rng.bi() * 0.5;
                }
                sp.wait = sp.wait.saturating_sub(1);
                if sp.can {
                    let (line1, line2) = self.buf2.split_at_mut(BUF2 / 2);
                    let o1 = tap(line1, sp.w, sp.d1);
                    let o2 = tap(line2, sp.w, sp.d2);
                    sp.lp[0] = fz(sp.lp[0] + (o1 - sp.lp[0]) * sp.lpc);
                    sp.lp[1] = fz(sp.lp[1] + (o2 - sp.lp[1]) * sp.lpc);
                    let in1 = x + sp.g * (0.7 * sp.lp[0] + 0.3 * sp.lp[1]);
                    let in2 = x * 0.7 + sp.g * (0.3 * sp.lp[0] + 0.7 * sp.lp[1]);
                    let d = sp.drive;
                    line1[sp.w] = fz((in1 * d).tanh() / d);
                    line2[sp.w] = fz((in2 * d).tanh() / d);
                    sp.w = (sp.w + 1) & (BUF2 / 2 - 1);
                    (o1 + o2) * 0.5 * vel
                } else {
                    let o = tap(&self.buf, sp.w, sp.d1);
                    let mut v = o;
                    for a in sp.ap.iter_mut() {
                        v = a.tick(v);
                    }
                    sp.lp[0] = fz(sp.lp[0] + (v - sp.lp[0]) * sp.lpc);
                    self.buf[sp.w] = fz(x + sp.lp[0] * sp.g);
                    sp.w = (sp.w + 1) & (BUF - 1);
                    // a gentle high-pass: a tank's transducers pass little bass
                    sp.hp = fz(sp.hp + (v - sp.hp) * 0.01);
                    // a kicked tank shakes its output transducer at once as well as down the spring
                    (v - sp.hp + 0.3 * x) * vel * 0.9
                }
            }
            Kind::Glitch(g) => {
                let t = g.t;
                g.t = g.t.saturating_add(1);
                let total = g.slice * g.reps;
                if t >= total {
                    0.0
                } else {
                    let k = t % g.slice;
                    let rep = t / g.slice;
                    let raw = if rep == 0 {
                        let env = 1.0 - k as f32 / g.slice as f32;
                        let s = match g.wave {
                            0 => sin_cyc(g.ph),
                            1 => {
                                if g.ph.fract() < 0.5 {
                                    0.7
                                } else {
                                    -0.7
                                }
                            }
                            2 => rng.bi(),
                            _ => sin_cyc(g.ph * (1.0 + 3.0 * env)),
                        };
                        g.ph = (g.ph + g.inc).fract();
                        let v = s * env;
                        self.buf[k as usize] = v;
                        v
                    } else {
                        if k == 0 {
                            g.lvl *= 0.8;
                        }
                        self.buf[k as usize] * g.lvl
                    };
                    // a few samples of fade at each slice end: the stutter's own click, tamed
                    let edge = ((g.slice - k).min(k + 1) as f32 / 24.0).min(1.0);
                    // sample-rate reduction (hold) and bit reduction
                    if g.hcount == 0 {
                        g.held = (raw * g.q).round() / g.q;
                    }
                    g.hcount = (g.hcount + 1) % g.hold.max(1);
                    g.held * edge * vel * 0.8
                }
            }
        }
    }
}
