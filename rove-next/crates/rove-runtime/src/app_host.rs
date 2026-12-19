//! Persistent control-plane host. Focus is independent of audio lifetime.
//! Not a device callback, process sandbox or replacement for the routed rack.
use crate::{
    cartridge::Cartridge,
    cartridge_preset,
    cartridge_store::Store,
    cartridge_ui,
    preview_engine::Engine,
    registry::{Registry, State},
    resources,
};
use rove_audio::output::OutputProtection;
use rove_sdk::{app::Update, midi::NoteEvent, Processor, TARGET};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

mod fm;
mod live_input;
mod modulation;
mod monitor;
mod performance;
mod peripheral;
pub mod rhythm;
mod routing;
mod signal_view;
pub use signal_view::WAVE;
pub mod snapshot;
mod virtual_gpu;
pub use modulation::{Modulation, MAX_MODULATIONS};
pub use monitor::Hear;
pub use routing::{
    TimedNote, TimedStrike, MAX_AUDIO_PATCHES, MAX_PERCUSSION_STRIKES, MAX_TIMED_NOTES,
};

pub const MAX_INSTANCES: usize = 128;
pub type Id = u64;

#[derive(Debug)]
pub enum Error {
    Capacity,
    Resources(resources::Error),
    UnknownInstance,
    Suspended,
    InvalidControl,
    InvalidBlock,
    NoAction,
    InvalidPerformance,
    InvalidPatch,
    PatchCycle,
    Store(crate::cartridge_store::Error),
    Preset(cartridge_preset::Error),
    Action(cartridge_ui::Error),
    Engine(crate::launcher::EngineError),
}

struct Instance {
    package: Cartridge,
    state: State,
    engine: Option<Engine>,
    level: f32,
    mute: bool,
    solo: bool,
    peak: f32,
    performance_enabled: bool,
    modulation_controls: Vec<&'static str>,
    direct: bool,
    hear: Hear,
    /// Hears the device's audio input (guitar, mic, line) on its own input.
    live_input: bool,
    /// A footswitch: the app's input passes through untouched.
    bypass: bool,
    /// Input level and recent output, for meters and scopes.
    view: Box<signal_view::SignalView>,
}

pub struct Host {
    instances: BTreeMap<Id, Instance>,
    focus: Option<Id>,
    next_id: Id,
    master: f32,
    protection: OutputProtection,
    performance_notes: [u8; 128],
    audio_patches: BTreeSet<(Id, Id)>,
    modulations: Vec<Modulation>,
    hand: peripheral::HandRoutes,
    gpu: crate::gpu_budget::SurfacePool,
    render_order: Vec<Id>,
    rhythm: Option<rhythm::Binding>,
    /// One block of the device's audio input, owned here so the render loop
    /// never allocates; `input_frames` is 0 outside `render_with_input`.
    input: Box<[[f32; TARGET.max_frames]; 2]>,
    input_frames: usize,
    /// One stereo block per running app, reused every render.
    blocks: Box<[[[f32; TARGET.max_frames]; 2]]>,
}

impl Host {
    pub fn new() -> Result<Self, Error> {
        let mut protection = OutputProtection::new(0.95).ok_or(Error::InvalidBlock)?;
        protection
            .prepare(TARGET)
            .map_err(|e| Error::Engine(crate::launcher::EngineError::Prepare(e)))?;
        Ok(Self {
            instances: BTreeMap::new(),
            focus: None,
            next_id: 0,
            master: 1.0,
            protection,
            performance_notes: [0; 128],
            audio_patches: BTreeSet::new(),
            modulations: Vec::new(),
            hand: peripheral::HandRoutes::default(),
            gpu: crate::gpu_budget::SurfacePool::default(),
            render_order: Vec::new(),
            rhythm: None,
            input: Box::new([[0.0; TARGET.max_frames]; 2]),
            input_frames: 0,
            blocks: vec![[[0.0; TARGET.max_frames]; 2]; MAX_INSTANCES].into_boxed_slice(),
        })
    }

    pub fn is_pristine(&self) -> bool {
        self.next_id == 0 && self.instances.is_empty()
    }

    pub fn focus(&self) -> Option<Id> {
        self.focus
    }

