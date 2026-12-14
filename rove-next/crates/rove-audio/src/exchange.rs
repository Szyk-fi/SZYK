//! Two bounded SPSC queues transfer routing ownership without callback frees.
//! Construct and destroy both handles outside real-time processing.
use crate::graph::{BuildError, Graph, PreparedRouting};
use rtrb::{Consumer, Producer, PushError, RingBuffer};

/// The plan returned to the control thread, with its installation result.
/// On rejection, this is the proposed plan; on success, it is the old plan.
pub struct RetiredRouting {
    pub plan: PreparedRouting,
    pub result: Result<(), BuildError>,
}

/// Exactly one proposed edit may be outstanding.
pub struct RoutingControl {
    proposed: Producer<PreparedRouting>,
    retired: Consumer<RetiredRouting>,
    outstanding: bool,
}

/// Audio-owned endpoint. Keep it alive until the audio callback is stopped.
pub struct RoutingAudio {
    proposed: Consumer<PreparedRouting>,
    retired: Producer<RetiredRouting>,
    deferred: Option<RetiredRouting>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Poll {
    Idle,
    Installed,
    Rejected,
    Deferred,
}

/// Allocate both queues on the control thread.
pub fn channel() -> (RoutingControl, RoutingAudio) {
    let (send_plan, receive_plan) = RingBuffer::new(1);
    let (send_retired, receive_retired) = RingBuffer::new(1);
    (
        RoutingControl {
            proposed: send_plan,
            retired: receive_retired,
            outstanding: false,
        },
        RoutingAudio {
            proposed: receive_plan,
            retired: send_retired,
            deferred: None,
        },
    )
}

impl RoutingControl {
    /// Backpressure: return the entire proposal if an edit is still in flight.
    pub fn submit(&mut self, plan: PreparedRouting) -> Result<(), PreparedRouting> {
        if self.outstanding {
            return Err(plan);
        }
        match self.proposed.push(plan) {
            Ok(()) => {
                self.outstanding = true;
                Ok(())
            }
            Err(PushError::Full(plan)) => Err(plan),
        }
    }

    /// Reclaim or reuse the returned plan on the control thread.
    pub fn collect(&mut self) -> Option<RetiredRouting> {
        let retired = self.retired.pop().ok()?;
        self.outstanding = false;
        Some(retired)
    }
}

impl RoutingAudio {
    /// At most one edit per callback; never wait, allocate, or free a plan.
    pub fn poll(&mut self, graph: &mut Graph) -> Poll {
        self.poll_inner(graph, None)
    }

    /// Optional fixed-node output de-click at the ownership handoff.
    pub fn poll_smoothed(&mut self, graph: &mut Graph, frames: u32) -> Poll {
        self.poll_inner(graph, Some(frames))
    }

    fn poll_inner(&mut self, graph: &mut Graph, frames: Option<u32>) -> Poll {
        if let Some(retired) = self.deferred.take() {
            if let Err(PushError::Full(retired)) = self.retired.push(retired) {
                self.deferred = Some(retired);
                return Poll::Deferred;
            }
            return Poll::Idle;
        }
        let Ok(mut plan) = self.proposed.pop() else {
            return Poll::Idle;
        };
        let result = match frames {
            Some(frames) => graph.swap_routing_smoothed(&mut plan, frames),
            None => graph.swap_routing(&mut plan),
        };
        let status = if result.is_ok() {
            Poll::Installed
        } else {
            Poll::Rejected
        };
        if let Err(PushError::Full(retired)) = self.retired.push(RetiredRouting { plan, result }) {
            self.deferred = Some(retired);
            return Poll::Deferred;
        }
        status
    }
}
