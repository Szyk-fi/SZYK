//! Prepared stereo streaming STFT effect; no callback allocation by design.
use crate::{fft::Complex, stft::Stft};
use rove_dsp::{finite_sample, Ramp};
use rove_sdk::{AudioConfig, PrepareError, Processor};

pub const SIZE: usize = 1024;
pub const HOP: usize = 256;
const BINS: usize = SIZE / 2 + 1;
pub const MIX: u32 = 0;
pub const FREEZE: u32 = 1;
pub const CUTOFF: u32 = 2;
pub const BLUR: u32 = 3;
pub const COMB: u32 = 4;
pub const SPACING: u32 = 5;
pub const FEEDBACK: u32 = 6;
pub const TILT: u32 = 7;

pub const BOUNDS: [(f32, f32, f32); 8] = [
    (0.0, 1.0, 1.0),
    (0.0, 1.0, 0.0),
    (0.02, 1.0, 1.0),
    (0.0, 1.0, 0.0),
    (0.0, 1.0, 0.0),
    (2.0, 32.0, 8.0),
    (0.0, 0.95, 0.0),
    (-1.0, 1.0, 0.0),
];

/// Logical heap buffer payload for two channels, excluding inline fields.
pub fn buffer_bytes() -> u64 {
    let complex = std::mem::size_of::<Complex>();
    let scalar = std::mem::size_of::<f64>();
    let editor = BINS * (4 * complex + scalar);
    let stft = SIZE * (3 * scalar + complex) + SIZE / 2 * complex;
    let history = 2 * SIZE * std::mem::size_of::<f32>();
    (2 * (editor + stft + history)) as u64
}

fn magnitude(z: Complex) -> f64 {
    z.re.hypot(z.im)
}

fn multiply(a: Complex, b: Complex) -> Complex {
    Complex {
        re: a.re * b.re - a.im * b.im,
        im: a.re * b.im + a.im * b.re,
    }
}

fn scale(z: Complex, gain: f64) -> Complex {
    Complex {
        re: z.re * gain,
        im: z.im * gain,
    }
}

fn blend(a: Complex, b: Complex, mix: f64) -> Complex {
    Complex {
        re: a.re + (b.re - a.re) * mix,
        im: a.im + (b.im - a.im) * mix,
    }
}

fn unit(z: Complex, fallback: Complex) -> Complex {
    let m = magnitude(z);
    if m > 1e-12 {
        scale(z, 1.0 / m)
    } else {
        fallback
    }
}

fn rotation(bin: usize) -> Complex {
    // Hop is N/4, so the bin-center phase advance is an exact quadrant.
    match bin % 4 {
        0 => Complex { re: 1.0, im: 0.0 },
        1 => Complex { re: 0.0, im: 1.0 },
        2 => Complex { re: -1.0, im: 0.0 },
        _ => Complex { re: 0.0, im: -1.0 },
    }
}

struct Editor {
    previous: Vec<Complex>,
    held: Vec<Complex>,
    advance: Vec<Complex>,
    feedback: Vec<Complex>,
    magnitudes: Vec<f64>,
    freeze_mix: f64,
}

impl Editor {
    fn new() -> Self {
        Self {
            previous: vec![Complex::default(); BINS],
            held: vec![Complex::default(); BINS],
            advance: vec![Complex::default(); BINS],
            feedback: vec![Complex::default(); BINS],
            magnitudes: vec![0.0; BINS],
            freeze_mix: 0.0,
        }
    }

    fn edit(&mut self, bins: &mut [Complex], values: &[f32; 8]) {
        let freeze = values[FREEZE as usize] >= 0.5;
        let capture = freeze && self.freeze_mix == 0.0;
        self.freeze_mix = if freeze {
            (self.freeze_mix + 0.25).min(1.0)
        } else {
            (self.freeze_mix - 0.25).max(0.0)
        };
        for (i, bin) in bins.iter_mut().take(BINS).enumerate() {
            let live = *bin;
            if capture {
                let previous = self.previous[i];
                let conjugate = Complex {
                    re: previous.re,
                    im: -previous.im,
                };
                self.advance[i] = unit(multiply(live, conjugate), rotation(i));
                self.held[i] = live;
            } else if self.freeze_mix > 0.0 {
                self.held[i] = multiply(self.held[i], self.advance[i]);
            }
            self.previous[i] = live;
            *bin = blend(live, self.held[i], self.freeze_mix);
            self.magnitudes[i] = magnitude(*bin);
        }

        let cutoff = f64::from(values[CUTOFF as usize]) * (BINS - 1) as f64;
        let blur = f64::from(values[BLUR as usize]);
        let comb = f64::from(values[COMB as usize]);
        let spacing = values[SPACING as usize].round() as usize;
        let feedback = f64::from(values[FEEDBACK as usize]);
        let tilt = f64::from(values[TILT as usize]);
        let (positive, negative) = bins.split_at_mut(BINS);
        for (i, bin) in positive.iter_mut().enumerate() {
            let m = self.magnitudes[i];
            let left = self.magnitudes[i.saturating_sub(1)];
            let right = self.magnitudes[(i + 1).min(BINS - 1)];
            let blurred = m + ((left + m + right) / 3.0 - m) * blur;
            let position = i as f64 / (BINS - 1) as f64;
            let mask = ((cutoff - i as f64) / 4.0 + 1.0).clamp(0.0, 1.0);
            let slope = if tilt >= 0.0 {
                1.0 - tilt * (1.0 - position)
            } else {
                1.0 + tilt * position
            };
            let distance = i % spacing;
            let notch = if distance == 0 { 1.0 } else { 1.0 - comb };
            let current = scale(
                unit(*bin, Complex { re: 1.0, im: 0.0 }),
                blurred * mask * slope * notch,
            );
            let old = multiply(self.feedback[i], rotation(i));
            *bin = blend(current, old, feedback);
            if i == 0 || i == BINS - 1 {
                bin.im = 0.0;
            }
            // Bound every stored spectral component, including feedback.
            let m = magnitude(*bin);
            if m > SIZE as f64 {
                *bin = scale(*bin, SIZE as f64 / m);
            }
            self.feedback[i] = *bin;
        }
        for (target, source) in negative.iter_mut().zip(positive[1..BINS - 1].iter().rev()) {
            *target = Complex {
                re: source.re,
                im: -source.im,
            };
        }
    }
}