    pub fn instances(&self) -> impl Iterator<Item = (Id, &Cartridge, bool, f32, bool, bool, f32)> {
        self.instances.iter().map(|(&id, i)| {
            (
                id,
                &i.package,
                i.engine.is_some(),
                i.level,
                i.mute,
                i.solo,
                i.peak,
            )
        })
    }

    pub fn state(&self, id: Id) -> Option<&State> {
        self.instances.get(&id).map(|i| &i.state)
    }

    fn insert(
        &mut self,
        registry: &Registry,
        package: Cartridge,
        state: State,
    ) -> Result<Id, Error> {
        if self.instances.len() >= MAX_INSTANCES || self.next_id == Id::MAX {
            return Err(Error::Capacity);
        }
        self.admit(&state)?;
        let engine = Engine::prepare(registry, &state, TARGET).map_err(Error::Engine)?;
        let modulation_controls = modulation::supported_controls(&state, &engine);
        let id = self.next_id;
        self.next_id += 1;
        self.instances.insert(
            id,
            Instance {
                package,
                state,
                engine: Some(engine),
                level: 1.0,
                mute: false,
                solo: false,
                peak: 0.0,
                performance_enabled: false,
                modulation_controls,
                direct: true,
                hear: Hear::Processed,
                live_input: false,
                bypass: false,
                view: Box::default(),
            },
        );
        self.render_order.push(id);
        self.focus = Some(id);
        Ok(id)
    }

    pub fn launch(
        &mut self,
        registry: &Registry,
        store: &Store,
        package: &str,
        release: u32,
    ) -> Result<Id, Error> {
        let package = store
            .get(registry, package, release)
            .map_err(Error::Store)?;
        let state = package.launch();
        self.insert(registry, package, state)
    }

    pub fn show(&mut self, id: Id) -> Result<(), Error> {
        if !self.instances.contains_key(&id) {
            return Err(Error::UnknownInstance);
        }
        self.focus = Some(id);
        Ok(())
    }

    pub fn home(&mut self) {
        self.focus = None;
    }

    pub fn suspend(&mut self, id: Id) -> Result<(), Error> {
        let i = self.instances.get_mut(&id).ok_or(Error::UnknownInstance)?;
        i.engine = None;
        i.performance_enabled = false;
        i.peak = 0.0;
        self.invalidate_rhythm(id);
        Ok(())
    }

    pub fn resume(&mut self, registry: &Registry, id: Id) -> Result<(), Error> {
        let i = self.instances.get(&id).ok_or(Error::UnknownInstance)?;
        if i.engine.is_some() {
            return Ok(());
        }
        self.admit(&i.state)?;
        let engine = Engine::prepare(registry, &i.state, TARGET).map_err(Error::Engine)?;
        let modulation_controls = modulation::supported_controls(&i.state, &engine);
        let i = self.instances.get_mut(&id).ok_or(Error::UnknownInstance)?;
        i.modulation_controls = modulation_controls;
        i.engine = Some(engine);
        Ok(())
    }

    pub fn close(&mut self, id: Id) -> Result<(), Error> {
        self.remove_modulations(id)?;
        self.hand.routes.retain(|route| route.to != id);
        self.instances.remove(&id).ok_or(Error::UnknownInstance)?;
        self.audio_patches
            .retain(|&(from, to)| from != id && to != id);
        self.render_order.retain(|&node| node != id);
        self.invalidate_rhythm(id);
        if self.focus == Some(id) {
            self.home();
        }
        Ok(())
    }

    pub fn set(
        &mut self,
        registry: &Registry,
        id: Id,
        key: &str,
        normalized: f32,
    ) -> Result<(), Error> {
        if !(0.0..=1.0).contains(&normalized) {
            return Err(Error::InvalidControl);
        }
        let i = self.instances.get_mut(&id).ok_or(Error::UnknownInstance)?;
        let control = i
            .state
            .descriptor()
            .control(key)
            .ok_or(Error::InvalidControl)?;
        let value = control
            .parameter
            .from_normalized(normalized)
            .map_err(|_| Error::InvalidControl)?;
        let mut candidate = i.state.clone();
        candidate
            .set(key, value)
            .map_err(|_| Error::InvalidControl)?;
        if let Some(engine) = &mut i.engine {
            match control.update {
                Update::Live => engine
                    .control(control.local_id, value)
                    .map_err(Error::Engine)?,
                Update::Prepare => {
                    *engine =
                        Engine::prepare(registry, &candidate, TARGET).map_err(Error::Engine)?;
                    i.modulation_controls = modulation::supported_controls(&candidate, engine);
                    i.performance_enabled = false;
                }
            }
        }
        i.state = candidate;
        if matches!(control.update, Update::Prepare) {
            self.invalidate_rhythm(id);
        }
        Ok(())
    }

