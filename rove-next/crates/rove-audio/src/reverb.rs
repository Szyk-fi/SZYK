//! Small stereo FDN reverb. Delay memory and coefficients are prepared off-thread.
use rove_dsp::{reverb::Fdn, Ramp};
use rove_sdk::{AudioConfig, PrepareError, Processor};

pub const MIX: u32 = 0;
const DELAY_MS: [f64; 4] = [29.7, 37.1, 41.1, 43.7];

fn lengths(rate: u32) -> [usize; 4] {
    DELAY_MS.map(|ms| (ms * f64::from(rate) / 1000.0).round() as usize)
}

pub fn buffer_bytes(rate: u32) -> u64 {
    lengths(rate).into_iter().map(|n| n as u64 * 4).sum()
}

#[derive(Clone, Copy, Debug)]
pub struct Settings {
    pub decay_seconds: f32,
    pub damping: f32,
    pub mix: f32,
}

pub struct StereoReverb {
    settings: Settings,
    network: Option<Fdn>,
    memory: [Vec<f32>; 4],
    mix: Ramp,
    smoothing: u32,
}

impl StereoReverb {
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            network: None,
            memory: core::array::from_fn(|_| Vec::new()),
            mix: Ramp::new(0.0),
            smoothing: 0,
        }
    }
}

impl Processor for StereoReverb {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        let s = self.settings;
        if !(8000..=192000).contains(&config.sample_rate)
            || config.max_frames == 0
            || !(0.1..=10.0).contains(&s.decay_seconds)
            || !(0.0..=0.95).contains(&s.damping)
            || !(0.0..=1.0).contains(&s.mix)
        {
            return Err(PrepareError::InvalidConfig);
        }
        let rate = f64::from(config.sample_rate);
        let lengths = lengths(config.sample_rate);
        let gains = lengths
            .map(|n| 10.0_f64.powf(-3.0 * n as f64 / (rate * f64::from(s.decay_seconds))) as f32);
        let network = Fdn::new(gains, s.damping).ok_or(PrepareError::InvalidConfig)?;
        self.network = Some(network);
        self.memory = lengths.map(|len| vec![0.0; len]);
        self.mix = Ramp::new(s.mix);
        self.smoothing = (rate * 0.01).round() as u32;
        Ok(())
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let Some(network) = self.network.as_mut() else {
            left.fill(0.0);
            right.fill(0.0);
            return;
        };
        let [a, b, c, d] = &mut self.memory;
        let mut memory = [
            a.as_mut_slice(),
            b.as_mut_slice(),
            c.as_mut_slice(),
            d.as_mut_slice(),
        ];
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let dry = [*l, *r].map(rove_dsp::finite_sample);
            let [wet_l, wet_r] = network.tick(&mut memory, dry).unwrap_or([0.0; 2]);
            let mix = self.mix.tick();
            let [dry_l, dry_r] = dry;
            *l = rove_dsp::finite_sample(dry_l * (1.0 - mix) + wet_l * mix);
            *r = rove_dsp::finite_sample(dry_r * (1.0 - mix) + wet_r * mix);
        }
    }

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        if id != MIX || !(0.0..=1.0).contains(&value) {
            return false;
        }
        self.settings.mix = value;
        self.mix.set(value, self.smoothing)
    }
}
