//! Multiport clock and CV processors using the existing DSP kernels.
use super::{ControlKind, CLOCK, CLOCKED, CV, PULSE, RESET, SEED, STEPS};
use rove_dsp::{
    bastl::{
        self,
        swing::{Control as SwingControl, Swing},
        Feed, Sequencer,
    },
    plinky::{Direction, RandomArp, Traversal},
    sndkit::{
        control::{ExponentialMap, QuantizedGlide},
        Crossing, Threshold,
    },
    soundpipe::{sequence::Increment, Port as Smoother, TrackHold, TriggerSwitch},
};
use rove_sdk::signal::{Kind, Port};

const VALUE: Port = Port {
    id: "value",
    kind: Kind::Cv,
};
const PHASE: Port = Port {
    id: "phase",
    kind: Kind::Cv,
};
const FIRST: Port = Port {
    id: "first",
    kind: Kind::Cv,
};
const SECOND: Port = Port {
    id: "second",
    kind: Kind::Cv,
};
const DOWN: Port = Port {
    id: "down",
    kind: Kind::Trigger,
};
const UP: Port = Port {
    id: "up",
    kind: Kind::Trigger,
};
const BOUNDARY: Port = Port {
    id: "boundary",
    kind: Kind::Trigger,
};
const NEXT: Port = Port {
    id: "next_cv",
    kind: Kind::Cv,
};

const VALUE_INPUTS: [Port; 2] = [VALUE, RESET];
const TRACK_INPUTS: [Port; 3] = [
    VALUE,
    Port {
        id: "track",
        kind: Kind::Gate,
    },
    RESET,
];
const GLIDE_INPUTS: [Port; 3] = [VALUE, PHASE, RESET];
const SWITCH_INPUTS: [Port; 4] = [CLOCK, FIRST, SECOND, RESET];
const INCREMENT_INPUTS: [Port; 3] = [UP, DOWN, RESET];
const SEQ_OUTPUTS: [Port; 3] = [CV[0], PULSE[0], NEXT];
const TRAVERSE_OUTPUTS: [Port; 2] = [CV[0], BOUNDARY];
const ARP_OUTPUTS: [Port; 2] = [CV[0], PULSE[0]];

pub(super) fn inputs(kind: ControlKind) -> Option<&'static [Port]> {
    Some(match kind {
        ControlKind::Swing
        | ControlKind::Pattern
        | ControlKind::KastleSeq
        | ControlKind::Traversal
        | ControlKind::RandomArp => &CLOCKED,
        ControlKind::Threshold | ControlKind::Curve | ControlKind::Smooth => &VALUE_INPUTS,
        ControlKind::Track => &TRACK_INPUTS,
        ControlKind::Switch => &SWITCH_INPUTS,
        ControlKind::Increment => &INCREMENT_INPUTS,
        ControlKind::Glide => &GLIDE_INPUTS,
        _ => return None,
    })
}

pub(super) fn outputs(kind: ControlKind) -> Option<&'static [Port]> {
    Some(match kind {
        ControlKind::Swing | ControlKind::Pattern | ControlKind::Threshold => &PULSE,
        ControlKind::KastleSeq => &SEQ_OUTPUTS,
        ControlKind::Traversal => &TRAVERSE_OUTPUTS,
        ControlKind::RandomArp => &ARP_OUTPUTS,
        ControlKind::Switch
        | ControlKind::Increment
        | ControlKind::Glide
        | ControlKind::Curve
        | ControlKind::Track
        | ControlKind::Smooth => &CV,
        _ => return None,
    })
}

pub(super) enum Extra {
    Swing(Swing, u64),
    Pattern(u8),
    Sequencer(Sequencer),
    Traversal(Traversal, u8, u8),
    Arp(RandomArp, f32),
    Threshold(Threshold),
    Switch(TriggerSwitch),
    Increment(Increment, bool),
    Glide(QuantizedGlide<'static>),
    Curve(Box<ExponentialMap>),
    Track(TrackHold),
    Smooth(Smoother, f32, u32),
}

fn feed(value: f32) -> Feed {
    match value.round() as u8 {
        0 => Feed::Same,
        1 => Feed::Invert,
        _ => Feed::Random,
    }
}

fn direction(value: f32) -> Direction {
    match value.round() as u8 {
        0 => Direction::Forward,
        1 => Direction::Backward,
        2 => Direction::PingPong,
        3 => Direction::RepeatEnds,
        4 => Direction::Random,
        _ => Direction::Pause,
    }
}

fn bit(value: bool) -> f32 {
    f32::from(u8::from(value))
}

impl Extra {
    pub(super) fn new(kind: ControlKind, p: [f32; 3]) -> Option<Self> {
        let [a, b, _] = p;
        Some(match kind {
            ControlKind::Swing => Self::Swing(Swing::default(), 0),
            ControlKind::Pattern => Self::Pattern(0),
            ControlKind::KastleSeq => Self::Sequencer(Sequencer::new(
                bastl::Pattern::spaced(16, 5)?,
                bastl::Pattern::new(16, 0x9a6d)?,
                SEED,
            )?),
            ControlKind::Traversal => {
                let start = a.round() as u8;
                let length = b.round() as u8;
                Self::Traversal(Traversal::new(start, length, SEED)?, start, length)
            }
            ControlKind::RandomArp => Self::Arp(RandomArp::new(SEED), 0.0),
            ControlKind::Threshold => Self::Threshold(Threshold::default()),
            ControlKind::Switch => Self::Switch(TriggerSwitch::default()),
            ControlKind::Increment => Self::Increment(Increment::new(-1.0, 1.0, a, 0.0)?, false),
            ControlKind::Glide => Self::Glide(QuantizedGlide::new(&STEPS)?),
            ControlKind::Curve => Self::Curve(Box::new(ExponentialMap::new(4.0)?)),
            ControlKind::Track => Self::Track(TrackHold::default()),
            ControlKind::Smooth => Self::Smooth(Smoother::new(0.0)?, -1.0, 0),
            _ => return None,
        })
    }

