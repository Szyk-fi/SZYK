//! First Elements-derived ROVE instrument. Shared modal bank and original
//! Flow recurrence with ROVE procedural strike, breath and friction excitation.
use rove_dsp::{
    elements::{self, Flow, Patch},
    modal::{ModalBank, ModalPlan},
    physical_excitation::{Continuous, PhysicalExciter, Strike},
    Ramp,
};
use rove_sdk::{midi::NoteEvent, AudioConfig, PrepareError, Processor};

pub const POLYPHONY: usize = 4;
pub const GAIN: u32 = 0;
pub const BOW: u32 = 1;
pub const BLOW: u32 = 2;
pub const STRIKE: u32 = 3;
pub const GEOMETRY: u32 = 4;
pub const BRIGHTNESS: u32 = 5;
pub const DAMPING: u32 = 6;
pub const POSITION: u32 = 7;
pub const SPREAD: u32 = 8;
pub const DEFAULTS: [f32; 9] = [0.6, 0.3, 0.2, 0.7, 0.25, 0.5, 0.5, 0.3, 0.8];

#[derive(Clone, Copy)]
struct Live {
    bow: f32,
    blow: f32,
}

struct Voice {
    bank: ModalBank,
    exciter: PhysicalExciter,
    flow: Flow,
    channel: u8,
    key: u8,
    age: u64,
    held: bool,
    remaining: u32,
    velocity: f32,
    brightness: f32,
    envelope: Ramp,
    surface: f32,
}

impl Voice {
    fn new(empty: ModalPlan) -> Self {
        Self {
            bank: ModalBank::new(empty),
            exciter: PhysicalExciter::new(0),
            flow: Flow::new(0),
            channel: 0,
            key: 0,
            age: 0,
            held: false,
            remaining: 0,
            velocity: 0.0,
            brightness: 0.5,
            envelope: Ramp::new(0.0),
            surface: 0.0,
        }
    }

    fn tick(&mut self, live: Live, fade: u32) -> (f32, f32) {
        if self.remaining == 0 {
            return (0.0, 0.0);
        }
        let envelope = self.envelope.tick() * self.velocity;
        let Some(control) = Continuous::new(
            live.blow * envelope,
            self.brightness,
            live.bow * envelope,
            0.25,
        ) else {
            return (0.0, 0.0);
        };
        let sources = self.exciter.tick(control, self.surface);
        let flow = self.flow.tick(0.7).unwrap_or(0.0);
        let input = (sources.contact + sources.breath + sources.bow * flow) * 0.125;
        let (odd, even) = self.bank.tick(input);
        // Explicit one-sample causal feedback, bounded before friction lookup.
        self.surface = (odd + even).clamp(-1.0, 1.0);
        let level = (self.remaining as f32 / fade as f32).min(1.0);
        self.remaining -= 1;
        (odd.clamp(-1.0, 1.0) * level, even.clamp(-1.0, 1.0) * level)
    }
}

pub struct Instrument {
    voices: [Voice; POLYPHONY],
    values: [f32; 9],
    ramps: [Ramp; 4],
    frequencies: [f32; 128],
    rate: u32,
    age: u64,
}

impl Instrument {
    pub fn new() -> Option<Self> {
        let empty = ModalPlan::new(&[])?;
        Some(Self {
            voices: core::array::from_fn(|_| Voice::new(empty)),
            values: DEFAULTS,
            ramps: [0.6, 0.3, 0.2, 0.8].map(Ramp::new),
            frequencies: [0.0; 128],
            rate: 0,
            age: 0,
        })
    }

    fn start(&mut self, channel: u8, key: u8, velocity: u8) -> Option<()> {
        let [_, _, _, strike, structure, brightness, damping, position, _] = self.values;
        let plan = elements::plan(
            *self.frequencies.get(usize::from(key))?,
            Patch {
                structure,
                brightness,
                damping,
                position,
            },
        )?;
        let accent = f32::from(velocity) / 127.0;
        let contact = Strike::new((self.rate / 500).max(3), strike * accent, brightness)?;
        let slot = self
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
        let voice = self.voices.get_mut(slot)?;
        self.age = self.age.saturating_add(1);
        let seed = (self.age as u32).wrapping_add(0x454c_454d);
        voice.bank.set_plan(plan);
        voice.bank.reset();
        voice.exciter.reset(seed);
        voice.exciter.trigger(contact);
        voice.flow = Flow::new(seed ^ 0x464c_4f57);
        voice.channel = channel;
        voice.key = key;
        voice.age = self.age;
        voice.held = true;
        voice.remaining = self.rate * 60;
        voice.velocity = accent;
        voice.brightness = brightness;
        voice.surface = 0.0;
        voice.envelope = Ramp::new(0.0);
        voice.envelope.set(1.0, self.rate / 100);
        Some(())
    }

    fn release(&mut self, channel: u8, key: Option<u8>) {
        for voice in &mut self.voices {
            if voice.held && voice.channel == channel && key.is_none_or(|k| k == voice.key) {
                voice.held = false;
                voice.envelope.set(0.0, self.rate / 10);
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
        self.age = 0;
        self.frequencies = core::array::from_fn(|key| {
            (440.0 * 2.0_f64.powf((key as f64 - 69.0) / 12.0) / f64::from(self.rate))
                as f32
        });
        let [gain, bow, blow, _, _, _, _, _, spread] = self.values;
        self.ramps = [gain, bow, blow, spread].map(Ramp::new);
        Ok(())
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.rate == 0 {
            return;
        }
        let [gain, bow, blow, spread] = &mut self.ramps;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let gain = gain.tick() / POLYPHONY as f32;
            let live = Live {
                bow: bow.tick(),
                blow: blow.tick(),
            };
            let spread = spread.tick();
            let (mut odd, mut even) = (0.0, 0.0);
            for voice in &mut self.voices {
                let (a, b) = voice.tick(live, self.rate / 20);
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
        let [gain, bow, blow, spread] = &mut self.ramps;
        let ramp = match id {
            GAIN => gain,
            BOW => bow,
            BLOW => blow,
            SPREAD => spread,
            _ => return true,
        };
        ramp.set(value, self.rate / 200)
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
