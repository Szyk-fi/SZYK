//! Control-plane topology derived from the exact scalar FM bus table.
use super::resolved_patch;
use crate::registry::State;
use rove_audio::fm_instrument::{editor::Address, routing};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Topology {
    pub algorithm: u8,
    pub feedback: u8,
    pub inherited: bool,
    /// Bit 0 is operator 6, bit 5 is operator 1.
    pub carriers: u8,
    pub self_feedback: u8,
    /// Potential modulator sources for each operator, assuming all active.
    pub inputs: [u8; 6],
}

impl Topology {
    pub fn from_state(state: &State) -> Option<Self> {
        let patch = resolved_patch(state)?;
        let algorithm = Address::global("algorithm")?.read(&patch)?;
        let feedback = Address::global("feedback")?.read(&patch)?;
        let mut result = Self {
            algorithm,
            feedback,
            inherited: state.get("algorithm")?.round() == -1.0,
            carriers: 0,
            self_feedback: 0,
            inputs: [0; 6],
        };
        let mut buses = [0_u8; 3];
        for (index, (&flags, input)) in routing(algorithm)?
            .iter()
            .zip(&mut result.inputs)
            .enumerate()
        {
            let bit = 1_u8 << index;
            let source = usize::from((flags >> 4) & 3);
            let destination = usize::from(flags & 3);
            if source != 0 {
                *input = *buses.get(source)?;
            }
            if *input == 0 && flags & 0xc0 == 0xc0 {
                result.self_feedback |= bit;
            }
            if destination == 0 {
                result.carriers |= bit;
            }
            let bus = buses.get_mut(destination)?;
            *bus = if flags & 4 != 0 { *bus | bit } else { bit };
        }
        Some(result)
    }

    /// Compact metadata token for the trusted detailed host view.
    pub fn wire(self) -> String {
        use std::fmt::Write as _;
        let mut result = format!(
            "@fm={}:{}:{}:{}:{}",
            self.algorithm,
            self.feedback,
            u8::from(self.inherited),
            self.carriers,
            self.self_feedback
        );
        for input in self.inputs {
            let _ = write!(result, ":{input}");
        }
        result
    }
}
