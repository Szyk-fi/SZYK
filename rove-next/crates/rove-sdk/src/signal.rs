//! Typed sample-domain control signals, separate from stereo audio.
use crate::{AudioConfig, PrepareError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Cv,
    Gate,
    Trigger,
}

impl Kind {
    pub fn accepts(self, value: f32) -> bool {
        match self {
            Self::Cv => (-1.0..=1.0).contains(&value),
            Self::Gate | Self::Trigger => value == 0.0 || value == 1.0,
        }
    }

    pub fn sanitize(self, value: f32) -> f32 {
        if self.accepts(value) {
            value
        } else {
            0.0
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Port {
    pub id: &'static str,
    pub kind: Kind,
}

/// A trusted, independently prepared control processor.
/// Inputs and outputs are in declared port order, with normalized values.
/// Trigger consumers detect rising edges; a one-sample pulse is sufficient.
/// No allocation, blocking, I/O or panic in tick.
pub trait SignalProcessor: Send {
    fn inputs(&self) -> &'static [Port];
    fn outputs(&self) -> &'static [Port];
    fn prepare(&mut self, config: AudioConfig) -> Result<(), PrepareError>;
    fn tick(&mut self, inputs: &[f32], outputs: &mut [f32]);

    fn set_control(&mut self, _local_id: u32, _value: f32) -> bool {
        false
    }
}
