//! Eight-voice phase-distortion synth, generated directly at 4x.
use crate::oversample::SynthDecimator;
use rove_dsp::{
    envelope::{Adsr, AdsrConfig, Stage},
    msfa::sine::Sine,
    nonlinear::{Shape, Shaper},
    phase_distortion::{PhaseControl, PhaseOscillator},
    Ramp,
};
use rove_sdk::{midi::NoteEvent, AudioConfig, PrepareError, Processor};

pub const POLYPHONY: usize = 8;
pub const GAIN: u32 = 0;
pub const SHAPE: u32 = 1;
pub const PM: u32 = 2;
pub const RATIO: u32 = 3;
pub const FOLD: u32 = 4;
pub const ATTACK: u32 = 5;
pub const RELEASE: u32 = 6;
pub const SPREAD: u32 = 7;

pub const BOUNDS: [(f32, f32, f32); 8] = [
    (0.0, 1.0, 0.6),
    (0.0, 1.0, 0.5),
    (0.0, 1.0, 0.15),
    (0.5, 4.0, 1.0),
    (0.0, 1.0, 0.2),
    (2.0, 500.0, 10.0),
    (10.0, 2000.0, 200.0),
    (0.0, 1.0, 0.5),
];

struct Voice {
    carrier: PhaseOscillator,
    modulator: PhaseOscillator,
    envelope: Adsr,
    increment: f64,
    velocity: f32,
    channel: u8,
    key: u8,
    serial: u64,
    last: [f32; 2],
    tail: [f32; 2],
    fade: u32,
}

impl Voice {
    fn tick(
        &mut self,
        sine: &Sine,
        values: &[f32; 8],
        shaper: &Shaper,
        fade_frames: u32,
    ) -> [f32; 2] {
        let level = self.envelope.tick() * self.velocity;
        let increment = (self.increment * f64::from(values[RATIO as usize])).min(0.25);
        let Some(m) = PhaseControl::new(increment, 0.5, 0.0) else {
            return [0.0; 2];
        };
        let (modulation, _) = self.modulator.tick(sine, m);
        let breakpoint = (0.05 + 0.9 * f64::from(values[SHAPE as usize])).clamp(0.05, 0.95);
        let Some(c) = PhaseControl::new(
            self.increment,
            breakpoint,
            2.0 * f64::from(modulation) * f64::from(values[PM as usize]),
        ) else {
            return [0.0; 2];
        };
        let (a, b) = self.carrier.tick(sine, c);
        let spread = values[SPREAD as usize];
        let blend = self.fade as f32 / fade_frames as f32;
        self.fade = self.fade.saturating_sub(1);
        let a = shaper.tick(a);
        let b = shaper.tick(b);
        let output = [
            a * level * (1.0 - blend) + self.tail[0] * blend,
            (a + (b - a) * spread) * level * (1.0 - blend) + self.tail[1] * blend,
        ];
        self.last = output;
        output
    }
}

pub struct PhaseInstrument {
    voices: [Option<Voice>; POLYPHONY],
    sine: Sine,
    decimator: Option<SynthDecimator>,
    base: [f32; 8],
    ramps: [Ramp; 8],
    offsets: [f32; 8],
    increments: [f64; 128],
    rate: u32,
    serial: u64,
}

impl Default for PhaseInstrument {
    fn default() -> Self {
        let base = BOUNDS.map(|(_, _, v)| v);
        Self {
            voices: core::array::from_fn(|_| None),
            sine: Sine::new(),
            decimator: None,
            base,
            ramps: base.map(Ramp::new),
            offsets: [0.0; 8],
            increments: [0.0; 128],
            rate: 0,
            serial: 0,
        }
    }
}

impl PhaseInstrument {
    pub fn active_voices(&self) -> usize {
        self.voices.iter().flatten().count()
    }

