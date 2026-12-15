//! Original polyphonic modal instrument using shared physical excitation.
//! Preparation caches all MIDI-key plans; audio rendering uses fixed voices.
use rove_dsp::{
    finite_sample,
    modal::{ModalBank, ModalPlan, Mode},
    physical_excitation::{Continuous, PhysicalExciter, Strike},
    Ramp,
};
use rove_sdk::{midi::NoteEvent, AudioConfig, PrepareError, Processor};

pub const POLYPHONY: usize = 8;
pub const GAIN_ID: u32 = 0;
pub const BRIGHTNESS_ID: u32 = 1;
pub const SPREAD_ID: u32 = 2;
pub const MODEL_ID: u32 = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Preset {
    #[default]
    Wood,
    Metal,
    Air,
}

const PRESETS: [Preset; 3] = [Preset::Wood, Preset::Metal, Preset::Air];

/// Prepared modal plan cache, excluding inline processor state.
pub fn buffer_bytes() -> u64 {
    (PRESETS.len() * 128 * std::mem::size_of::<ModalPlan>()) as u64
}

impl Preset {
    fn index(self) -> usize {
        match self {
            Self::Wood => 0,
            Self::Metal => 1,
            Self::Air => 2,
        }
    }

    fn ratios(self) -> [f64; 8] {
        match self {
            Self::Wood => [1.0, 2.76, 5.4, 8.93, 13.34, 18.64, 24.82, 31.87],
            Self::Metal => [1.0, 2.0, 2.76, 3.76, 5.4, 7.12, 9.2, 12.0],
            Self::Air => [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0],
        }
    }

    fn decay(self) -> f64 {
        match self {
            Self::Wood => 0.35,
            Self::Metal => 1.8,
            Self::Air => 0.2,
        }
    }

    fn strike(self, rate: u32, accent: f32) -> Option<Strike> {
        let (divisor, noise) = match self {
            Self::Wood => (1000, 0.25),
            Self::Metal => (2000, 0.1),
            Self::Air => (1000, 0.8),
        };
        Strike::new((rate / divisor).max(3), accent, noise)
    }
}

/// All modes use approximate modal coefficients; high-frequency partials
/// above 0.45 cycles/sample are omitted rather than folded.
fn plan(preset: Preset, key: u8, rate: u32) -> Option<ModalPlan> {
    let fundamental = 440.0 * 2.0_f64.powf((f64::from(key) - 69.0) / 12.0);
    let mut modes = Vec::with_capacity(8);
    for (i, ratio) in preset.ratios().into_iter().enumerate() {
        let hz = fundamental * ratio;
        let frequency = hz / f64::from(rate);
        if frequency > 0.45 {
            break;
        }
        let decay = preset.decay() / (1.0 + 0.2 * i as f64);
        let q = (core::f64::consts::PI * hz * decay / 1000.0_f64.ln()).max(0.5);
        let gain = 0.7 / (1.0 + i as f32);
        modes.push(Mode::new(frequency as f32, q as f32, gain)?);
    }
    ModalPlan::new(&modes)
}

struct Voice {
    bank: ModalBank,
    exciter: PhysicalExciter,
    channel: u8,
    key: u8,
    velocity: f32,
    preset: Preset,
    active: bool,
    held: bool,
    release: u32,
    serial: u64,
    last: (f32, f32),
    tail: (f32, f32),
    fade: u32,
}

impl Voice {
    fn new(empty: ModalPlan, seed: u32) -> Self {
        Self {
            bank: ModalBank::new(empty),
            exciter: PhysicalExciter::new(seed),
            channel: 0,
            key: 0,
            velocity: 0.0,
            preset: Preset::Wood,
            active: false,
            held: false,
            release: 0,
            serial: 0,
            last: (0.0, 0.0),
            tail: (0.0, 0.0),
            fade: 0,
        }
    }

    fn tick(&mut self, brightness: f32, release_frames: u32, fade_frames: u32) -> (f32, f32) {
        let envelope = if self.held {
            1.0
        } else {
            self.release as f32 / release_frames as f32
        };
        let breath = if self.preset == Preset::Air {
            0.5 * self.velocity * envelope
        } else {
            0.0
        };
        let Some(control) = Continuous::new(breath, brightness, 0.0, 0.0) else {
            return (0.0, 0.0);
        };
        let source = self.exciter.tick(control, 0.0);
        let (main, aux) = self.bank.tick(source.contact + source.breath);
        if !self.held {
            self.release = self.release.saturating_sub(1);
            if self.release == 0 {
                self.active = false;
            }
        }
        let blend = self.fade as f32 / fade_frames as f32;
        let output = (
            main * envelope * (1.0 - blend) + self.tail.0 * blend,
            aux * envelope * (1.0 - blend) + self.tail.1 * blend,
        );
        self.fade = self.fade.saturating_sub(1);
        self.last = output;
        output
    }
}

pub struct ModalInstrument {
    voices: [Voice; POLYPHONY],
    plans: Vec<ModalPlan>,
    preset: Preset,
    rate: u32,
    release_frames: u32,
    gain: Ramp,
    brightness: Ramp,
    spread: Ramp,
    base: [f32; 3],
    modulation: [f32; 3],
    seed: u32,
    dropped: u64,
    stolen: u64,
    serial: u64,
    fade_frames: u32,
}

impl ModalInstrument {
    pub fn new(seed: u32) -> Option<Self> {
        let empty = ModalPlan::new(&[])?;
        Some(Self {
            voices: core::array::from_fn(|i| Voice::new(empty, seed.wrapping_add(i as u32))),
            plans: Vec::new(),
            preset: Preset::Wood,
            rate: 0,
            release_frames: 1,
            gain: Ramp::new(0.5),
            brightness: Ramp::new(0.7),
            spread: Ramp::new(0.5),
            base: [0.5, 0.7, 0.5],
            modulation: [0.0; 3],
            seed,
            dropped: 0,
            stolen: 0,
            serial: 0,
            fade_frames: 1,
        })
    }

