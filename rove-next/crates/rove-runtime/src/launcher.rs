//! Mobile launcher lifecycle, with one foreground preview and parked settings.
//! Control-thread API only: not a real-time device callback or process sandbox.
pub use crate::preview_engine::Error as EngineError;
use crate::{
    cartridge::Cartridge,
    cartridge_store::{self, Store},
    preview_engine::Engine,
    registry::{Registry, RegistryError, State},
};
use rove_sdk::{app::Update, midi::NoteEvent, AudioConfig};
use std::collections::BTreeMap;

pub type InstanceId = u64;
pub const MAX_OPEN: usize = 32;

#[derive(Debug)]
pub enum Error {
    Store(cartridge_store::Error),
    Registry(RegistryError),
    Engine(EngineError),
    Capacity,
    UnknownInstance,
    NoForeground,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Foreground,
    Suspended,
}

struct Instance {
    cartridge: Cartridge,
    state: State,
}

pub struct Launcher {
    instances: BTreeMap<InstanceId, Instance>,
    foreground: Option<(InstanceId, Engine)>,
    config: AudioConfig,
    next_id: InstanceId,
}

impl Launcher {
    pub fn new(config: AudioConfig) -> Self {
        Self {
            instances: BTreeMap::new(),
            foreground: None,
            config,
            next_id: 0,
        }
    }

    pub fn foreground(&self) -> Option<InstanceId> {
        self.foreground.as_ref().map(|(id, _)| *id)
    }

    pub fn instances(&self) -> impl Iterator<Item = (InstanceId, &Cartridge, Status)> {
        self.instances.iter().map(|(&id, instance)| {
            let status = if self.foreground() == Some(id) {
                Status::Foreground
            } else {
                Status::Suspended
            };
            (id, &instance.cartridge, status)
        })
    }

    pub fn state(&self, id: InstanceId) -> Option<&State> {
        self.instances.get(&id).map(|instance| &instance.state)
    }

    /// Prepare a candidate before replacing the current foreground. Failed
    /// preparation leaves the previous app and its engine untouched.
    pub fn launch(
        &mut self,
        registry: &Registry,
        store: &Store,
        package: &str,
        release: u32,
    ) -> Result<InstanceId, Error> {
        if self.instances.len() >= MAX_OPEN || self.next_id == u64::MAX {
            return Err(Error::Capacity);
        }
        let cartridge = store
            .get(registry, package, release)
            .map_err(Error::Store)?;
        self.launch_package(registry, cartridge)
    }

    /// Prepare a validated package without installing it. Used by the isolated
    /// authoring audition; callers own the launcher and its lifetime.
    pub(crate) fn launch_package(
        &mut self,
        registry: &Registry,
        cartridge: Cartridge,
    ) -> Result<InstanceId, Error> {
        if self.instances.len() >= MAX_OPEN || self.next_id == u64::MAX {
            return Err(Error::Capacity);
        }
        let state = cartridge.launch();
        let engine = Engine::prepare(registry, &state, self.config).map_err(Error::Engine)?;
        let id = self.next_id;
        self.next_id += 1;
        self.instances.insert(id, Instance { cartridge, state });
        self.foreground = Some((id, engine));
        Ok(id)
    }

    pub fn focus(&mut self, registry: &Registry, id: InstanceId) -> Result<(), Error> {
        if self.foreground() == Some(id) {
            return Ok(());
        }
        let state = self.state(id).ok_or(Error::UnknownInstance)?;
        let engine = Engine::prepare(registry, state, self.config).map_err(Error::Engine)?;
        self.foreground = Some((id, engine));
        Ok(())
    }

    /// Release all prepared DSP resources; settings remain in the open instance.
    /// Resuming creates fresh DSP state, without held notes or old effect tails.
    pub fn home(&mut self) {
        self.foreground = None;
    }

    pub fn close(&mut self, id: InstanceId) -> Result<State, Error> {
        let instance = self.instances.remove(&id).ok_or(Error::UnknownInstance)?;
        if self.foreground() == Some(id) {
            self.home();
        }
        Ok(instance.state)
    }

    /// Commit settings only after acceptance. Prepare-only changes replace
    /// the foreground engine off-thread; suspended edits need no DSP resource.
    pub fn set_control(
        &mut self,
        registry: &Registry,
        id: InstanceId,
        key: &str,
        value: f32,
    ) -> Result<(), Error> {
        let instance = self.instances.get_mut(&id).ok_or(Error::UnknownInstance)?;
        let control = instance
            .state
            .descriptor()
            .control(key)
            .ok_or(Error::Registry(RegistryError::UnknownControl))?;
        let mut candidate = instance.state.clone();
        candidate.set(key, value).map_err(Error::Registry)?;
        if let Some((active, engine)) = self.foreground.as_mut() {
            if *active == id {
                match control.update {
                    Update::Live => engine
                        .control(control.local_id, value)
                        .map_err(Error::Engine)?,
                    Update::Prepare => {
                        *engine = Engine::prepare(registry, &candidate, self.config)
                            .map_err(Error::Engine)?
                    }
                }
            }
        }
        instance.state = candidate;
        Ok(())
    }

    /// Reset to this cartridge release's factory settings, not engine defaults.
    pub fn reset(&mut self, registry: &Registry, id: InstanceId) -> Result<(), Error> {
        let instance = self.instances.get_mut(&id).ok_or(Error::UnknownInstance)?;
        let candidate = instance.cartridge.launch();
        if self
            .foreground
            .as_ref()
            .is_some_and(|(active, _)| *active == id)
        {
            let engine =
                Engine::prepare(registry, &candidate, self.config).map_err(Error::Engine)?;
            self.foreground = Some((id, engine));
        }
        instance.state = candidate;
        Ok(())
    }

    fn engine(&mut self) -> Result<&mut Engine, Error> {
        self.foreground
            .as_mut()
            .map(|(_, engine)| engine)
            .ok_or(Error::NoForeground)
    }

    pub fn note(&mut self, event: NoteEvent) -> Result<(), Error> {
        self.engine()?.note(event).map_err(Error::Engine)
    }

    pub fn signal_input(&mut self, name: &str, value: f32) -> Result<(), Error> {
        self.engine()?.input(name, value).map_err(Error::Engine)
    }

    pub fn signal_output(&self, name: &str) -> Result<f32, Error> {
        self.foreground
            .as_ref()
            .ok_or(Error::NoForeground)?
            .1
            .output(name)
            .map_err(Error::Engine)
    }

    pub fn process(&mut self, left: &mut [f32], right: &mut [f32]) -> Result<(), Error> {
        if left.len() != right.len() || left.len() > self.config.max_frames {
            left.fill(0.0);
            right.fill(0.0);
            return Err(Error::Engine(EngineError::InvalidBlock));
        }
        if let Some((_, engine)) = self.foreground.as_mut() {
            engine.process(left, right);
        } else {
            left.fill(0.0);
            right.fill(0.0);
        }
        Ok(())
    }
}
