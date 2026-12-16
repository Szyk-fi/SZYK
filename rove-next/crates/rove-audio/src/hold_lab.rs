//! Native hold and glide utility using DaisySP and Soundpipe recurrences.
use rove_dsp::{
    daisy::SampleHold,
    soundpipe::{Port as Glide, TrackHold},
};
use rove_sdk::{
    signal::{Kind, Port, SignalProcessor},
    AudioConfig, PrepareError,
};

pub const INPUTS: [Port; 3] = [
    Port {
        id: "input",
        kind: Kind::Cv,
    },
    Port {
        id: "gate",
        kind: Kind::Gate,
    },
    Port {
        id: "reset",
        kind: Kind::Trigger,
    },
];
pub const OUTPUTS: [Port; 4] = [
    Port {
        id: "sample",
        kind: Kind::Cv,
    },
    Port {
        id: "track",
        kind: Kind::Cv,
    },
    Port {
        id: "glide",
        kind: Kind::Cv,
    },
    Port {
        id: "level_hold",
        kind: Kind::Cv,
    },
];

pub struct HoldLab {
    hold: SampleHold,
    track: TrackHold,
    glide: Option<Glide>,
    seconds: f32,
    mode: f32,
    rate: u32,
    reset: bool,
}

impl Default for HoldLab {
    fn default() -> Self {
        Self {
            hold: SampleHold::default(),
            track: TrackHold::default(),
            glide: None,
            seconds: 0.1,
            mode: 0.0,
            rate: 0,
            reset: false,
        }
    }
}

fn pole(seconds: f32, rate: u32) -> f32 {
    0.5_f64.powf(1.0 / (f64::from(seconds) * f64::from(rate))) as f32
}

impl SignalProcessor for HoldLab {
    fn inputs(&self) -> &'static [Port] {
        &INPUTS
    }

    fn outputs(&self) -> &'static [Port] {
        &OUTPUTS
    }

    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError> {
        if !(8000..=192000).contains(&config.sample_rate) || config.max_frames == 0 {
            return Err(PrepareError::InvalidConfig);
        }
        let glide = Glide::new(pole(self.seconds, config.sample_rate))
            .ok_or(PrepareError::InvalidConfig)?;
        self.glide = Some(glide);
        self.hold = SampleHold::default();
        self.track = TrackHold::default();
        self.rate = config.sample_rate;
        self.reset = false;
        Ok(())
    }

    fn set_control(&mut self, id: u32, value: f32) -> bool {
        match id {
            0 if (0.001..=5.0).contains(&value) => {
                if self
                    .glide
                    .as_mut()
                    .is_some_and(|glide| !glide.set_pole(pole(value, self.rate)))
                {
                    return false;
                }
                self.seconds = value;
                true
            }
            1 if (0.0..=2.0).contains(&value) => {
                self.mode = value;
                true
            }
            _ => false,
        }
    }

    fn tick(&mut self, inputs: &[f32], outputs: &mut [f32]) {
        outputs.fill(0.0);
        let ([input, gate, reset], [sample, track, glide, level_hold]) = (inputs, outputs) else {
            return;
        };
        let Some(port) = &mut self.glide else {
            return;
        };
        let reset_high = *reset == 1.0;
        if reset_high && !self.reset {
            self.hold = SampleHold::default();
            self.track = TrackHold::default();
            port.reset(0.0);
            self.reset = reset_high;
            return;
        }
        self.reset = reset_high;
        let input = Kind::Cv.sanitize(*input);
        let gate = *gate == 1.0;
        [*sample, *track] = self.hold.tick(gate, input);
        *level_hold = self.track.tick(if gate { 1.0 } else { 0.0 }, input);
        let source = match self.mode.round() as u8 {
            0 => *sample,
            1 => *track,
            _ => input,
        };
        *glide = port.tick(source);
    }
}
