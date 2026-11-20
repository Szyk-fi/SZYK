//! The oscillators of a small 8-bit sound chip, written from the public descriptions of how such chips work.
//!
//! * PULSE: a square wave with one of four duties (12.5, 25, 50 and 75 %).
//! * TRIANGLE: a 32-step staircase, 4 bits tall (15 down to 0, then 0 up to 15).
//! * WAVE: a 32-step, 4-bit table the player draws.
//! * NOISE: a 15-bit linear-feedback shift register. LONG mode feeds back bit 0 xor bit 1 (32767 steps before it
//!   repeats); SHORT mode feeds back bit 0 xor bit 6 (a 93-step loop that sounds like a buzzy tone, "periodic noise").
//!
//! Each one can be sampled two ways. RAW takes the stepped wave as it is (nearest sample), so every edge lands on a
//! sample and the high harmonics fold back as aliasing, the way a bare DAC does. CLEAN corrects every edge with a
//! two-sample polynomial band-limited step (PolyBLEP), or, for the noise register, averages the register's output over
//! the sample (area sampling). Nothing here allocates.
//!
//! Everything returns the level with its mean taken out, so a channel switching on makes no DC step.

/// The 2A03-family CPU clock the register formulas are written against (NTSC), in Hz.
pub const CPU_HZ: f32 = 1_789_773.0;
pub const DUTIES: [f32; 4] = [0.125, 0.25, 0.5, 0.75];
pub const DUTY_NAMES: [&str; 4] = ["12.5%", "25%", "50%", "75%"];
/// The sixteen noise timer periods, in CPU clocks.
pub const NOISE_PERIODS: [u16; 16] = [4, 8, 16, 32, 64, 96, 128, 160, 202, 254, 380, 508, 762, 1016, 2034, 4068];
/// The triangle's 32 steps, 4 bits.
pub const TRI_LEVELS: [u8; 32] = [15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
/// The length counter's table, in half-frames (1/120 s): how long a note rings when its length is switched on.
pub const LENGTHS: [u16; 16] = [2, 4, 6, 8, 10, 12, 14, 16, 20, 24, 32, 48, 72, 96, 160, 254];

/// The largest phase step the oscillators take (just under Nyquist: a note above this is clamped).
pub const MAX_INC: f32 = 0.45;

/// The PolyBLEP residual of a step at phase 0: `t` is the phase since the step (0 to 1), `dt` the phase step per sample.
#[inline]
pub fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

/// A pulse wave's phase. Output is the level (1 while `phase < duty`) minus the duty, so its mean is zero.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pulse {
    pub phase: f32,
}

impl Pulse {
    #[inline]
    pub fn next(&mut self, inc: f32, duty: f32, clean: bool) -> f32 {
        let p = self.phase;
        let mut y = if p < duty { 1.0 } else { 0.0 };
        if clean {
            y += 0.5 * blep(p, inc);
            let t = p - duty;
            let t = if t < 0.0 { t + 1.0 } else { t };
            y -= 0.5 * blep(t, inc);
        }
        let mut n = p + inc;
        if n >= 1.0 {
            n -= 1.0;
        }
        self.phase = n;
        y - duty
    }
}

/// A 32-step table read by phase. `lv` holds the levels as 0..1 (the 4-bit value over 15). The level minus `mean` comes back.
#[inline]
pub fn stairs(lv: &[f32; 32], mean: f32, phase: f32, inc: f32, clean: bool) -> f32 {
    let idx = ((phase * 32.0) as usize).min(31);
    let mut y = lv[idx];
    if clean {
        // boundary k sits at k/32 between lv[k-1] and lv[k]; only the ones within one step of the sample matter
        let reach = ((inc * 32.0).ceil() as i32).clamp(1, 3);
        for j in (1 - reach)..=reach {
            let k = (idx as i32 + j).rem_euclid(32) as usize;
            let h = lv[k] - lv[(k + 31) % 32];
            if h != 0.0 {
                let mut t = phase - k as f32 / 32.0;
                t -= t.floor();
                y += 0.5 * h * blep(t, inc);
            }
        }
    }
    y - mean
}

/// The mean of a 32-step table.
pub fn mean_of(lv: &[f32; 32]) -> f32 {
    lv.iter().sum::<f32>() / 32.0
}

/// The 4-bit table as 0..1 levels.
pub fn levels(t: &[u8; 32]) -> [f32; 32] {
    std::array::from_fn(|i| (t[i].min(15)) as f32 / 15.0)
}

