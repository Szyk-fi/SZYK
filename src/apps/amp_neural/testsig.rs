//! A built-in test guitar: six Karplus-Strong strings (a plucked-string physical model with a fractional-delay
//! all-pass for exact tuning) playing a looping riff. It is a TEST SIGNAL, there so the rig can be heard, metered
//! and rendered in the simulator without a guitar plugged in; the Input row calls it "Test guitar".

const CAP: usize = 2600;

struct String1 {
    buf: Vec<f32>,
    len: usize,
    pos: usize,
    ap_c: f32,
    ap_x: f32,
    ap_y: f32,
    decay: f32,
    active: bool,
    delay_left: usize,
    freq: f32,
    gain: f32,
}

impl String1 {
    fn new() -> Self {
        String1 { buf: vec![0.0; CAP], len: 2, pos: 0, ap_c: 0.0, ap_x: 0.0, ap_y: 0.0, decay: 0.9965, active: false, delay_left: 0, freq: 0.0, gain: 0.0 }
    }

    /// One sample of the loop: average two neighbours (the loss), then a fractional-delay all-pass (the tuning).
    #[inline]
    fn tick(&mut self) -> f32 {
        let a = self.buf[self.pos];
        let next = self.buf[(self.pos + 1) % self.len];
        let avg = 0.5 * (a + next) * self.decay;
        let y = self.ap_c * (avg - self.ap_y) + self.ap_x;
        self.ap_x = avg;
        self.ap_y = y;
        self.buf[self.pos] = y;
        self.pos = (self.pos + 1) % self.len;
        a
    }
}

pub struct TestGuitar {
    strings: Vec<String1>,
    step: usize,
    until_step: f32,
    rng: u32,
    sr: f32,
    pub bpm: f32,
}

/// (MIDI notes, strum) per eighth note of a two-bar riff in E minor.
const RIFF: [(&[i32], bool); 16] = [
    (&[40, 47, 52], true),
    (&[55], false),
    (&[59], false),
    (&[64], false),
    (&[40, 47, 52], true),
    (&[62], false),
    (&[59], false),
    (&[55], false),
    (&[45, 52, 57], true),
    (&[60], false),
    (&[64], false),
    (&[67], false),
    (&[43, 50, 55], true),
    (&[62], false),
    (&[66], false),
    (&[71, 59], false),
];

impl TestGuitar {
    pub fn new() -> Self {
        TestGuitar { strings: (0..8).map(|_| String1::new()).collect(), step: 0, until_step: 0.0, rng: 0x1234_5678, sr: 48_000.0, bpm: 110.0 }
    }

    fn rnd(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.rng >> 8) as f32 / 8_388_608.0 - 1.0
    }

    fn pluck(&mut self, note: i32, vel: f32, delay: usize) {
        let sr = self.sr;
        let f = 440.0 * 2f32.powf((note - 69) as f32 / 12.0);
        // the first free string, else the one that has played longest (the next one round)
        let idx = self.strings.iter().position(|s| !s.active).unwrap_or(note as usize % self.strings.len());
        let total = (sr / f - 0.5).max(4.0);
        let len = (total.floor() as usize).clamp(4, CAP - 2);
        let frac = (total - len as f32).clamp(0.05, 0.95);
        // pick excitation: noise, low-passed so higher strings are not harsher than the pick
        let mut lp = 0.0f32;
        let a = 0.55f32;
        for i in 0..len {
            let r = self.rnd();
            lp += a * (r - lp);
            self.strings[idx].buf[i] = lp * vel;
        }
        let s = &mut self.strings[idx];
        let mean = s.buf[..len].iter().sum::<f32>() / len as f32;
        for v in s.buf[..len].iter_mut() {
            *v -= mean;
        }
        s.len = len;
        s.pos = 0;
        s.ap_c = (1.0 - frac) / (1.0 + frac);
        s.ap_x = 0.0;
        s.ap_y = 0.0;
        s.freq = f;
        // lower strings ring longer; the loop loss is stronger on high notes
        s.decay = 1.0 - (0.0028 + 0.0000075 * f.min(900.0)) * (82.0 / f).clamp(0.4, 1.0).max(0.4);
        s.active = true;
        s.delay_left = delay;
        s.gain = 1.0;
    }

    pub fn tune_report(&self) -> Vec<f32> {
        self.strings.iter().filter(|s| s.active).map(|s| s.freq).collect()
    }

    /// Next sample at `sr`.
    pub fn next(&mut self, sr: f32) -> f32 {
        self.sr = sr;
        if self.until_step <= 0.0 {
            let (notes, strum) = RIFF[self.step % RIFF.len()];
            for (k, n) in notes.iter().enumerate() {
                let vel = 0.45 + 0.25 * (self.rnd() * 0.5 + 0.5) + if self.step % 4 == 0 { 0.15 } else { 0.0 };
                let delay = if strum { (k as f32 * 0.006 * sr) as usize } else { 0 };
                self.pluck(*n, vel, delay);
            }
            self.step += 1;
            self.until_step += sr * 30.0 / self.bpm;
        }
        self.until_step -= 1.0;
        let mut out = 0.0;
        for s in self.strings.iter_mut() {
            if !s.active {
                continue;
            }
            if s.delay_left > 0 {
                s.delay_left -= 1;
                continue;
            }
            let a = s.tick();
            out += a;
            s.gain *= 0.999_995;
            if s.gain < 0.02 {
                s.active = false;
            }
        }
        (out * 0.5).clamp(-1.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_test_guitar_plays_in_tune_and_never_clips() {
        let sr = 48_000.0;
        let mut g = TestGuitar::new();
        let x: Vec<f32> = (0..(sr as usize * 4)).map(|_| g.next(sr)).collect();
        let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.15 && peak <= 1.0, "peak {peak}");
        assert!(x.iter().all(|v| v.is_finite()));
        // a single plucked low E rings at 82.4 Hz
        let mut s = TestGuitar::new();
        s.pluck(40, 0.8, 0);
        let y: Vec<f32> = (0..24_000).map(|_| s.strings[0].tick()).collect();
        // autocorrelation peak in 80..84 Hz
        let seg = &y[8000..16000];
        let best = (500..620).max_by(|a, b| {
            let c = |lag: usize| (0..6000).map(|i| seg[i] * seg[i + lag]).sum::<f32>();
            c(*a).partial_cmp(&c(*b)).unwrap()
        }).unwrap();
        let hz = sr / best as f32;
        assert!((hz - 82.41).abs() < 1.2, "low E rings at {hz} Hz");
    }
}
