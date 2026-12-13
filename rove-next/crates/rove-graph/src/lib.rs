//! Control-thread graph validation. Delayed edges are explicit, never inferred.
use std::collections::{BTreeSet, VecDeque};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Edge {
    pub from: usize,
    pub to: usize,
    pub delayed: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum GraphError {
    UnknownNode,
    DuplicateEdge,
    UndelayedCycle,
    Capacity,
}

/// A validated execution order and its explicit one-sample feedback edges.
#[derive(Debug, PartialEq, Eq)]
pub struct Schedule {
    pub order: Vec<usize>,
    pub feedback: Vec<Edge>,
}

/// Compile off the audio thread. Bounds prevent untrusted graphs exhausting memory.
pub fn compile(nodes: usize, edges: &[Edge]) -> Result<Schedule, GraphError> {
    if nodes > 4096 || edges.len() > 65536 {
        return Err(GraphError::Capacity);
    }
    let mut seen = BTreeSet::new();
    let mut outgoing = vec![Vec::new(); nodes];
    let mut incoming = vec![0usize; nodes];
    let mut feedback = Vec::new();
    for &edge in edges {
        if edge.from >= nodes || edge.to >= nodes {
            return Err(GraphError::UnknownNode);
        }
        if !seen.insert((edge.from, edge.to)) {
            return Err(GraphError::DuplicateEdge);
        }
        if edge.delayed {
            feedback.push(edge);
        } else {
            outgoing[edge.from].push(edge.to);
            incoming[edge.to] += 1;
        }
    }
    for targets in &mut outgoing {
        targets.sort_unstable();
    }
    feedback.sort_unstable();
    let mut ready: VecDeque<_> = incoming
        .iter()
        .enumerate()
        .filter_map(|(id, count)| (*count == 0).then_some(id))
        .collect();
    let mut order = Vec::with_capacity(nodes);
    while let Some(id) = ready.pop_front() {
        order.push(id);
        for &target in &outgoing[id] {
            incoming[target] -= 1;
            if incoming[target] == 0 {
                ready.push_back(target);
            }
        }
    }
    if order.len() != nodes {
        return Err(GraphError::UndelayedCycle);
    }
    Ok(Schedule { order, feedback })
}
