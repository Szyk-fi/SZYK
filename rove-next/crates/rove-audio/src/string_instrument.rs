//! Eight prepared plucked-string voices, synthesized at four times host rate.
use crate::oversample::SynthDecimator;
use rove_dsp::{
    physical_excitation::{Continuous, PhysicalExciter, Strike},
    waveguide::{StringControl, WaveguideState},
    Ramp,
};
use rove_sdk::{midi::NoteEvent, AudioConfig, PrepareError, Processor};

pub const POLYPHONY: usize = 8;
pub const GAIN: u32 = 0;
pub const DECAY: u32 = 1;
pub const DAMPING: u32 = 2;
pub const DISPERSION: u32 = 3;
pub const PLUCK: u32 = 4;
pub const NOISE: u32 = 5;
pub const RELEASE: u32 = 6;
pub const SPREAD: u32 = 7;

pub const BOUNDS: [(f32, f32, f32); 8] = [
    (0.0, 1.0, 0.6),
    (0.1, 8.0, 2.0),
    (0.0, 1.0, 0.3),
    (0.0, 1.0, 0.2),
    (0.0, 1.0, 0.5),
    (0.0, 1.0, 0.8),
    (20.0, 2000.0, 200.0),
    (0.0, 1.0, 0.5),
];

/// Solve the fundamental phase condition of the linear delay interpolator,
/// one-pole two-tap damping blend and optional first-order allpass.
/// Computed at note-on only. The nonfundamental partials remain dispersive.
pub fn tuned_delay(rate: u32, hz: f64, damping: f32, dispersion: Option<f32>) -> Option<f64> {
    if rate == 0
        || !hz.is_finite()
        || hz <= 0.0
        || hz >= f64::from(rate) * 0.25
        || !(0.0..=0.5).contains(&damping)
        || dispersion.is_some_and(|a| !(-0.8..=0.8).contains(&a))
    {
        return None;
    }
    let period = f64::from(rate) / hz;
    if !period.is_finite() {
        return None;
    }
    let w = core::f64::consts::TAU / period;
    if w == 0.0 {
        return None;
    }
    let (sin, cos) = w.sin_cos();
    let d = f64::from(damping);
    let mut lag = (d * sin).atan2(1.0 - d + d * cos);
    if let Some(a) = dispersion {
        let a = f64::from(a);
        lag += sin.atan2(a + cos) - (a * sin).atan2(1.0 + a * cos);
    }
    let target = period - lag / w;
    let whole = target.floor();
    if whole < 2.0 {
        return None;
    }
    let theta = (target - whole) * w;
    let numerator = theta.sin();
    let delay = whole + numerator / (numerator + (w - theta).sin());
    (delay.is_finite() && delay >= 2.0).then_some(delay)
}

fn voice_capacity(rate: u32) -> usize {
    let lowest = 440.0 * 2.0_f64.powf(-69.0 / 12.0);
    (f64::from(rate) * 4.0 / lowest).ceil() as usize + 4
}

/// Prepared voice vector and per-voice waveguide storage.
pub fn buffer_bytes(rate: u32) -> u64 {
    POLYPHONY as u64
        * (std::mem::size_of::<Voice>() as u64
            + voice_capacity(rate) as u64 * std::mem::size_of::<f32>() as u64)
}

struct Note {
    control: StringControl,
    channel: u8,
    key: u8,
    serial: u64,
    pan: f32,
    held: bool,
    remaining: u32,
    release: u32,
}

struct Voice {
    memory: Vec<f32>,
    string: WaveguideState,
    exciter: PhysicalExciter,
    note: Option<Note>,
    last: [f32; 2],
    tail: [f32; 2],
    fade: u32,
}

impl Voice {
    fn new(capacity: usize, seed: u32) -> Option<Self> {
        Some(Self {
            memory: vec![0.0; capacity],
            string: WaveguideState::new(capacity, seed)?,
            exciter: PhysicalExciter::new(seed),
            note: None,
            last: [0.0; 2],
            tail: [0.0; 2],
            fade: 0,
        })
    }

    fn tick(&mut self, continuous: Continuous, spread: f32, fade_frames: u32) -> [f32; 2] {
        let Some(note) = &mut self.note else {
            return [0.0; 2];
        };
        let source = self.exciter.tick(continuous, 0.0);
        let (tap, _) = self
            .string
            .tick(&mut self.memory, source.contact, note.control)
            .unwrap_or((0.0, 0.0));
        let level = if note.held {
            1.0
        } else {
            note.remaining as f32 / note.release as f32
        };
        let sample = tap.clamp(-1.0, 1.0) * level;
        let pan = note.pan * spread;
        let blend = self.fade as f32 / fade_frames as f32;
        let output = [
            sample * (1.0 - pan.max(0.0)) * (1.0 - blend) + self.tail[0] * blend,
            sample * (1.0 + pan.min(0.0)) * (1.0 - blend) + self.tail[1] * blend,
        ];
        self.fade = self.fade.saturating_sub(1);
        self.last = output;
        if !note.held {
            note.remaining = note.remaining.saturating_sub(1);
            if note.remaining == 0 {
                self.note = None;
            }
        }
        output
    }
}

pub struct StringInstrument {
    voices: Vec<Voice>,
    decimator: Option<SynthDecimator>,
    base: [f32; 8],
    gain: Ramp,
    spread: Ramp,
    offsets: [f32; 2],
    frequencies: [f64; 128],
    rate: u32,
    serial: u64,
}

