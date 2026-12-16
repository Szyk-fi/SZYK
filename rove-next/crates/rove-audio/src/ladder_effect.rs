//! Stereo native adapter for DaisySP's six-mode ladder filter.
use rove_dsp::{
    daisy_ladder::{Ladder, Mode, Settings},
    finite_sample, Ramp,
};
use rove_sdk::{AudioConfig, PrepareError, Processor};

pub const DEFAULTS: [f32; 6] = [2000.0, 0.7, 0.3, 1.5, 0.0, 1.0];
pub const BOUNDS: [(f32, f32); 6] = [
    (5.0, 20_000.0),
    (0.0, 1.8),
    (0.0, 0.5),
    (0.0, 4.0),
    (0.0, 5.0),
    (0.0, 1.0),
];

pub struct LadderEffect {
    values: [f32; 6],
    ramps: [Ramp; 6],
    filters: [Ladder; 2],
    sample_rate: u32,
}

impl Default for LadderEffect {
    fn default() -> Self {
        Self {
            values: DEFAULTS,
            ramps: DEFAULTS.map(Ramp::new),
            filters: core::array::from_fn(|_| Ladder::default()),
            sample_rate: 0,
        }
    }
}

impl Processor for LadderEffect {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(8000..=192000).contains(&config.sample_rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        self.sample_rate = config.sample_rate;
        self.ramps = self.values.map(Ramp::new);
        for filter in &mut self.filters {
            filter.reset();
        }
        Ok(())
    }

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        let Some(&(min, max)) = BOUNDS.get(id as usize) else {
            return false;
        };
        if !(min..=max).contains(&value) {
            return false;
        }
        let Some(slot) = self.values.get_mut(id as usize) else {
            return false;
        };
        let Some(ramp) = self.ramps.get_mut(id as usize) else {
            return false;
        };
        *slot = value;
        let frames = if id == 4 { 0 } else { self.sample_rate / 200 };
        ramp.set(value, frames)
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.sample_rate == 0 {
            return;
        }
        let [cutoff, resonance, passband, drive, mode, mix] = &mut self.ramps;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let mode = match mode.tick().round() as u8 {
                0 => Mode::Low24,
                1 => Mode::Low12,
                2 => Mode::Band24,
                3 => Mode::Band12,
                4 => Mode::High24,
                _ => Mode::High12,
            };
            let settings = Settings::new(
                self.sample_rate,
                cutoff.tick(),
                resonance.tick(),
                passband.tick(),
                drive.tick(),
                mode,
            );
            let mix = mix.tick();
            let Some(settings) = settings else {
                continue;
            };
            for (sample, filter) in [l, r].into_iter().zip(&mut self.filters) {
                let dry = finite_sample(*sample);
                let wet = filter.tick(dry, settings);
                *sample = finite_sample(dry + (wet - dry) * mix);
            }
        }
    }
}