    /// Scoped cartridge action. Prepare the entire candidate before committing.
    /// Running actions restart that instance, except FM factory-only changes
    /// which use its voice-preserving live selector.
    pub fn action(&mut self, registry: &Registry, id: Id, action: &str) -> Result<(), Error> {
        let i = self.instances.get_mut(&id).ok_or(Error::UnknownInstance)?;
        let ui = i.package.ui().ok_or(Error::NoAction)?;
        let candidate = ui.execute(action, &i.state).map_err(Error::Action)?;
        if let Some(value) = crate::fm_app::factory_action_value(&i.state, &candidate) {
            if let Some(engine) = &mut i.engine {
                let control = i
                    .state
                    .descriptor()
                    .control("factory")
                    .ok_or(Error::InvalidControl)?;
                engine
                    .control(control.local_id, value)
                    .map_err(Error::Engine)?;
            }
            i.state = candidate;
            return Ok(());
        }
        if i.engine.is_some() {
            let engine = Engine::prepare(registry, &candidate, TARGET).map_err(Error::Engine)?;
            i.modulation_controls = modulation::supported_controls(&candidate, &engine);
            i.engine = Some(engine);
            i.performance_enabled = false;
        }
        i.state = candidate;
        self.invalidate_rhythm(id);
        Ok(())
    }

    fn running(&mut self, id: Id) -> Result<&mut Engine, Error> {
        self.instances
            .get_mut(&id)
            .ok_or(Error::UnknownInstance)?
            .engine
            .as_mut()
            .ok_or(Error::Suspended)
    }

    pub fn note(&mut self, id: Id, event: NoteEvent) -> Result<(), Error> {
        self.running(id)?.note(event).map_err(Error::Engine)
    }

    pub fn signal(&mut self, id: Id, key: &str, value: f32) -> Result<(), Error> {
        self.running(id)?.input(key, value).map_err(Error::Engine)
    }

    /// Initial Mixer slice: independent output faders, remembered mute/solo.
    /// These affect only the host's direct mix, never engine settings.
    pub fn strip(&mut self, id: Id, level: f32, mute: bool, solo: bool) -> Result<(), Error> {
        if !(0.0..=1.5).contains(&level) {
            return Err(Error::InvalidControl);
        }
        let i = self.instances.get_mut(&id).ok_or(Error::UnknownInstance)?;
        if i.state.signal_ports().is_some() {
            return Err(Error::InvalidControl);
        }
        i.level = level;
        i.mute = mute;
        i.solo = solo;
        Ok(())
    }

    pub fn master_level(&self) -> f32 {
        self.master
    }

    pub fn master(&mut self, level: f32) -> Result<(), Error> {
        if !(0.0..=1.5).contains(&level) {
            return Err(Error::InvalidControl);
        }
        self.master = level;
        Ok(())
    }

    /// Explicit checkpoint of settings, not live voices, tails or mixer strips.
    pub fn checkpoint(&self, id: Id, path: &Path) -> Result<(), Error> {
        let i = self.instances.get(&id).ok_or(Error::UnknownInstance)?;
        cartridge_preset::save_new(&i.package, &i.state, path).map_err(Error::Preset)
    }

    /// Recover a fresh instance only after checking the exact installed release.
    pub fn recover(
        &mut self,
        registry: &Registry,
        store: &Store,
        package: &str,
        release: u32,
        path: &Path,
    ) -> Result<Id, Error> {
        let package = store
            .get(registry, package, release)
            .map_err(Error::Store)?;
        let state = cartridge_preset::load(registry, &package, path).map_err(Error::Preset)?;
        self.insert(registry, package, state)
    }
}
