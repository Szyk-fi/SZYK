//! Eight-voice instrument using the pinned Braids fixed-point fold kernel.
//! Native 96 kHz oscillator, with two-sample averaging at the 48 kHz host.
//! This is an initial folding model, not the complete upstream macro oscillator.
use rove_dsp::{braids::FoldOscillator, Ramp};
use rove_sdk::{midi::NoteEvent, AudioConfig, PrepareError, Processor};

pub const POLYPHONY: usize = 8;
pub const GAIN: u32 = 0;
pub const TIMBRE: u32 = 1;
pub const BALANCE: u32 = 2;

#[derive(Clone, Copy, Default)]
struct Voice {
    oscillator: FoldOscillator,
    channel: u8,
    key: u8,
    age: u64,
    active: bool,
    held: bool,
    level: f32,
    target: f32,
    remaining: u32,
}

impl Voice {
    fn release(&mut self, frames: u32) {
        self.held = false;
        self.target = 0.0;
        self.remaining = frames;
    }

    fn tick(&mut self, timbre: u16, balance: u16, oversample: usize) -> f32 {
        if !self.active {
            return 0.0;
        }
        if self.remaining > 0 {
            self.level += (self.target - self.level) / self.remaining as f32;
            self.remaining -= 1;
        }
        if !self.held && self.remaining == 0 {
            self.active = false;
            return 0.0;
        }
        let mut sum = 0.0;
        for _ in 0..oversample {
            sum += f32::from(
                self.oscillator
                    .tick(i16::from(self.key) * 128, timbre, balance, false)
                    .unwrap_or(0),
            );
        }
        sum * self.level / (32768.0 * oversample as f32)
    }
}

pub struct Instrument {
    voices: [Voice; POLYPHONY],
    age: u64,
    values: [f32; 3],
    ramps: [Ramp; 3],
    attack: u32,
    release: u32,
    oversample: usize,
}

impl Default for Instrument {
    fn default() -> Self {
        let values = [0.6, 0.4, 0.5];
        Self {
            voices: [Voice::default(); POLYPHONY],
            age: 0,
            values,
            ramps: values.map(Ramp::new),
            attack: 0,
            release: 0,
            oversample: 0,
        }
    }
}

impl Instrument {
    fn start(&mut self, channel: u8, key: u8, velocity: u8) -> bool {
        let selected = self
            .voices
            .iter_mut()
            .find(|v| v.active && v.channel == channel && v.key == key);
        let voice = if let Some(voice) = selected {
            voice
        } else {
            let Some(index) = self
                .voices
                .iter()
                .position(|v| !v.active)
                .or_else(|| {
                    self.voices
                        .iter()
                        .enumerate()
                        .min_by_key(|(_, v)| (v.held, v.age))
                        .map(|(i, _)| i)
                })
            else {
                return false;
            };
            let Some(voice) = self.voices.get_mut(index) else {
                return false;
            };
            voice
        };
        self.age = self.age.saturating_add(1);
        *voice = Voice {
            channel,
            key,
            age: self.age,
            active: true,
            held: true,
            target: f32::from(velocity) / 127.0,
            remaining: self.attack,
            ..Voice::default()
        };
        true
    }
}

impl Processor for Instrument {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if config.max_frames == 0 || !matches!(config.sample_rate, 48_000 | 96_000) {
            return Err(PrepareError::InvalidConfig);
        }
        self.oversample = (96_000 / config.sample_rate) as usize;
        self.attack = config.sample_rate / 200;
        self.release = config.sample_rate / 20;
        self.voices.fill(Voice::default());
        self.age = 0;
        self.ramps = self.values.map(Ramp::new);
        Ok(())
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.oversample == 0 {
            return;
        }
        let [gain, timbre, balance] = &mut self.ramps;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let gain = gain.tick();
            let timbre = (timbre.tick() * 32767.0).round() as u16;
            let balance = (balance.tick() * 32767.0).round() as u16;
            let sample = self
                .voices
                .iter_mut()
                .map(|voice| voice.tick(timbre, balance, self.oversample))
                .sum::<f32>()
                * (gain / POLYPHONY as f32);
            *l += sample;
            *r += sample;
        }
    }

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        if !(0.0..=1.0).contains(&value) {
            return false;
        }
        let Some(stored) = self.values.get_mut(id as usize) else {
            return false;
        };
        let Some(ramp) = self.ramps.get_mut(id as usize) else {
            return false;
        };
        *stored = value;
        ramp.set(value, self.attack)
    }

    fn note(&mut self, event: NoteEvent) -> bool {
        if self.oversample == 0 || !event.valid() {
            return false;
        }
        match event {
            NoteEvent::On {
                channel,
                key,
                velocity,
            } => self.start(channel, key, velocity),
            NoteEvent::Off { channel, key } => {
                for voice in &mut self.voices {
                    if voice.held && voice.channel == channel && voice.key == key {
                        voice.release(self.release);
                    }
                }
                true
            }
            NoteEvent::AllNotesOff { channel } => {
                for voice in &mut self.voices {
                    if voice.held && voice.channel == channel {
                        voice.release(self.release);
                    }
                }
                true
            }
        }
    }
}
