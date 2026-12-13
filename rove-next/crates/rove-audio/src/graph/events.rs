//! Sample-accurate, bounded parameter automation for a prepared graph.
use super::{EventReport, Graph};
use crate::BlockError;
use rove_bridge::ParameterEvent;
use rove_sdk::midi::NoteEvent;

/// Event relative to the beginning of the supplied audio block.
/// Equal offsets preserve the order of the caller's event slice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimedParameter {
    pub offset: usize,
    pub event: ParameterEvent,
}

/// A single event stream preserves ordering between notes and parameters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ControlEvent {
    Parameter(ParameterEvent),
    Note { node: usize, event: NoteEvent },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimedEvent {
    pub offset: usize,
    pub event: ControlEvent,
}

trait Scheduled {
    fn offset(&self) -> usize;
    fn valid(&self) -> bool;
    fn apply(&self, graph: &mut Graph) -> bool;
}

impl Scheduled for TimedParameter {
    fn offset(&self) -> usize {
        self.offset
    }

    fn valid(&self) -> bool {
        self.event.value.is_finite()
    }

    fn apply(&self, graph: &mut Graph) -> bool {
        graph.apply_parameter(self.event)
    }
}

impl Scheduled for TimedEvent {
    fn offset(&self) -> usize {
        self.offset
    }

    fn valid(&self) -> bool {
        match self.event {
            ControlEvent::Parameter(event) => event.value.is_finite(),
            ControlEvent::Note { event, .. } => event.valid(),
        }
    }

    fn apply(&self, graph: &mut Graph) -> bool {
        match self.event {
            ControlEvent::Parameter(event) => graph.apply_parameter(event),
            ControlEvent::Note { node, event } => graph
                .nodes
                .get_mut(node)
                .is_some_and(|node| node.processor.note(event)),
        }
    }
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
        self.process_schedule(left, right, events)
    }

    /// Render a pre-sorted mixed MIDI and parameter stream.
    pub fn process_events(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        events: &[TimedEvent],
    ) -> Result<EventReport, BlockError> {
        self.process_schedule(left, right, events)
    }

    fn process_schedule<E: Scheduled>(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        events: &[E],
    ) -> Result<EventReport, BlockError> {
        if left.len() != right.len() || left.len() > self.config.max_frames {
            return self.process(left, right).map(|()| EventReport::default());
        }
        let frames = left.len();
        if events.len() > MAX_EVENTS_PER_BLOCK
            || events
                .iter()
                .any(|e| e.offset() >= frames || !e.valid())
            || events.windows(2).any(|p| p[0].offset() > p[1].offset())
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
            let length = timed.offset() - position;
            let (prefix_l, rest_l) = left.split_at_mut(length);
            let (prefix_r, rest_r) = right.split_at_mut(length);
            self.process(prefix_l, prefix_r)?;
            left = rest_l;
            right = rest_r;
            position = timed.offset();
            if timed.apply(self) {
                report.accepted += 1;
            } else {
                report.rejected += 1;
            }
        }
        self.process(left, right)?;
        Ok(report)
    }
}
