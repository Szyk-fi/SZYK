//! The shared block library a voice patch is built from. Each block wraps a
//! `rove-dsp` module unchanged; a block adds only named ports and settings.
//! New blocks are added here once and every patch can use them.
//!
//! Pitch-like inputs (`note`, `cutoff`) are in MIDI semitones, so a patch
//! can add, scale and modulate them with plain `add`/`mul` blocks; they are
//! turned into frequencies with stmlib's table-based `semitones_to_ratio`,
//! never a libm call on the audio thread.
use rove_dsp::{
    daisy_ladder::{Ladder, Mode, Settings as LadderSettings},
    envelope::{Adsr, AdsrConfig, Stage},
    lfo::{Lfo, Shape},
    oscillator::{Oscillator, Waveform},
    pitch::semitones_to_ratio,
    plaits::virtual_analog::{Parameters, VirtualAnalog},
    stmlib::Random,
};

pub const MAX_INPUTS: usize = 4;
pub const MAX_OUTPUTS: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setting {
    pub id: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
}

const fn setting(id: &'static str, min: f32, max: f32, default: f32) -> Setting {
    Setting {
        id,
        min,
        max,
        default,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Plaits virtual-analog oscillator pair (rove_dsp::plaits::virtual_analog).
    PlaitsVa,
    /// PolyBLEP saw/pulse and a triangle (rove_dsp::oscillator).
    Osc,
    /// Daisy ladder filter, six responses (rove_dsp::daisy_ladder).
    Ladder,
    /// Linear ADSR (rove_dsp::envelope::Adsr), times in milliseconds.
    Adsr,
    /// Modulation oscillator, rate in Hz (rove_dsp::lfo).
    Lfo,
    /// White noise from stmlib's LCG.
    Noise,
    /// One-sample delay: the only way to close a feedback loop.
    Z1,
    Mul,
    Add,
}

const ADSR: [Setting; 4] = [
    setting("attack", 0.0, 10_000.0, 5.0),
    setting("decay", 0.0, 10_000.0, 100.0),
    setting("sustain", 0.0, 1.0, 0.8),
    setting("release", 0.0, 30_000.0, 200.0),
];
/// 0 saw, 1 pulse, 2 triangle.
const OSC: [Setting; 1] = [setting("wave", 0.0, 2.0, 0.0)];
/// 0 low24, 1 low12, 2 band24, 3 band12, 4 high24, 5 high12.
const LADDER: [Setting; 2] = [
    setting("mode", 0.0, 5.0, 0.0),
    setting("drive", 0.0, 4.0, 1.0),
];
/// 0 triangle, 1 saw, 2 square, 3 sample and hold.
const LFO: [Setting; 2] = [
    setting("shape", 0.0, 3.0, 0.0),
    setting("seed", 1.0, 65_535.0, 1.0),
];
const NOISE: [Setting; 1] = [setting("seed", 1.0, 65_535.0, 1.0)];

impl Kind {
    pub const ALL: [Self; 9] = [
        Self::PlaitsVa,
        Self::Osc,
        Self::Ladder,
        Self::Adsr,
        Self::Lfo,
        Self::Noise,
        Self::Z1,
        Self::Mul,
        Self::Add,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::PlaitsVa => "plaits.va",
            Self::Osc => "osc",
            Self::Ladder => "ladder",
            Self::Adsr => "adsr",
            Self::Lfo => "lfo",
            Self::Noise => "noise",
            Self::Z1 => "z1",
            Self::Mul => "mul",
            Self::Add => "add",
        }
    }

    pub fn parse(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.key() == key)
    }

    pub fn inputs(self) -> &'static [&'static str] {
        match self {
            Self::PlaitsVa => &["note", "harmonics", "timbre", "morph"],
            Self::Osc => &["note", "width"],
            Self::Ladder => &["in", "cutoff", "resonance"],
            Self::Adsr => &["gate"],
            Self::Lfo => &["rate"],
            Self::Noise => &[],
            Self::Z1 => &["in"],
            Self::Mul | Self::Add => &["a", "b"],
        }
    }

    pub fn outputs(self) -> &'static [&'static str] {
        match self {
            Self::PlaitsVa => &["main", "aux"],
            Self::Adsr => &["env"],
            _ => &["out"],
        }
    }

    pub fn settings(self) -> &'static [Setting] {
        match self {
            Self::Adsr => &ADSR,
            Self::Osc => &OSC,
            Self::Ladder => &LADDER,
            Self::Lfo => &LFO,
            Self::Noise => &NOISE,
            Self::PlaitsVa | Self::Z1 | Self::Mul | Self::Add => &[],
        }
    }
}

/// One prepared block in one voice. Created on the control thread; `tick`
/// never allocates.
pub enum Block {
    PlaitsVa(Box<VirtualAnalog>),
    Osc(Oscillator, Waveform),
    Ladder(Ladder, Mode, f32),
    Adsr { envelope: Adsr, gate: bool },
    Lfo(Lfo, Shape, u32),
    Noise(Random, u32),
    Z1(f32),
    Mul,
    Add,
}

fn frames(rate: u32, ms: f32) -> u32 {
    // Settings are range-checked, so this cannot overflow u32 at 192 kHz.
    (rate as f32 * ms / 1000.0) as u32
}

/// Hz for a MIDI note, from the stmlib table; 0 if out of its range.
fn hz(note: f32) -> f32 {
    semitones_to_ratio(note.clamp(-60.0, 140.0) - 69.0).map_or(0.0, |r| 440.0 * r)
}

fn waveform(value: f32) -> Waveform {
    match value as u8 {
        1 => Waveform::Pulse,
        2 => Waveform::Triangle,
        _ => Waveform::Saw,
    }
}