    pub(super) fn tick(
        &mut self,
        p: [f32; 3],
        rate: u32,
        clock: bool,
        input: &[f32],
        output: &mut [f32],
    ) {
        let [a, b, c] = p;
        match (self, input, output) {
            (Self::Swing(engine, step), [_, _], [out]) => {
                if clock {
                    let ticks = (rate as f32 / b).round().max(1.0) as u32;
                    if let Some(control) = SwingControl::from_position(f64::from(a)) {
                        let _ = engine.schedule(*step, ticks, control);
                    }
                    *step = step.wrapping_add(1);
                }
                *out = bit(engine.tick());
            }
            (Self::Pattern(position), [_, _], [out]) => {
                if clock {
                    let length = a.round() as u8;
                    *position %= length;
                    if let Some(pattern) =
                        bastl::Pattern::spaced(length, (b.round() as u8).min(length))
                    {
                        *out = bit(pattern.hit(*position));
                    }
                    *position = (*position + 1) % length;
                }
            }
            (Self::Sequencer(engine), [_, _], [cv, trigger, next]) => {
                let value = if clock {
                    engine.advance(feed(a), feed(b))
                } else {
                    engine.output()
                };
                *cv = value.cv;
                *trigger = bit(clock && value.gate);
                *next = engine.preview_cv();
            }
            (Self::Traversal(engine, previous_start, previous_length), [_, _], [cv, boundary]) => {
                if clock {
                    let start = a.round() as u8;
                    let length = b.round() as u8;
                    if start != *previous_start || length != *previous_length {
                        if let Some(new) = Traversal::new(start, length, SEED) {
                            *engine = new;
                            *previous_start = start;
                            *previous_length = length;
                        }
                    }
                    let step = engine.advance(direction(c));
                    *boundary = bit(step.boundary);
                }
                *cv = f32::from(engine.current()) / 63.0;
            }
            (Self::Arp(engine, held), [_, _], [cv, trigger]) => {
                if clock {
                    if let Some(index) = engine.tick(a.round() as u8) {
                        *held = f32::from(index) / 7.0;
                        *trigger = 1.0;
                    }
                }
                *cv = *held;
            }
            (Self::Threshold(engine), [value, _], [out]) => {
                let mode = match b.round() as u8 {
                    0 => Crossing::Rising,
                    1 => Crossing::Falling,
                    _ => Crossing::Either,
                };
                engine.configure(a, mode);
                *out = bit(engine.tick(Kind::Cv.sanitize(*value)).unwrap_or(false));
            }
            (Self::Switch(engine), [_, first, second, _], [out]) => {
                *out =
                    engine.tick(clock, Kind::Cv.sanitize(*first), Kind::Cv.sanitize(*second)) * a;
            }
            (Self::Increment(engine, down_high), [_, down, _], [out]) => {
                let high = *down == 1.0;
                let falling_step = high && !*down_high;
                *down_high = high;
                engine.set_step(a);
                *out = engine.tick(if clock == falling_step {
                    0.0
                } else if clock {
                    1.0
                } else {
                    -1.0
                });
            }
            (Self::Track(engine), [value, gate, _], [out]) => {
                *out = engine.tick(Kind::Gate.sanitize(*gate), Kind::Cv.sanitize(*value)) * a;
            }
            (Self::Smooth(engine, previous, previous_rate), [value, _], [out]) => {
                if a != *previous || rate != *previous_rate {
                    let samples = f64::from(a) * f64::from(rate) / 1000.0;
                    let pole = if samples == 0.0 {
                        0.0
                    } else {
                        (0.5_f64.powf(1.0 / samples) as f32).min(1.0 - f32::EPSILON)
                    };
                    engine.set_pole(pole);
                    *previous = a;
                    *previous_rate = rate;
                }
                *out = engine.tick(Kind::Cv.sanitize(*value)) * b;
            }
            (Self::Curve(engine), [value, _], [out]) => {
                let value = Kind::Cv.sanitize(*value);
                let magnitude = f64::from(value.abs());
                let curved = if a >= 0.0 {
                    engine.map(magnitude).unwrap_or(0.0)
                } else {
                    1.0 - engine.map(1.0 - magnitude).unwrap_or(0.0)
                };
                *out = value.signum() * (value.abs() + (curved - value.abs()) * a.abs()) * b;
            }
            (Self::Glide(engine), [value, phase, _], [out]) => {
                let value = Kind::Cv.sanitize(*value).clamp(0.0, 1.0);
                let phase = Kind::Cv.sanitize(*phase).clamp(0.0, 1.0);
                *out = engine
                    .tick(f64::from(value), f64::from(phase), f64::from(a))
                    .unwrap_or(0.0)
                    * b;
            }
            _ => {}
        }
    }
}
