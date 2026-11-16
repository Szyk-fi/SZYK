//! Weave on the SNAP: what the keys do (milestone 4 fills this in).

use crate::snap_input::{Keys, Mapper, SnapApp};

/// What the SNAP layout remembers beyond the project.
#[derive(Clone, Copy, Default)]
pub struct SnapState {
    pub map: Mapper,
    /// SHIFT is held (the screen shows the second labels).
    pub shift: bool,
}

impl SnapApp for super::WeaveApp {
    fn snap_tick(&mut self, keys: &Keys) {
        self.snap.shift = keys.shift;
        let _ = self.snap.map.feed(keys);
    }
}