fn mode(value: f32) -> Mode {
    match value as u8 {
        1 => Mode::Low12,
        2 => Mode::Band24,
        3 => Mode::Band12,
        4 => Mode::High24,
        5 => Mode::High12,
        _ => Mode::Low24,
    }
}

fn shape(value: f32) -> Shape {
    match value as u8 {
        1 => Shape::Saw,
        2 => Shape::Square,
        3 => Shape::SampleHold,
        _ => Shape::Triangle,
    }
}

impl Block {
    pub fn new(kind: Kind, s: &[f32], rate: u32) -> Option<Self> {
        Some(match (kind, s) {
            (Kind::PlaitsVa, _) => Self::PlaitsVa(Box::new(VirtualAnalog::new(rate)?)),
            (Kind::Osc, [wave]) => Self::Osc(Oscillator::new(waveform(*wave)), waveform(*wave)),
            (Kind::Ladder, [m, drive]) => Self::Ladder(Ladder::default(), mode(*m), *drive),
            (Kind::Adsr, [attack, decay, sustain, release]) => Self::Adsr {
                envelope: Adsr::new(AdsrConfig {
                    attack: frames(rate, *attack),
                    decay: frames(rate, *decay),
                    sustain: *sustain,
                    release: frames(rate, *release),
                })?,
                gate: false,
            },
            (Kind::Lfo, [s, seed]) => {
                Self::Lfo(Lfo::new(shape(*s), *seed as u32), shape(*s), *seed as u32)
            }
            (Kind::Noise, [seed]) => Self::Noise(Random::new(*seed as u32), *seed as u32),
            (Kind::Z1, _) => Self::Z1(0.0),
            (Kind::Mul, _) => Self::Mul,
            (Kind::Add, _) => Self::Add,
            _ => return None,
        })
    }

    pub fn reserved_bytes(kind: Kind) -> usize {
        size_of::<Self>()
            + match kind {
                Kind::PlaitsVa => size_of::<VirtualAnalog>(),
                _ => 0,
            }
    }

    /// Back to the state of a fresh block, for a new note.
    pub fn reset(&mut self, rate: u32) -> Option<()> {
        match self {
            Self::PlaitsVa(engine) => **engine = VirtualAnalog::new(rate)?,
            Self::Osc(osc, wave) => *osc = Oscillator::new(*wave),
            Self::Ladder(ladder, ..) => ladder.reset(),
            Self::Adsr { gate, .. } => *gate = false,
            Self::Lfo(lfo, shape, seed) => *lfo = Lfo::new(*shape, *seed),
            Self::Noise(random, seed) => *random = Random::new(*seed),
            Self::Z1(state) => *state = 0.0,
            Self::Mul | Self::Add => {}
        }
        Some(())
    }

    /// An envelope that has finished frees its voice.
    pub fn idle(&self) -> bool {
        matches!(self, Self::Adsr { envelope, .. } if envelope.stage() == Stage::Idle)
    }

    /// A one-sample delay's output: last sample's input.
    pub fn delayed(&self) -> Option<f32> {
        match self {
            Self::Z1(state) => Some(*state),
            _ => None,
        }
    }

    pub fn store(&mut self, input: f32) {
        if let Self::Z1(state) = self {
            *state = input;
        }
    }

    /// One sample. `strike` marks a retrigger of a voice already sounding.
    pub fn tick(
        &mut self,
        input: &[f32; MAX_INPUTS],
        strike: bool,
        rate: u32,
        out: &mut [f32; MAX_OUTPUTS],
    ) {
        let rate_f = rate as f32;
        match self {
            Self::PlaitsVa(engine) => {
                // Plaits' note range; the compiled adapter clamps the same way.
                let p = Parameters {
                    note: input[0].clamp(-119.0, 120.0),
                    harmonics: input[1].clamp(0.0, 1.0),
                    timbre: input[2].clamp(0.0, 1.0),
                    morph: input[3].clamp(0.0, 1.0),
                };
                let (mut main, mut aux) = ([0.0], [0.0]);
                if engine.render(p, &mut main, &mut aux).is_none() {
                    main[0] = 0.0;
                    aux[0] = 0.0;
                }
                *out = [main[0], aux[0]];
            }
            Self::Osc(osc, _) => {
                osc.set_increment(f64::from((hz(input[0]) / rate_f).min(0.49)));
                osc.set_width(f64::from(
                    0.5 + 0.45 * (input[1].clamp(0.0, 1.0) * 2.0 - 1.0),
                ));
                out[0] = osc.tick();
            }
            Self::Ladder(ladder, mode, drive) => {
                let cutoff = hz(input[1]).clamp(5.0, 20_000.0);
                let resonance = input[2].clamp(0.0, 1.0) * 1.8;
                out[0] = LadderSettings::new(rate, cutoff, resonance, 0.0, *drive, *mode)
                    .map_or(0.0, |s| ladder.tick(input[0], s));
            }
            Self::Adsr { envelope, gate } => {
                let high = input[0] >= 0.5;
                if (high && !*gate) || (high && strike) {
                    envelope.note_on();
                } else if !high && *gate {
                    envelope.note_off();
                }
                *gate = high;
                out[0] = envelope.tick();
            }
            Self::Lfo(lfo, ..) => {
                lfo.set_increment(f64::from((input[0].max(0.0) / rate_f).min(0.49)));
                out[0] = lfo.tick();
            }
            Self::Noise(random, _) => out[0] = random.unit() * 2.0 - 1.0,
            Self::Z1(state) => out[0] = *state,
            Self::Mul => out[0] = input[0] * input[1],
            Self::Add => out[0] = input[0] + input[1],
        }
    }
}
