//! Stereo feedback delay. Memory is allocated only during preparation.
use rove_dsp::{delay::DelayCursor, Ramp};
use rove_sdk::{AudioConfig, PrepareError, Processor};

pub const TIME_MS: u32 = 0;
pub const FEEDBACK: u32 = 1;
pub const MIX: u32 = 2;

pub const BUFFER_SECONDS: usize = 2;

pub fn buffer_bytes(rate: u32) -> u64 {
    u64::from(rate) * BUFFER_SECONDS as u64 * 2 * std::mem::size_of::<f32>() as u64
}

pub struct StereoDelay {
    milliseconds: f32,
    feedback: f32,
    mix: f32,
    rate: f32,
    smoothing: u32,
    time_ramp: Ramp,
    feedback_ramp: Ramp,
    mix_ramp: Ramp,
    memory: [Vec<f32>; 2],
    cursors: [DelayCursor; 2],
}

impl StereoDelay {
    pub fn new(milliseconds: f32, feedback: f32, mix: f32) -> Option<Self> {
        if !(1.0..=2000.0).contains(&milliseconds)
            || !(-0.95..=0.95).contains(&feedback)
            || !(0.0..=1.0).contains(&mix)
        {
            return None;
        }
        Some(Self {
            milliseconds,
            feedback,
            mix,
            rate: 0.0,
            smoothing: 0,
            time_ramp: Ramp::new(1.0),
            feedback_ramp: Ramp::new(feedback),
            mix_ramp: Ramp::new(mix),
            memory: [Vec::new(), Vec::new()],
            cursors: [DelayCursor::default(), DelayCursor::default()],
        })
    }

    fn set_time(&mut self, value: f32) -> bool {
        if !(1.0..=2000.0).contains(&value) {
            return false;
        }
        self.milliseconds = value;
        self.time_ramp
            .set((value * self.rate / 1000.0).max(1.0), self.smoothing)
    }
}

impl Processor for StereoDelay {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(8000..=192000).contains(&config.sample_rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        self.rate = config.sample_rate as f32;
        self.smoothing = (self.rate * 0.01).round() as u32;
        self.memory =
            std::array::from_fn(|_| vec![0.0; config.sample_rate as usize * BUFFER_SECONDS]);
        self.cursors = [DelayCursor::default(), DelayCursor::default()];
        self.time_ramp = Ramp::new(self.milliseconds * self.rate / 1000.0);
        self.feedback_ramp = Ramp::new(self.feedback);
        self.mix_ramp = Ramp::new(self.mix);
        Ok(())
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let [memory_l, memory_r] = &mut self.memory;
        let [cursor_l, cursor_r] = &mut self.cursors;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let time = f64::from(self.time_ramp.tick());
            let feedback = self.feedback_ramp.tick();
            let mix = self.mix_ramp.tick();
            let dry_l = rove_dsp::finite_sample(*l);
            let dry_r = rove_dsp::finite_sample(*r);
            let wet_l = cursor_l
                .tick(memory_l, dry_l, time, feedback)
                .unwrap_or(0.0);
            let wet_r = cursor_r
                .tick(memory_r, dry_r, time, feedback)
                .unwrap_or(0.0);
            *l = rove_dsp::finite_sample(dry_l * (1.0 - mix) + wet_l * mix);
            *r = rove_dsp::finite_sample(dry_r * (1.0 - mix) + wet_r * mix);
        }
    }

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        match id {
            TIME_MS => self.set_time(value),
            FEEDBACK if (-0.95..=0.95).contains(&value) => {
                self.feedback = value;
                self.feedback_ramp.set(value, self.smoothing)
            }
            MIX if (0.0..=1.0).contains(&value) => {
                self.mix = value;
                self.mix_ramp.set(value, self.smoothing)
            }
            _ => false,
        }
    }
}