impl Default for StringInstrument {
    fn default() -> Self {
        let base = BOUNDS.map(|(_, _, v)| v);
        Self {
            voices: Vec::new(),
            decimator: None,
            gain: Ramp::new(base[GAIN as usize]),
            spread: Ramp::new(base[SPREAD as usize]),
            base,
            offsets: [0.0; 2],
            frequencies: [0.0; 128],
            rate: 0,
            serial: 0,
        }
    }
}

impl StringInstrument {
    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.note.is_some()).count()
    }

    fn start(&mut self, channel: u8, key: u8, velocity: u8) -> Option<()> {
        let hz = *self.frequencies.get(usize::from(key))?;
        let high_rate = self.rate * 4;
        let rate = f64::from(high_rate);
        let damping = self.base[DAMPING as usize] * 0.5;
        let dispersion = Some(0.8 - 1.4 * self.base[DISPERSION as usize]);
        let delay = tuned_delay(high_rate, hz, damping, dispersion)?;
        let decay = f64::from(self.base[DECAY as usize]);
        let feedback = 0.001_f64.powf(1.0 / (hz * decay)).min(0.99999) as f32;
        let control = StringControl::new(delay, feedback, damping, dispersion)?;
        let frames = (rate / hz * (0.25 + 0.75 * f64::from(self.base[PLUCK as usize])))
            .round()
            .max(3.0) as u32;
        let strike = Strike::new(
            frames,
            f32::from(velocity) / 127.0,
            self.base[NOISE as usize],
        )?;
        let release = (rate * f64::from(self.base[RELEASE as usize]) / 1000.0).round() as u32;
        let slot = self
            .voices
            .iter()
            .position(|v| {
                v.note
                    .as_ref()
                    .is_some_and(|n| n.channel == channel && n.key == key)
            })
            .or_else(|| self.voices.iter().position(|v| v.note.is_none()))
            .or_else(|| {
                self.voices
                    .iter()
                    .enumerate()
                    .filter_map(|(i, v)| v.note.as_ref().map(|n| (i, n.held, n.serial)))
                    .min_by_key(|&(_, held, serial)| (held, serial))
                    .map(|(i, _, _)| i)
            })?;
        let voice = self.voices.get_mut(slot)?;
        let was_active = voice.note.is_some();
        voice.tail = if was_active { voice.last } else { [0.0; 2] };
        voice.fade = if was_active { self.rate / 50 } else { 0 };
        voice.last = voice.tail;
        voice.string.reset();
        self.serial = self.serial.saturating_add(1);
        voice
            .exciter
            .reset((self.serial as u32).wrapping_add(0x5354_5247));
        voice.exciter.trigger(strike);
        voice.note = Some(Note {
            control,
            channel,
            key,
            serial: self.serial,
            pan: f32::from(key % 12) / 5.5 - 1.0,
            held: true,
            remaining: release,
            release,
        });
        Some(())
    }

    fn release(&mut self, channel: u8, key: Option<u8>) {
        for note in self.voices.iter_mut().filter_map(|v| v.note.as_mut()) {
            if note.channel == channel && key.is_none_or(|k| k == note.key) {
                note.held = false;
            }
        }
    }

    fn render_high(&mut self, continuous: Continuous, gain: f32, spread: f32) -> [f32; 2] {
        let mut sum = [0.0; 2];
        for voice in &mut self.voices {
            let frame = voice.tick(continuous, spread, (self.rate / 50).max(1));
            for (out, sample) in sum.iter_mut().zip(frame) {
                *out += sample * gain / POLYPHONY as f32;
            }
        }
        sum
    }
}

impl Processor for StringInstrument {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(32000..=192000).contains(&config.sample_rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        let frequencies =
            core::array::from_fn(|key| 440.0 * 2.0_f64.powf((key as f64 - 69.0) / 12.0));
        let capacity = voice_capacity(config.sample_rate);
        let mut voices = Vec::with_capacity(POLYPHONY);
        for i in 0..POLYPHONY {
            voices.push(Voice::new(capacity, i as u32).ok_or(PrepareError::InvalidConfig)?);
        }
        self.voices = voices;
        self.frequencies = frequencies;
        self.rate = config.sample_rate;
        self.decimator = Some(SynthDecimator::new());
        self.gain = Ramp::new(self.base[GAIN as usize]);
        self.spread = Ramp::new(self.base[SPREAD as usize]);
        self.offsets = [0.0; 2];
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

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        let Some(&(min, max, _)) = BOUNDS.get(id as usize) else {
            return false;
        };
        if !(min..=max).contains(&value) {
            return false;
        }
        self.base[id as usize] = value;
        match id {
            GAIN => self.gain.set(value, self.rate / 200),
            SPREAD => self.spread.set(value, self.rate / 200),
            _ => true,
        }
    }

    fn supports_modulation(&self, id: u32) -> bool {
        matches!(id, GAIN | SPREAD)
    }

    fn set_modulation(&mut self, id: u32, offset: f32) -> bool {
        if !(-1.0..=1.0).contains(&offset) {
            return false;
        }
        match id {
            GAIN => self.offsets[0] = offset,
            SPREAD => self.offsets[1] = offset,
            _ => return false,
        }
        true
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.rate == 0 {
            return;
        }
        let Some(continuous) = Continuous::new(0.0, 1.0, 0.0, 0.0) else {
            return;
        };
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let gain = (self.gain.tick() + self.offsets[0]).clamp(0.0, 1.0);
            let spread = (self.spread.tick() + self.offsets[1]).clamp(0.0, 1.0);
            let frames = core::array::from_fn(|_| self.render_high(continuous, gain, spread));
            if let Some(decimator) = &mut self.decimator {
                let [a, b] = decimator.tick(frames);
                *l += a;
                *r += b;
            }
        }
    }
}
