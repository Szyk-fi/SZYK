//! Original dual-input stereo morphing and twelve-band vocoder.
use rove_dsp::{
    filter::{StateVariable, SvfCoefficients},
    finite_sample,
    nonlinear::{Shape, Shaper},
};

pub const BANDS: usize = 12;

#[derive(Clone, Copy, Debug)]
pub struct Control {
    mode: f32,
    depth: f32,
    mix: f32,
    gain: f32,
    attack: f32,
    release: f32,
}

impl Control {
    /// Mode 0 crossfade, 1 ring, 2 AM, 3 fold, 4 vocoder.
    /// Fractional modes interpolate adjacent algorithms.
    /// Attack/release are one-pole coefficients, not milliseconds.
    pub fn new(
        mode: f32,
        depth: f32,
        mix: f32,
        gain: f32,
        attack: f32,
        release: f32,
    ) -> Option<Self> {
        if !(0.0..=4.0).contains(&mode)
            || [depth, mix, gain, attack, release]
                .iter()
                .any(|v| !(0.0..=1.0).contains(v))
            || attack == 0.0
            || release == 0.0
        {
            return None;
        }
        Some(Self {
            mode,
            depth,
            mix,
            gain,
            attack,
            release,
        })
    }
}

struct Band {
    analysis: StateVariable,
    synthesis: StateVariable,
    envelope: f32,
}

impl Band {
    fn new(coefficients: SvfCoefficients) -> Self {
        Self {
            analysis: StateVariable::new(coefficients),
            synthesis: StateVariable::new(coefficients),
            envelope: 0.0,
        }
    }

    fn tick(&mut self, a: f32, b: f32, control: Control) -> f32 {
        // Q=2; compensate the band-pass center gain by 1/Q.
        let level = (self.analysis.tick(a).band * 0.5).abs().min(1.0);
        let coefficient = if level > self.envelope {
            control.attack
        } else {
            control.release
        };
        self.envelope = finite_sample(self.envelope + coefficient * (level - self.envelope));
        self.synthesis.tick(b).band * 0.5 * self.envelope
    }
}

struct Channel {
    bands: Vec<Band>,
}

impl Channel {
    fn new(rate: u32) -> Option<Self> {
        let mut bands = Vec::with_capacity(BANDS);
        for i in 0..BANDS {
            let hz = 120.0 * (10000.0_f64 / 120.0).powf(i as f64 / (BANDS - 1) as f64);
            let g = (core::f64::consts::PI * hz / f64::from(rate)).tan();
            bands.push(Band::new(SvfCoefficients::new(g, 0.5)?));
        }
        Some(Self { bands })
    }

    fn tick(&mut self, a: f32, b: f32, control: Control) -> f32 {
        let a = finite_sample(a).clamp(-1.0, 1.0);
        let b = finite_sample(b).clamp(-1.0, 1.0);
        // Keep the vocoder warm during algorithm changes.
        let vocoder: f32 = self
            .bands
            .iter_mut()
            .map(|band| band.tick(a, b, control))
            .sum();
        let fold = Shaper::new(Shape::Fold, 1.0 + 7.0 * b.abs(), 0.0, 1.0)
            .map_or(a, |shaper| shaper.tick(a));
        let modes = [
            b,
            a * b,
            a * (0.5 + 0.5 * b),
            fold,
            (vocoder * 2.0).clamp(-1.0, 1.0),
        ];
        let lo = control.mode as usize;
        let hi = (lo + 1).min(4);
        let fraction = control.mode - lo as f32;
        let transformed = modes[lo] + (modes[hi] - modes[lo]) * fraction;
        let wet = a + (transformed - a) * control.depth;
        finite_sample((a + (wet - a) * control.mix) * control.gain).clamp(-1.0, 1.0)
    }
}

/// Both stereo input pairs are independent. A is the dry/modulator
/// signal, B the second signal/vocoder carrier. No implicit routing.
/// Preparation allocates; sample processing uses only prepared state.
pub struct Morph {
    channels: [Channel; 2],
}

impl Morph {
    pub fn new(rate: u32) -> Option<Self> {
        if !(32000..=192000).contains(&rate) {
            return None;
        }
        Some(Self {
            channels: [Channel::new(rate)?, Channel::new(rate)?],
        })
    }

    pub fn tick(&mut self, a: [f32; 2], b: [f32; 2], control: Control) -> [f32; 2] {
        let [left, right] = &mut self.channels;
        [
            left.tick(a[0], b[0], control),
            right.tick(a[1], b[1], control),
        ]
    }
}
