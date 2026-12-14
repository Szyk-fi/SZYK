//! Control-plane session model. No real-time graph edits or disk I/O here.
use crate::registry::{Registry, RegistryError, State};
use std::collections::{BTreeMap, BTreeSet};

pub type InstanceId = u64;
pub const MAX_INSTANCES: usize = 256;
pub const MAX_CONNECTIONS: usize = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Connection {
    pub from: InstanceId,
    pub to: InstanceId,
    pub delayed: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ProjectError {
    Registry(RegistryError),
    Capacity,
    UnknownInstance,
    InvalidDestination,
    DuplicateConnection,
    Cycle,
}

#[derive(Default)]
pub struct Project {
    instances: BTreeMap<InstanceId, State>,
    connections: BTreeSet<Connection>,
    next_id: InstanceId,
}

impl Project {
    pub fn add(&mut self, registry: &Registry, app: &str) -> Result<InstanceId, ProjectError> {
        let state = registry.defaults(app).map_err(ProjectError::Registry)?;
        self.add_state(state)
    }

    pub fn add_state(&mut self, state: State) -> Result<InstanceId, ProjectError> {
        if self.instances.len() >= MAX_INSTANCES || self.next_id == u64::MAX {
            return Err(ProjectError::Capacity);
        }
        let id = self.next_id;
        self.next_id += 1;
        self.instances.insert(id, state);
        Ok(id)
    }

    pub fn state(&self, id: InstanceId) -> Option<&State> {
        self.instances.get(&id)
    }

    pub fn state_mut(&mut self, id: InstanceId) -> Option<&mut State> {
        self.instances.get_mut(&id)
    }

    pub fn instances(&self) -> impl Iterator<Item = (InstanceId, &State)> {
        self.instances.iter().map(|(&id, state)| (id, state))
    }

    pub fn connections(&self) -> impl Iterator<Item = Connection> + '_ {
        self.connections.iter().copied()
    }

    pub fn remove(&mut self, id: InstanceId) -> Option<State> {
        let state = self.instances.remove(&id)?;
        self.connections.retain(|c| c.from != id && c.to != id);
        Some(state)
    }

    pub fn disconnect(&mut self, connection: Connection) -> bool {
        self.connections.remove(&connection)
    }

    /// Reject ordinary cycles. Explicit delayed edges break instantaneous dependencies.
    pub fn connect(&mut self, connection: Connection) -> Result<(), ProjectError> {
        let target = self
            .instances
            .get(&connection.to)
            .ok_or(ProjectError::UnknownInstance)?;
        if !self.instances.contains_key(&connection.from) {
            return Err(ProjectError::UnknownInstance);
        }
        if !target.descriptor().audio_input {
            return Err(ProjectError::InvalidDestination);
        }
        if self
            .connections
            .iter()
            .any(|c| c.from == connection.from && c.to == connection.to)
        {
            return Err(ProjectError::DuplicateConnection);
        }
        if self.connections.len() >= MAX_CONNECTIONS {
            return Err(ProjectError::Capacity);
        }
        if !connection.delayed && self.reaches(connection.to, connection.from) {
            return Err(ProjectError::Cycle);
        }
        self.connections.insert(connection);
        Ok(())
    }

    fn reaches(&self, from: InstanceId, target: InstanceId) -> bool {
        let mut pending = vec![from];
        let mut visited = BTreeSet::new();
        while let Some(node) = pending.pop() {
            if node == target {
                return true;
            }
            if visited.insert(node) {
                pending.extend(
                    self.connections
                        .iter()
                        .filter(|c| !c.delayed && c.from == node)
                        .map(|c| c.to),
                );
            }
        }
        false
    }
}
