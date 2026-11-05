//! Output channels: what an app publishes on the mod bus, and how a raw measurement becomes that number.
//!
//! The vision thread calls `push` with raw measurements (a yaw in radians, a finger's extension, a headcount);
//! each channel maps its raw value through a calibration (a low and a high raw value, optional invert) and
//! smoothing into the number the audio thread publishes. The audio thread only reads atomics (`val`, `fired`)
//! and never waits on the vision thread.

use super::hub::AF32;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// 0..1.
    Cv,
    /// -1..1, the middle of the calibrated range is 0.
    Bipolar,
    /// 0 or 1, follows the raw value (raw above 0.5 is high).
    Gate,
    /// A pulse each time the raw value is above 0.5 for a push.
    Trigger,
    /// A gate on a measurement: the calibrated value (like `Cv`) is high above 0.55 and stays high until it falls
    /// under 0.45, so calibrating the range moves the threshold.
    Threshold,
}

#[derive(Clone, Copy, Debug)]
pub struct ChanSpec {
    /// What the row says.
    pub label: &'static str,
    /// The mod-bus source name, `App: Name`.
    pub port: &'static str,
    pub kind: Kind,
    /// Default calibration: the raw value that maps to the bottom and the top of the output.
    pub lo: f32,
    pub hi: f32,
}

pub struct Chan {
    pub spec: ChanSpec,
    pub lo: AF32,
    pub hi: AF32,
    pub invert: AtomicBool,
    /// The last raw measurement, for the screen.
    pub raw: AF32,
    /// What the audio thread publishes (smoothed target).
    pub val: AF32,
    /// Counts triggers.
    pub fired: AtomicU32,
    learn_min: AF32,
    learn_max: AF32,
}

pub struct Bank {
    pub chans: Vec<Chan>,
    /// 0 = none, 1 = about 0.4 s of smoothing on the CV channels.
    pub smooth: AF32,
    /// The channel being learnt, or -1.
    pub learning: AtomicI32,
}

impl Bank {
    pub fn new(specs: &[ChanSpec]) -> Arc<Bank> {
        Arc::new(Bank {
            chans: specs
                .iter()
                .map(|s| Chan {
                    spec: *s,
                    lo: AF32::new(s.lo),
                    hi: AF32::new(s.hi),
                    invert: AtomicBool::new(false),
                    raw: AF32::new(0.0),
                    val: AF32::new(0.0),
                    fired: AtomicU32::new(0),
                    learn_min: AF32::new(f32::MAX),
                    learn_max: AF32::new(f32::MIN),
                })
                .collect(),
            smooth: AF32::new(0.25),
            learning: AtomicI32::new(-1),
        })
    }

    /// Raw measurements to outputs. `raw` is in `chans` order; `dt` is the seconds since the last push.
    pub fn push(&self, raw: &[f32], dt: f32) {
        let tau = self.smooth.get() * 0.4;
        let alpha = if tau <= 1e-3 { 1.0 } else { 1.0 - (-dt / tau).exp() };
        let learning = self.learning.load(Ordering::Relaxed);
        for (i, c) in self.chans.iter().enumerate() {
            let r = raw.get(i).copied().unwrap_or(0.0);
            let r = if r.is_finite() { r } else { 0.0 };
            c.raw.set(r);
            if learning == i as i32 {
                c.learn_min.set(c.learn_min.get().min(r));
                c.learn_max.set(c.learn_max.get().max(r));
            }
            let inv = c.invert.load(Ordering::Relaxed);
            match c.spec.kind {
                Kind::Gate => c.val.set(if (r > 0.5) != inv { 1.0 } else { 0.0 }),
                Kind::Threshold => {
                    let (lo, hi) = (c.lo.get(), c.hi.get());
                    let n = if (hi - lo).abs() < 1e-6 { 0.0 } else { ((r - lo) / (hi - lo)).clamp(0.0, 1.0) };
                    let was = c.val.get() > 0.5;
                    let on = if was { n > 0.45 } else { n > 0.55 };
                    c.val.set(if on != inv { 1.0 } else { 0.0 });
                }
                Kind::Trigger => {
                    if r > 0.5 {
                        c.fired.fetch_add(1, Ordering::Relaxed);
                    }
                }
                Kind::Cv | Kind::Bipolar => {
                    let (lo, hi) = (c.lo.get(), c.hi.get());
                    let mut n = if (hi - lo).abs() < 1e-6 { 0.0 } else { ((r - lo) / (hi - lo)).clamp(0.0, 1.0) };
                    if inv {
                        n = 1.0 - n;
                    }
                    let target = if c.spec.kind == Kind::Bipolar { n * 2.0 - 1.0 } else { n };
                    c.val.set(c.val.get() + (target - c.val.get()) * alpha);
                }
            }
        }
    }

    /// The camera is off or nothing was seen at all: every output goes to its rest value.
    pub fn rest(&self) {
        for c in &self.chans {
            c.raw.set(0.0);
            c.val.set(0.0);
        }
    }

    pub fn begin_learn(&self, i: usize) {
        if let Some(c) = self.chans.get(i) {
            c.learn_min.set(f32::MAX);
            c.learn_max.set(f32::MIN);
            self.learning.store(i as i32, Ordering::Relaxed);
        }
    }

