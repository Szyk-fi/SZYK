//! Warps-derived cross modulation with ROVE stereo bus routing.
//! Left input is carrier, right is modulator. No original 6x SRC or vocoder.
use rove_dsp::{braids, finite_sample, warps, Ramp};
use rove_sdk::{AudioConfig, PrepareError, Processor};

pub const ALGORITHM: u32 = 0;
pub const TIMBRE: u32 = 1;
pub const CARRIER: u32 = 2;
pub const FREQUENCY: u32 = 3;
pub const DRIVE_A: u32 = 4;
pub const DRIVE_B: u32 = 5;
pub const MIX: u32 = 6;
pub const AUX: u32 = 7;

pub const BOUNDS: [(f32, f32, f32); 8] = [
    (0.0, 6.0, 3.0),
    (0.0, 1.0, 0.5),
    (0.0, 2.0, 0.0),
    (20.0, 2000.0, 220.0),
    (0.0, 1.0, 0.5),
    (0.0, 1.0, 0.5),
    (0.0, 1.0, 1.0),
    (0.0, 1.0, 0.5),
];

pub struct CrossMod {
    values: [f32; 8],
    ramps: [Ramp; 8],
    rate: u32,
    phase: u32,
}

impl Default for CrossMod {
    fn default() -> Self {
        let values = BOUNDS.map(|(_, _, v)| v);
        Self {
            values,
            ramps: values.map(Ramp::new),
            rate: 0,
            phase: 0,
        }
    }
}

impl Processor for CrossMod {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(8000..=192000).contains(&config.sample_rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        self.rate = config.sample_rate;
        self.ramps = self.values.map(Ramp::new);
        self.phase = 0;
        Ok(())
    }

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        let Some(&(min, max, _)) = BOUNDS.get(id as usize) else {
            return false;
        };
        if !(min..=max).contains(&value) {
            return false;
        }
        let Some(ramp) = self.ramps.get_mut(id as usize) else {
            return false;
        };
        self.values[id as usize] = value;
        ramp.set(value, self.rate / 200)
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.rate == 0 {
            return;
        }
        let [algorithm, timbre, carrier, frequency, drive_a, drive_b, mix, aux] =
            &mut self.ramps;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let dry_l = finite_sample(*l).clamp(-1.0, 1.0);
            let dry_r = finite_sample(*r).clamp(-1.0, 1.0);
            let step = (f64::from(frequency.tick()) * 4_294_967_296.0
                / f64::from(self.rate)) as u32;
            self.phase = self.phase.wrapping_add(step);
            let sine = f32::from(braids::sine(self.phase)) / 32768.0;
            let triangle = f32::from(braids::triangle(self.phase)) / 32768.0;
            let shape = carrier.tick();
            let a = if shape < 1.0 {
                dry_l + (sine - dry_l) * shape
            } else {
                sine + (triangle - sine) * (shape - 1.0)
            };
            let a = (a * drive_a.tick() * 2.0).clamp(-1.0, 1.0);
            let b = (dry_r * drive_b.tick() * 2.0).clamp(-1.0, 1.0);
            let wet = warps::morph(algorithm.tick(), b, a, timbre.tick())
                .unwrap_or(0.0)
                .clamp(-1.0, 1.0);
            let raw = (a + b) * 0.5;
            let auxiliary = wet + (raw - wet) * aux.tick();
            let mix = mix.tick();
            *l = dry_l + (wet - dry_l) * mix;
            *r = dry_r + (auxiliary - dry_r) * mix;
        }
    }
}
