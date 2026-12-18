//! Typed utility adapters for existing stmlib and DaisySP control kernels.
use super::{ControlKind, CV, FREE, RESET, SEED};
use rove_dsp::{
    daisy::{Dust, SampleHold},
    stmlib::{Gate, HysteresisFilter, Quantizer},
};
use rove_sdk::signal::{Kind, Port};

const VALUE: Port = Port {
    id: "value",
    kind: Kind::Cv,
};
const GATE: Port = Port {
    id: "gate",
    kind: Kind::Gate,
};
const VALUE_INPUTS: [Port; 2] = [VALUE, RESET];
const GATE_INPUTS: [Port; 2] = [GATE, RESET];
const HOLD_INPUTS: [Port; 3] = [VALUE, GATE, RESET];
const EDGE_OUTPUTS: [Port; 3] = [
    Port {
        id: "rise",
        kind: Kind::Trigger,
    },
    Port {
        id: "fall",
        kind: Kind::Trigger,
    },
    GATE,
];
const HOLD_OUTPUTS: [Port; 2] = [
    Port {
        id: "sample",
        kind: Kind::Cv,
    },
    Port {
        id: "track",
        kind: Kind::Cv,
    },
];
const DUST_OUTPUTS: [Port; 2] = [
    Port {
        id: "pulse",
        kind: Kind::Trigger,
    },
    Port {
        id: "amplitude",
        kind: Kind::Cv,
    },
];

pub(super) fn inputs(kind: ControlKind) -> Option<&'static [Port]> {
    Some(match kind {
        ControlKind::Quantize | ControlKind::Deadband => &VALUE_INPUTS,
        ControlKind::DualHold => &HOLD_INPUTS,
        ControlKind::GateEdges => &GATE_INPUTS,
        ControlKind::DustPulse => &FREE,
        _ => return None,
    })
}

pub(super) fn outputs(kind: ControlKind) -> Option<&'static [Port]> {
    Some(match kind {
        ControlKind::Quantize | ControlKind::Deadband => &CV,
        ControlKind::DualHold => &HOLD_OUTPUTS,
        ControlKind::GateEdges => &EDGE_OUTPUTS,
        ControlKind::DustPulse => &DUST_OUTPUTS,
        _ => return None,
    })
}

pub(super) enum Utility {
    Quantizer(Quantizer, u16, f32),
    Deadband(HysteresisFilter),
    Hold(SampleHold),
    Edges(Gate),
    Dust(Dust, bool),
}

fn bit(value: bool) -> f32 {
    f32::from(u8::from(value))
}

impl Utility {
    pub(super) fn new(kind: ControlKind, values: [f32; 3]) -> Option<Self> {
        let [a, b, _] = values;
        Some(match kind {
            ControlKind::Quantize => {
                let steps = a.round() as u16;
                Self::Quantizer(Quantizer::new(steps, b, true)?, steps, b)
            }
            ControlKind::Deadband => Self::Deadband(HysteresisFilter::new(a)?),
            ControlKind::DualHold => Self::Hold(SampleHold::default()),
            ControlKind::GateEdges => Self::Edges(Gate::default()),
            ControlKind::DustPulse => Self::Dust(Dust::new(SEED), false),
            _ => return None,
        })
    }

    pub(super) fn tick(
        &mut self,
        values: [f32; 3],
        rate: u32,
        inputs: &[f32],
        outputs: &mut [f32],
    ) {
        let [a, b, c] = values;
        match (self, inputs, outputs) {
            (Self::Quantizer(engine, old_steps, old_hysteresis), [value, _], [output]) => {
                let steps = a.round() as u16;
                if steps != *old_steps || b != *old_hysteresis {
                    let Some(new) = Quantizer::new(steps, b, true) else {
                        return;
                    };
                    *engine = new;
                    *old_steps = steps;
                    *old_hysteresis = b;
                }
                let normalized = (Kind::Cv.sanitize(*value) + 1.0) * 0.5;
                if let Some(bin) = engine.process(0, normalized) {
                    *output = (2.0 * f32::from(bin) / f32::from(steps - 1) - 1.0) * c;
                }
            }
            (Self::Deadband(engine), [value, _], [output]) => {
                if engine.set_threshold(a) {
                    *output = engine.process(Kind::Cv.sanitize(*value)).unwrap_or(0.0) * b;
                }
            }
            (Self::Hold(engine), [value, gate, _], [sample, track]) => {
                let [held, tracked] = engine.tick(*gate == 1.0, Kind::Cv.sanitize(*value));
                *sample = held * a;
                *track = tracked * a;
            }
            (Self::Edges(engine), [gate, _], [rise, fall, high]) => {
                let input_high = (*gate == 1.0) != (a >= 0.5);
                let state = engine.tick(input_high);
                *rise = bit(state == Gate::Rising);
                *fall = bit(state == Gate::Falling);
                *high = bit(input_high);
            }
            (Self::Dust(engine, previous), [_], [pulse, amplitude]) => {
                // The pinned Dust kernel uses 0.3 * density per sample.
                // Leave a low sample between events for edge-triggered receivers.
                let hit = engine
                    .tick((a / (0.3 * rate as f32)).min(1.0))
                    .unwrap_or(0.0);
                let active = hit > 0.0 && !*previous;
                *previous = active;
                *pulse = bit(active);
                *amplitude = if active { hit * b } else { 0.0 };
            }
            _ => {}
        }
    }
}
