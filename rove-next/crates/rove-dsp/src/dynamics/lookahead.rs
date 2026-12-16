//! Original ROVE stereo-linked sample-peak lookahead limiter.
//! Fixed delay, bounded sliding peak queue. Not a true-peak limiter.

use crate::finite_sample;

#[derive(Clone, Copy, Default)]
struct Peak {
    value: f32,
    time: u64,
}

/// N samples of audio latency. Queue capacity is N: the newest sample
/// is included in the peak calculation separately before insertion.
/// Queue work is amortized O(1), with a worst-case O(N) burst.
pub struct Lookahead<const N: usize> {
    audio: [[f32; 2]; N],
    peaks: [Peak; N],
    position: usize,
    front: usize,
    count: usize,
    time: u64,
    ceiling: f32,
    release: f64,
    gain: f64,
}

impl<const N: usize> Lookahead<N> {
    pub fn new(ceiling: f32, release: f32) -> Option<Self> {
        if !(1..=8192).contains(&N)
            || !(0.0001..=1.0).contains(&ceiling)
            || !(0.000001..=1.0).contains(&release)
        {
            return None;
        }
        Some(Self {
            audio: [[0.0; 2]; N],
            peaks: [Peak::default(); N],
            position: 0,
            front: 0,
            count: 0,
            time: 0,
            ceiling,
            release: f64::from(release),
            gain: 1.0,
        })
    }

    /// Retain the peak queue and delay history during live control changes.
    pub fn configure(&mut self, ceiling: f32, release: f32) -> bool {
        if !(0.0001..=1.0).contains(&ceiling) || !(0.000001..=1.0).contains(&release) {
            return false;
        }
        self.ceiling = ceiling;
        self.release = f64::from(release);
        true
    }

    pub const fn latency(&self) -> usize {
        N
    }

    pub fn gain(&self) -> f64 {
        self.gain
    }

    pub fn reset(&mut self) {
        self.audio.fill([0.0; 2]);
        self.peaks.fill(Peak::default());
        self.position = 0;
        self.front = 0;
        self.count = 0;
        self.time = 0;
        self.gain = 1.0;
    }

    /// The common gain never exceeds that allowed by the largest
    /// absolute sample in the lookahead window. Gain reduction is
    /// immediate; gain recovery is smoothed. No intersample guarantee.
    pub fn tick(&mut self, input: [f32; 2]) -> Option<[f32; 2]> {
        let input = input.map(finite_sample);
        let [left, right] = input;
        let incoming = left.abs().max(right.abs());
        let delayed = *self.audio.get(self.position)?;
        *self.audio.get_mut(self.position)? = input;
        self.position = (self.position + 1) % N;

        let oldest = self.time.wrapping_sub(N as u64);
        let previous_max = if self.count > 0 {
            self.peaks.get(self.front)?.value
        } else {
            0.0
        };
        let maximum = incoming.max(previous_max);
        let target = if maximum > self.ceiling {
            f64::from(self.ceiling) / f64::from(maximum)
        } else {
            1.0
        };
        self.gain = if target < self.gain {
            target
        } else {
            self.gain + self.release * (target - self.gain)
        };

        // Expire the just-emitted sample after calculating its gain.
        if self.count > 0 && self.peaks.get(self.front)?.time == oldest {
            self.front = (self.front + 1) % N;
            self.count -= 1;
        }
        while self.count > 0 {
            let back = (self.front + self.count - 1) % N;
            if self.peaks.get(back)?.value > incoming {
                break;
            }
            self.count -= 1;
        }
        let back = (self.front + self.count) % N;
        *self.peaks.get_mut(back)? = Peak {
            value: incoming,
            time: self.time,
        };
        self.count += 1;
        self.time = self.time.wrapping_add(1);

        Some(delayed.map(|sample| {
            finite_sample((f64::from(sample) * self.gain) as f32).clamp(-self.ceiling, self.ceiling)
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::Lookahead;

    #[test]
    fn exact_delay_and_ceiling() -> Result<(), &'static str> {
        let mut limiter = Lookahead::<8>::new(0.5, 0.1).ok_or("limiter")?;
        for n in 0..64 {
            let input = if n == 3 { [2.0, -1.0] } else { [0.0; 2] };
            let out = limiter.tick(input).ok_or("tick")?;
            assert_eq!(out, if n == 11 { [0.5, -0.25] } else { [0.0; 2] });
        }
        limiter.reset();
        assert_eq!(limiter.gain(), 1.0);
        assert!(Lookahead::<0>::new(0.5, 0.1).is_none());
        Ok(())
    }

    #[test]
    fn sliding_peak_matches_direct_window() -> Result<(), &'static str> {
        let mut limiter = Lookahead::<17>::new(0.7, 1.0).ok_or("limiter")?;
        let source: [f32; 1024] = core::array::from_fn(|i| (i * 73 % 101) as f32 / 20.0);
        for (n, input) in source.iter().enumerate() {
            let [l, r] = limiter.tick([*input, -*input * 0.5]).ok_or("tick")?;
            let start = n.saturating_sub(17);
            let peak = source
                .get(start..=n)
                .ok_or("window")?
                .iter()
                .copied()
                .fold(0.0_f32, f32::max);
            let delayed = n
                .checked_sub(17)
                .and_then(|i| source.get(i))
                .copied()
                .unwrap_or(0.0);
            let expected = delayed * (0.7 / peak.max(0.7));
            assert!((l - expected).abs() < 1e-6);
            assert!((r + l * 0.5).abs() < 1e-6);
            assert!(l.abs() <= 0.7);
        }
        Ok(())
    }
}
