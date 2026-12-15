//! Shared ROVE instrument adapter for pinned Plaits synthesis signal paths.
//! ROVE-specific polyphony, ADSR, and sample-counted control smoothing.
//! MAIN and AUX use separate output planes; StringMachine is stereo.
use rove_dsp::{
    envelope::{Adsr, AdsrConfig, Stage},
    plaits::{
        additive::Additive,
        chiptune::Chiptune,
        chord::Chord,
        fm::Fm,
        grain::Grain,
        phase_distortion::PhaseDistortion,
        string_machine::StringMachine,
        virtual_analog::{Parameters, VirtualAnalog},
        waveshaping::Waveshaping,
        wavetable::Wavetable,
    },
    Ramp,
};
use rove_sdk::{midi::NoteEvent, AudioConfig, PrepareError, Processor};

pub const POLYPHONY: usize = 4;
const ADDITIVE_BLOCK: usize = 12;
pub const GAIN: u32 = 0;
pub const HARMONICS: u32 = 1;
pub const TIMBRE: u32 = 2;
pub const MORPH: u32 = 3;
pub const BOUNDS: [(f32, f32, f32); 4] = [
    (0.0, 1.0, 0.6),
    (0.0, 1.0, 0.5),
    (0.0, 1.0, 0.4),
    (0.0, 1.0, 0.5),
];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Model {
    #[default]
    Analog,
    FeedbackFm,
    PhaseDistortion,
    Waveshaping,
    Additive,
    Grain,
    Wavetable,
    Chord,
    StringMachine,
    Chiptune,
}

// Engines are allocated exclusively during prepare, then moved between active
// and parked slots. Note handling and audio callbacks do not allocate or free.
enum Engine {
    Analog(Box<VirtualAnalog>),
    FeedbackFm(Box<Fm>),
    PhaseDistortion(Box<PhaseDistortion>),
    Waveshaping(Box<Waveshaping>),
    Additive(Box<Additive>),
    Grain(Box<Grain>),
    Wavetable(Box<Wavetable>),
    Chord(Box<Chord>),
    StringMachine(Box<StringMachine>),
    Chiptune(Box<Chiptune>),
}

impl Engine {
    fn new(model: Model, rate: u32) -> Option<Self> {
        match model {
            Model::Analog => VirtualAnalog::new(rate).map(Box::new).map(Self::Analog),
            Model::FeedbackFm => Fm::new(rate).map(Box::new).map(Self::FeedbackFm),
            Model::PhaseDistortion => PhaseDistortion::new(rate).map(Box::new).map(Self::PhaseDistortion),
            Model::Waveshaping => Waveshaping::new(rate).map(Box::new).map(Self::Waveshaping),
            Model::Additive => Additive::new(rate).map(Box::new).map(Self::Additive),
            Model::Grain => Grain::new(rate).map(Box::new).map(Self::Grain),
            Model::Wavetable => Wavetable::new(rate).map(Box::new).map(Self::Wavetable),
            Model::Chord => Chord::new(rate).map(Box::new).map(Self::Chord),
            Model::StringMachine => StringMachine::new(rate).map(Box::new).map(Self::StringMachine),
            Model::Chiptune => Chiptune::new(rate).map(Box::new).map(Self::Chiptune),
        }
    }

    fn reset(&mut self, rate: u32) -> Option<()> {
        match self {
            Self::Analog(engine) => **engine = VirtualAnalog::new(rate)?,
            Self::FeedbackFm(engine) => **engine = Fm::new(rate)?,
            Self::PhaseDistortion(engine) => **engine = PhaseDistortion::new(rate)?,
            Self::Waveshaping(engine) => **engine = Waveshaping::new(rate)?,
            Self::Additive(engine) => **engine = Additive::new(rate)?,
            Self::Grain(engine) => **engine = Grain::new(rate)?,
            Self::Wavetable(engine) => **engine = Wavetable::new(rate)?,
            Self::Chord(engine) => **engine = Chord::new(rate)?,
            Self::StringMachine(engine) => **engine = StringMachine::new(rate)?,
            Self::Chiptune(engine) => **engine = Chiptune::new(rate)?,
        }
        Some(())
    }

