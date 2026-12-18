//! DaisySP AdEnv, Electrosmith (2020, MIT, parent notice), author shensley.
//! Source/Control/adenv.cpp at 2c72eaf9eac5fc0dca1919d65d606da907832618.
//! ROVE adaptation: explicit sample lengths and prepared exponential map.

use crate::sndkit::control::ExponentialMap;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Idle,
    Attack,
    Decay,
}

/// One-shot attack/decay, continuous from the current level on retrigger.
/// Curve preparation and range validation happen before processing.
pub struct CurvedAd<'a> {
    attack: u32,
    decay: u32,
    curve: &'a ExponentialMap,
    stage: Stage,
    elapsed: u32,
    start: f32,
    level: f32,
}

impl<'a> CurvedAd<'a> {
    pub fn new(attack: u32, decay: u32, curve: &'a ExponentialMap) -> Self {
        Self {
            attack,
            decay,
            curve,
            stage: Stage::Idle,
            elapsed: 0,
            start: 0.0,
            level: 0.0,
        }
    }

    pub fn reset(&mut self) {
        self.stage = Stage::Idle;
        self.elapsed = 0;
        self.level = 0.0;
        self.start = 0.0;
    }

    pub fn tick(&mut self, trigger: bool) -> f32 {
        if trigger {
            self.start = self.level;
            self.elapsed = 0;
            self.stage = Stage::Attack;
        }
        if self.stage == Stage::Attack && self.attack == 0 {
            self.stage = Stage::Decay;
            self.level = 1.0;
            self.elapsed = 0;
        }
        if self.stage == Stage::Decay && self.decay == 0 {
            self.reset();
        }
        let out = self.level;
        match self.stage {
            Stage::Idle => {}
            Stage::Attack => {
                self.elapsed += 1;
                let x = f64::from(self.elapsed) / f64::from(self.attack);
                let u = self.curve.map(x).unwrap_or(1.0);
                self.level = self.start + (1.0 - self.start) * u;
                if self.elapsed == self.attack {
                    self.stage = Stage::Decay;
                    self.elapsed = 0;
                    self.level = 1.0;
                }
            }
            Stage::Decay => {
                self.elapsed += 1;
                let x = f64::from(self.elapsed) / f64::from(self.decay);
                self.level = 1.0 - self.curve.map(x).unwrap_or(1.0);
                if self.elapsed == self.decay {
                    self.reset();
                }
            }
        }
        out
    }
}
