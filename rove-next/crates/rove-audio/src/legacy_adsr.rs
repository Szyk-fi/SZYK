//! First legacy CV app DSP adapter. UI and global project wiring remain separate.
use rove_dsp::exponential_envelope::{Coefficients, Envelope, Stage};
use rove_sdk::{
    signal::{Kind, Port, SignalProcessor},
    AudioConfig, PrepareError,
};

pub const DEFAULTS: [f32; 4] = [0.30, 0.55, 0.70, 0.55];
pub const RANGES: [(f32, f32); 3] = [(0.001, 4.0), (0.005, 4.0), (0.005, 8.0)];
pub const INPUTS: [Port; 6] = [
    Port {
        id: "gate",
        kind: Kind::Gate,
    },
    Port {
        id: "trig",
        kind: Kind::Trigger,
    },
    Port {
        id: "attack",
        kind: Kind::Cv,
    },
    Port {
        id: "decay",
        kind: Kind::Cv,
    },
    Port {
        id: "sustain",
        kind: Kind::Cv,
    },
    Port {
        id: "release",
        kind: Kind::Cv,
    },
];
pub const OUTPUTS: [Port; 1] = [Port {
    id: "envelope",
    kind: Kind::Cv,
}];
const TABLE_STEPS: usize = 16384;

/// Prepared coefficient table payload for three envelope stages.
pub fn buffer_bytes() -> u64 {
    (3 * (TABLE_STEPS + 1) * std::mem::size_of::<f32>()) as u64
}

pub struct LegacyAdsr {
    dials: [f32; 4],
    tables: [Vec<f32>; 3],
    envelope: Envelope,
    gate_high: bool,
    trigger_high: bool,
    manual: bool,
}

impl Default for LegacyAdsr {
    fn default() -> Self {
        Self {
            dials: DEFAULTS,
            tables: core::array::from_fn(|_| Vec::new()),
            envelope: Envelope::default(),
            gate_high: false,
            trigger_high: false,
            manual: false,
        }
    }
}

impl LegacyAdsr {
    pub fn set_manual_gate(&mut self, held: bool) {
        self.manual = held;
    }

    pub fn stage(&self) -> Stage {
        self.envelope.stage()
    }

    pub fn level(&self) -> f32 {
        self.envelope.level()
    }

    fn coefficient(table: &[f32], dial: f32) -> Option<f32> {
        let index = dial * TABLE_STEPS as f32;
        let whole = index as usize;
        let a = *table.get(whole)?;
        let b = table.get(whole + 1).copied().unwrap_or(a);
        Some(a + (b - a) * (index - whole as f32))
    }
}

impl SignalProcessor for LegacyAdsr {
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
        let rate = config.sample_rate as f32;
        self.tables = core::array::from_fn(|i| {
            let (lo, hi) = RANGES[i];
            let factor = if i == 0 {
                (1.3_f32 / (1.3_f32 - 1.0)).ln()
            } else {
                4.6
            };
            (0..=TABLE_STEPS)
                .map(|step| {
                    let dial = step as f32 / TABLE_STEPS as f32;
                    let seconds = lo * (hi / lo).powf(dial);
                    1.0 - (-1.0 / ((seconds / factor).max(1e-5) * rate)).exp()
                })
                .collect()
        });
        self.envelope = Envelope::default();
        self.gate_high = false;
        self.trigger_high = false;
        Ok(())
    }

    fn set_control(&mut self, local_id: u32, value: f32) -> bool {
        if !(0.0..=1.0).contains(&value) {
            return false;
        }
        if let Some(dial) = self.dials.get_mut(local_id as usize) {
            *dial = value;
            true
        } else {
            false
        }
    }

    fn tick(&mut self, inputs: &[f32], outputs: &mut [f32]) {
        let [out] = outputs else {
            outputs.fill(0.0);
            return;
        };
        let [gate, trigger, a, d, s, r] = inputs else {
            *out = 0.0;
            return;
        };
        let [a, d, s, r] = core::array::from_fn(|i| {
            let mods = [*a, *d, *s, *r];
            (self.dials[i] + Kind::Cv.sanitize(mods[i])).clamp(0.0, 1.0)
        });
        let Some(coefficients) = Self::coefficient(&self.tables[0], a)
            .zip(Self::coefficient(&self.tables[1], d))
            .zip(Self::coefficient(&self.tables[2], r))
            .and_then(|((a, d), r)| Coefficients::new(a, d, r))
        else {
            *out = 0.0;
            return;
        };
        let gate = *gate == 1.0 || self.manual;
        let trigger = *trigger == 1.0;
        let edge = trigger && !self.trigger_high;
        // Match legacy gate precedence; simultaneous gate fall and trigger releases.
        if gate && (!self.gate_high || edge) {
            self.envelope.fire(false);
        } else if !gate && self.gate_high {
            self.envelope.release();
        } else if !gate && edge {
            self.envelope.fire(true);
        }
        self.gate_high = gate;
        self.trigger_high = trigger;
        *out = self.envelope.tick(coefficients, s);
    }
}