    fn render(&mut self, p: Parameters, main: &mut [f32], aux: &mut [f32]) -> Option<()> {
        match self {
            Self::Analog(engine) => engine.render(p, main, aux),
            Self::FeedbackFm(engine) => engine.render(p, main, aux),
            Self::PhaseDistortion(engine) => engine.render(p, main, aux),
            Self::Waveshaping(engine) => engine.render(p, main, aux),
            Self::Additive(engine) => engine.render(p, main, aux),
            Self::Grain(engine) => engine.render(p, main, aux),
            Self::Wavetable(engine) => engine.render(p, main, aux),
            Self::Chord(engine) => engine.render(p, main, aux),
            Self::StringMachine(engine) => engine.render(p, main, aux),
            Self::Chiptune(engine) => engine.render(p, main, aux),
        }
    }
}

impl Model {
    fn engine_bytes(self) -> usize {
        match self {
            Self::Analog => core::mem::size_of::<VirtualAnalog>(),
            Self::FeedbackFm => core::mem::size_of::<Fm>(),
            Self::PhaseDistortion => core::mem::size_of::<PhaseDistortion>(),
            Self::Waveshaping => core::mem::size_of::<Waveshaping>(),
            Self::Additive => core::mem::size_of::<Additive>(),
            Self::Grain => core::mem::size_of::<Grain>(),
            Self::Wavetable => core::mem::size_of::<Wavetable>(),
            Self::Chord => core::mem::size_of::<Chord>(),
            Self::StringMachine => core::mem::size_of::<StringMachine>(),
            Self::Chiptune => core::mem::size_of::<Chiptune>(),
        }
    }
}

struct Voice {
    engine: Engine,
    envelope: Adsr,
    channel: u8,
    key: u8,
    velocity: f32,
    cached_main: [f32; ADDITIVE_BLOCK],
    cached_aux: [f32; ADDITIVE_BLOCK],
    cursor: usize,
}

impl Voice {
    fn tick(&mut self, p: Parameters) -> Option<(f32, f32)> {
        if matches!(
            self.engine,
            Engine::Additive(_)
                | Engine::Wavetable(_)
                | Engine::Chord(_)
                | Engine::StringMachine(_)
        ) {
            // Fixed internal 12-frame cadence for block-rate spectral updates.
            // New parameters take effect at the next internal block boundary.
            if self.cursor == ADDITIVE_BLOCK {
                self.engine.render(p, &mut self.cached_main, &mut self.cached_aux)?;
                self.cursor = 0;
            }
            let main = *self.cached_main.get(self.cursor)?;
            let aux = *self.cached_aux.get(self.cursor)?;
            self.cursor += 1;
            return Some((main, aux));
        }
        let (mut main, mut aux) = ([0.0], [0.0]);
        self.engine.render(p, &mut main, &mut aux)?;
        Some((main[0], aux[0]))
    }
}

pub struct Instrument {
    model: Model,
    voices: [Option<Voice>; POLYPHONY],
    parked: [Option<Engine>; POLYPHONY],
    base: [f32; 4],
    ramps: [Ramp; 4],
    offsets: [f32; 4],
    rate: u32,
}

impl Default for Instrument {
    fn default() -> Self {
        let base = BOUNDS.map(|(_, _, v)| v);
        Self {
            model: Model::Analog,
            voices: core::array::from_fn(|_| None),
            parked: core::array::from_fn(|_| None),
            base,
            ramps: base.map(Ramp::new),
            offsets: [0.0; 4],
            rate: 0,
        }
    }
}

impl Instrument {
    pub fn with_model(model: Model) -> Self {
        Self {
            model,
            ..Self::default()
        }
    }

    /// Fixed object plus all prepared heap payloads; excludes allocator metadata.
    pub fn buffer_bytes(model: Model) -> u64 {
        (core::mem::size_of::<Self>() + POLYPHONY * model.engine_bytes()) as u64
    }

