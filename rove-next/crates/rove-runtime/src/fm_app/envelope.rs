//! Resolved raw envelope targets for the control-plane editor.
use super::resolved_patch;
use crate::registry::State;
use rove_audio::fm_instrument::editor::Address;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnvelopeView {
    /// Physical operator 1..6; zero is the pitch envelope.
    pub operator: u8,
    /// Bits 0..3: rates, bits 4..7: levels. Set means inherited.
    pub inherited: u8,
    pub rates: [u8; 4],
    pub levels: [u8; 4],
}

impl EnvelopeView {
    pub fn from_state(state: &State, page: &str) -> Option<Self> {
        let operator = if page == "pitch_env" {
            0
        } else {
            let number: u8 = page.strip_prefix("op")?.parse().ok()?;
            if !(1..=6).contains(&number) {
                return None;
            }
            number
        };
        let patch = resolved_patch(state)?;
        let mut result = Self {
            operator,
            inherited: 0,
            rates: [0; 4],
            levels: [0; 4],
        };
        for (index, value) in result
            .rates
            .iter_mut()
            .chain(&mut result.levels)
            .enumerate()
        {
            let field = if index < 4 { "rate" } else { "level" };
            let stage = index % 4 + 1;
            let name = format!("{field}{stage}");
            let key = if operator == 0 {
                format!("pitch_{name}")
            } else {
                format!("op{operator}_{name}")
            };
            let address = if operator == 0 {
                Address::global(&key)?
            } else {
                Address::operator(usize::from(6 - operator), &name)?
            };
            *value = address.read(&patch)?;
            if state.get(&key)?.round() == -1.0 {
                result.inherited |= 1 << index;
            }
        }
        Some(result)
    }

    /// Compact raw parameter metadata; not a calibrated time or gain plot.
    pub fn wire(self) -> String {
        use std::fmt::Write as _;
        let mut result = format!("@eg={}:{}", self.operator, self.inherited);
        for value in self.rates.into_iter().chain(self.levels) {
            let _ = write!(result, ":{value}");
        }
        result
    }
}
