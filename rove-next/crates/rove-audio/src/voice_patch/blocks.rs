//! The shared block library a voice patch is built from. Each block wraps a
//! `rove-dsp` module unchanged; a block adds only named ports and settings.
//! New blocks are added here once and every patch can use them.
use rove_dsp::{
    envelope::{Adsr, AdsrConfig, Stage},
    plaits::virtual_analog::{Parameters, VirtualAnalog},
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
    /// Linear ADSR (rove_dsp::envelope::Adsr), times in milliseconds.
    Adsr,
    Mul,
    Add,
}

const ADSR_SETTINGS: [Setting; 4] = [
    setting("attack", 0.0, 10_000.0, 5.0),
    setting("decay", 0.0, 10_000.0, 100.0),
    setting("sustain", 0.0, 1.0, 0.8),
    setting("release", 0.0, 30_000.0, 200.0),
];

impl Kind {
    pub const ALL: [Self; 4] = [Self::PlaitsVa, Self::Adsr, Self::Mul, Self::Add];

    pub fn key(self) -> &'static str {
        match self {
            Self::PlaitsVa => "plaits.va",
            Self::Adsr => "adsr",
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
            Self::Adsr => &["gate"],
            Self::Mul | Self::Add => &["a", "b"],
        }
    }

    pub fn outputs(self) -> &'static [&'static str] {
        match self {
            Self::PlaitsVa => &["main", "aux"],
            Self::Adsr => &["env"],
            Self::Mul | Self::Add => &["out"],
        }
    }

    pub fn settings(self) -> &'static [Setting] {
        match self {
            Self::Adsr => &ADSR_SETTINGS,
            Self::PlaitsVa | Self::Mul | Self::Add => &[],
        }
    }
}

/// One prepared block in one voice. Created on the control thread; `tick`
/// never allocates.
pub enum Block {
    PlaitsVa(Box<VirtualAnalog>),
    Adsr { envelope: Adsr, gate: bool },
    Mul,
    Add,
}

fn frames(rate: u32, ms: f32) -> u32 {
    // Settings are range-checked, so this cannot overflow u32 at 192 kHz.
    (rate as f32 * ms / 1000.0) as u32
}

impl Block {
    pub fn new(kind: Kind, settings: &[f32], rate: u32) -> Option<Self> {
        Some(match kind {
            Kind::PlaitsVa => Self::PlaitsVa(Box::new(VirtualAnalog::new(rate)?)),
            Kind::Adsr => {
                let [attack, decay, sustain, release] = settings else {
                    return None;
                };
                Self::Adsr {
                    envelope: Adsr::new(AdsrConfig {
                        attack: frames(rate, *attack),
                        decay: frames(rate, *decay),
                        sustain: *sustain,
                        release: frames(rate, *release),
                    })?,
                    gate: false,
                }
            }
            Kind::Mul => Self::Mul,
            Kind::Add => Self::Add,
        })
    }

    pub fn reserved_bytes(kind: Kind) -> usize {
        size_of::<Self>()
            + match kind {
                Kind::PlaitsVa => size_of::<VirtualAnalog>(),
                Kind::Adsr | Kind::Mul | Kind::Add => 0,
            }
    }

    /// Back to the state of a fresh block, for a new note.
    pub fn reset(&mut self, rate: u32) -> Option<()> {
        match self {
            Self::PlaitsVa(engine) => **engine = VirtualAnalog::new(rate)?,
            Self::Adsr { gate, .. } => *gate = false,
            Self::Mul | Self::Add => {}
        }
        Some(())
    }

    /// An envelope that has finished frees its voice.
    pub fn idle(&self) -> bool {
        matches!(self, Self::Adsr { envelope, .. } if envelope.stage() == Stage::Idle)
    }

    /// One sample. `strike` marks a retrigger of a voice already sounding.
    pub fn tick(&mut self, input: &[f32; MAX_INPUTS], strike: bool, out: &mut [f32; MAX_OUTPUTS]) {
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
            Self::Mul => out[0] = input[0] * input[1],
            Self::Add => out[0] = input[0] + input[1],
        }
    }
}
