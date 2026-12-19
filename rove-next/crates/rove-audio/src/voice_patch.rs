//! A polyphonic instrument assembled from shared DSP blocks by a text patch
//! (see `spec`). This is how apps reuse the same blocks instead of each
//! compiling its own copy: the patch names blocks from `blocks::Kind`, wires
//! them, and maps up to eight macros onto their inputs.
//!
//! Voice handling matches the compiled Plaits adapter (`plaits_va`): the
//! same retrigger rule, first-free-slot allocation, parameter ramps over
//! 5 ms and modulation offsets, so a patch that wires the same blocks the
//! same way renders the same samples.
pub mod blocks;
pub mod spec;

use blocks::{Block, MAX_INPUTS, MAX_OUTPUTS};
use rove_dsp::Ramp;
use rove_sdk::{midi::NoteEvent, AudioConfig, PrepareError, Processor};
pub use spec::{Error, Source, Spec, MAX_MACROS};

struct Voice {
    blocks: Vec<Block>,
    /// Block outputs, `MAX_OUTPUTS` per block.
    signals: Vec<f32>,
    active: bool,
    channel: u8,
    key: u8,
    velocity: f32,
    gate: bool,
    strike: bool,
}

pub struct VoicePatch {
    spec: Spec,
    voices: Vec<Voice>,
    base: [f32; MAX_MACROS],
    ramps: [Ramp; MAX_MACROS],
    offsets: [f32; MAX_MACROS],
    rate: u32,
}

impl VoicePatch {
    pub fn new(spec: Spec) -> Self {
        let base = [0.5; MAX_MACROS];
        Self {
            spec,
            voices: Vec::new(),
            base,
            ramps: base.map(Ramp::new),
            offsets: [0.0; MAX_MACROS],
            rate: 0,
        }
    }

    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.active).count()
    }

    fn start(&mut self, channel: u8, key: u8, velocity: u8) -> bool {
        let velocity = f32::from(velocity) / 127.0;
        if let Some(voice) = self
            .voices
            .iter_mut()
            .find(|v| v.active && v.channel == channel && v.key == key)
        {
            voice.velocity = velocity;
            voice.gate = true;
            voice.strike = true;
            return true;
        }
        let Some(voice) = self.voices.iter_mut().find(|v| !v.active) else {
            return true;
        };
        for block in &mut voice.blocks {
            if block.reset(self.rate).is_none() {
                return false;
            }
        }
        voice.signals.fill(0.0);
        voice.active = true;
        voice.channel = channel;
        voice.key = key;
        voice.velocity = velocity;
        voice.gate = true;
        voice.strike = false;
        true
    }

    fn release(&mut self, channel: u8, key: Option<u8>) {
        for voice in self.voices.iter_mut().filter(|v| v.active) {
            if voice.channel == channel && key.is_none_or(|k| k == voice.key) {
                voice.gate = false;
            }
        }
    }
}

fn read(source: Source, voice: &Voice, macros: &[f32; MAX_MACROS]) -> f32 {
    match source {
        Source::Zero => 0.0,
        Source::Constant(v) => v,
        Source::Voice(0) => f32::from(voice.key),
        Source::Voice(1) => f32::from(u8::from(voice.gate)),
        Source::Voice(_) => voice.velocity,
        Source::Macro(i) => macros.get(i).copied().unwrap_or(0.0),
        Source::Block { block, port } => voice
            .signals
            .get(block * MAX_OUTPUTS + port)
            .copied()
            .unwrap_or(0.0),
    }
}

impl Processor for VoicePatch {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(8_000..=192_000).contains(&config.sample_rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        let mut voices = Vec::with_capacity(self.spec.voices);
        for _ in 0..self.spec.voices {
            let blocks = self
                .spec
                .blocks
                .iter()
                .map(|b| Block::new(b.kind, &b.settings, config.sample_rate))
                .collect::<Option<Vec<_>>>()
                .ok_or(PrepareError::InvalidConfig)?;
            voices.push(Voice {
                signals: vec![0.0; blocks.len() * MAX_OUTPUTS],
                blocks,
                active: false,
                channel: 0,
                key: 0,
                velocity: 0.0,
                gate: false,
                strike: false,
            });
        }
        self.voices = voices;
        self.rate = config.sample_rate;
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

    /// Macro slots are the parameters, normalized 0..1.
    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        let slot = id as usize;
        if slot >= MAX_MACROS || !(0.0..=1.0).contains(&value) {
            return false;
        }
        self.base[slot] = value;
        self.ramps[slot].set(value, self.rate / 200)
    }

    fn supports_modulation(&self, id: u32) -> bool {
        self.spec.macros.iter().any(|m| m.slot == id as usize)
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
        let spec = &self.spec;
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let macros: [f32; MAX_MACROS] =
                core::array::from_fn(|i| (self.ramps[i].tick() + self.offsets[i]).clamp(0.0, 1.0));
            for voice in self.voices.iter_mut().filter(|v| v.active) {
                for &index in &spec.delays {
                    let value = voice.blocks.get(index).and_then(Block::delayed);
                    if let (Some(value), Some(slot)) =
                        (value, voice.signals.get_mut(index * MAX_OUTPUTS))
                    {
                        *slot = value;
                    }
                }
                for &index in &spec.order {
                    let Some(def) = spec.blocks.get(index) else {
                        continue;
                    };
                    let input: [f32; MAX_INPUTS] =
                        core::array::from_fn(|i| read(def.inputs[i], voice, &macros));
                    let mut out = [0.0; MAX_OUTPUTS];
                    if let Some(block) = voice.blocks.get_mut(index) {
                        block.tick(&input, voice.strike, self.rate, &mut out);
                    }
                    let base = index * MAX_OUTPUTS;
                    if let Some(slots) = voice.signals.get_mut(base..base + MAX_OUTPUTS) {
                        slots.copy_from_slice(&out);
                    }
                }
                for &index in &spec.delays {
                    let Some(def) = spec.blocks.get(index) else {
                        continue;
                    };
                    let value = read(def.inputs[0], voice, &macros);
                    if let Some(block) = voice.blocks.get_mut(index) {
                        block.store(value);
                    }
                }
                voice.strike = false;
                *l += read(spec.out[0], voice, &macros);
                *r += read(spec.out[1], voice, &macros);
                if voice.blocks.get(spec.end).is_some_and(Block::idle) {
                    voice.active = false;
                }
            }
        }
    }
}

impl VoicePatch {
    /// Bytes the prepared voices reserve, excluding allocator overhead.
    pub fn payload_bytes(spec: &Spec) -> u64 {
        let per_voice: usize = spec
            .blocks
            .iter()
            .map(|b| blocks::Block::reserved_bytes(b.kind) + MAX_OUTPUTS * size_of::<f32>())
            .sum();
        (size_of::<Self>() + spec.voices * (size_of::<Voice>() + per_voice)) as u64
    }
}
