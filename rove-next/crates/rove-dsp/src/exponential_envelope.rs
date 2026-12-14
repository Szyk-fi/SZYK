//! Legacy-compatible exponential envelope with prepared update coefficients.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

#[derive(Clone, Copy)]
pub struct Coefficients {
    attack: f32,
    decay: f32,
    release: f32,
}

impl Coefficients {
    pub fn new(attack: f32, decay: f32, release: f32) -> Option<Self> {
        if [attack, decay, release]
            .iter()
            .all(|v| (0.0..=1.0).contains(v) && *v > 0.0)
        {
            Some(Self {
                attack,
                decay,
                release,
            })
        } else {
            None
        }
    }
}

#[derive(Default)]
pub struct Envelope {
    stage: Stage,
    level: f32,
    oneshot: bool,
}

impl Envelope {
    pub fn stage(&self) -> Stage {
        self.stage
    }

    pub fn level(&self) -> f32 {
        self.level
    }

    pub fn fire(&mut self, oneshot: bool) {
        self.stage = Stage::Attack;
        self.oneshot = oneshot;
    }

    pub fn release(&mut self) {
        if self.stage != Stage::Idle {
            self.stage = Stage::Release;
        }
        self.oneshot = false;
    }

    pub fn tick(&mut self, coefficients: Coefficients, sustain: f32) -> f32 {
        let sustain = crate::finite_sample(sustain).clamp(0.0, 1.0);
        match self.stage {
            Stage::Idle => {}
            Stage::Attack => {
                self.level += (1.3 - self.level) * coefficients.attack;
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                self.level += (sustain - self.level) * coefficients.decay;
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
                self.level += (sustain - self.level) * coefficients.decay;
            }
            Stage::Release => {
                self.level -= self.level * coefficients.release;
                if self.level < 1e-4 {
                    self.level = 0.0;
                    self.stage = Stage::Idle;
                }
            }
        }
        self.level
    }
}
