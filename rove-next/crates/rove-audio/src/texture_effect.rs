//! Trusted stereo effect adapter for the prepared live texture engine.
use crate::{
    granular::Envelope,
    live_granular::LiveSpec,
    texture::{Counts, Schedule, Texture},
};
use rove_dsp::Ramp;
use rove_sdk::{AudioConfig, PrepareError, Processor};

pub const MIX: u32 = 0;
pub const SIZE: u32 = 1;
pub const DENSITY: u32 = 2;
pub const POSITION: u32 = 3;
pub const SPEED: u32 = 4;
pub const FEEDBACK: u32 = 5;
pub const DIFFUSION: u32 = 6;
pub const FREEZE: u32 = 7;

// Minimum, maximum, default; shared with runtime metadata.
pub const BOUNDS: [(f32, f32, f32); 8] = [
    (0.0, 1.0, 0.5),
    (20.0, 200.0, 80.0),
    (5.0, 40.0, 20.0),
    (0.5, 3.0, 0.75),
    (0.5, 2.0, 1.0),
    (0.0, 0.95, 0.2),
    (0.0, 1.0, 0.25),
    (0.0, 1.0, 0.0),
];

fn schedule(values: &[f32; 8], rate: u32) -> Schedule {
    let rate = f64::from(rate);
    Schedule {
        grain: LiveSpec {
            delay: (f64::from(values[POSITION as usize]) * rate).round() as u32,
            duration: (f64::from(values[SIZE as usize]) * rate / 1000.0).round() as u32,
            speed: f64::from(values[SPEED as usize]),
            gain: 0.8,
            pan: 0.0,
            envelope: Envelope::Hann,
        },
        period: (rate / f64::from(values[DENSITY as usize])).round() as u32,
        delay_jitter: (rate * 0.025).round() as u32,
        stereo_spread: 0.7,
        reverse_probability: 0.15,
    }
}

pub const CAPTURE_SECONDS: usize = 4;

pub fn capture_bytes(rate: u32) -> u64 {
    u64::from(rate) * CAPTURE_SECONDS as u64 * std::mem::size_of::<[f32; 2]>() as u64
}

pub struct TextureEffect {
    engine: Option<Texture>,
    values: [f32; 8],
    feedback: Ramp,
    rate: u32,
    seed: u32,
}

impl TextureEffect {
    pub fn new(seed: u32) -> Self {
        Self {
            engine: None,
            values: BOUNDS.map(|(_, _, default)| default),
            feedback: Ramp::new(BOUNDS[FEEDBACK as usize].2),
            rate: 0,
            seed,
        }
    }

    pub fn counts(&self) -> Counts {
        self.engine
            .as_ref()
            .map_or_else(Counts::default, Texture::counts)
    }

    pub fn frozen(&self) -> bool {
        self.engine.as_ref().is_some_and(Texture::frozen)
    }

    pub fn resume_pending(&self) -> bool {
        self.engine.as_ref().is_some_and(Texture::resume_pending)
    }
}

impl Processor for TextureEffect {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        let rate = config.sample_rate;
        if !(8000..=192000).contains(&rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        let mut engine = Texture::new(rate, rate as usize * CAPTURE_SECONDS, self.seed)
            .ok_or(PrepareError::InvalidConfig)?;
        if !engine.set_schedule(Some(schedule(&self.values, rate)))
            || !engine.set_mix(self.values[MIX as usize], 0)
            || !engine.set_diffusion(0.5, self.values[DIFFUSION as usize], 0)
            || !engine.set_feedback(self.values[FEEDBACK as usize])
        {
            return Err(PrepareError::InvalidConfig);
        }
        engine.set_cubic(true);
        engine.request_freeze(self.values[FREEZE as usize] >= 0.5);
        self.feedback = Ramp::new(self.values[FEEDBACK as usize]);
        self.engine = Some(engine);
        self.rate = rate;
        Ok(())
    }

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        let Some(&(min, max, _)) = BOUNDS.get(id as usize) else {
            return false;
        };
        if !(min..=max).contains(&value) {
            return false;
        }
        let mut candidate = self.values;
        candidate[id as usize] = value;
        if let Some(engine) = &mut self.engine {
            let smoothing = self.rate / 100;
            let accepted = match id {
                MIX => engine.set_mix(value, smoothing),
                SIZE | DENSITY | POSITION | SPEED => {
                    engine.set_schedule(Some(schedule(&candidate, self.rate)))
                }
                FEEDBACK => self.feedback.set(value, smoothing),
                DIFFUSION => engine.set_diffusion(0.5, value, smoothing),
                FREEZE => {
                    engine.request_freeze(value >= 0.5);
                    true
                }
                _ => false,
            };
            if !accepted {
                return false;
            }
        }
        self.values = candidate;
        true
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let Some(engine) = &mut self.engine else {
            return;
        };
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            engine.set_feedback(self.feedback.tick());
            [*l, *r] = engine.tick([*l, *r]);
        }
    }
}