    pub fn active_voices(&self) -> usize {
        self.voices.iter().flatten().count()
    }

    fn start(&mut self, channel: u8, key: u8, velocity: u8) -> bool {
        if let Some(voice) = self
            .voices
            .iter_mut()
            .flatten()
            .find(|v| v.channel == channel && v.key == key)
        {
            voice.velocity = f32::from(velocity) / 127.0;
            voice.envelope.note_on();
            return true;
        }
        // Do not steal a held voice or introduce an abrupt output discontinuity.
        // Over-capacity notes are consumed without creating another voice.
        let Some(index) = self.voices.iter().position(Option::is_none) else {
            return true;
        };
        let Some(mut envelope) = Adsr::new(AdsrConfig {
            attack: self.rate / 200,
            decay: self.rate / 10,
            sustain: 0.8,
            release: self.rate / 5,
        }) else {
            return false;
        };
        let Some(mut engine) = self.parked[index].take() else {
            return false;
        };
        if engine.reset(self.rate).is_none() {
            self.parked[index] = Some(engine);
            return false;
        }
        envelope.note_on();
        self.voices[index] = Some(Voice {
            engine,
            envelope,
            channel,
            key,
            velocity: f32::from(velocity) / 127.0,
            cached_main: [0.0; ADDITIVE_BLOCK],
            cached_aux: [0.0; ADDITIVE_BLOCK],
            cursor: ADDITIVE_BLOCK,
        });
        true
    }

    fn release(&mut self, channel: u8, key: Option<u8>) {
        for voice in self.voices.iter_mut().flatten() {
            if voice.channel == channel && key.is_none_or(|k| k == voice.key) {
                voice.envelope.note_off();
            }
        }
    }
}

impl Processor for Instrument {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(8_000..=192_000).contains(&config.sample_rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        let mut parked = core::array::from_fn(|_| None);
        for slot in &mut parked {
            *slot = Engine::new(self.model, config.sample_rate);
            if slot.is_none() {
                return Err(PrepareError::InvalidConfig);
            }
        }
        self.rate = config.sample_rate;
        self.voices = core::array::from_fn(|_| None);
        self.parked = parked;
        self.ramps = self.base.map(Ramp::new);
        self.offsets.fill(0.0);
        Ok(())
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
            } => self.start(channel, key, velocity),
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

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        let Some(&(min, max, _)) = BOUNDS.get(id as usize) else {
            return false;
        };
        if !(min..=max).contains(&value) {
            return false;
        }
        self.base[id as usize] = value;
        self.ramps[id as usize].set(value, self.rate / 200)
    }

    fn supports_modulation(&self, id: u32) -> bool {
        (id as usize) < BOUNDS.len()
    }

    fn set_modulation(&mut self, id: u32, offset: f32) -> bool {
        if !self.supports_modulation(id) || !(-1.0..=1.0).contains(&offset) {
            return false;
        }
        self.offsets[id as usize] = offset;
        true
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.rate == 0 || left.len() != right.len() {
            return;
        }
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let [gain, harmonics, timbre, morph] = core::array::from_fn(|i| {
                (self.ramps[i].tick() + self.offsets[i]).clamp(0.0, 1.0)
            });
            for (slot, parked) in self.voices.iter_mut().zip(&mut self.parked) {
                if let Some(voice) = slot {
                    let level = voice.envelope.tick() * voice.velocity * gain / POLYPHONY as f32;
                    let p = Parameters {
                        note: f32::from(voice.key).min(120.0),
                        harmonics,
                        timbre,
                        morph,
                    };
                    if let Some((main, aux)) = voice.tick(p) {
                        *l += main * level;
                        *r += aux * level;
                    }
                    if voice.envelope.stage() == Stage::Idle {
                        if let Some(released) = slot.take() {
                            *parked = Some(released.engine);
                        }
                    }
                }
            }
        }
    }
}
