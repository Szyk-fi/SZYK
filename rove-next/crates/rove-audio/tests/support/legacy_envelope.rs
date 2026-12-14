//! Independent reference extracted from original src/apps/adsr.rs, blob 03531bc39dbf01f436919001d09c1921b572c0d1.
//! Original recurrence retained; only range visibility and formatting changed.
pub const ATTACK_RANGE: (f32, f32) = (0.001, 4.0);
pub const DECAY_RANGE: (f32, f32) = (0.005, 4.0);
pub const RELEASE_RANGE: (f32, f32) = (0.005, 8.0);
/// The attack aims past 1.0 so it bends; this is how far.
const ATTACK_TARGET: f32 = 1.3;
/// Decay and release time constant as a fraction of the dial's time.
const TIME_TO_1_PERCENT: f32 = 4.6;

/// Seconds for a 0..1 dial on an exponential span.
pub fn seconds(dial: f32, range: (f32, f32)) -> f32 {
    range.0 * (range.1 / range.0).powf(dial.clamp(0.0, 1.0))
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

/// The envelope itself, free of the bus so it can be tested alone.
pub struct Envelope {
    pub stage: Stage,
    pub level: f32,
    oneshot: bool,
}

impl Envelope {
    pub fn new() -> Self {
        Envelope {
            stage: Stage::Idle,
            level: 0.0,
            oneshot: false,
        }
    }

    /// A gate edge: attack from the current level. `oneshot` (a trigger)
    /// skips the sustain hold.
    pub fn fire(&mut self, oneshot: bool) {
        self.stage = Stage::Attack;
        self.oneshot = oneshot;
    }

    /// The gate fell.
    pub fn release(&mut self) {
        if self.stage != Stage::Idle {
            self.stage = Stage::Release;
        }
        self.oneshot = false;
    }

    /// One sample. Times in seconds, `sustain` a level.
    pub fn step(&mut self, attack: f32, decay: f32, sustain: f32, release: f32, rate: f32) -> f32 {
        let coef = |tau: f32| 1.0 - (-1.0 / (tau.max(1e-5) * rate)).exp();
        match self.stage {
            Stage::Idle => {}
            Stage::Attack => {
                self.level += (ATTACK_TARGET - self.level)
                    * coef(attack / (ATTACK_TARGET / (ATTACK_TARGET - 1.0)).ln());
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                self.level += (sustain - self.level) * coef(decay / TIME_TO_1_PERCENT);
                if (self.level - sustain).abs() < 0.0005 {
                    self.level = sustain;
                    self.stage = if self.oneshot {
                        Stage::Release
                    } else {
                        Stage::Sustain
                    };
                }
            }
            Stage::Sustain => {
                // Follows the Sustain dial while it is turned.
                self.level += (sustain - self.level) * coef(decay / TIME_TO_1_PERCENT);
            }
            Stage::Release => {
                self.level -= self.level * coef(release / TIME_TO_1_PERCENT);
                if self.level < 1e-4 {
                    self.level = 0.0;
                    self.stage = Stage::Idle;
                }
            }
        }
        self.level
    }
}