/// The linear-feedback shift register of the noise channel.
#[derive(Clone, Copy, Debug)]
pub struct Noise {
    pub lfsr: u16,
    pub short: bool,
    /// Phase of the register clock, 0 to 1.
    pub ph: f32,
    /// The register's current output: 1 while bit 0 is clear (the chip outputs its volume then), else 0.
    pub level: f32,
}

impl Default for Noise {
    fn default() -> Noise {
        Noise { lfsr: 1, short: false, ph: 0.0, level: 0.0 }
    }
}

/// One step of the register. `short`: tap bit 6 instead of bit 1.
#[inline]
pub fn lfsr_step(l: u16, short: bool) -> u16 {
    let tap = if short { (l >> 6) & 1 } else { (l >> 1) & 1 };
    let fb = (l & 1) ^ tap;
    (l >> 1) | (fb << 14)
}

/// The register's output for state `l`: 1.0 when bit 0 is clear.
#[inline]
pub fn lfsr_out(l: u16) -> f32 {
    if l & 1 == 0 {
        1.0
    } else {
        0.0
    }
}

/// The mean output over the register's whole loop from the reset state (about 0.5 long, 0.83 short).
pub fn lfsr_mean(short: bool) -> f32 {
    let mut l = 1u16;
    let (mut ones, mut n) = (0u32, 0u32);
    loop {
        ones += (l & 1 == 0) as u32;
        n += 1;
        l = lfsr_step(l, short);
        if l == 1 || n >= 40_000 {
            break;
        }
    }
    ones as f32 / n.max(1) as f32
}

impl Noise {
    pub fn reset(&mut self, short: bool) {
        self.lfsr = 1;
        self.short = short;
        self.ph = 0.0;
        self.level = lfsr_out(1);
    }

    /// One output sample with the register clocked `rate` times per sample. Returns the level 0..1 (mean not removed).
    #[inline]
    pub fn next(&mut self, rate: f32, clean: bool) -> f32 {
        let rate = rate.clamp(1e-4, 40.0);
        if !clean {
            self.ph += rate;
            let mut guard = 0;
            while self.ph >= 1.0 && guard < 48 {
                self.ph -= 1.0;
                self.lfsr = lfsr_step(self.lfsr, self.short);
                self.level = lfsr_out(self.lfsr);
                guard += 1;
            }
            if self.ph >= 1.0 {
                self.ph = 0.0;
            }
            return self.level;
        }
        // area sampling: the average of the register's output over the sample's `rate` clocks
        let mut left = rate;
        let mut sum = 0.0;
        let mut guard = 0;
        while left > 1e-6 && guard < 48 {
            let to_next = 1.0 - self.ph;
            let dt = left.min(to_next);
            sum += self.level * dt;
            left -= dt;
            self.ph += dt;
            if self.ph >= 1.0 - 1e-6 {
                self.ph = 0.0;
                self.lfsr = lfsr_step(self.lfsr, self.short);
                self.level = lfsr_out(self.lfsr);
            }
            guard += 1;
        }
        sum / rate
    }
}

// ---------------------------------------------------------------------------------------------- tuning

/// A note (semitones, MIDI) as a frequency in Hz.
#[inline]
pub fn mtof(semis: f32) -> f32 {
    440.0 * ((semis - 69.0) * (1.0 / 12.0)).exp2()
}

/// The frequency a pulse, triangle or wave channel really plays when its pitch is a whole timer period, as in the
/// chip's 11-bit timer register: `divider` is 16 for a pulse and 32 for the 32-step channels.
pub fn register_hz(f: f32, divider: f32) -> f32 {
    let t = (CPU_HZ / (divider * f.max(1.0)) - 1.0).round().clamp(8.0, 2047.0);
    CPU_HZ / (divider * (t + 1.0))
}

/// The noise register clock for a note: chosen so that SHORT mode (93 steps) sounds the note's pitch.
#[inline]
pub fn noise_clock_for(f: f32) -> f32 {
    (f * 93.0).clamp(30.0, CPU_HZ / 4.0)
}

