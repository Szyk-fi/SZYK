//! Linear ADSR, specified in integer samples and independent of block size.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AdsrConfig {
    pub attack: u32,
    pub decay: u32,
    pub sustain: f32,
    pub release: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

pub struct Adsr {
    config: AdsrConfig,
    stage: Stage,
    level: f32,
    target: f32,
    remaining: u32,
}

impl Adsr {
    pub fn new(config: AdsrConfig) -> Option<Self> {
        if !(0.0..=1.0).contains(&config.sustain) {
            return None;
        }
        Some(Self {
            config,
            stage: Stage::Idle,
            level: 0.0,
            target: 0.0,
            remaining: 0,
        })
    }

    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// Retrigger from the current level rather than forcing a discontinuity.
    pub fn note_on(&mut self) {
        if self.config.attack == 0 {
            self.level = 1.0;
            self.start_decay();
        } else {
            self.start(Stage::Attack, 1.0, self.config.attack);
        }
    }

    pub fn note_off(&mut self) {
        if matches!(self.stage, Stage::Idle | Stage::Release) {
            return;
        }
        if self.config.release == 0 {
            self.start(Stage::Idle, 0.0, 0);
        } else {
            self.start(Stage::Release, 0.0, self.config.release);
        }
    }

    fn start(&mut self, stage: Stage, target: f32, frames: u32) {
        self.stage = stage;
        self.target = target;
        self.remaining = frames;
        if frames == 0 {
            self.level = target;
        }
    }

    fn start_decay(&mut self) {
        if self.config.decay == 0 {
            self.start(Stage::Sustain, self.config.sustain, 0);
        } else {
            self.start(Stage::Decay, self.config.sustain, self.config.decay);
        }
    }

    /// Emit the next level. A nonzero stage reaches its target on its last sample.
    pub fn tick(&mut self) -> f32 {
        if self.remaining == 0 {
            return self.level;
        }
        if self.remaining == 1 {
            self.level = self.target;
        } else {
            self.level += (self.target - self.level) / self.remaining as f32;
        }
        self.remaining -= 1;
        let output = crate::finite_sample(self.level);
        if self.remaining == 0 {
            match self.stage {
                Stage::Attack => self.start_decay(),
                Stage::Decay => self.start(Stage::Sustain, self.config.sustain, 0),
                Stage::Release => self.start(Stage::Idle, 0.0, 0),
                Stage::Idle | Stage::Sustain => {}
            }
        }
        output
    }
}
