//! Prepared stereo allpass diffusion. Original delay layout.
use rove_dsp::{delay::DelayCursor, finite_sample, Ramp};

const LENGTH_MS: [[f64; 4]; 2] = [[3.7, 5.3, 8.3, 11.7], [4.1, 6.1, 9.1, 13.1]];

fn lengths(rate: u32) -> [[usize; 4]; 2] {
    LENGTH_MS.map(|channel| channel.map(|ms| (ms * f64::from(rate) / 1000.0).round() as usize))
}

pub fn buffer_bytes(rate: u32) -> u64 {
    lengths(rate)
        .into_iter()
        .flatten()
        .map(|n| n as u64 * 4)
        .sum()
}

struct Stage {
    memory: Vec<f32>,
    cursor: DelayCursor,
}

impl Stage {
    fn new(length: usize) -> Self {
        Self {
            memory: vec![0.0; length],
            cursor: DelayCursor::default(),
        }
    }

    fn tick(&mut self, input: f32, coefficient: f32) -> f32 {
        let length = self.memory.len();
        self.cursor
            .tick_allpass(&mut self.memory, input, length, coefficient)
            .unwrap_or(0.0)
    }
}

/// Four cascaded allpasses per channel, with distinct delay lengths.
pub struct Diffuser {
    stages: [[Stage; 4]; 2],
    coefficient: Ramp,
    mix: Ramp,
}

impl Diffuser {
    pub fn new(rate: u32) -> Option<Self> {
        if !(8000..=192000).contains(&rate) {
            return None;
        }
        let stages = lengths(rate).map(|channel| channel.map(Stage::new));
        Some(Self {
            stages,
            coefficient: Ramp::new(0.5),
            mix: Ramp::new(0.0),
        })
    }

    pub fn set(&mut self, coefficient: f32, mix: f32, frames: u32) -> bool {
        if !(-0.75..=0.75).contains(&coefficient) || !(0.0..=1.0).contains(&mix) {
            return false;
        }
        self.coefficient.set(coefficient, frames) && self.mix.set(mix, frames)
    }

    /// Reset delay memory off-thread.
    pub fn reset(&mut self) {
        for stage in self.stages.iter_mut().flatten() {
            stage.cursor.reset(&mut stage.memory);
        }
    }

    pub fn tick(&mut self, input: [f32; 2]) -> [f32; 2] {
        let coefficient = self.coefficient.tick();
        let mix = self.mix.tick();
        let mut output = input.map(finite_sample);
        for (sample, stages) in output.iter_mut().zip(&mut self.stages) {
            let dry = *sample;
            let mut wet = dry;
            for stage in stages {
                wet = stage.tick(wet, coefficient);
            }
            *sample = finite_sample(dry * (1.0 - mix) + wet * mix);
        }
        output
    }
}
