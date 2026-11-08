//! The wavetable oscillator (see `osc.rs` for the parameter conventions).
use super::common::*;
use super::osc::OscIn;
use super::tables::{self, Table, FRAMES, TABLE_COUNT};


/// Generic parameters: 0 table, 1 position, 2 travel, 3 travel mode, 4 limit/wrap, 5 phase,
/// 6 noisy, 7 spectrum, 8 brilliance, 9 spectrum keytrack, 10 mode, 11 position interpolation,
/// 12 sync division, 13 bend.
pub struct Wt {
    phase: f32,
    travel: f32,
    dir: f32,
    done: bool,
    table: usize,
    old_table: usize,
    xfade: f32,
    g: [f32; 2],
    rng: Rng,
    noise_lp: f32,
    drift: f32,
}

pub const SYNC_DIVS: [f32; 16] = [0.25, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0, 12.0, 16.0, 32.0, 64.0, 128.0, 256.0, 1024.0];

impl Wt {
    pub fn new(seed: u32) -> Wt {
        Wt { phase: 0.0, travel: 0.0, dir: 1.0, done: false, table: 0, old_table: 0, xfade: 0.0, g: [0.0, 0.5], rng: Rng::new(seed), noise_lp: 0.0, drift: 0.0 }
    }

    #[inline]
    fn hann(u: f32) -> f32 {
        // u in 0..2 -> 0..1..0
        0.5 - 0.5 * (PI * u).cos()
    }

    /// One wave read at table position `pos` (frames, fractional).
    #[inline]
    fn read_pos(t: &Table, pos: f32, mip: usize, phase: f32, interp: usize) -> f32 {
        let p = pos.clamp(0.0, (FRAMES - 1) as f32);
        let f0 = p as usize;
        let fr = p - f0 as f32;
        match interp {
            0 => t.read((p + 0.5) as usize, mip, phase),
            1 => {
                let f1 = (f0 + 1).min(FRAMES - 1);
                lerp(t.read(f0, mip, phase), t.read(f1, mip, phase), fr)
            }
            2 => {
                let f1 = (f0 + 1).min(FRAMES - 1);
                let w = 0.5 - 0.5 * (PI * fr).cos();
                lerp(t.read(f0, mip, phase), t.read(f1, mip, phase), w)
            }
            3 => {
                let fm = f0.saturating_sub(1);
                let f1 = (f0 + 1).min(FRAMES - 1);
                let f2 = (f0 + 2).min(FRAMES - 1);
                let (y0, y1, y2, y3) = (t.read(fm, mip, phase), t.read(f0, mip, phase), t.read(f1, mip, phase), t.read(f2, mip, phase));
                let c1 = 0.5 * (y2 - y0);
                let c2 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
                let c3 = 0.5 * (y3 - y0) + 1.5 * (y1 - y2);
                ((c3 * fr + c2) * fr + c1) * fr + y1
            }
            _ => {
                // Coarse: eight steps across the table, each blended smoothly into the next.
                let q = p / 8.0;
                let a = q as usize;
                let u = q - a as f32;
                let s = u * u * (3.0 - 2.0 * u);
                let fa = (a * 8).min(FRAMES - 1);
                let fb = ((a + 1) * 8).min(FRAMES - 1);
                lerp(t.read(fa, mip, phase), t.read(fb, mip, phase), s)
            }
        }
    }

