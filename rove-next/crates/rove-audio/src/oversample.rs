//! Prepared 2x/4x FIR oversampling for bounded memoryless shapers.
//! Fixed latency; construction belongs off the audio callback.

use rove_dsp::{finite_sample, nonlinear::Shaper};

const HOST_TAPS: usize = 65;
const MAX_TAPS: usize = 257;
pub const LATENCY_FRAMES: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Factor {
    Two,
    Four,
}

impl Factor {
    fn value(self) -> usize {
        match self {
            Self::Two => 2,
            Self::Four => 4,
        }
    }
}

struct Filter {
    factor: usize,
    taps: [f64; MAX_TAPS],
    len: usize,
}

impl Filter {
    fn new(factor: Factor) -> Self {
        let factor = factor.value();
        let len = (HOST_TAPS - 1) * factor + 1;
        let center = (len - 1) as f64 * 0.5;
        let cutoff = 0.85 / factor as f64;
        let mut taps = [0.0; MAX_TAPS];
        for (i, weight) in taps.iter_mut().take(len).enumerate() {
            let distance = i as f64 - center;
            let phase = core::f64::consts::PI * distance / center;
            let window = 0.42 + 0.5 * phase.cos() + 0.08 * (2.0 * phase).cos();
            let angle = core::f64::consts::PI * cutoff * distance;
            let sinc = if i == (len - 1) / 2 {
                1.0
            } else {
                angle.sin() / angle
            };
            *weight = cutoff * sinc * window;
        }
        let sum: f64 = taps.iter().sum();
        for weight in &mut taps {
            *weight /= sum;
        }
        Self { factor, taps, len }
    }
}

struct Channel {
    input: [f64; HOST_TAPS],
    high: [f64; MAX_TAPS],
    input_head: usize,
    high_head: usize,
}

impl Default for Channel {
    fn default() -> Self {
        Self {
            input: [0.0; HOST_TAPS],
            high: [0.0; MAX_TAPS],
            input_head: 0,
            high_head: 0,
        }
    }
}

fn older(index: usize, len: usize) -> usize {
    if index == 0 {
        len - 1
    } else {
        index - 1
    }
}

fn newer(index: usize, len: usize) -> usize {
    if index + 1 == len {
        0
    } else {
        index + 1
    }
}

impl Channel {
    fn tick(&mut self, input: f32, filter: &Filter, shaper: &Shaper) -> f32 {
        self.input[self.input_head] = f64::from(finite_sample(input).clamp(-1.0, 1.0));
        let mut output = 0.0;
        for phase in 0..filter.factor {
            let mut up = 0.0;
            let mut index = self.input_head;
            for &weight in filter.taps[..filter.len]
                .iter()
                .skip(phase)
                .step_by(filter.factor)
            {
                up += weight * self.input[index];
                index = older(index, HOST_TAPS);
            }
            self.high[self.high_head] = f64::from(shaper.tick((up * filter.factor as f64) as f32));
            // Decimate at phase zero to preserve integer host latency.
            if phase == 0 {
                let mut index = self.high_head;
                for &weight in &filter.taps[..filter.len] {
                    output += weight * self.high[index];
                    index = older(index, filter.len);
                }
            }
            self.high_head = newer(self.high_head, filter.len);
        }
        self.input_head = newer(self.input_head, HOST_TAPS);
        finite_sample(output as f32)
    }
}

/// Stateful, latency-bearing stereo processor. The entire output,
/// including a shaper's dry mix, is filtered and delayed. Overshoot
/// is possible; output protection and host latency compensation are
/// separate. Factor is fixed for the lifetime of the prepared instance.
pub struct OversampledShaper {
    filter: Filter,
    channels: [Channel; 2],
}

impl OversampledShaper {
    pub fn new(factor: Factor) -> Self {
        Self {
            filter: Filter::new(factor),
            channels: core::array::from_fn(|_| Channel::default()),
        }
    }

    pub fn latency_frames(&self) -> usize {
        LATENCY_FRAMES
    }

    pub fn reset(&mut self) {
        self.channels = core::array::from_fn(|_| Channel::default());
    }

    /// The caller supplies one validated shaper control per host frame.
    /// No allocations, locks or per-sample transcendental calls.
    pub fn tick(&mut self, input: [f32; 2], shaper: &Shaper) -> [f32; 2] {
        let [left, right] = &mut self.channels;
        [
            left.tick(input[0], &self.filter, shaper),
            right.tick(input[1], &self.filter, shaper),
        ]
    }
}

/// Decimate four directly synthesized stereo frames to one host frame.
/// Same prepared low-pass as the 4x shaper, without upsampling.
/// Group delay is 32 host frames, retaining the first high-rate phase.
pub struct SynthDecimator {
    filter: Filter,
    history: [[f64; MAX_TAPS]; 2],
    head: usize,
}

impl Default for SynthDecimator {
    fn default() -> Self {
        Self::new()
    }
}

impl SynthDecimator {
    pub fn new() -> Self {
        Self {
            filter: Filter::new(Factor::Four),
            history: [[0.0; MAX_TAPS]; 2],
            head: 0,
        }
    }

    pub fn tick(&mut self, frames: [[f32; 2]; 4]) -> [f32; 2] {
        let mut output = [0.0; 2];
        for (phase, frame) in frames.into_iter().enumerate() {
            for (history, sample) in self.history.iter_mut().zip(frame) {
                history[self.head] = f64::from(finite_sample(sample));
            }
            if phase == 0 {
                for (out, history) in output.iter_mut().zip(&self.history) {
                    let mut sum = 0.0;
                    let mut index = self.head;
                    for &weight in &self.filter.taps[..self.filter.len] {
                        sum += weight * history[index];
                        index = older(index, self.filter.len);
                    }
                    *out = finite_sample(sum as f32);
                }
            }
            self.head = newer(self.head, self.filter.len);
        }
        output
    }
}