    fn start(&mut self, channel: u8, key: u8, velocity: u8) -> bool {
        let Some(&increment) = self.increments.get(usize::from(key)) else {
            return false;
        };
        let rate = self.rate as f32 * 4.0;
        let Some(mut envelope) = Adsr::new(AdsrConfig {
            attack: (self.base[ATTACK as usize] * rate / 1000.0).round() as u32,
            decay: (rate * 0.1).round() as u32,
            sustain: 0.8,
            release: (self.base[RELEASE as usize] * rate / 1000.0).round() as u32,
        }) else {
            return false;
        };
        let slot = self
            .voices
            .iter()
            .position(|v| {
                v.as_ref()
                    .is_some_and(|v| v.channel == channel && v.key == key)
            })
            .or_else(|| self.voices.iter().position(Option::is_none))
            .or_else(|| {
                self.voices
                    .iter()
                    .enumerate()
                    .filter_map(|(i, v)| {
                        v.as_ref()
                            .map(|v| (i, v.envelope.stage() != Stage::Release, v.serial))
                    })
                    .min_by_key(|&(_, held, serial)| (held, serial))
                    .map(|(i, _, _)| i)
            });
        let Some(slot) = slot.and_then(|i| self.voices.get_mut(i)) else {
            return false;
        };
        let tail = slot.as_ref().map_or([0.0; 2], |v| v.last);
        let fade = if slot.is_some() { self.rate / 50 } else { 0 };
        envelope.note_on();
        self.serial = self.serial.saturating_add(1);
        *slot = Some(Voice {
            carrier: PhaseOscillator::default(),
            modulator: PhaseOscillator::default(),
            envelope,
            increment,
            velocity: f32::from(velocity) / 127.0,
            channel,
            key,
            serial: self.serial,
            last: tail,
            tail,
            fade,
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

    fn render_high(&mut self, values: &[f32; 8], shaper: &Shaper) -> [f32; 2] {
        let mut sum = [0.0; 2];
        for slot in &mut self.voices {
            if let Some(voice) = slot {
                let frame = voice.tick(&self.sine, values, shaper, (self.rate / 50).max(1));
                for (out, sample) in sum.iter_mut().zip(frame) {
                    *out += sample / POLYPHONY as f32;
                }
                if voice.envelope.stage() == Stage::Idle {
                    *slot = None;
                }
            }
        }
        sum.map(|v| v * values[GAIN as usize])
    }
}

impl Processor for PhaseInstrument {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(32000..=192000).contains(&config.sample_rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        self.rate = config.sample_rate;
        let high_rate = f64::from(self.rate) * 4.0;
        self.increments = core::array::from_fn(|key| {
            440.0 * 2.0_f64.powf((key as f64 - 69.0) / 12.0) / high_rate
        });
        self.voices = core::array::from_fn(|_| None);
        self.decimator = Some(SynthDecimator::new());
        self.ramps = self.base.map(Ramp::new);
        self.offsets.fill(0.0);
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
        matches!(id, GAIN | SHAPE | PM | FOLD | SPREAD)
    }

    fn set_modulation(&mut self, id: u32, offset: f32) -> bool {
        if !self.supports_modulation(id) || !(-1.0..=1.0).contains(&offset) {
            return false;
        }
        self.offsets[id as usize] = offset;
        true
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        if self.rate == 0 {
            return;
        }
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let values = core::array::from_fn(|i| {
                let (min, max, _) = BOUNDS[i];
                (self.ramps[i].tick() + self.offsets[i]).clamp(min, max)
            });
            let fold = values[FOLD as usize];
            let Some(shaper) = Shaper::new(Shape::Fold, 1.0 + 7.0 * fold, 0.0, fold) else {
                continue;
            };
            let frames = core::array::from_fn(|_| self.render_high(&values, &shaper));
            if let Some(decimator) = &mut self.decimator {
                let [a, b] = decimator.tick(frames);
                *l += a;
                *r += b;
            }
        }
    }
}
