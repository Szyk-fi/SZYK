//! State-preserving Afterimage control and explicit offline phrase operations.
use super::{Engine, Error, Host, Id, Instance, TARGET};
use crate::{
    afterimage_app,
    afterimage_bank::Preset,
    cartridge_preset,
    registry::{Registry, State},
};
use rove_audio::afterimage::{LOOP_COMMAND, LOOP_ENABLE};
use rove_sdk::{PhraseAudio, PhraseState};

pub(super) fn apply_live(
    i: &mut Instance,
    mut candidate: State,
    command: bool,
) -> Result<(), Error> {
    let descriptor = i.state.descriptor();
    if descriptor.id != afterimage_app::ID || candidate.descriptor().id != descriptor.id {
        return Err(Error::InvalidControl);
    }
    let trigger = candidate.get("loop_command").ok_or(Error::InvalidControl)?;
    candidate
        .set("loop_command", 0.0)
        .map_err(|_| Error::InvalidControl)?;
    if command && trigger > 0.0 {
        candidate
            .set("loop_enable", 1.0)
            .map_err(|_| Error::InvalidControl)?;
    }
    if let Some(engine) = &mut i.engine {
        for control in descriptor.controls {
            let key = control.parameter.id;
            let value = candidate.get(key).ok_or(Error::InvalidControl)?;
            if i.state.get(key) != Some(value) && control.local_id != LOOP_COMMAND as u32 {
                engine
                    .control(control.local_id, value)
                    .map_err(Error::Engine)?;
            }
        }
        if command && trigger > 0.0 {
            engine
                .control(LOOP_COMMAND as u32, 0.0)
                .map_err(Error::Engine)?;
            engine
                .control(LOOP_COMMAND as u32, trigger)
                .map_err(Error::Engine)?;
            engine
                .control(LOOP_COMMAND as u32, 0.0)
                .map_err(Error::Engine)?;
        }
    }
    i.state = candidate;
    Ok(())
}

impl Host {
    pub fn is_afterimage(&self, id: Id) -> bool {
        self.state(id)
            .is_some_and(|s| s.descriptor().id == afterimage_app::ID)
    }

    pub fn afterimage_status(&self, id: Id) -> Option<(PhraseState, usize)> {
        self.instances.get(&id)?.engine.as_ref()?.phrase_status()
    }

    pub fn afterimage_parameter(&mut self, id: Id, local_id: u32, value: f32) -> Result<(), Error> {
        let i = self.instances.get_mut(&id).ok_or(Error::UnknownInstance)?;
        if !is_afterimage_instance(i) {
            return Err(Error::InvalidControl);
        }
        let control = i
            .state
            .descriptor()
            .controls
            .iter()
            .find(|c| c.local_id == local_id)
            .ok_or(Error::InvalidControl)?;
        let mut candidate = i.state.clone();
        candidate
            .set(control.parameter.id, value)
            .map_err(|_| Error::InvalidControl)?;
        apply_live(i, candidate, local_id == LOOP_COMMAND as u32)
    }

    pub fn afterimage_command(&mut self, id: Id, command: u8) -> Result<(), Error> {
        if !(1..=6).contains(&command) {
            return Err(Error::InvalidControl);
        }
        self.afterimage_parameter(id, LOOP_ENABLE as u32, 1.0)?;
        self.afterimage_parameter(id, LOOP_COMMAND as u32, f32::from(command))
    }

    pub fn afterimage_scene(&mut self, id: Id, scene: u8, variant: u8) -> Result<(), Error> {
        let i = self.instances.get_mut(&id).ok_or(Error::UnknownInstance)?;
        let mut candidate = i.state.clone();
        candidate
            .set("scene", f32::from(scene))
            .map_err(|_| Error::InvalidControl)?;
        candidate
            .set("variant", f32::from(variant))
            .map_err(|_| Error::InvalidControl)?;
        apply_live(i, candidate, false)
    }

    /// Control-plane only; capture a completed phrase mixed down with overdubs.
    pub fn afterimage_capture(&self, id: Id) -> Result<Preset, Error> {
        let i = self.instances.get(&id).ok_or(Error::UnknownInstance)?;
        if !is_afterimage_instance(i) {
            return Err(Error::InvalidControl);
        }
        let mut state = i.state.clone();
        state
            .set("loop_command", 0.0)
            .map_err(|_| Error::InvalidControl)?;
        let settings = cartridge_preset::encode(&i.package, &state).map_err(Error::Preset)?;
        let audio = i
            .engine
            .as_ref()
            .ok_or(Error::Suspended)?
            .export_phrase()
            .ok_or(Error::InvalidPerformance)?;
        Ok(Preset { settings, audio })
    }

    /// Validate and prepare before replacing any live state. Recall is stopped.
    pub fn afterimage_recall(
        &mut self,
        registry: &Registry,
        id: Id,
        preset: &Preset,
    ) -> Result<(), Error> {
        let i = self.instances.get_mut(&id).ok_or(Error::UnknownInstance)?;
        if !is_afterimage_instance(i) || i.engine.is_none() {
            return Err(Error::InvalidControl);
        }
        let mut candidate = cartridge_preset::decode(registry, &i.package, &preset.settings)
            .map_err(Error::Preset)?;
        candidate
            .set("loop_command", 0.0)
            .map_err(|_| Error::InvalidControl)?;
        let mut engine = Engine::prepare(registry, &candidate, TARGET).map_err(Error::Engine)?;
        engine.import_phrase(&preset.audio).map_err(Error::Engine)?;
        i.engine = Some(engine);
        i.state = candidate;
        Ok(())
    }

    /// Transfer the copied phrase only; retain all live effect settings.
    pub fn afterimage_transfer(&mut self, id: Id, phrase: &PhraseAudio) -> Result<(), Error> {
        if !self.is_afterimage(id) {
            return Err(Error::InvalidControl);
        }
        self.running(id)?
            .import_phrase(phrase)
            .map_err(Error::Engine)
    }
}

fn is_afterimage_instance(i: &Instance) -> bool {
    i.state.descriptor().id == afterimage_app::ID
}
