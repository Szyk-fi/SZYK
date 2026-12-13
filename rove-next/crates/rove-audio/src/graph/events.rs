//! Sample-accurate, bounded parameter automation for a prepared graph.
use super::{EventReport, Graph};
use crate::BlockError;
use rove_bridge::ParameterEvent;

/// Event relative to the beginning of the supplied audio block.
/// Equal offsets preserve the order of the caller's event slice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimedParameter {
    pub offset: usize,
    pub event: ParameterEvent,
}

/// Explicit upper bound on the number of callback segment splits.
pub const MAX_EVENTS_PER_BLOCK: usize = 256;

impl Graph {
    /// Render a block with pre-sorted parameter events. Validate the entire
    /// schedule before modifying DSP state. Events at the block end belong to
    /// the following block at offset zero. No sorting or allocation occurs here.
    pub fn process_timed(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        events: &[TimedParameter],
    ) -> Result<EventReport, BlockError> {
        if left.len() != right.len() || left.len() > self.config.max_frames {
            return self.process(left, right).map(|()| EventReport::default());
        }
        let frames = left.len();
        if events.len() > MAX_EVENTS_PER_BLOCK
            || events
                .iter()
                .any(|e| e.offset >= frames || !e.event.value.is_finite())
            || events.windows(2).any(|p| p[0].offset > p[1].offset)
        {
            left.fill(0.0);
            right.fill(0.0);
            return Err(BlockError::InvalidEvents);
        }

        let mut report = EventReport::default();
        let mut left = left;
        let mut right = right;
        let mut position = 0;
        for timed in events {
            let length = timed.offset - position;
            let (prefix_l, rest_l) = left.split_at_mut(length);
            let (prefix_r, rest_r) = right.split_at_mut(length);
            self.process(prefix_l, prefix_r)?;
            left = rest_l;
            right = rest_r;
            position = timed.offset;
            if self.apply_parameter(timed.event) {
                report.accepted += 1;
            } else {
                report.rejected += 1;
            }
        }
        self.process(left, right)?;
        Ok(report)
    }
}
