//! Registry and independently owned instance settings.
use rove_sdk::{
    app::{Descriptor, SchemaError},
    profile::{Profile, ProfileError},
    signal::{Port, SignalProcessor},
    Processor,
};
use std::collections::BTreeMap;

pub type Factory = fn(&State) -> Option<Box<dyn Processor>>;

#[derive(Clone, Copy)]
pub struct Entry {
    pub descriptor: &'static Descriptor,
    pub factory: Factory,
}

pub type SignalFactory = fn(&State) -> Option<Box<dyn SignalProcessor>>;

#[derive(Clone, Copy, Debug)]
pub struct SignalPorts {
    pub inputs: &'static [Port],
    pub outputs: &'static [Port],
}

#[derive(Clone, Copy)]
pub struct SignalEntry {
    pub descriptor: &'static Descriptor,
    pub ports: SignalPorts,
    pub factory: SignalFactory,
}

#[derive(Debug, PartialEq, Eq)]
pub enum RegistryError {
    Schema(SchemaError),
    DuplicateApp,
    UnknownApp,
    UnknownControl,
    InvalidValue,
    FactoryRejected,
    Profile(ProfileError),
}

/// Control-plane values in descriptor order. Never shared mutable DSP state.
#[derive(Clone, Debug)]
pub struct State {
    descriptor: &'static Descriptor,
    values: Vec<f32>,
    ports: Option<SignalPorts>,
    program: Option<String>,
    bank: Option<String>,
}

impl State {
    fn new(descriptor: &'static Descriptor) -> Self {
        Self {
            descriptor,
            ports: None,
            bank: None,
            program: match descriptor.id {
                crate::program_app::ID => Some(crate::program_app::DEFAULT_PROGRAM.to_owned()),
                crate::patch_app::ID => Some(crate::patch_app::DEFAULT_PATCH.to_owned()),
                _ => None,
            },
            values: descriptor
                .controls
                .iter()
                .map(|c| c.parameter.default)
                .collect(),
        }
    }

    pub fn program_source(&self) -> Option<&str> {
        self.program.as_deref()
    }

    /// Program identity is immutable once published in a cartridge release.
    /// Call only on a candidate state before validation/publication.
    pub fn with_program(mut self, text: &str) -> Result<Self, RegistryError> {
        // A voice patch is the other data-defined engine: shared native
        // blocks wired by text, carried in the same program slot.
        let limit = match self.descriptor.id {
            crate::program_app::ID => {
                rove_audio::program::Program::decode(text)
                    .map_err(|_| RegistryError::FactoryRejected)?;
                rove_audio::program::MAX_BYTES
            }
            crate::patch_app::ID => {
                rove_audio::voice_patch::Spec::decode(text)
                    .map_err(|_| RegistryError::FactoryRejected)?;
                rove_audio::voice_patch::spec::MAX_BYTES
            }
            _ => return Err(RegistryError::FactoryRejected),
        };
        let canonical = text.lines().collect::<Vec<_>>().join("\n") + "\n";
        if canonical.len() > limit {
            return Err(RegistryError::FactoryRejected);
        }
        self.program = Some(canonical);
        Ok(self)
    }

    pub fn bank_source(&self) -> Option<&str> {
        self.bank.as_deref()
    }

    pub fn with_bank(mut self, text: &str) -> Result<Self, RegistryError> {
        let canonical = if self.descriptor.id == crate::sample_app::ID {
            crate::sample_bank::Bank::decode(text).map_err(|_| RegistryError::FactoryRejected)?;
            let canonical = text.lines().collect::<Vec<_>>().join("\n") + "\n";
            if canonical.len() > crate::sample_bank::MAX_MANIFEST_BYTES {
                return Err(RegistryError::FactoryRejected);
            }
            canonical
        } else if crate::fm_bank::supports(self.descriptor.id) {
            let packet = crate::fm_bank::decode(text).ok_or(RegistryError::FactoryRejected)?;
            crate::fm_bank::encode(&packet).ok_or(RegistryError::FactoryRejected)?
        } else if crate::speech_word::supports(self.descriptor.id) {
            crate::speech_word::canonical(text).ok_or(RegistryError::FactoryRejected)?
        } else if let Some(kind) = crate::wave_asset::Kind::for_engine(self.descriptor.id) {
            let packet = kind.decode(text).ok_or(RegistryError::FactoryRejected)?;
            kind.encode(&packet).ok_or(RegistryError::FactoryRejected)?
        } else {
            return Err(RegistryError::FactoryRejected);
        };
        self.bank = Some(canonical);
        Ok(self)
    }

