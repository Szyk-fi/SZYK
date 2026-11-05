//! The device's bus wiring and app roles, shared by the Patch model: the
//! `Wiring` (buses an app is plugged through), the `Roles` read from the app
//! manifests, and helpers to find an app's audio source and mixer strip.

use crate::audio_bus::AudioBus;
use crate::manifest::AppManifest;
use crate::mixer_bus::MixerBus;
use crate::modbus::ModBus;
use crate::note_bus::NoteBus;
use std::sync::Arc;

pub const CV_TOOLS: &str = "CV Tools";

/// The roles apps can take in a rig, read from the manifests.
pub struct Roles {
    pub manifests: Vec<AppManifest>,
}

impl Roles {
    pub fn new(manifests: Vec<AppManifest>) -> Self {
        crate::patch::register_owners(&manifests);
        Self { manifests }
    }
    /// A runtime copy of an app joins the roles (its manifest names its own ports); gone again with `remove`.
    pub fn add(&mut self, m: AppManifest) {
        crate::patch::register_owners(std::slice::from_ref(&m));
        self.manifests.retain(|x| x.name != m.name);
        self.manifests.push(m);
    }
    pub fn remove(&mut self, name: &str) {
        self.manifests.retain(|x| x.name != name);
    }
    fn by_name(&self, name: &str) -> Option<&AppManifest> {
        self.manifests.iter().find(|m| m.name == name)
    }
    pub fn id_of(&self, name: &str) -> Option<&str> {
        self.by_name(name).map(|m| m.id.as_str())
    }
}

/// The buses an app is wired through.
pub struct Wiring {
    pub notes: Arc<NoteBus>,
    pub audio: Arc<AudioBus>,
    pub mixer: Arc<MixerBus>,
    pub modbus: Arc<ModBus>,
}

/// The audio source an app publishes: its own name, or its first named
/// output ("Natural Gate: Ch1").
pub fn audio_index(audio: &AudioBus, app: &str) -> Option<usize> {
    let names = audio.names();
    names.iter().position(|n| n == app).or_else(|| names.iter().position(|n| n.starts_with(app) && n[app.len()..].starts_with([':', ' '])))
}

/// The bus source output number `out` of `app` is: the name at that place in the app's manifest `audio_outputs`
/// (0 is the main output, and also what an old cable without an output number means). An output number the
/// manifest does not have, or a name that is not on the bus, gives `None`; for output 0 it falls back to the
/// app's first bus source, as before.
pub fn audio_source(audio: &AudioBus, roles: &Roles, app: &str, out: usize) -> Option<usize> {
    let names = audio.names();
    if let Some(name) = roles.by_name(app).and_then(|m| m.audio_outputs.get(out)) {
        if let Some(i) = names.iter().position(|n| n == name) {
            return Some(i);
        }
    }
    if out == 0 { audio_index(audio, app) } else { None }
}

pub fn mixer_index(mixer: &MixerBus, app: &str) -> Option<usize> {
    mixer.names().iter().position(|n| n == app)
}