/// The noise register clock of timer index `i` (0 to 15), in Hz.
pub fn noise_clock_of(i: usize) -> f32 {
    CPU_HZ / NOISE_PERIODS[i.min(15)] as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_long_register_has_32767_steps_and_the_short_one_93() {
        let period = |short: bool| {
            let mut l = 1u16;
            let mut n = 0u32;
            loop {
                l = lfsr_step(l, short);
                n += 1;
                if l == 1 {
                    return n;
                }
                assert!(n < 100_000);
            }
        };
        assert_eq!(period(false), 32_767);
        assert_eq!(period(true), 93);
    }

    #[test]
    fn the_register_follows_the_published_feedback() {
        // hand-worked: state 1 (bit0 = 1, bit1 = 0): long feedback 1 -> 0b100000000000000 (bit 14 set), nothing else
        assert_eq!(lfsr_step(1, false), 0x4000);
        // state 3 (bit0 = 1, bit1 = 1): feedback 0 -> 1
        assert_eq!(lfsr_step(3, false), 1);
        // short: state 0x41 has bit0 = 1 and bit6 = 1: feedback 0
        assert_eq!(lfsr_step(0x41, true), 0x20);
        // it never reaches the all-zero state it could not leave
        let mut l = 1u16;
        for _ in 0..40_000 {
            l = lfsr_step(l, false);
            assert_ne!(l, 0);
            assert!(l < 0x8000, "a 15-bit register");
        }
    }

    #[test]
    fn the_register_means_are_what_the_noise_channel_removes() {
        assert!((lfsr_mean(false) - 0.5).abs() < 0.001, "{}", lfsr_mean(false));
        assert!((lfsr_mean(true) - 0.828).abs() < 0.005, "{}", lfsr_mean(true));
    }

    #[test]
    fn the_four_duties_are_exact_fractions_of_the_cycle() {
        for (i, d) in DUTIES.iter().enumerate() {
            let mut p = Pulse::default();
            let inc = 1.0 / 800.0;
            let mut high = 0;
            for _ in 0..800 * 20 {
                if p.next(inc, *d, false) > 0.0 {
                    high += 1;
                }
            }
            let frac = high as f32 / (800.0 * 20.0);
            assert!((frac - d).abs() < 0.002, "duty {i}: {frac}");
        }
    }

    #[test]
    fn a_pulse_has_no_dc_in_either_mode() {
        for clean in [false, true] {
            for d in DUTIES {
                let mut p = Pulse::default();
                let inc = 0.0137;
                let n = 50_000;
                let mean: f64 = (0..n).map(|_| p.next(inc, d, clean) as f64).sum::<f64>() / n as f64;
                assert!(mean.abs() < 0.003, "duty {d} clean {clean}: {mean}");
            }
        }
    }

    #[test]
    fn the_triangle_table_is_a_4_bit_staircase_with_sixteen_levels() {
        let mut seen = [false; 16];
        for v in TRI_LEVELS {
            assert!(v <= 15);
            seen[v as usize] = true;
        }
        assert!(seen.iter().all(|s| *s), "all sixteen 4-bit levels are used");
        // down 15..0 then up 0..15
        assert_eq!(TRI_LEVELS[0], 15);
        assert_eq!(TRI_LEVELS[15], 0);
        assert_eq!(TRI_LEVELS[16], 0);
        assert_eq!(TRI_LEVELS[31], 15);
        let lv = levels(&TRI_LEVELS);
        assert!((mean_of(&lv) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_raw_triangle_only_takes_the_sixteen_levels() {
        let lv = levels(&TRI_LEVELS);
        let m = mean_of(&lv);
        let mut ph = 0.0f32;
        let inc = 0.0071;
        let mut set = std::collections::BTreeSet::new();
        for _ in 0..40_000 {
            let y = stairs(&lv, m, ph, inc, false);
            set.insert(((y + m) * 15.0).round() as i32);
            ph += inc;
            if ph >= 1.0 {
                ph -= 1.0;
            }
        }
        assert_eq!(set.len(), 16, "{set:?}");
    }

    #[test]
    fn register_tuning_rounds_to_a_whole_timer_period() {
        // 440 Hz as a pulse: 1789773 / (16 * 440) - 1 = 253.2, so period 253 and 1789773 / (16 * 254) = 440.4 Hz
        let f = register_hz(440.0, 16.0);
        assert!((f - 440.4).abs() < 0.1, "{f}");
        let cents = 1200.0 * (f / 440.0).log2();
        assert!(cents.abs() < 3.0, "{cents}");
        // high notes land on coarser steps: the real chip's detune
        let hi = register_hz(mtof(96.0), 16.0);
        let c = 1200.0 * (hi / mtof(96.0)).log2();
        assert!(c.abs() < 40.0, "{c}");
        assert_ne!(c, 0.0);
    }
}