    /// Preset changes apply only to new notes.
    pub fn select_preset(&mut self, preset: Preset) {
        self.preset = preset;
    }

    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.active).count()
    }

    pub fn dropped_notes(&self) -> u64 {
        self.dropped
    }

    pub fn stolen_notes(&self) -> u64 {
        self.stolen
    }

    fn start(&mut self, channel: u8, key: u8, velocity: u8) -> bool {
        let index = self.preset.index() * 128 + usize::from(key);
        let Some(&plan) = self.plans.get(index) else {
            return false;
        };
        if plan.is_empty() {
            self.dropped = self.dropped.saturating_add(1);
            return false;
        }
        let accent = f32::from(velocity) / 127.0;
        let Some(strike) = self.preset.strike(self.rate, accent) else {
            return false;
        };
        // A repeated held key retriggers its own slot. Otherwise prefer
        // free slots, then the oldest released voice, then oldest held.
        let candidate = self
            .voices
            .iter()
            .position(|v| v.active && v.held && v.channel == channel && v.key == key)
            .or_else(|| self.voices.iter().position(|v| !v.active))
            .or_else(|| {
                self.voices
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, v)| (v.held, v.serial))
                    .map(|(i, _)| i)
            });
        let Some(voice) = candidate.and_then(|i| self.voices.get_mut(i)) else {
            return false;
        };
        if voice.active {
            if !(voice.held && voice.channel == channel && voice.key == key) {
                self.stolen = self.stolen.saturating_add(1);
            }
            voice.tail = voice.last;
            voice.fade = self.fade_frames;
        } else {
            voice.tail = (0.0, 0.0);
            voice.fade = 0;
        }
        self.serial = self.serial.saturating_add(1);
        voice.serial = self.serial;
        self.seed = self.seed.wrapping_add(1);
        voice.bank.set_plan(plan);
        voice.bank.reset();
        voice.exciter.reset(self.seed);
        voice.exciter.trigger(strike);
        voice.channel = channel;
        voice.key = key;
        voice.velocity = accent;
        voice.preset = self.preset;
        voice.active = true;
        voice.held = true;
        voice.release = self.release_frames;
        true
    }

    fn release(&mut self, channel: u8, key: Option<u8>) {
        for voice in &mut self.voices {
            if voice.active && voice.channel == channel && key.is_none_or(|k| k == voice.key) {
                voice.held = false;
            }
        }
    }

    /// Render independent modal sums, before stereo cross-mixing.
    pub fn tick_ports(&mut self) -> (f32, f32) {
        let gain = (self.gain.tick() + self.modulation[0]).clamp(0.0, 1.0);
        let brightness = (self.brightness.tick() + self.modulation[1]).clamp(0.0, 1.0);
        let mut main = 0.0;
        let mut aux = 0.0;
        for voice in self.voices.iter_mut().filter(|v| v.active) {
            let (a, b) = voice.tick(brightness, self.release_frames, self.fade_frames);
            main += a;
            aux += b;
        }
        let scale = gain / POLYPHONY as f32;
        (finite_sample(main * scale), finite_sample(aux * scale))
    }
}

impl Processor for ModalInstrument {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(32000..=192000).contains(&config.sample_rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        let mut plans = Vec::with_capacity(PRESETS.len() * 128);
        for preset in PRESETS {
            for key in 0..128 {
                plans.push(
                    plan(preset, key, config.sample_rate).ok_or(PrepareError::InvalidConfig)?,
                );
            }
        }
        let empty = ModalPlan::new(&[]).ok_or(PrepareError::InvalidConfig)?;
        self.voices = core::array::from_fn(|i| Voice::new(empty, self.seed.wrapping_add(i as u32)));
        self.plans = plans;
        self.rate = config.sample_rate;
        self.release_frames = self.rate / 5;
        self.fade_frames = (self.rate / 200).max(1);
        self.gain = Ramp::new(self.base[0]);
        self.brightness = Ramp::new(self.base[1]);
        self.spread = Ramp::new(self.base[2]);
        self.modulation.fill(0.0);
        self.dropped = 0;
        self.stolen = 0;
        self.serial = 0;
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

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let (main, aux) = self.tick_ports();
            let spread = (self.spread.tick() + self.modulation[2]).clamp(0.0, 1.0);
            let mono = (main + aux) * 0.5;
            *l += mono + (main - mono) * spread;
            *r += mono + (aux - mono) * spread;
        }
    }

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        if id == MODEL_ID {
            if !(0.0..=2.0).contains(&value) {
                return false;
            }
            self.select_preset(if value < 0.5 {
                Preset::Wood
            } else if value < 1.5 {
                Preset::Metal
            } else {
                Preset::Air
            });
            return true;
        }
        if !(0.0..=1.0).contains(&value) {
            return false;
        }
        let ramp = match id {
            GAIN_ID => &mut self.gain,
            BRIGHTNESS_ID => &mut self.brightness,
            SPREAD_ID => &mut self.spread,
            _ => return false,
        };
        self.base[id as usize] = value;
        ramp.set(value, self.rate / 200)
    }

    fn supports_modulation(&self, id: u32) -> bool {
        matches!(id, GAIN_ID | BRIGHTNESS_ID | SPREAD_ID)
    }

    fn set_modulation(&mut self, id: u32, offset: f32) -> bool {
        if !self.supports_modulation(id) || !(-1.0..=1.0).contains(&offset) {
            return false;
        }
        self.modulation[id as usize] = offset;
        true
    }
}
