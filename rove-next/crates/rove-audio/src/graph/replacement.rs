//! Whole-graph replacement at a block boundary. Old graph ownership is
//! returned off-thread; fixed-node routing edits remain the stateful path.
use super::{BuildError, Graph, Transition};
use crate::exchange::Poll;
use rtrb::{Consumer, Producer, PushError, RingBuffer};

impl Graph {
    /// Replace a fully prepared graph, including node count and parameter
    /// bindings. The caller retains the old graph; new nodes start from
    /// their prepared state. Never allocate or destroy a graph here.
    pub fn replace_prepared(&mut self, next: &mut Graph, frames: u32) -> Result<(), BuildError> {
        if self.config != next.config {
            return Err(BuildError::IncompatibleRouting);
        }
        if !(2..=4096).contains(&frames) {
            return Err(BuildError::InvalidTransition);
        }
        let anchor = self.last_output;
        std::mem::swap(self, next);
        self.last_output = anchor;
        self.transition = Some(Transition {
            anchor,
            frames,
            elapsed: 0,
        });
        Ok(())
    }
}

pub struct Proposal {
    pub graph: Graph,
    pub frames: u32,
}

pub struct Retired {
    pub graph: Graph,
    pub result: Result<(), BuildError>,
}

pub struct Control {
    proposed: Producer<Proposal>,
    retired: Consumer<Retired>,
    outstanding: bool,
}

pub struct Audio {
    proposed: Consumer<Proposal>,
    retired: Producer<Retired>,
    deferred: Option<Retired>,
}

pub fn channel() -> (Control, Audio) {
    let (send, receive) = RingBuffer::new(1);
    let (return_graph, collect) = RingBuffer::new(1);
    (
        Control {
            proposed: send,
            retired: collect,
            outstanding: false,
        },
        Audio {
            proposed: receive,
            retired: return_graph,
            deferred: None,
        },
    )
}

impl Control {
    /// Box the error on the control plane so large graph payloads never
    /// inflate the ordinary Result size. Ownership is returned on backpressure.
    pub fn submit(&mut self, proposal: Proposal) -> Result<(), Box<Proposal>> {
        if self.outstanding {
            return Err(Box::new(proposal));
        }
        match self.proposed.push(proposal) {
            Ok(()) => {
                self.outstanding = true;
                Ok(())
            }
            Err(PushError::Full(proposal)) => Err(Box::new(proposal)),
        }
    }

    pub fn collect(&mut self) -> Option<Retired> {
        let retired = self.retired.pop().ok()?;
        self.outstanding = false;
        Some(retired)
    }
}

impl Audio {
    /// Exactly one proposal per boundary. Do not drop endpoints or retired
    /// graphs on this thread. The event producer must switch parameter-slot
    /// mappings only after acknowledgment; no old queued events may cross it.
    pub fn poll(&mut self, graph: &mut Graph) -> Poll {
        if let Some(retired) = self.deferred.take() {
            if let Err(PushError::Full(retired)) = self.retired.push(retired) {
                self.deferred = Some(retired);
                return Poll::Deferred;
            }
            return Poll::Idle;
        }
        let Ok(mut proposal) = self.proposed.pop() else {
            return Poll::Idle;
        };
        let result = graph.replace_prepared(&mut proposal.graph, proposal.frames);
        let status = if result.is_ok() {
            Poll::Installed
        } else {
            Poll::Rejected
        };
        let retired = Retired {
            graph: proposal.graph,
            result,
        };
        if let Err(PushError::Full(retired)) = self.retired.push(retired) {
            self.deferred = Some(retired);
            return Poll::Deferred;
        }
        status
    }
}
