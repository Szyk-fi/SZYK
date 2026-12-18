//! Prepared live capture, granulation, lookahead and partitioned convolution.
use super::Effect;
use rove_dsp::{
    dynamics::lookahead::Lookahead,
    finite_sample,
    granular::{
        live::{CaptureEngine, LivePoolEngine},
        GrainControl, Window,
    },
    spectral::{partitioned::PartitionedEngine, Complex},
};

const HISTORY: usize = 192000;
const VOICES: usize = 8;
const LOOK: usize = 128;
const FFT: usize = 128;
const HOP: usize = FFT / 2;
const IR: usize = 1024;
type Memory = Box<[f32]>;
type Capture = CaptureEngine<Memory>;
type Pool = LivePoolEngine<Memory, VOICES>;
type Conv = PartitionedEngine<Box<[Complex]>, FFT>;

fn memory() -> Memory {
    vec![0.0; HISTORY].into_boxed_slice()
}

fn blend(dry: f32, wet: f32, mix: f32) -> f32 {
    finite_sample(dry + (wet - dry) * mix)
}

pub(super) struct Granular {
    pool: Pool,
    reverse: bool,
    phase: f64,
    alternate: bool,
}

impl Granular {
    fn new(reverse: bool) -> Option<Self> {
        Some(Self {
            pool: Pool::new(memory())?,
            reverse,
            phase: 1.0,
            alternate: false,
        })
    }

    fn tick(&mut self, dry: [f32; 2], p: [f32; 4], rate: f32) -> [f32; 2] {
        let [density, duration, hold, mix] = p;
        let frozen = hold >= 0.5;
        self.pool.set_frozen(frozen);
        let samples = (duration * rate / 1000.0).round().max(3.0) as u32;
        let age = f64::from(samples) + 2.0;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
            // Enough valid history for a complete reverse grain at 1x.
            let needed = samples as usize * 3 + 4;
            if self.pool.capture().len() >= needed {
                let pan = if self.alternate { -0.7 } else { 0.7 };
                self.alternate = !self.alternate;
                let increment = if self.reverse { -1.0 } else { 1.0 };
                if let Some(control) =
                    GrainControl::new(age, increment, samples, 1.0, pan, Window::Hann)
                {
                    self.pool.spawn(control);
                }
            }
        }
        self.phase += f64::from(density / rate);
        let [l, r] = dry;
        let [wl, wr] = self.pool.tick((l + r) * 0.5).unwrap_or([0.0; 2]);
        [blend(l, wl, mix), blend(r, wr, mix)]
    }
}

pub(super) struct Loop {
    capture: Capture,
    phase: f64,
    frozen: bool,
    length: usize,
}

impl Loop {
    fn new() -> Option<Self> {
        Some(Self {
            capture: Capture::new(memory())?,
            phase: 0.0,
            frozen: false,
            length: 0,
        })
    }

    fn tick(&mut self, dry: [f32; 2], p: [f32; 4], rate: f32) -> [f32; 2] {
        let [ms, speed, hold, mix] = p;
        let frozen = hold >= 0.5;
        if frozen && !self.frozen {
            // Latch the loop size on capture; changing length while held
            // does not move the seam or invalidate an existing read head.
            self.length = ((ms * rate / 1000.0).round() as usize).min(self.capture.len());
            self.phase = 0.0;
        }
        self.frozen = frozen;
        let [l, r] = dry;
        if !frozen {
            let _ = self.capture.push((l + r) * 0.5);
            return dry;
        }
        if self.length < 8 {
            return dry;
        }
        let fade = (self.length / 8).max(1) as f64;
        let length = self.length as f64;
        let period = length - fade;
        let read = |position: f64| {
            self.capture
                .read((length - 1.0 - position).max(0.0))
                .unwrap_or(0.0)
        };
        let position = self.phase + fade;
        let wet = if position >= period {
            let amount = ((position - period) / fade).clamp(0.0, 1.0) as f32;
            blend(read(position), read(position - period), amount)
        } else {
            read(position)
        };
        self.phase = (self.phase + f64::from(speed)) % period;
        [blend(l, wet, mix), blend(r, wet, mix)]
    }
}

