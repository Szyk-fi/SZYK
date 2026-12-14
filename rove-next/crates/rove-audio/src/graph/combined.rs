//! One-way CV-to-audio integration. The signal graph runs before each audio sample.
use super::{
    events::{Scheduled, TimedEvent, MAX_EVENTS_PER_BLOCK},
    EventReport, Graph,
};
use crate::{
    signal_graph::{Endpoint, SignalGraph},
    BlockError,
};
use rove_sdk::signal::Kind;

const MAX_ROUTES: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModulationRoute {
    pub source: Endpoint,
    pub slot: u32,
    pub depth: f32,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    ConfigMismatch,
    Capacity,
    InvalidSource,
    InvalidDestination,
    InvalidDepth,
    Duplicate,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Audio(TimedEvent),
    SignalInput {
        offset: usize,
        endpoint: Endpoint,
        value: f32,
    },
    SignalControl {
        offset: usize,
        node: usize,
        id: u32,
        value: f32,
    },
}

impl Event {
    fn offset(self) -> usize {
        match self {
            Self::Audio(event) => event.offset,
            Self::SignalInput { offset, .. } | Self::SignalControl { offset, .. } => offset,
        }
    }

    fn valid(self) -> bool {
        match self {
            Self::Audio(event) => event.valid(),
            Self::SignalInput { value, .. } | Self::SignalControl { value, .. } => {
                value.is_finite()
            }
        }
    }
}

struct Group {
    slot: u32,
    start: usize,
    end: usize,
}

/// Prepared, fixed-topology combined graph. Build and destroy off-thread.
/// Audio-only graphs retain the existing efficient block executor.
pub struct Combined {
    audio: Graph,
    signals: SignalGraph,
    routes: Vec<ModulationRoute>,
    groups: Vec<Group>,
}

impl Combined {
    pub fn new(
        audio: Graph,
        signals: SignalGraph,
        mut routes: Vec<ModulationRoute>,
    ) -> Result<Self, Error> {
        if audio.config != signals.config() {
            return Err(Error::ConfigMismatch);
        }
        if routes.len() > MAX_ROUTES {
            return Err(Error::Capacity);
        }
        for route in &routes {
            if signals.output_kind(route.source) != Some(Kind::Cv) {
                return Err(Error::InvalidSource);
            }
            if !(-1.0..=1.0).contains(&route.depth) {
                return Err(Error::InvalidDepth);
            }
            let target = audio
                .parameters
                .get(route.slot as usize)
                .ok_or(Error::InvalidDestination)?;
            if !audio.nodes[target.node]
                .processor
                .supports_modulation(target.local_id)
            {
                return Err(Error::InvalidDestination);
            }
        }
        routes.sort_unstable_by_key(|r| (r.slot, r.source));
        if routes
            .windows(2)
            .any(|p| p[0].slot == p[1].slot && p[0].source == p[1].source)
        {
            return Err(Error::Duplicate);
        }
        let mut groups = Vec::new();
        let mut start = 0;
        while start < routes.len() {
            let slot = routes[start].slot;
            let end = start
                + routes[start..]
                    .iter()
                    .take_while(|r| r.slot == slot)
                    .count();
            groups.push(Group { slot, start, end });
            start = end;
        }
        Ok(Self {
            audio,
            signals,
            routes,
            groups,
        })
    }

    pub fn signal_output(&self, endpoint: Endpoint) -> Option<f32> {
        self.signals.output(endpoint)
    }

    fn apply(&mut self, event: Event) -> bool {
        match event {
            Event::Audio(event) => event.apply(&mut self.audio),
            Event::SignalInput {
                endpoint, value, ..
            } => self.signals.set_input(endpoint, value).is_ok(),
            Event::SignalControl {
                node, id, value, ..
            } => self.signals.set_control(node, id, value),
        }
    }

    fn modulate(&mut self) -> bool {
        self.signals.tick();
        for group in &self.groups {
            let mut sum = 0.0_f64;
            for route in &self.routes[group.start..group.end] {
                let value = self.signals.output(route.source).unwrap_or(0.0);
                sum += f64::from(value) * f64::from(route.depth);
            }
            let target = self.audio.parameters[group.slot as usize];
            if !self.audio.nodes[target.node]
                .processor
                .set_modulation(target.local_id, sum.clamp(-1.0, 1.0) as f32)
            {
                return false;
            }
        }
        true
    }

    /// Sorted mixed events, applied before the addressed sample.
    /// Structurally invalid schedules silence the whole block without advancing.
    /// Rejected individual control writes are counted, not applied.
    pub fn process(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        events: &[Event],
    ) -> Result<EventReport, BlockError> {
        let frames = left.len();
        let error = if frames != right.len() {
            Some(BlockError::LengthMismatch)
        } else if frames > self.audio.config.max_frames {
            Some(BlockError::TooLarge)
        } else if events.len() > MAX_EVENTS_PER_BLOCK
            || events.iter().any(|e| e.offset() >= frames || !e.valid())
            || events.windows(2).any(|p| p[0].offset() > p[1].offset())
        {
            Some(BlockError::InvalidEvents)
        } else {
            None
        };
        if let Some(error) = error {
            left.fill(0.0);
            right.fill(0.0);
            return Err(error);
        }
        let mut report = EventReport::default();
        let mut pending = events.iter().copied().peekable();
        let mut completed = 0;
        for (i, (l, r)) in left.iter_mut().zip(right.iter_mut()).enumerate() {
            while pending.peek().is_some_and(|e| e.offset() == i) {
                if let Some(event) = pending.next() {
                    if self.apply(event) {
                        report.accepted += 1;
                    } else {
                        report.rejected += 1;
                    }
                }
            }
            if !self.modulate() {
                // End the iterator borrow before muting the whole block.
                break;
            }
            self.audio
                .process(core::slice::from_mut(l), core::slice::from_mut(r))?;
            completed += 1;
        }
        if completed != frames {
            left.fill(0.0);
            right.fill(0.0);
            return Err(BlockError::ModulationRejected);
        }
        Ok(report)
    }
}
