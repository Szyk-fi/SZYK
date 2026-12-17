//! Two-channel spectral transformations and onset-triggered dynamics.
use super::Effect;
use rove_dsp::{
    finite_sample,
    spectral::{
        cross::CrossSynthesis, effects::morph, stft::Stft, transient::FluxDetector, Complex,
    },
};

const N: usize = 256;
const HOP: usize = N / 2;
const BINS: usize = HOP + 1;

struct Pair {
    carrier: Stft<N>,
    modulator: Stft<N>,
    spectrum: [Complex; BINS],
    cross: Option<CrossSynthesis<BINS>>,
    input: [[f32; HOP]; 2],
    output: [f32; HOP],
    scratch: [f32; HOP],
    cursor: usize,
}

impl Pair {
    fn new(cross: bool) -> Option<Self> {
        Some(Self {
            carrier: Stft::new()?,
            modulator: Stft::new()?,
            spectrum: [Complex::ZERO; BINS],
            cross: if cross {
                Some(CrossSynthesis::new()?)
            } else {
                None
            },
            input: [[0.0; HOP]; 2],
            output: [0.0; HOP],
            scratch: [0.0; HOP],
            cursor: 0,
        })
    }

    fn advance(&mut self, p: [f32; 4]) {
        let [left, right] = &self.input;
        let target = &mut self.spectrum;
        if self
            .modulator
            .process(right, &mut self.scratch, |bins| {
                target.copy_from_slice(bins);
            })
            .is_none()
        {
            self.output.fill(0.0);
            return;
        }
        let cross = &mut self.cross;
        let [a, b, c, _] = p.map(f64::from);
        if self
            .carrier
            .process(left, &mut self.output, |bins| {
                if let Some(engine) = cross {
                    let _ = engine.process(bins, target, a.round() as usize, b, c);
                } else {
                    let _ = morph(bins, target, a);
                }
            })
            .is_none()
        {
            self.output.fill(0.0);
        }
    }

    fn tick(&mut self, input: [f32; 2], p: [f32; 4]) -> [f32; 2] {
        let mix = if self.cross.is_some() { p[3] } else { p[1] };
        let wet = self.output[self.cursor];
        for (channel, sample) in self.input.iter_mut().zip(input) {
            channel[self.cursor] = sample;
        }
        self.cursor += 1;
        if self.cursor == HOP {
            self.cursor = 0;
            self.advance(p);
        }
        input.map(|dry| blend(dry, wet, mix))
    }
}

struct Onset {
    stft: Stft<N>,
    flux: FluxDetector<BINS>,
    input: [f32; HOP],
    scratch: [f32; HOP],
    cursor: usize,
    gain: f32,
}

impl Onset {
    fn new() -> Option<Self> {
        Some(Self {
            stft: Stft::new()?,
            flux: FluxDetector::new()?,
            input: [0.0; HOP],
            scratch: [0.0; HOP],
            cursor: 0,
            gain: 0.0,
        })
    }

    fn tick(&mut self, input: [f32; 2], p: [f32; 4], rate: f32) -> [f32; 2] {
        let [l, r] = input;
        let [sensitivity, floor, ms, mix] = p;
        self.input[self.cursor] = (l + r) * 0.5;
        self.cursor += 1;
        if self.cursor == HOP {
            self.cursor = 0;
            let flux = &mut self.flux;
            let mut onset = false;
            let _ = self.stft.process(&self.input, &mut self.scratch, |bins| {
                onset = flux
                    .process(bins, 0.1, f64::from(sensitivity), f64::from(floor), 2)
                    .is_some_and(|event| event.triggered);
            });
            if onset {
                self.gain = 1.0;
            }
        }
        let gain = self.gain;
        self.gain = (self.gain - 1000.0 / (ms * rate)).max(0.0);
        input.map(|dry| blend(dry, dry * gain, mix))
    }
}

fn blend(dry: f32, wet: f32, mix: f32) -> f32 {
    finite_sample(dry + (wet - dry) * mix)
}

pub(super) struct SpectralPair {
    engine: Engine,
}

enum Engine {
    Pair(Box<Pair>),
    Onset(Box<Onset>),
}

impl SpectralPair {
    pub(super) fn new(effect: Effect) -> Option<Self> {
        let engine = match effect {
            Effect::CrossSpectrum => Engine::Pair(Box::new(Pair::new(true)?)),
            Effect::MorphSpectrum => Engine::Pair(Box::new(Pair::new(false)?)),
            Effect::OnsetGate => Engine::Onset(Box::new(Onset::new()?)),
            _ => return None,
        };
        Some(Self { engine })
    }

    pub(super) fn heap_bytes(effect: Effect) -> usize {
        match effect {
            Effect::CrossSpectrum | Effect::MorphSpectrum => core::mem::size_of::<Pair>(),
            Effect::OnsetGate => core::mem::size_of::<Onset>(),
            _ => 0,
        }
    }

    pub(super) fn tick(&mut self, input: [f32; 2], p: [f32; 4], rate: f32) -> [f32; 2] {
        let dry = input.map(finite_sample);
        match &mut self.engine {
            Engine::Pair(engine) => engine.tick(dry, p),
            Engine::Onset(engine) => engine.tick(dry, p, rate),
        }
    }
}