pub(super) struct Convolution {
    engine: Conv,
    input: [f32; HOP],
    output: [f32; HOP],
    cursor: usize,
}

impl Convolution {
    fn new() -> Option<Self> {
        // Original sparse echo-response kernel, no measured IR or preset.
        let mut impulse = [0.0; IR];
        for (index, gain) in [(0, 0.5), (97, 0.2), (233, -0.15), (467, 0.1), (901, 0.06)] {
            impulse[index] = gain;
        }
        let size = Conv::storage_len(IR)?;
        let engine = Conv::new(
            &impulse,
            vec![Complex::ZERO; size].into_boxed_slice(),
            vec![Complex::ZERO; size].into_boxed_slice(),
        )?;
        Some(Self {
            engine,
            input: [0.0; HOP],
            output: [0.0; HOP],
            cursor: 0,
        })
    }

    fn tick(&mut self, input: f32) -> f32 {
        let wet = self.output[self.cursor];
        self.input[self.cursor] = input;
        self.cursor += 1;
        if self.cursor == HOP {
            self.cursor = 0;
            if self.engine.process(&self.input, &mut self.output).is_none() {
                self.output.fill(0.0);
            }
        }
        wet
    }
}

pub(super) enum CaptureEffects {
    Grains(Box<Granular>),
    Loop(Box<Loop>),
    Limiter(Box<Lookahead<LOOK>>),
    Convolution(Box<[Convolution; 2]>),
}

impl CaptureEffects {
    pub(super) fn new(effect: Effect) -> Option<Self> {
        match effect {
            Effect::LiveGrains | Effect::ReverseGrains => Some(Self::Grains(Box::new(
                Granular::new(effect == Effect::ReverseGrains)?,
            ))),
            Effect::CaptureLoop => Some(Self::Loop(Box::new(Loop::new()?))),
            Effect::Lookahead => Some(Self::Limiter(Box::new(Lookahead::new(1.0, 0.01)?))),
            Effect::PartitionedConv => Some(Self::Convolution(Box::new([
                Convolution::new()?,
                Convolution::new()?,
            ]))),
            _ => None,
        }
    }

    pub(super) fn heap_bytes(effect: Effect) -> usize {
        match effect {
            Effect::LiveGrains | Effect::ReverseGrains => {
                core::mem::size_of::<Granular>() + HISTORY * core::mem::size_of::<f32>()
            }
            Effect::CaptureLoop => {
                core::mem::size_of::<Loop>() + HISTORY * core::mem::size_of::<f32>()
            }
            Effect::Lookahead => core::mem::size_of::<Lookahead<LOOK>>(),
            Effect::PartitionedConv => {
                core::mem::size_of::<[Convolution; 2]>()
                    + 4 * (IR / HOP) * FFT * core::mem::size_of::<Complex>()
            }
            _ => 0,
        }
    }

    pub(super) fn tick(&mut self, input: [f32; 2], p: [f32; 4], rate: f32) -> [f32; 2] {
        let dry = input.map(finite_sample);
        match self {
            Self::Grains(engine) => engine.tick(dry, p, rate),
            Self::Loop(engine) => engine.tick(dry, p, rate),
            Self::Limiter(engine) => {
                let [ceiling, ms, mix, _] = p;
                let release = (1000.0 / (ms * rate)).clamp(0.000001, 1.0);
                engine.configure(ceiling, release);
                let [wl, wr] = engine.tick(dry).unwrap_or([0.0; 2]);
                let [l, r] = dry;
                [blend(l, wl, mix), blend(r, wr, mix)]
            }
            Self::Convolution(channels) => {
                let mut output = dry;
                for (sample, engine) in output.iter_mut().zip(channels.iter_mut()) {
                    *sample = blend(*sample, engine.tick(*sample), p[0]);
                }
                output
            }
        }
    }
}
