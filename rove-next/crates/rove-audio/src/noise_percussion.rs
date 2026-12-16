//! Eight-voice noise percussion instrument using sndkit modal/bit/chaos
//! primitives and DaisySP Dust. The instrument design is original ROVE.
use rove_dsp::{
    daisy::Dust,
    sndkit::{self, BitNoise, ChaosNoise},
    sndkit_modal::{Coefficients, Resonator},
    Ramp,
};
use rove_sdk::{midi::NoteEvent, AudioConfig, PrepareError, Processor};

pub const POLYPHONY: usize = 8;
pub const DEFAULTS: [f32; 7] = [0.6, 250.0, 0.0, 5000.0, 45.0, 0.8, 0.7];
pub const BOUNDS: [(f32, f32); 7] = [
    (0.0, 1.0),
    (20.0, 2000.0),
    (0.0, 2.0),
    (100.0, 20000.0),
    (0.5, 200.0),
    (0.0, 1.0),
    (0.0, 1.0),
];

struct Voice {
    modes: [Resonator; 3],
    coefficients: Option<[Coefficients; 3]>,
    bit: BitNoise,
    chaos: Option<ChaosNoise>,
    dust: Dust,
    clock: u32,
    color: u8,
    channel: u8,
    age: u64,
    remaining: u32,
    duration: u32,
    velocity: f32,
    body: f32,
    pan: f32,
}

impl Voice {
    fn new() -> Self {
        Self {
            modes: core::array::from_fn(|_| Resonator::default()),
            coefficients: None,
            bit: BitNoise::default(),
            chaos: ChaosNoise::new(0.25),
            dust: Dust::new(0),
            clock: 0,
            color: 0,
            channel: 0,
            age: 0,
            remaining: 0,
            duration: 0,
            velocity: 0.0,
            body: 0.0,
            pan: 0.0,
        }
    }

    fn tick(&mut self, fade: u32) -> (f32, f32) {
        let Some(coefficients) = self.coefficients else {
            return (0.0, 0.0);
        };
        if self.remaining == 0 {
            return (0.0, 0.0);
        }
        let elapsed = self.duration.saturating_sub(self.remaining);
        let excitation_frames = (self.duration / 8).max(1);
        let excitation = (1.0 - elapsed as f32 / excitation_frames as f32).max(0.0);
        let noise = match self.color {
            0 => self.dust.tick(0.8).unwrap_or(0.0),
            1 => self.bit.tick(self.clock, false).unwrap_or(0.0),
            _ => self
                .chaos
                .as_mut()
                .and_then(|c| c.tick(self.clock, 1.7))
                .map_or(0.0, |v| (v * 2.0 - 1.0).clamp(-1.0, 1.0)),
        };
        let input = noise * excitation;
        let modal = self
            .modes
            .iter_mut()
            .zip(coefficients)
            .map(|(mode, c)| mode.tick(input, c))
            .sum::<f32>()
            / 3.0;
        let level = (self.remaining as f32 / fade as f32).min(1.0) * self.velocity;
        self.remaining -= 1;
        let output = (input + (modal - input) * self.body).clamp(-1.0, 1.0) * level;
        (
            output * (1.0 - self.pan) * 0.5,
            output * (1.0 + self.pan) * 0.5,
        )
    }
}

pub struct NoisePercussion {
    values: [f32; 7],
    gain: Ramp,
    voices: [Voice; POLYPHONY],
    frequencies: [f32; 128],
    rate: u32,
    age: u64,
}

impl Default for NoisePercussion {
    fn default() -> Self {
        Self {
            values: DEFAULTS,
            gain: Ramp::new(DEFAULTS[0]),
            voices: core::array::from_fn(|_| Voice::new()),
            frequencies: [0.0; 128],
            rate: 0,
            age: 0,
        }
    }
}

impl NoisePercussion {
    fn start(&mut self, channel: u8, key: u8, velocity: u8) -> Option<()> {
        let [_, decay_ms, color, clock_hz, q, body, spread] = self.values;
        let frequency = self
            .frequencies
            .get(usize::from(key))?
            .clamp(20.0, self.rate as f32 * 0.09);
        let [Some(a), Some(b), Some(c)] =
            [1.0, 1.5, 2.1].map(|ratio| Coefficients::new(frequency * ratio, self.rate, q))
        else {
            return None;
        };
        let clock = sndkit::increment(clock_hz.min(self.rate as f32), self.rate)?;
        let slot = self
            .voices
            .iter()
            .position(|v| v.remaining == 0)
            .or_else(|| {
                self.voices
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, v)| v.age)
                    .map(|(i, _)| i)
            })?;
        let voice = self.voices.get_mut(slot)?;
        self.age = self.age.saturating_add(1);
        let seed = (self.age as u32).wrapping_add(0x4e4f_4953);
        let duration = (decay_ms * self.rate as f32 / 1000.0).round().max(1.0) as u32;
        *voice = Voice {
            coefficients: Some([a, b, c]),
            dust: Dust::new(seed),
            clock,
            color: color.round() as u8,
            channel,
            age: self.age,
            remaining: duration,
            duration,
            velocity: f32::from(velocity) / 127.0,
            body,
            pan: (2.0 * (f32::from(key % 12) / 11.0) - 1.0) * spread,
            ..Voice::new()
        };
        Some(())
    }
}

impl Processor for NoisePercussion {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(8000..=192000).contains(&config.sample_rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        self.rate = config.sample_rate;
        self.voices = core::array::from_fn(|_| Voice::new());
        self.gain = Ramp::new(self.values[0]);
        self.age = 0;
        self.frequencies =
            core::array::from_fn(|key| (440.0 * 2.0_f64.powf((key as f64 - 69.0) / 12.0)) as f32);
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
        *slot = value;
        if id == 0 {
            self.gain.set(value, self.rate / 200)
        } else {
            true
        }
    }

    fn note(&mut self, event: NoteEvent) -> bool {
        if self.rate == 0 || !event.valid() {
            return false;
        }
        match event {
            NoteEvent::On {
                channel,
                key,
                velocity,
            } => self.start(channel, key, velocity).is_some(),
            // One-shot percussion tails deliberately survive ordinary note-off.
            NoteEvent::Off { .. } => true,
            NoteEvent::AllNotesOff { channel } => {
                for voice in &mut self.voices {
                    if voice.channel == channel {
                        voice.remaining = voice.remaining.min(self.rate / 200);
                    }
                }
                true
            }
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.rate == 0 {
            return;
        }
        let fade = (self.rate / 200).max(1);
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let gain = self.gain.tick() / POLYPHONY as f32;
            let (mut a, mut b) = (0.0, 0.0);
            for voice in &mut self.voices {
                let (x, y) = voice.tick(fade);
                a += x;
                b += y;
            }
            *l += a * gain;
            *r += b * gain;
        }
    }
}
