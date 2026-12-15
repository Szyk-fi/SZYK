//! Four independent struck modal bodies using the Rings coefficient plan.
//! Structure, brightness, damping and position are latched at note-on.
use rove_dsp::{
    modal::{ModalBank, ModalPlan},
    rings::{self, Patch},
    Ramp,
};
use rove_sdk::{midi::NoteEvent, AudioConfig, PrepareError, Processor};

pub const POLYPHONY: usize = 4;
pub const GAIN: u32 = 0;
pub const STRUCTURE: u32 = 1;
pub const BRIGHTNESS: u32 = 2;
pub const DAMPING: u32 = 3;
pub const POSITION: u32 = 4;
pub const SPREAD: u32 = 5;

struct Voice {
    bank: ModalBank,
    channel: u8,
    key: u8,
    age: u64,
    held: bool,
    remaining: u32,
    pulse: f32,
    coefficient: f32,
}

impl Voice {
    fn new(empty: ModalPlan) -> Self {
        Self {
            bank: ModalBank::new(empty),
            channel: 0,
            key: 0,
            age: 0,
            held: false,
            remaining: 0,
            pulse: 0.0,
            coefficient: 0.0,
        }
    }

    fn tick(&mut self, fade: u32) -> (f32, f32) {
        if self.remaining == 0 {
            return (0.0, 0.0);
        }
        let source = self.pulse * self.coefficient;
        self.pulse = rove_dsp::finite_sample(self.pulse - source);
        let (odd, even) = self.bank.tick(source);
        let level = (self.remaining as f32 / fade as f32).min(1.0);
        self.remaining -= 1;
        (odd.clamp(-1.0, 1.0) * level, even.clamp(-1.0, 1.0) * level)
    }
}

pub struct Instrument {
    voices: [Voice; POLYPHONY],
    values: [f32; 6],
    frequencies: [f32; 128],
    gain: Ramp,
    spread: Ramp,
    rate: u32,
    age: u64,
}

impl Instrument {
    pub fn new() -> Option<Self> {
        let empty = ModalPlan::new(&[])?;
        Some(Self {
            voices: core::array::from_fn(|_| Voice::new(empty)),
            values: [0.6, 0.25, 0.5, 0.5, 0.3, 0.8],
            frequencies: [0.0; 128],
            gain: Ramp::new(0.6),
            spread: Ramp::new(0.8),
            rate: 0,
            age: 0,
        })
    }

    fn strike(&mut self, channel: u8, key: u8, velocity: u8) -> Option<()> {
        let [_, structure, brightness, damping, position, _] = self.values;
        let frequency = *self.frequencies.get(usize::from(key))?;
        let plan = rings::plan(
            frequency,
            Patch {
                structure,
                brightness,
                damping,
                position,
            },
        )?;
        let index = self
            .voices
            .iter()
            .position(|v| v.remaining > 0 && v.channel == channel && v.key == key)
            .or_else(|| self.voices.iter().position(|v| v.remaining == 0))
            .or_else(|| {
                self.voices
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, v)| (v.held, v.age))
                    .map(|(i, _)| i)
            })?;
        let voice = self.voices.get_mut(index)?;
        self.age = self.age.saturating_add(1);
        voice.bank.set_plan(plan);
        voice.bank.reset();
        voice.channel = channel;
        voice.key = key;
        voice.age = self.age;
        voice.held = true;
        voice.remaining = self.rate * 20;
        // ROVE's bounded internal exciter, not the upstream part-level filter.
        voice.pulse = f32::from(velocity) / 127.0 * 0.125;
        voice.coefficient = (0.03 + 0.8 * brightness * brightness)
            * (48_000.0 / self.rate as f32);
        voice.coefficient = voice.coefficient.clamp(0.01, 1.0);
        Some(())
    }

    fn release(&mut self, channel: u8, key: Option<u8>) {
        for voice in &mut self.voices {
            if voice.held && voice.channel == channel && key.is_none_or(|k| k == voice.key) {
                voice.held = false;
                voice.remaining = voice.remaining.min(self.rate * 2);
            }
        }
    }
}

impl Processor for Instrument {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(32_000..=192_000).contains(&config.sample_rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        let empty = ModalPlan::new(&[]).ok_or(PrepareError::InvalidConfig)?;
        self.voices = core::array::from_fn(|_| Voice::new(empty));
        self.rate = config.sample_rate;
        self.frequencies = core::array::from_fn(|key| {
            (440.0 * 2.0_f64.powf((key as f64 - 69.0) / 12.0) / f64::from(self.rate))
                as f32
        });
        self.age = 0;
        self.gain = Ramp::new(self.values[GAIN as usize]);
        self.spread = Ramp::new(self.values[SPREAD as usize]);
        Ok(())
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.rate == 0 {
            return;
        }
        let fade = self.rate / 20;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let gain = self.gain.tick() / POLYPHONY as f32;
            let spread = self.spread.tick();
            let (mut odd, mut even) = (0.0, 0.0);
            for voice in &mut self.voices {
                let (a, b) = voice.tick(fade);
                odd += a;
                even += b;
            }
            let mono = (odd + even) * 0.5;
            *l += (mono + spread * (odd - mono)) * gain;
            *r += (mono + spread * (even - mono)) * gain;
        }
    }

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        if !(0.0..=1.0).contains(&value) {
            return false;
        }
        let Some(stored) = self.values.get_mut(id as usize) else {
            return false;
        };
        *stored = value;
        match id {
            GAIN => self.gain.set(value, self.rate / 200),
            SPREAD => self.spread.set(value, self.rate / 200),
            _ => true,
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
            } => self.strike(channel, key, velocity).is_some(),
            NoteEvent::Off { channel, key } => {
                self.release(channel, Some(key));
                true
            }
            NoteEvent::AllNotesOff { channel } => {
                self.release(channel, None);
                true
            }
        }
    }
}
