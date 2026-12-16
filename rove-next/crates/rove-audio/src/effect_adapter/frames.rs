//! Streaming adapters for the original ROVE positive-frequency DSP kernels.
use super::Effect;
use rove_dsp::{
    finite_sample,
    spectral::{
        cross::SpectralDynamics,
        effects::{gate, morph, MagnitudeFreeze},
        stft::Stft,
        texture::{blur, PhaseFreeze, SpectralDelayEngine},
        transient::harmonic_mask,
        Complex,
    },
};

const N: usize = 256;
const HOP: usize = N / 2;
const BINS: usize = HOP + 1;
const FRAMES: usize = 32;

type Delay = SpectralDelayEngine<Box<[Complex]>>;

struct PhaseState {
    engine: PhaseFreeze<BINS>,
    previous: [Complex; BINS],
    rendered: [Complex; BINS],
    primed: bool,
    held: bool,
}

enum Editor {
    Gate,
    Blur,
    Magnitude {
        engine: Box<MagnitudeFreeze<BINS>>,
        held: bool,
    },
    Phase(Box<PhaseState>),
    Dynamics(Box<SpectralDynamics<BINS>>),
    Harmonic,
    Delay(Delay),
}

impl Editor {
    fn new(effect: Effect) -> Option<Self> {
        match effect {
            Effect::SpectralGate => Some(Self::Gate),
            Effect::SpectralBlur => Some(Self::Blur),
            Effect::MagnitudeHold => Some(Self::Magnitude {
                engine: Box::new(MagnitudeFreeze::new()?),
                held: false,
            }),
            Effect::PhaseHold => Some(Self::Phase(Box::new(PhaseState {
                engine: PhaseFreeze::new()?,
                previous: [Complex::ZERO; BINS],
                rendered: [Complex::ZERO; BINS],
                primed: false,
                held: false,
            }))),
            Effect::SpectralComp => Some(Self::Dynamics(Box::new(SpectralDynamics::new()?))),
            Effect::HarmonicMask => Some(Self::Harmonic),
            Effect::SpectralEcho => Some(Self::Delay(Delay::new(
                vec![Complex::ZERO; FRAMES * BINS].into_boxed_slice(),
                BINS,
            )?)),
            _ => None,
        }
    }

    fn heap_bytes(effect: Effect) -> usize {
        match effect {
            Effect::MagnitudeHold => core::mem::size_of::<MagnitudeFreeze<BINS>>(),
            Effect::PhaseHold => core::mem::size_of::<PhaseState>(),
            Effect::SpectralComp => core::mem::size_of::<SpectralDynamics<BINS>>(),
            Effect::SpectralEcho => FRAMES * BINS * core::mem::size_of::<Complex>(),
            _ => 0,
        }
    }

    fn edit(&mut self, bins: &mut [Complex], p: [f32; 4], rate: f32) {
        let [a, b, c, _] = p.map(f64::from);
        match self {
            Self::Gate => {
                let _ = gate(bins, a * HOP as f64, b);
            }
            Self::Blur => {
                let _ = blur(bins, a);
            }
            Self::Magnitude { engine, held } => {
                let hold = a >= 0.5;
                if hold && !*held {
                    *held = engine.capture(bins).is_some();
                } else if !hold {
                    engine.clear();
                    *held = false;
                }
                if *held {
                    let _ = engine.apply(bins, b);
                }
            }
            Self::Phase(state) => {
                if let Some(first) = bins.first_mut() {
                    first.im = 0.0;
                }
                if let Some(last) = bins.last_mut() {
                    last.im = 0.0;
                }
                let hold = a >= 0.5;
                if hold && !state.held && state.primed {
                    state.held = state.engine.capture(&state.previous, bins).is_some();
                } else if !hold {
                    state.engine.clear();
                    state.held = false;
                }
                state.previous.copy_from_slice(bins);
                state.primed = true;
                if state.held && state.engine.render(&mut state.rendered).is_some() {
                    let _ = morph(bins, &state.rendered, b);
                }
            }
            Self::Dynamics(engine) => {
                let _ = engine.process(bins, a * HOP as f64, b, 0.5, 0.1);
            }
            Self::Harmonic => {
                let fundamental = (a * N as f64 / f64::from(rate)).clamp(0.5, HOP as f64);
                let _ = harmonic_mask(bins, fundamental, b, c);
            }
            Self::Delay(engine) => {
                let spread = a.round() as usize;
                let delays: [usize; BINS] =
                    core::array::from_fn(|i| 1 + (spread - 1) * i / HOP);
                let _ = engine.process(bins, &delays, b, 1.0);
            }
        }
    }
}

struct Channel {
    stft: Stft<N>,
    editor: Editor,
    input: [f32; HOP],
    output: [f32; HOP],
}

impl Channel {
    fn new(effect: Effect) -> Option<Self> {
        Some(Self {
            stft: Stft::new()?,
            editor: Editor::new(effect)?,
            input: [0.0; HOP],
            output: [0.0; HOP],
        })
    }

    fn advance(&mut self, p: [f32; 4], rate: f32) {
        let editor = &mut self.editor;
        if self
            .stft
            .process(&self.input, &mut self.output, |bins| editor.edit(bins, p, rate))
            .is_none()
        {
            self.output.fill(0.0);
        }
    }
}

pub(super) struct Frames {
    channels: [Channel; 2],
    effect: Effect,
    cursor: usize,
}

impl Frames {
    pub(super) fn new(effect: Effect) -> Option<Self> {
        Some(Self {
            channels: [Channel::new(effect)?, Channel::new(effect)?],
            effect,
            cursor: 0,
        })
    }

    pub(super) fn heap_bytes(effect: Effect) -> usize {
        match effect {
            Effect::SpectralGate
            | Effect::SpectralBlur
            | Effect::MagnitudeHold
            | Effect::PhaseHold
            | Effect::SpectralComp
            | Effect::HarmonicMask
            | Effect::SpectralEcho => {
                core::mem::size_of::<Self>() + 2 * Editor::heap_bytes(effect)
            }
            _ => 0,
        }
    }

    pub(super) fn tick(&mut self, input: [f32; 2], p: [f32; 4], rate: f32) -> [f32; 2] {
        let mix = match self.effect {
            Effect::SpectralBlur => p[1],
            Effect::HarmonicMask => p[3],
            _ => p[2],
        };
        let mut output = input.map(finite_sample);
        for (sample, channel) in output.iter_mut().zip(&mut self.channels) {
            channel.input[self.cursor] = *sample;
            let wet = channel.output[self.cursor];
            *sample = finite_sample(*sample + (wet - *sample) * mix);
        }
        self.cursor += 1;
        if self.cursor == HOP {
            self.cursor = 0;
            for channel in &mut self.channels {
                channel.advance(p, rate);
            }
        }
        output
    }
}