struct Channel {
    transform: Stft,
    editor: Editor,
    history: Vec<f32>,
    output: [f32; HOP],
    dry: Vec<f32>,
}

impl Channel {
    fn new() -> Option<Self> {
        Some(Self {
            transform: Stft::new(SIZE, HOP)?,
            editor: Editor::new(),
            history: vec![0.0; SIZE],
            output: [0.0; HOP],
            dry: vec![0.0; SIZE],
        })
    }

    fn tick(&mut self, input: f32, hop_index: usize, dry_index: usize, mix: f32) -> f32 {
        let input = finite_sample(input).clamp(-1.0, 1.0);
        let dry = self.dry[dry_index];
        self.dry[dry_index] = input;
        self.history[SIZE - HOP + hop_index] = input;
        let wet = self.output[hop_index];
        finite_sample(dry + (wet - dry) * mix)
    }

    fn advance(&mut self, values: &[f32; 8]) {
        if let Some(bins) = self.transform.analyze(&self.history) {
            self.editor.edit(bins, values);
            if !self.transform.synthesize(&mut self.output) {
                self.output.fill(0.0);
            }
        } else {
            self.output.fill(0.0);
        }
        self.history.copy_within(HOP.., 0);
    }
}

pub struct SpectralEffect {
    channels: Option<[Channel; 2]>,
    base: [f32; 8],
    mix: Ramp,
    rate: u32,
    hop_index: usize,
    dry_index: usize,
    primed: usize,
}

impl Default for SpectralEffect {
    fn default() -> Self {
        let base = BOUNDS.map(|(_, _, v)| v);
        Self {
            channels: None,
            mix: Ramp::new(base[MIX as usize]),
            base,
            rate: 0,
            hop_index: 0,
            dry_index: 0,
            primed: 0,
        }
    }
}

impl SpectralEffect {
    pub fn latency_frames(&self) -> usize {
        SIZE
    }
}

impl Processor for SpectralEffect {
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(8000..=192000).contains(&config.sample_rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        let left = Channel::new().ok_or(PrepareError::InvalidConfig)?;
        let right = Channel::new().ok_or(PrepareError::InvalidConfig)?;
        self.channels = Some([left, right]);
        self.mix = Ramp::new(self.base[MIX as usize]);
        self.rate = config.sample_rate;
        self.hop_index = 0;
        self.dry_index = 0;
        self.primed = 0;
        Ok(())
    }

    fn set_parameter(&mut self, id: u32, value: f32) -> bool {
        let Some(&(min, max, _)) = BOUNDS.get(id as usize) else {
            return false;
        };
        if !(min..=max).contains(&value) {
            return false;
        }
        self.base[id as usize] = value;
        if id == MIX {
            self.mix.set(value, self.rate / 100)
        } else {
            true
        }
    }

    fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let Some([a, b]) = &mut self.channels else {
            return;
        };
        for (l, r) in left.iter_mut().zip(right.iter_mut()) {
            let mix = self.mix.tick();
            *l = a.tick(*l, self.hop_index, self.dry_index, mix);
            *r = b.tick(*r, self.hop_index, self.dry_index, mix);
            // Do not emit edited pre-history while overlap weights are small.
            if self.primed < SIZE {
                *l = 0.0;
                *r = 0.0;
                self.primed += 1;
            }
            self.hop_index += 1;
            self.dry_index = (self.dry_index + 1) % SIZE;
            if self.hop_index == HOP {
                a.advance(&self.base);
                b.advance(&self.base);
                self.hop_index = 0;
            }
        }
    }
}
