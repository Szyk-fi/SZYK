//! Original ROVE struck modal percussion using the existing modal bank.
//! Illustrative inharmonic mode layouts, not measured instrument models.

use super::{ModalBank, ModalPlan, Mode, MAX_MODES};
use crate::finite_sample;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Body {
    Membrane,
    MetalBar,
}

fn ratios(body: Body) -> &'static [f32] {
    match body {
        Body::Membrane => &[1.0, 1.59, 2.14, 2.30, 2.65, 2.92, 3.16, 3.50],
        Body::MetalBar => &[1.0, 2.76, 5.40, 8.93, 13.34, 18.64],
    }
}

/// Prepare an inharmonic bank with brightness-dependent modal weights.
/// Frequencies are nominal cycles/sample; the existing modal filter's
/// tangent approximation affects actual tuning. Higher modes are
/// omitted above 0.2 cycles/sample and decay faster.
pub fn prepare(body: Body, fundamental: f32, quality: f32, brightness: f32) -> Option<ModalPlan> {
    if !(0.00001..=0.1).contains(&fundamental)
        || !(2.0..=10000.0).contains(&quality)
        || !(0.0..=1.0).contains(&brightness)
    {
        return None;
    }
    let initial = Mode::new(fundamental, quality, 1.0)?;
    let mut modes = [initial; MAX_MODES];
    let mut count = 0;
    for (index, (ratio, mode)) in ratios(body).iter().zip(&mut modes).enumerate() {
        let frequency = fundamental * ratio;
        if frequency > 0.2 {
            break;
        }
        let harmonic = index as f32;
        let q = (quality / (1.0 + 0.3 * harmonic)).max(0.5);
        let gain = 1.0 / (1.0 + harmonic * (1.0 + 5.0 * (1.0 - brightness)));
        *mode = Mode::new(frequency, q, gain / 8.0)?;
        count += 1;
    }
    ModalPlan::new(modes.get(..count)?)
}

/// A one-sample strike excites the modal bank. Repeated strikes add
/// to the existing tail instead of resetting it. The prepared plan
/// is immutable for this voice; use a new voice for abrupt retuning.
pub struct StruckBody {
    bank: ModalBank,
    pending: f32,
}

impl StruckBody {
    pub fn new(plan: ModalPlan) -> Self {
        Self {
            bank: ModalBank::new(plan),
            pending: 0.0,
        }
    }

    /// Multiple strikes between ticks are summed with bounded accent.
    pub fn strike(&mut self, accent: f32) -> bool {
        if !(0.0..=1.0).contains(&accent) {
            return false;
        }
        self.pending = (self.pending + accent).min(1.0);
        true
    }

    pub fn reset(&mut self) {
        self.bank.reset();
        self.pending = 0.0;
    }

    /// The two modal groups are returned separately. Their sums are
    /// not guaranteed to have equal energy or to be decorrelated.
    pub fn tick(&mut self) -> [f32; 2] {
        let impulse = core::mem::take(&mut self.pending);
        let (main, aux) = self.bank.tick(impulse);
        [finite_sample(main), finite_sample(aux)]
    }
}

#[cfg(test)]
mod tests {
    use super::{prepare, Body, StruckBody};

    #[test]
    fn body_shapes_omit_high_modes() -> Result<(), &'static str> {
        let membrane = prepare(Body::Membrane, 0.01, 20.0, 0.5).ok_or("membrane")?;
        let metal = prepare(Body::MetalBar, 0.01, 20.0, 0.5).ok_or("metal")?;
        assert_eq!(membrane.len(), 8);
        assert_eq!(metal.len(), 6);
        assert!((metal.mode(1).ok_or("mode")?.frequency() - 0.0276).abs() < 1e-6);
        let high = prepare(Body::MetalBar, 0.1, 20.0, 0.5).ok_or("high")?;
        assert_eq!(high.len(), 1);
        assert!(prepare(Body::Membrane, f32::NAN, 20.0, 0.5).is_none());
        Ok(())
    }

    #[test]
    fn struck_bodies_ring_and_decay() -> Result<(), &'static str> {
        for body in [Body::Membrane, Body::MetalBar] {
            let plan = prepare(body, 0.03, 20.0, 0.7).ok_or("plan")?;
            let mut voice = StruckBody::new(plan);
            assert_eq!(voice.tick(), [0.0; 2]);
            assert!(voice.strike(0.8));
            let mut peak = 0.0_f32;
            for n in 0..16384 {
                for sample in voice.tick() {
                    assert!(sample.is_finite());
                    peak = peak.max(sample.abs());
                    if n > 16000 {
                        assert!(sample.abs() < 1e-5);
                    }
                }
            }
            assert!(peak > 1e-5);
            voice.reset();
            assert_eq!(voice.tick(), [0.0; 2]);
            assert!(!voice.strike(f32::NAN));
        }
        Ok(())
    }
}
