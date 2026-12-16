//! Native stereo adapter for pinned DaisySP decimator, fold and drive.
use rove_dsp::{
    daisy::{wavefold, Decimator, Overdrive},
    finite_sample, Ramp,
};
use rove_sdk::{AudioConfig, PrepareError, Processor};

pub const DEFAULTS: [f32; 7] = [0.2, 0.25, 0.0, 1.0, 0.0, 0.5, 1.0];
pub const BOUNDS: [(f32, f32); 7] = [
    (0.0, 1.0),
    (0.0, 1.0),
    (0.0, 1.0),
    (-16.0, 16.0),
    (-1.0, 1.0),
    (0.0, 1.0),
    (0.0, 1.0),
];

pub struct DigitalTexture {
    values: [f32; 7],
    ramps: [Ramp; 7],
    decimators: [Decimator; 2],
    rate: u32,
}

impl Default for DigitalTexture {
    fn default() -> Self {
        Self {
            values: DEFAULTS,
            ramps: DEFAULTS.map(Ramp::new),
            decimators: [Decimator::default(); 2],
            rate: 0,
        }
    }
}

impl Processor for DigitalTexture {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(8000..=192000).contains(&config.sample_rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        self.rate = config.sample_rate;
        self.ramps = self.values.map(Ramp::new);
        self.decimators = [Decimator::default(); 2];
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
        ramp.set(value, self.rate / 200)
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.rate == 0 {
            return;
        }
        let [rate, crush, smooth, fold, offset, drive, mix] = &mut self.ramps;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let rate = rate.tick();
            let crush = crush.tick();
            let smooth = smooth.tick() >= 0.5;
            let fold = fold.tick();
            let offset = offset.tick();
            let drive = drive.tick();
            let mix = mix.tick();
            let Some(overdrive) = Overdrive::new(drive) else {
                continue;
            };
            for (sample, decimator) in [l, r].into_iter().zip(&mut self.decimators) {
                let dry = finite_sample(*sample);
                decimator.configure(rate, crush, smooth);
                let crushed = decimator.tick(dry);
                let folded = wavefold(crushed.clamp(-1.0, 1.0), fold, offset).unwrap_or(0.0);
                let wet = overdrive.tick(folded).clamp(-1.0, 1.0);
                *sample = finite_sample(dry + (wet - dry) * mix);
            }
        }
    }
}