    pub fn render(&mut self, i: &OscIn, l: &mut [f32], r: &mut [f32]) {
        let bank = tables::bank();
        let tsel = ((i.p[0] * (TABLE_COUNT - 1) as f32) + 0.5) as usize;
        if tsel != self.table {
            self.old_table = self.table;
            self.table = tsel;
            self.xfade = 1.0;
        }
        if i.trigger {
            if i.retrig_phase {
                self.phase = i.p[5].fract();
            }
            self.travel = 0.0;
            self.dir = 1.0;
            self.done = false;
        }
        let n = l.len();
        let dt = (i.freq / i.sr).clamp(1e-6, 0.45);
        // ---- table position
        let base = i.p[1] * (FRAMES - 1) as f32;
        let tr = i.p[2] * 2.0 - 1.0;
        let mode = ((i.p[3] * 5.0) + 0.5) as usize;
        let speed = tr * tr.abs() * 200.0; // frames per second
        let wrap = i.p[4] > 0.5;
        let mut pos = base;
        let span = (FRAMES - 1) as f32;
        match mode {
            0 => {
                // Cycle
                self.travel += speed * n as f32 / i.sr;
                pos = (base + self.travel).rem_euclid(span + 1e-3);
            }
            1 => {
                pos = (base + speed * i.time).rem_euclid(span + 1e-3);
            }
            2 => {
                // Sync: one full pass in `div` beats, direction by the travel sign.
                let div = SYNC_DIVS[((i.p[12] * 15.0) + 0.5) as usize];
                let cyc = (i.beat / div as f64).fract() as f32;
                pos = (base + if tr >= 0.0 { cyc } else { 1.0 - cyc } * span * tr.abs().max(0.05)).rem_euclid(span + 1e-3);
            }
            3 => {
                if !self.done {
                    self.travel += speed * n as f32 / i.sr;
                }
                pos = base + self.travel;
                if (speed >= 0.0 && pos >= span) || (speed < 0.0 && pos <= 0.0) {
                    self.done = true;
                    pos = pos.clamp(0.0, span);
                    self.travel = pos - base;
                }
            }
            4 => {
                self.travel += speed * self.dir * n as f32 / i.sr;
                pos = base + self.travel;
                if pos > span {
                    self.dir = -1.0;
                    self.travel -= 2.0 * (pos - span);
                    pos = base + self.travel;
                } else if pos < 0.0 {
                    self.dir = 1.0;
                    self.travel -= 2.0 * pos;
                    pos = base + self.travel;
                }
            }
            _ => {
                let t = i.time * speed;
                let x = (base + t).rem_euclid(2.0 * span);
                pos = if x > span { 2.0 * span - x } else { x };
            }
        }
        // Positions pushed out of range by modulation either wrap or stick to the end.
        pos = if wrap { pos.rem_euclid(span + 1.0) } else { pos.clamp(0.0, span) };
        let interp = ((i.p[11] * 4.0) + 0.5) as usize;
        // ---- spectrum / brilliance
        let spec = i.p[7] * 2.0 - 1.0;
        let speckey = i.p[9];
        let mut k = 2.0f32.powf(spec * 1.5);
        k *= (261.63 / i.freq.max(20.0)).powf(1.0 - speckey);
        let formant = (k - 1.0).abs() > 0.02;
        let bril = i.p[8] * 2.0 - 1.0;
        let wmode = ((i.p[10] * 3.0) + 0.5) as usize;
        let noisy = i.p[6];
        let bend = i.p[13] * 2.0 - 1.0;
        let mut mip = Table::mip_for(dt);
        match wmode {
            1 => mip = mip.max(2),
            3 => mip = mip.max(1),
            _ => {}
        }
        // The formant path reads a stretched copy of the cycle, so keep headroom against aliasing.
        if formant && k > 1.0 {
            mip = Table::mip_for(dt * k).max(mip);
        }
        let dark = (mip + 2).min(tables::MIPS - 1);
        let tab = &bank[self.table];
        let old = &bank[self.old_table];
        let drift = &mut self.drift;
        for s in 0..n {
            // phase and its distortions
            self.phase += dt * (1.0 + noisy * 0.02 * self.rng.next());
            if self.phase >= 1.0 {
                self.phase -= 1.0;
            }
            let mut ph = self.phase;
            if bend > 0.01 {
                ph = ph.powf(1.0 + 3.0 * bend);
            } else if bend < -0.01 {
                ph = 1.0 - (1.0 - ph).powf(1.0 - 3.0 * bend);
            }
            let rd = |t: &Table, pos: f32, ph: f32, mip: usize| -> f32 { Wt::read_pos(t, pos, mip, ph, interp) };
            let mut y;
            if formant {
                // Two Hann grains of two periods each, half a grain apart, reading the cycle at rate k.
                self.g[0] += dt;
                self.g[1] += dt;
                if self.g[0] >= 2.0 {
                    self.g[0] -= 2.0;
                }
                if self.g[1] >= 2.0 {
                    self.g[1] -= 2.0;
                }
                y = 0.0;
                for gi in 0..2 {
                    let u = self.g[gi];
                    let w = Wt::hann(u);
                    let rp = (u * k + ph).fract();
                    y += w * rd(tab, pos, rp, mip);
                }
            } else {
                y = rd(tab, pos, ph, mip);
            }
            if bril.abs() > 0.01 {
                let d = if formant { y } else { rd(tab, pos, ph, dark) };
                if bril > 0.0 {
                    y += bril * 1.5 * (y - d);
                } else {
                    y = lerp(y, d, -bril);
                }
            }
            if self.xfade > 0.0 {
                let yo = rd(old, pos, ph, mip);
                y = lerp(y, yo, self.xfade);
                self.xfade = (self.xfade - 1.0 / (0.006 * i.sr)).max(0.0);
            }
            match wmode {
                1 => {
                    // Legacy: a 10-bit read of a shorter table, the way early wavetable chips sounded.
                    y = (y * 512.0).round() / 512.0;
                }
                2 => {
                    // Harsh: bite and saturation.
                    y = sat(y * 2.4) * 0.85;
                }
                3 => {
                    // Dirty: a coarse, noisy converter.
                    let n = self.rng.next() * (1.0 / 96.0);
                    y = ((y + n) * 64.0).round() / 64.0;
                }
                _ => {}
            }
            if noisy > 0.0 {
                self.noise_lp += 0.3 * (self.rng.next() - self.noise_lp);
                y += noisy * 0.25 * self.noise_lp;
            }
            *drift = 0.0;
            l[s] += y;
            r[s] += y;
        }
        let _ = old;
    }
}


