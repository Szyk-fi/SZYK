//! Shared ROVE instrument adapter for pinned Plaits synthesis signal paths.
//! ROVE-specific polyphony, ADSR, and sample-counted control smoothing.
//! MAIN and AUX use separate output planes; StringMachine is stereo.
use rove_dsp::{
    envelope::{Adsr, AdsrConfig, Stage},
    msfa::{Bank as DxBank, BANK_BYTES},
    plaits::virtual_analog::Parameters,
    Ramp,
};
use rove_sdk::{midi::NoteEvent, AudioConfig, PrepareError, Processor};

mod engine;
use engine::Engine;

pub const POLYPHONY: usize = 4;
const ADDITIVE_BLOCK: usize = 12;
const MAX_NATIVE_RELEASE_SECONDS: u32 = 30;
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
    Swarm,
    Noise,
    Particles,
    Modal,
    PhysicalString,
    BassDrum,
    SnareDrum,
    HiHat,
    AnalogVcf,
    WaveTerrain,
    Speech,
    SixOpBass,
    SixOpKeys,
    SixOpTexture,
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
    pending_strike: bool,
    release_frames: u32,
    tail_frames: Option<u32>,
}

impl Voice {
    fn native_envelope(&self) -> bool {
        matches!(self.engine, Engine::SixOp(_))
    }

    /// Keep a released FM voice alive until its own envelopes finish.
    /// A short final fade also handles nonzero DX release levels.
    fn native_tail(&mut self, rate: u32) -> (f32, bool) {
        if !matches!(self.envelope.stage(), Stage::Idle | Stage::Release) {
            return (1.0, false);
        }
        self.release_frames = self.release_frames.saturating_add(1);
        let fade = (rate / 200).max(1);
        if self.tail_frames.is_none()
            && ((self.cursor == ADDITIVE_BLOCK && self.engine.native_release_complete())
                || self.release_frames >= rate * MAX_NATIVE_RELEASE_SECONDS)
        {
            self.tail_frames = Some(fade);
        }
        match &mut self.tail_frames {
            Some(left) => {
                *left = left.saturating_sub(1);
                (*left as f32 / fade as f32, *left == 0)
            }
            None => (1.0, false),
        }
    }

    fn tick(&mut self, p: Parameters) -> Option<(f32, f32)> {
        let gate = !matches!(self.envelope.stage(), Stage::Idle | Stage::Release);
        if matches!(
            self.engine,
            Engine::Additive(_)
                | Engine::Wavetable(_)
                | Engine::Chord(_)
                | Engine::StringMachine(_)
                | Engine::Swarm(_)
                | Engine::Noise(_)
                | Engine::Particles(_)
                | Engine::Modal(_)
                | Engine::PhysicalString(_)
                | Engine::BassDrum(_)
                | Engine::SnareDrum(_)
                | Engine::HiHat(_)
                | Engine::WaveTerrain(_)
                | Engine::Speech(_)
                | Engine::SixOp(_)
        ) {
            // Fixed internal 12-frame cadence for block-rate spectral updates.
            // New parameters take effect at the next internal block boundary.
            if self.cursor == ADDITIVE_BLOCK {
                self.engine.render(
                    p,
                    self.pending_strike,
                    gate,
                    self.velocity,
                    &mut self.cached_main,
                    &mut self.cached_aux,
                )?;
                self.pending_strike = false;
                self.cursor = 0;
            }
            let main = *self.cached_main.get(self.cursor)?;
            let aux = *self.cached_aux.get(self.cursor)?;
            self.cursor += 1;
            return Some((main, aux));
        }
        let (mut main, mut aux) = ([0.0], [0.0]);
        self.engine.render(p, self.pending_strike, gate, self.velocity, &mut main, &mut aux)?;
        self.pending_strike = false;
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
    fm_bank: Option<Box<[u8; BANK_BYTES]>>,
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
            fm_bank: None,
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

    /// Only six-operator models accept a DX7 bulk asset.
    pub fn accepts_fm_bank(model: Model) -> bool {
        matches!(model, Model::SixOpBass | Model::SixOpKeys | Model::SixOpTexture)
    }

    pub fn valid_fm_bank(packet: &[u8]) -> bool {
        DxBank::parse(packet).is_ok()
    }

    /// Configure an instance before its first prepare. No live asset mutation.
    pub fn set_fm_bank(&mut self, packet: &[u8]) -> bool {
        if self.rate != 0 || !Self::accepts_fm_bank(self.model)
            || !Self::valid_fm_bank(packet)
        {
            return false;
        }
        let Ok(bytes) = <&[u8; BANK_BYTES]>::try_from(packet) else {
            return false;
        };
        self.fm_bank = Some(Box::new(*bytes));
        true
    }

    /// Fixed object plus all prepared heap payloads; excludes allocator metadata.
    pub fn buffer_bytes(model: Model) -> u64 {
        let asset = if Self::accepts_fm_bank(model) { BANK_BYTES } else { 0 };
        (core::mem::size_of::<Self>() + POLYPHONY * model.engine_bytes() + asset) as u64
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
            voice.pending_strike = true;
            voice.release_frames = 0;
            voice.tail_frames = None;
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
            pending_strike: true,
            release_frames: 0,
            tail_frames: None,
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
            let mut engine =
                Engine::new(self.model, config.sample_rate).ok_or(PrepareError::InvalidConfig)?;
            if let Some(bank) = &self.fm_bank {
                engine.import_fm_bank(bank.as_slice()).ok_or(PrepareError::InvalidConfig)?;
            }
            *slot = Some(engine);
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
                    let outer = voice.envelope.tick();
                    let native = voice.native_envelope();
                    let level = if native { 1.0 } else { outer * voice.velocity }
                        * gain / POLYPHONY as f32;
                    let p = Parameters {
                        note: f32::from(voice.key).min(120.0),
                        harmonics,
                        timbre,
                        morph,
                    };
                    let sample = voice.tick(p);
                    let (tail, finished) = if native {
                        voice.native_tail(self.rate)
                    } else {
                        (1.0, voice.envelope.stage() == Stage::Idle)
                    };
                    if let Some((main, aux)) = sample {
                        *l += main * level * tail;
                        *r += aux * level * tail;
                    }
                    if finished {
                        if let Some(released) = slot.take() {
                            *parked = Some(released.engine);
                        }
                    }
                }
            }
        }
    }
}