    /// Ends learning and, if the raw value moved enough, makes the range it covered the new calibration.
    /// Returns whether a range was set.
    pub fn end_learn(&self) -> bool {
        let i = self.learning.swap(-1, Ordering::Relaxed);
        let Some(c) = (i >= 0).then(|| self.chans.get(i as usize)).flatten() else { return false };
        let (lo, hi) = (c.learn_min.get(), c.learn_max.get());
        if hi - lo > 1e-4 && lo != f32::MAX {
            c.lo.set(lo);
            c.hi.set(hi);
            true
        } else {
            false
        }
    }

    /// "This is neutral": a signed channel is re-centred on the current raw value; a 0..1 channel or a threshold
    /// starts its range there (the current reading becomes 0). The width is kept.
    pub fn centre_on_current(&self, i: usize) {
        if let Some(c) = self.chans.get(i) {
            let w = c.hi.get() - c.lo.get();
            let r = c.raw.get();
            if c.spec.kind == Kind::Bipolar {
                c.lo.set(r - w / 2.0);
                c.hi.set(r + w / 2.0);
            } else {
                c.lo.set(r);
                c.hi.set(r + w);
            }
        }
    }

    pub fn reset_calibration(&self, i: usize) {
        if let Some(c) = self.chans.get(i) {
            c.lo.set(c.spec.lo);
            c.hi.set(c.spec.hi);
            c.invert.store(false, Ordering::Relaxed);
        }
    }

    pub fn index_of(&self, label: &str) -> Option<usize> {
        self.chans.iter().position(|c| c.spec.label == label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPECS: [ChanSpec; 4] = [
        ChanSpec { label: "A", port: "T: A", kind: Kind::Cv, lo: 0.0, hi: 10.0 },
        ChanSpec { label: "B", port: "T: B", kind: Kind::Bipolar, lo: -1.0, hi: 1.0 },
        ChanSpec { label: "G", port: "T: G", kind: Kind::Gate, lo: 0.0, hi: 1.0 },
        ChanSpec { label: "T", port: "T: T", kind: Kind::Trigger, lo: 0.0, hi: 1.0 },
    ];

    #[test]
    fn calibration_maps_the_raw_range_and_invert_flips_it() {
        let b = Bank::new(&SPECS);
        b.smooth.set(0.0);
        b.push(&[5.0, 0.5, 0.0, 0.0], 0.03);
        assert!((b.chans[0].val.get() - 0.5).abs() < 1e-6);
        assert!((b.chans[1].val.get() - 0.5).abs() < 1e-6, "0.5 of -1..1 is 0.75 of the range = +0.5");
        b.chans[0].invert.store(true, Ordering::Relaxed);
        b.push(&[2.0, 0.0, 0.0, 0.0], 0.03);
        assert!((b.chans[0].val.get() - 0.8).abs() < 1e-6);
        b.push(&[50.0, -9.0, 0.0, 0.0], 0.03);
        assert_eq!(b.chans[1].val.get(), -1.0, "past the end clamps");
    }

    #[test]
    fn smoothing_slews_and_gates_and_triggers_do_not() {
        let b = Bank::new(&SPECS);
        b.smooth.set(1.0);
        b.push(&[10.0, 0.0, 1.0, 1.0], 0.03);
        let v = b.chans[0].val.get();
        assert!(v > 0.0 && v < 0.2, "one 30 ms step of a 0.4 s smoother moves a little: {v}");
        assert_eq!(b.chans[2].val.get(), 1.0, "a gate follows at once");
        assert_eq!(b.chans[3].fired.load(Ordering::Relaxed), 1);
        b.push(&[10.0, 0.0, 0.0, 0.0], 0.03);
        assert_eq!(b.chans[2].val.get(), 0.0);
        assert_eq!(b.chans[3].fired.load(Ordering::Relaxed), 1, "no raw pulse, no trigger");
    }

    #[test]
    fn learning_sets_the_range_from_what_was_seen_and_neutral_recentres_it() {
        let b = Bank::new(&SPECS);
        b.smooth.set(0.0);
        b.begin_learn(0);
        for r in [3.0, 4.5, 7.0, 6.0] {
            b.push(&[r, 0.0, 0.0, 0.0], 0.03);
        }
        assert!(b.end_learn());
        assert_eq!((b.chans[0].lo.get(), b.chans[0].hi.get()), (3.0, 7.0));
        b.push(&[0.0, 0.5, 0.0, 0.0], 0.03);
        b.centre_on_current(1);
        assert_eq!((b.chans[1].lo.get(), b.chans[1].hi.get()), (-0.5, 1.5), "a signed channel is centred on the reading");
        b.push(&[6.0, 0.0, 0.0, 0.0], 0.03);
        b.centre_on_current(0);
        assert_eq!((b.chans[0].lo.get(), b.chans[0].hi.get()), (6.0, 10.0), "a 0..1 channel starts at the reading");
        b.begin_learn(0);
        b.push(&[6.0, 0.0, 0.0, 0.0], 0.03);
        assert!(!b.end_learn(), "a value that never moved is not a range");
        b.reset_calibration(0);
        assert_eq!(b.chans[0].hi.get(), 10.0);
    }
}
