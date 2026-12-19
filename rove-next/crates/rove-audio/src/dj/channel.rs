//! A DJ mixer channel: trim, three-band EQ with kills, a one-knob filter
//! and the channel fader. Coefficients are recomputed only when a knob
//! moves, between blocks, so `process` does no trigonometry.
use rove_dsp::biquad::{Biquad, Coefficients};

/// Band corners of a typical club mixer's three-band EQ.
const LOW_HZ: f64 = 250.0;
const MID_HZ: f64 = 1_000.0;
const HIGH_HZ: f64 = 4_000.0;
/// An EQ knob runs from a kill (-26 dB, effectively off) to +6 dB.
pub const EQ_MIN_DB: f32 = -26.0;
pub const EQ_MAX_DB: f32 = 6.0;
/// The filter knob's dead zone around the centre, where it is bypassed.
const FILTER_DEAD: f32 = 0.02;

pub struct Channel {
    rate: f64,
    pub trim: f32,
    pub fader: f32,
    eq_db: [f32; 3],
    /// -1 (low-pass closed) .. 0 (off) .. 1 (high-pass closed).
    filter: f32,
    eq: [[Biquad; 3]; 2],
    filters: [Biquad; 2],
    pub peak: f32,
}

impl Channel {
    pub fn new(rate: u32) -> Self {
        let mut channel = Self {
            rate: f64::from(rate.max(1)),
            trim: 1.0,
            fader: 1.0,
            eq_db: [0.0; 3],
            filter: 0.0,
            eq: std::array::from_fn(|_| {
                std::array::from_fn(|_| Biquad::new(Coefficients::IDENTITY))
            }),
            filters: std::array::from_fn(|_| Biquad::new(Coefficients::IDENTITY)),
            peak: 0.0,
        };
        channel.retune();
        channel
    }

    pub fn set_rate(&mut self, rate: u32) {
        self.rate = f64::from(rate.max(1));
        self.retune();
    }

    pub fn set_eq(&mut self, band: usize, db: f32) {
        if let Some(slot) = self.eq_db.get_mut(band) {
            *slot = db.clamp(EQ_MIN_DB, EQ_MAX_DB);
            self.retune();
        }
    }

    pub fn set_filter(&mut self, amount: f32) {
        self.filter = amount.clamp(-1.0, 1.0);
        self.retune();
    }

    fn retune(&mut self) {
        let [low, mid, high] = self.eq_db.map(f64::from);
        let bands = [
            shelf(self.rate, LOW_HZ, low, false),
            peak(self.rate, MID_HZ, mid, 0.7),
            shelf(self.rate, HIGH_HZ, high, true),
        ];
        for side in &mut self.eq {
            for (filter, c) in side.iter_mut().zip(bands) {
                filter.set_coefficients(c.unwrap_or(Coefficients::IDENTITY));
            }
        }
        let f = self.filter;
        let c = if f.abs() < FILTER_DEAD {
            Coefficients::IDENTITY
        } else if f < 0.0 {
            // Low-pass sweeping down from 20 kHz to 60 Hz, exponentially.
            let hz = 20_000.0 * (60.0f64 / 20_000.0).powf(f64::from(-f));
            pass(self.rate, hz, false).unwrap_or(Coefficients::IDENTITY)
        } else {
            let hz = 20.0 * (8_000.0f64 / 20.0).powf(f64::from(f));
            pass(self.rate, hz, true).unwrap_or(Coefficients::IDENTITY)
        };
        for filter in &mut self.filters {
            filter.set_coefficients(c);
        }
    }

    /// Process in place and track the post-fader peak.
    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) {
        let mut peak = 0.0f32;
        for (side, buffer) in [&mut *left, &mut *right].into_iter().enumerate() {
            for s in buffer.iter_mut() {
                let mut x = *s * self.trim;
                for band in &mut self.eq[side] {
                    x = band.tick(x);
                }
                x = self.filters[side].tick(x);
                *s = x * self.fader;
                peak = peak.max(s.abs());
            }
        }
        self.peak = peak;
    }
}

fn db_to_amplitude(db: f64) -> f64 {
    10f64.powf(db / 40.0)
}

/// RBJ cookbook shelf (S = 1).
fn shelf(rate: f64, hz: f64, db: f64, high: bool) -> Option<Coefficients> {
    let a = db_to_amplitude(db);
    let w = std::f64::consts::TAU * hz / rate;
    let (sin, cos) = w.sin_cos();
    let alpha = sin / 2.0 * 2f64.sqrt();
    let k = 2.0 * a.sqrt() * alpha;
    let (b, den) = if high {
        (
            [
                a * ((a + 1.0) + (a - 1.0) * cos + k),
                -2.0 * a * ((a - 1.0) + (a + 1.0) * cos),
                a * ((a + 1.0) + (a - 1.0) * cos - k),
            ],
            [
                (a + 1.0) - (a - 1.0) * cos + k,
                2.0 * ((a - 1.0) - (a + 1.0) * cos),
                (a + 1.0) - (a - 1.0) * cos - k,
            ],
        )
    } else {
        (
            [
                a * ((a + 1.0) - (a - 1.0) * cos + k),
                2.0 * a * ((a - 1.0) - (a + 1.0) * cos),
                a * ((a + 1.0) - (a - 1.0) * cos - k),
            ],
            [
                (a + 1.0) + (a - 1.0) * cos + k,
                -2.0 * ((a - 1.0) + (a + 1.0) * cos),
                (a + 1.0) + (a - 1.0) * cos - k,
            ],
        )
    };
    normalize(b, den)
}

/// RBJ cookbook peaking EQ.
fn peak(rate: f64, hz: f64, db: f64, q: f64) -> Option<Coefficients> {
    let a = db_to_amplitude(db);
    let w = std::f64::consts::TAU * hz / rate;
    let (sin, cos) = w.sin_cos();
    let alpha = sin / (2.0 * q);
    normalize(
        [1.0 + alpha * a, -2.0 * cos, 1.0 - alpha * a],
        [1.0 + alpha / a, -2.0 * cos, 1.0 - alpha / a],
    )
}

/// RBJ cookbook 2-pole low- or high-pass at Q 0.9: a little bite at the
/// corner, as DJ filters have, without self-oscillating.
fn pass(rate: f64, hz: f64, high: bool) -> Option<Coefficients> {
    let w = std::f64::consts::TAU * hz.min(rate * 0.45) / rate;
    let (sin, cos) = w.sin_cos();
    let alpha = sin / (2.0 * 0.9);
    let b = if high {
        [(1.0 + cos) / 2.0, -(1.0 + cos), (1.0 + cos) / 2.0]
    } else {
        [(1.0 - cos) / 2.0, 1.0 - cos, (1.0 - cos) / 2.0]
    };
    normalize(b, [1.0 + alpha, -2.0 * cos, 1.0 - alpha])
}

fn normalize(b: [f64; 3], a: [f64; 3]) -> Option<Coefficients> {
    let a0 = a[0];
    Coefficients::new([b[0] / a0, b[1] / a0, b[2] / a0], [a[1] / a0, a[2] / a0])
}
