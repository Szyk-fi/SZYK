//! The pure logic behind ACID LAB's instrument-grade screen: truthful meter scaling with peak hold, the ladder filter's
//! response curve, a UI-side copy of the filter envelope (so the curve can move with the notes), the compressor and drive
//! transfer curves, and the song timeline's layout and hit-testing. Nothing here touches the canvas or the audio thread.

use super::dsp::tanh_fast;

// ---------------------------------------------------------------- meters

/// The bottom of every meter scale in dB.
pub const METER_FLOOR_DB: f32 = -48.0;
/// Meter positions where the green zone ends (-12 dB) and the amber zone ends (-3 dB).
pub const GREEN_TO: f32 = 0.75;
pub const AMBER_TO: f32 = 0.9375;

/// Linear level to dB (floored at -100).
pub fn level_db(lin: f32) -> f32 {
    if lin.is_finite() && lin > 1e-5 {
        20.0 * lin.log10()
    } else {
        -100.0
    }
}
/// Linear level to a 0..1 position on a -48..0 dB scale.
pub fn meter_pos(lin: f32) -> f32 {
    ((level_db(lin) - METER_FLOOR_DB) / -METER_FLOOR_DB).clamp(0.0, 1.0)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Zone {
    Green,
    Amber,
    Red,
}
pub fn zone_of(pos: f32) -> Zone {
    if pos <= GREEN_TO {
        Zone::Green
    } else if pos <= AMBER_TO {
        Zone::Amber
    } else {
        Zone::Red
    }
}

/// A meter with a fast-attack, smooth-release bar and a held peak tick (positions on the 0..1 meter scale).
#[derive(Clone, Copy, Debug, Default)]
pub struct PeakHold {
    pub level: f32,
    pub peak: f32,
    hold_left: f32,
}
impl PeakHold {
    pub const FALL: f32 = 1.8;
    pub const HOLD_S: f32 = 1.2;
    pub const PEAK_FALL: f32 = 0.6;
    /// Feed the new reading (a meter position) and the time since the last one.
    pub fn update(&mut self, pos: f32, dt: f32) {
        let pos = if pos.is_finite() { pos.clamp(0.0, 1.0) } else { 0.0 };
        let dt = dt.clamp(0.0, 0.25);
        if pos >= self.level {
            self.level = pos;
        } else {
            self.level = (self.level - Self::FALL * dt).max(pos);
        }
        if self.level >= self.peak {
            self.peak = self.level;
            self.hold_left = Self::HOLD_S;
        } else if self.hold_left > 0.0 {
            self.hold_left -= dt;
        } else {
            self.peak = (self.peak - Self::PEAK_FALL * dt).max(self.level);
        }
    }
    pub fn peak_db(&self) -> f32 {
        METER_FLOOR_DB + self.peak * -METER_FLOOR_DB
    }
}

// ---------------------------------------------------------------- filter

/// Magnitude in dB at `f` Hz of the four-pole ladder with cutoff `fc` and feedback `k`, including the engine's input
/// make-up gain (1 + 0.45 k). The same transfer function the audio filter solves, drawn as a curve.
pub fn ladder_db(f: f32, fc: f32, k: f32) -> f32 {
    let w = f / fc.max(1.0);
    let (mut zr, mut zi) = (1.0f32, 0.0f32);
    for _ in 0..4 {
        let (nr, ni) = (zr - zi * w, zr * w + zi);
        zr = nr;
        zi = ni;
    }
    let (dr, di) = (zr + k, zi);
    let mag = (1.0 + 0.45 * k) / (dr * dr + di * di).sqrt().max(1e-4);
    20.0 * mag.log10()
}

/// The bass filter envelope as the engine runs it, kept on the UI side so the curve can follow the sequence.
#[derive(Clone, Copy, Debug)]
pub struct EnvSim {
    pub fenv: f32,
    pub acc_cap: f32,
    pub accented: bool,
}
impl Default for EnvSim {
    fn default() -> Self {
        EnvSim { fenv: 0.0, acc_cap: 0.0, accented: false }
    }
}
impl EnvSim {
    /// A new note starts (a slid note keeps the envelope running).
    pub fn trigger(&mut self, accent: bool, slide: bool) {
        if slide {
            if accent {
                self.accented = true;
            }
        } else {
            self.fenv = 1.0;
            self.accented = accent;
            if accent {
                self.acc_cap += (1.0 - self.acc_cap) * 0.45;
            }
        }
    }
    /// Advance by `dt` seconds with the bass's decay time in seconds.
    pub fn tick(&mut self, dt: f32, decay_s: f32) {
        let dt = dt.clamp(0.0, 0.25);
        let dec = if self.accented { (decay_s * 0.4).max(0.03) } else { decay_s.max(0.03) };
        self.fenv *= (-dt / (dec * 0.45)).exp();
        self.acc_cap *= (-dt / 0.6).exp();
        if self.fenv < 1e-4 {
            self.fenv = 0.0;
        }
    }
    /// How many octaves the cutoff is swept up right now (envmod in octaves, accent in 0..1).
    pub fn octaves(&self, envmod: f32, accent: f32) -> f32 {
        let acc = if self.accented { accent } else { 0.0 };
        (envmod * self.fenv * (1.0 + 0.7 * acc) + acc * 1.6 * (0.35 + self.acc_cap)).clamp(0.0, 9.0)
    }
    /// The cutoff in Hz right now.
    pub fn cutoff(&self, base: f32, envmod: f32, accent: f32) -> f32 {
        base * self.octaves(envmod, accent).exp2()
    }
}

/// Lowest note, and how many semitones, of the window the piano roll shows (at least an octave, with a semitone of air).
pub fn pitch_window(notes: &[u8]) -> (i32, i32) {
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for &n in notes {
        lo = lo.min(n as i32);
        hi = hi.max(n as i32);
    }
    if lo > hi {
        return (36, 13);
    }
    lo -= 1;
    hi += 1;
    let mut span = hi - lo + 1;
    if span < 13 {
        lo -= (13 - span) / 2;
        span = 13;
    }
    (lo.max(0), span)
}

// ---------------------------------------------------------------- transfer curves

/// Compressor output level (dB) for an input level (dB): a 6 dB soft knee around the threshold, as the engine does.
pub fn comp_out_db(in_db: f32, thresh_db: f32, ratio: f32) -> f32 {
    let over = in_db - thresh_db;
    let k = 1.0 - 1.0 / ratio.max(1.0);
    let red = if over <= -3.0 {
        0.0
    } else if over < 3.0 {
        let t = over + 3.0;
        k * t * t / 12.0
    } else {
        k * over
    };
    in_db - red
}
/// The drive bus's waveshaper.
pub fn drive_curve(x: f32, gain: f32) -> f32 {
    0.8 * tanh_fast(x * gain)
}
/// Level of each echo tap (1.0 is the first repeat) for a feedback amount.
pub fn delay_taps(fb: f32) -> [f32; 8] {
    let mut t = [0.0; 8];
    let mut a = 1.0;
    for v in t.iter_mut() {
        *v = a;
        a *= fb.clamp(0.0, 0.99);
    }
    t
}

// ---------------------------------------------------------------- song timeline

/// Lay sections out left to right across `width` pixels, proportional to their length in steps but never narrower than
/// `min_w`. Returns (x offset, width) for each section that fits (as many as `width / min_w` at most).
pub fn timeline_blocks(steps: &[usize], width: i32, min_w: i32) -> Vec<(i32, i32)> {
    let n = steps.len().min((width / min_w.max(1)).max(1) as usize);
    if n == 0 {
        return Vec::new();
    }
    let st: Vec<f32> = steps[..n].iter().map(|s| (*s).max(1) as f32).collect();
    let mut fixed = vec![false; n];
    let mut w = vec![min_w as f32; n];
    loop {
        let fixed_n = fixed.iter().filter(|f| **f).count() as i32;
        let free_w = (width - fixed_n * min_w) as f32;
        let free_total: f32 = (0..n).filter(|i| !fixed[*i]).map(|i| st[i]).sum();
        let mut changed = false;
        for i in 0..n {
            if !fixed[i] {
                w[i] = st[i] * free_w / free_total.max(1.0);
                if w[i] < min_w as f32 {
                    fixed[i] = true;
                    w[i] = min_w as f32;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    let mut out = Vec::with_capacity(n);
    let mut x = 0;
    for i in 0..n {
        let wi = if i + 1 == n { width - x } else { w[i].round() as i32 };
        out.push((x, wi.max(1)));
        x += wi;
    }
    out
}
/// Which block a pixel offset falls in.
pub fn timeline_hit(blocks: &[(i32, i32)], x: i32) -> Option<usize> {
    blocks.iter().position(|(bx, bw)| x >= *bx && x < bx + bw)
}
/// How far through a section the playhead is, 0..1: repeat `rep` of `reps`, at `step` of a pattern `len` steps long.
pub fn section_progress(rep: u32, reps: u32, step: u32, len: usize) -> f32 {
    let (len, reps) = (len.max(1) as f32, reps.max(1) as f32);
    ((rep as f32 * len + (step as f32).min(len - 1.0)) / (len * reps)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meter_scale_runs_minus_48_to_0_db_with_three_zones() {
        assert_eq!(meter_pos(0.0), 0.0);
        assert!((meter_pos(1.0) - 1.0).abs() < 1e-6);
        assert!((meter_pos(0.251_188_6) - GREEN_TO).abs() < 1e-3, "-12 dB sits at the end of green");
        assert!((meter_pos(0.707_945_8) - AMBER_TO).abs() < 1e-3, "-3 dB sits at the end of amber");
        assert_eq!(zone_of(0.5), Zone::Green);
        assert_eq!(zone_of(0.8), Zone::Amber);
        assert_eq!(zone_of(0.99), Zone::Red);
        assert_eq!(meter_pos(f32::NAN), 0.0);
        assert_eq!(meter_pos(10.0), 1.0);
    }

    #[test]
    fn peak_hold_jumps_up_holds_then_falls() {
        let mut p = PeakHold::default();
        p.update(0.9, 1.0 / 60.0);
        assert_eq!((p.level, p.peak), (0.9, 0.9));
        // the bar falls at once, the tick stays for the hold time
        for _ in 0..30 {
            p.update(0.1, 1.0 / 60.0);
        }
        assert!(p.level < 0.9 && p.level >= 0.1);
        assert_eq!(p.peak, 0.9, "held for half a second");
        for _ in 0..60 {
            p.update(0.1, 1.0 / 60.0);
        }
        assert!(p.peak < 0.9, "after the hold time the tick starts falling");
        assert!(p.peak >= p.level, "the tick never drops below the bar");
        for _ in 0..600 {
            p.update(0.1, 1.0 / 60.0);
        }
        assert!((p.peak - 0.1).abs() < 1e-4 && (p.level - 0.1).abs() < 1e-4);
        // a new, higher peak re-arms the hold
        p.update(0.5, 0.0);
        assert_eq!(p.peak, 0.5);
        assert!((p.peak_db() - (-24.0)).abs() < 1e-3);
    }

    #[test]
    fn filter_curve_is_a_lowpass_with_a_resonant_peak_at_the_cutoff() {
        // k = 0: -12 dB at the cutoff (four identical poles), flat well below, 24 dB per octave above
        assert!(ladder_db(20.0, 1000.0, 0.0).abs() < 0.1);
        assert!((ladder_db(1000.0, 1000.0, 0.0) + 12.04).abs() < 0.1);
        let (a, b) = (ladder_db(8000.0, 1000.0, 0.0), ladder_db(16000.0, 1000.0, 0.0));
        assert!((a - b - 24.0).abs() < 1.5, "about 24 dB per octave far above the cutoff: {a} {b}");
        // resonance lifts the region around the cutoff and lowers the passband (the feedback eats the bass)
        let (flat, res) = (ladder_db(1000.0, 1000.0, 0.0), ladder_db(1000.0, 1000.0, 3.5));
        assert!(res > flat + 20.0);
        assert!(ladder_db(20.0, 1000.0, 3.9) < ladder_db(20.0, 1000.0, 0.0));
        // the peak sits near the cutoff
        let mut best = (0.0, f32::MIN);
        for i in 0..400 {
            let f = 100.0 * 1.012f32.powi(i);
            let d = ladder_db(f, 1000.0, 3.0);
            if d > best.1 {
                best = (f, d);
            }
        }
        assert!((best.0 / 1000.0 - 1.0).abs() < 0.15, "peak at {}", best.0);
        // a higher cutoff moves the whole knee up
        assert!(ladder_db(2000.0, 3000.0, 1.0) > ladder_db(2000.0, 500.0, 1.0));
    }

    #[test]
    fn envelope_copy_decays_retriggers_and_sweeps_the_cutoff() {
        let mut e = EnvSim::default();
        assert_eq!(e.cutoff(300.0, 2.0, 0.5), 300.0, "idle: the base cutoff");
        e.trigger(false, false);
        let top = e.cutoff(300.0, 2.0, 0.5);
        assert!((top - 1200.0).abs() < 1.0, "env mod of 2 octaves: {top}");
        let mut last = top;
        for _ in 0..30 {
            e.tick(1.0 / 60.0, 0.3);
            let c = e.cutoff(300.0, 2.0, 0.5);
            assert!(c <= last + 1e-3 && c >= 300.0);
            last = c;
        }
        assert!(last < top * 0.6, "falls back toward the base");
        // a slid note does not restart the sweep; a new note does
        e.trigger(false, true);
        assert!(e.cutoff(300.0, 2.0, 0.5) <= last + 1e-3);
        e.trigger(true, false);
        assert!(e.cutoff(300.0, 2.0, 0.5) > top, "accent sweeps higher and faster");
        let mut fast = e;
        let mut slow = EnvSim::default();
        slow.trigger(false, false);
        fast.tick(0.2, 0.5);
        slow.tick(0.2, 0.5);
        assert!(fast.fenv < slow.fenv, "accent decay is shorter");
        for _ in 0..2000 {
            e.tick(0.05, 0.3);
        }
        assert_eq!(e.fenv, 0.0);
    }

    #[test]
    fn roll_window_covers_the_notes_and_is_at_least_an_octave() {
        let (lo, span) = pitch_window(&[]);
        assert!(span >= 13 && lo >= 0);
        let (lo, span) = pitch_window(&[40, 41]);
        assert!(span >= 13 && lo <= 39 && lo + span > 42);
        let (lo, span) = pitch_window(&[30, 60]);
        assert!(lo <= 29 && lo + span > 61);
        let (lo, _) = pitch_window(&[0]);
        assert_eq!(lo, 0);
    }

    #[test]
    fn compressor_curve_has_a_knee_and_the_set_ratio() {
        let (thr, ratio) = (-18.0, 4.0);
        assert_eq!(comp_out_db(-40.0, thr, ratio), -40.0);
        assert_eq!(comp_out_db(-21.0, thr, ratio), -21.0, "the knee starts 3 dB below");
        // above the knee the slope is 1/ratio
        let (a, b) = (comp_out_db(-10.0, thr, ratio), comp_out_db(0.0, thr, ratio));
        assert!(((b - a) / 10.0 - 0.25).abs() < 1e-4);
        // continuous through the knee
        let mut prev = comp_out_db(-30.0, thr, ratio);
        for i in 1..300 {
            let x = -30.0 + i as f32 * 0.1;
            let y = comp_out_db(x, thr, ratio);
            assert!(y >= prev - 1e-4 && y - prev < 0.15, "smooth and rising at {x}");
            prev = y;
        }
    }

    #[test]
    fn drive_curve_is_odd_bounded_and_steeper_with_more_gain() {
        for g in [1.0, 4.0, 13.0] {
            for i in 0..=20 {
                let x = i as f32 / 20.0;
                assert!((drive_curve(x, g) + drive_curve(-x, g)).abs() < 1e-5);
                assert!(drive_curve(x, g).abs() <= 0.8 + 1e-5);
            }
        }
        assert!(drive_curve(0.2, 12.0) > drive_curve(0.2, 2.0));
        let t = delay_taps(0.5);
        assert_eq!(t[0], 1.0);
        assert!((t[3] - 0.125).abs() < 1e-6);
        assert!(delay_taps(2.0)[7] < 1.0, "feedback is capped below unity");
    }

    #[test]
    fn timeline_fills_the_width_in_proportion_and_hit_tests() {
        let b = timeline_blocks(&[16, 16, 32], 640, 20);
        assert_eq!(b.len(), 3);
        assert_eq!(b[0].0, 0);
        assert_eq!(b.iter().map(|x| x.1).sum::<i32>(), 640);
        assert_eq!(b[2].1, 320, "twice the steps, twice the width");
        for w in b.windows(2) {
            assert_eq!(w[0].0 + w[0].1, w[1].0, "no gaps");
        }
        // a very short section is not squeezed below the minimum
        let b = timeline_blocks(&[1, 64, 64], 300, 24);
        assert!(b.iter().all(|x| x.1 >= 24), "{b:?}");
        assert_eq!(b.iter().map(|x| x.1).sum::<i32>(), 300);
        // more sections than fit: only the first that fit are laid out
        let b = timeline_blocks(&vec![16; 50], 300, 24);
        assert_eq!(b.len(), 12);
        assert_eq!(b.iter().map(|x| x.1).sum::<i32>(), 300);
        assert!(timeline_blocks(&[], 300, 24).is_empty());
        // hit-testing
        let b = timeline_blocks(&[16, 16, 32], 640, 20);
        assert_eq!(timeline_hit(&b, 0), Some(0));
        assert_eq!(timeline_hit(&b, 159), Some(0));
        assert_eq!(timeline_hit(&b, 160), Some(1));
        assert_eq!(timeline_hit(&b, 639), Some(2));
        assert_eq!(timeline_hit(&b, 640), None);
        assert_eq!(timeline_hit(&b, -1), None);
    }

    #[test]
    fn section_progress_runs_through_the_repeats() {
        assert_eq!(section_progress(0, 2, 0, 16), 0.0);
        assert!((section_progress(0, 2, 8, 16) - 0.25).abs() < 1e-6);
        assert!((section_progress(1, 2, 0, 16) - 0.5).abs() < 1e-6);
        assert!(section_progress(1, 2, 15, 16) < 1.0);
        assert_eq!(section_progress(5, 2, 40, 16), 1.0);
    }
}