    pub fn signal_ports(&self) -> Option<SignalPorts> {
        self.ports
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
    signals: BTreeMap<&'static str, SignalEntry>,
    /// Declared profiles; an app without one is described by its descriptor.
    profiles: BTreeMap<&'static str, &'static Profile>,
    media: Option<crate::media_store::MediaStore>,
}

impl Registry {
    /// Explicit trusted host setup; the registry never obtains a path from a package.
    pub fn enable_media(
        &mut self,
        store: crate::media_store::MediaStore,
    ) -> Result<(), RegistryError> {
        crate::sample_app::register(self)?;
        self.media = Some(store);
        Ok(())
    }

    pub fn register(&mut self, entry: Entry) -> Result<(), RegistryError> {
        entry.descriptor.validate().map_err(RegistryError::Schema)?;
        if self.entries.contains_key(entry.descriptor.id)
            || self.signals.contains_key(entry.descriptor.id)
        {
            return Err(RegistryError::DuplicateApp);
        }
        self.entries.insert(entry.descriptor.id, entry);
        Ok(())
    }

    pub fn register_signal(&mut self, entry: SignalEntry) -> Result<(), RegistryError> {
        entry.descriptor.validate().map_err(RegistryError::Schema)?;
        if self.entries.contains_key(entry.descriptor.id)
            || self.signals.contains_key(entry.descriptor.id)
        {
            return Err(RegistryError::DuplicateApp);
        }
        let valid = |ports: &[Port]| {
            ports.len() <= 64
                && ports.iter().enumerate().all(|(i, p)| {
                    rove_sdk::app::valid_id(p.id) && !ports[..i].iter().any(|q| q.id == p.id)
                })
        };
        if entry.descriptor.audio_input
            || entry.descriptor.note_input
            || !valid(entry.ports.inputs)
            || !valid(entry.ports.outputs)
        {
            return Err(RegistryError::Schema(SchemaError::InvalidDescriptor));
        }
        self.signals.insert(entry.descriptor.id, entry);
        Ok(())
    }

    pub fn instantiate_signal(
        &self,
        state: &State,
    ) -> Result<Box<dyn SignalProcessor>, RegistryError> {
        let entry = self
            .signals
            .get(state.descriptor.id)
            .ok_or(RegistryError::UnknownApp)?;
        if !std::ptr::eq(entry.descriptor, state.descriptor) {
            return Err(RegistryError::FactoryRejected);
        }
        let processor = (entry.factory)(state).ok_or(RegistryError::FactoryRejected)?;
        if processor.inputs() != entry.ports.inputs || processor.outputs() != entry.ports.outputs {
            return Err(RegistryError::FactoryRejected);
        }
        Ok(processor)
    }

    /// Declare what a registered app is to the shell (`rove_sdk::profile`).
    /// Checked against the app's own controls; one profile per app.
    pub fn register_profile(
        &mut self,
        id: &str,
        profile: &'static Profile,
    ) -> Result<(), RegistryError> {
        let descriptor = self.descriptor(id).ok_or(RegistryError::UnknownApp)?;
        profile
            .validate(descriptor)
            .map_err(RegistryError::Profile)?;
        if self.profiles.contains_key(descriptor.id) {
            return Err(RegistryError::DuplicateApp);
        }
        self.profiles.insert(descriptor.id, profile);
        Ok(())
    }

    /// The app's profile: declared, else derived from its descriptor.
    pub fn profile(&self, id: &str) -> Option<Profile> {
        let descriptor = self.descriptor(id)?;
        Some(
            self.profiles
                .get(id)
                .map_or_else(|| Profile::derived(descriptor), |p| **p),
        )
    }

    pub fn descriptor(&self, id: &str) -> Option<&'static Descriptor> {
        self.entries
            .get(id)
            .map(|e| e.descriptor)
            .or_else(|| self.signals.get(id).map(|e| e.descriptor))
    }

    pub fn descriptors(&self) -> impl Iterator<Item = &'static Descriptor> + '_ {
        self.entries
            .values()
            .map(|entry| entry.descriptor)
            .chain(self.signals.values().map(|entry| entry.descriptor))
    }

    pub fn defaults(&self, id: &str) -> Result<State, RegistryError> {
        if let Some(entry) = self.signals.get(id) {
            let mut state = State::new(entry.descriptor);
            state.ports = Some(entry.ports);
            return Ok(state);
        }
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
        if state.descriptor.id == crate::sample_app::ID {
            let store = self.media.as_ref().ok_or(RegistryError::FactoryRejected)?;
            return crate::sample_app::instantiate(state, store)
                .ok_or(RegistryError::FactoryRejected);
        }
        (entry.factory)(state).ok_or(RegistryError::FactoryRejected)
    }
}