#[cfg(test)]
mod tests {
    use super::super::osc::tests::*;
    use super::super::osc::*;

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len() as f32).sqrt()
    }

    fn wt(freq: f32) -> OscIn<'static> {
        let mut inp = base_in(freq);
        inp.p = [0.0; NP];
        inp.p[0] = 5.0 / 33.0; // "Resonant"
        inp.p[1] = 0.3;
        inp.p[2] = 0.5; // no travel
        inp.p[3] = 0.8; // ping-pong
        inp.p[4] = 0.0;
        inp.p[7] = 0.5; // spectrum neutral
        inp.p[8] = 0.5;
        inp.p[9] = 1.0;
        inp.p[10] = 0.0;
        inp.p[11] = 0.25;
        inp.p[13] = 0.5;
        inp
    }

    #[test]
    fn it_plays_the_requested_pitch_across_the_keyboard() {
        for &f in &[55.0f32, 220.0, 880.0, 3520.0] {
            let mut o = Osc::new(1);
            let mut inp = wt(f);
            inp.p[0] = 0.0; // Sine > Saw
            inp.p[1] = 0.0; // pure sine frame
            let x = run(&mut o, MODEL_WAVETABLE, &mut inp, 800);
            assert!((peak_hz(&x, 48000.0) - f).abs() < f * 0.01 + 1.0, "{f}");
        }
    }

    #[test]
    fn the_position_changes_the_timbre_and_the_table_selects_a_different_sound() {
        let mut o = Osc::new(1);
        let mut a = wt(110.0);
        a.p[1] = 0.0;
        let x0 = run(&mut o, MODEL_WAVETABLE, &mut a, 600);
        let mut o2 = Osc::new(1);
        let mut b = wt(110.0);
        b.p[1] = 1.0;
        let x1 = run(&mut o2, MODEL_WAVETABLE, &mut b, 600);
        let d: f32 = x0.iter().zip(&x1).map(|(p, q)| (p - q).abs()).sum::<f32>() / x0.len() as f32;
        assert!(d > 0.05, "{d}");
        let mut o3 = Osc::new(1);
        let mut c = wt(110.0);
        c.p[0] = 20.0 / 33.0;
        let x2 = run(&mut o3, MODEL_WAVETABLE, &mut c, 600);
        let d2: f32 = x0.iter().zip(&x2).map(|(p, q)| (p - q).abs()).sum::<f32>() / x0.len() as f32;
        assert!(d2 > 0.05);
    }

    #[test]
    fn travel_moves_through_the_table_and_one_shot_stops_at_the_end() {
        let mut o = Osc::new(1);
        let mut inp = wt(100.0);
        inp.p[2] = 1.0; // fast forward
        inp.p[3] = 0.6; // one shot
        inp.p[1] = 0.0;
        let all = run(&mut o, MODEL_WAVETABLE, &mut inp, 2300);
        let diff = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(p, q)| (p - q).abs()).sum::<f32>();
        let early = &all[..1600];
        let late2 = &all[all.len() - 3200..];
        assert!(rms(early) > 0.1 && rms(late2) > 0.1);
        // once at the end the output is periodic: two successive 100 Hz cycles are identical
        let p = 480usize;
        assert!(diff(&late2[p..2 * p], &late2[2 * p..3 * p]) / (p as f32) < 0.05, "settled");
        // and while travelling it was not
        assert!(diff(&all[480..960], &all[960..1440]) / (p as f32) > 0.01, "moving");
    }

    #[test]
    fn spectrum_shifting_moves_the_formants_but_keeps_the_pitch() {
        let mut o = Osc::new(1);
        let mut inp = wt(165.0);
        inp.p[0] = 3.0 / 33.0; // Vowels
        inp.p[1] = 0.1;
        inp.p[7] = 0.5;
        let a = run(&mut o, MODEL_WAVETABLE, &mut inp, 900);
        let mut o2 = Osc::new(1);
        inp.p[7] = 0.9;
        let b = run(&mut o2, MODEL_WAVETABLE, &mut inp, 900);
        let centroid = |x: &[f32]| {
            let s = spectrum(x);
            let (mut n, mut d) = (0.0f32, 0.0f32);
            for (k, v) in s.iter().enumerate().take(1500) {
                n += k as f32 * v;
                d += v;
            }
            n / d
        };
        assert!(centroid(&b) > centroid(&a) * 1.1, "{} -> {}", centroid(&a), centroid(&b));
        assert!((peak_hz(&b, 48000.0) - 165.0).abs() < 3.0 || (peak_hz(&b, 48000.0) / 165.0).fract() < 0.05 || (peak_hz(&b, 48000.0) / 165.0).fract() > 0.95);
    }

    #[test]
    fn all_modes_interpolations_and_travel_modes_stay_finite_and_bounded() {
        for mode in 0..4 {
            for interp in 0..5 {
                for tm in 0..6 {
                    let mut o = Osc::new(7);
                    let mut inp = wt(440.0);
                    inp.p[10] = mode as f32 / 3.0;
                    inp.p[11] = interp as f32 / 4.0;
                    inp.p[3] = tm as f32 / 5.0;
                    inp.p[2] = 0.8;
                    inp.p[6] = 0.3;
                    let x = run(&mut o, MODEL_WAVETABLE, &mut inp, 300);
                    assert!(x.iter().all(|v| v.is_finite() && v.abs() < 4.0), "mode {mode} interp {interp} travel {tm}");
                    assert!(rms(&x) > 0.02);
                }
            }
        }
    }
}
