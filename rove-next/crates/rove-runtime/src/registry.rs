//! Registry and independently owned instance settings.
use rove_sdk::{
    app::{Descriptor, SchemaError},
    Processor,
};
use std::collections::BTreeMap;

pub type Factory = fn(&State) -> Option<Box<dyn Processor>>;

#[derive(Clone, Copy)]
pub struct Entry {
    pub descriptor: &'static Descriptor,
    pub factory: Factory,
}

#[derive(Debug, PartialEq, Eq)]
pub enum RegistryError {
    Schema(SchemaError),
    DuplicateApp,
    UnknownApp,
    UnknownControl,
    InvalidValue,
    FactoryRejected,
}

/// Control-plane values in descriptor order. Never shared mutable DSP state.
#[derive(Clone, Debug)]
pub struct State {
    descriptor: &'static Descriptor,
    values: Vec<f32>,
}

impl State {
    fn new(descriptor: &'static Descriptor) -> Self {
        Self {
            descriptor,
            values: descriptor
                .controls
                .iter()
                .map(|c| c.parameter.default)
                .collect(),
        }
    }

    pub fn descriptor(&self) -> &'static Descriptor {
        self.descriptor
    }

    pub fn values(&self) -> impl Iterator<Item = (&'static str, f32)> + '_ {
        self.descriptor
            .controls
            .iter()
            .zip(self.values.iter().copied())
            .map(|(c, v)| (c.parameter.id, v))
    }

    pub fn get(&self, id: &str) -> Option<f32> {
        self.values().find(|(key, _)| *key == id).map(|(_, v)| v)
    }

    pub fn set(&mut self, id: &str, value: f32) -> Result<(), RegistryError> {
        let i = self
            .descriptor
            .controls
            .iter()
            .position(|c| c.parameter.id == id)
            .ok_or(RegistryError::UnknownControl)?;
        let p = self.descriptor.controls[i].parameter;
        if !(p.min..=p.max).contains(&value) {
            return Err(RegistryError::InvalidValue);
        }
        self.values[i] = value;
        Ok(())
    }

    pub fn reset(&mut self) {
        for (value, control) in self.values.iter_mut().zip(self.descriptor.controls) {
            *value = control.parameter.default;
        }
    }
}

#[derive(Default)]
pub struct Registry {
    entries: BTreeMap<&'static str, Entry>,
}

impl Registry {
    pub fn register(&mut self, entry: Entry) -> Result<(), RegistryError> {
        entry.descriptor.validate().map_err(RegistryError::Schema)?;
        if self.entries.contains_key(entry.descriptor.id) {
            return Err(RegistryError::DuplicateApp);
        }
        self.entries.insert(entry.descriptor.id, entry);
        Ok(())
    }

    pub fn descriptors(&self) -> impl Iterator<Item = &'static Descriptor> + '_ {
        self.entries.values().map(|entry| entry.descriptor)
    }

    pub fn defaults(&self, id: &str) -> Result<State, RegistryError> {
        let entry = self.entries.get(id).ok_or(RegistryError::UnknownApp)?;
        Ok(State::new(entry.descriptor))
    }

    /// The factory builds an unprepared processor using the complete state.
    /// No state is applied to an already-running instance.
    pub fn instantiate(&self, state: &State) -> Result<Box<dyn Processor>, RegistryError> {
        let entry = self
            .entries
            .get(state.descriptor.id)
            .ok_or(RegistryError::UnknownApp)?;
        if !std::ptr::eq(entry.descriptor, state.descriptor) {
            return Err(RegistryError::FactoryRejected);
        }
        (entry.factory)(state).ok_or(RegistryError::FactoryRejected)
    }
}
