//! Transactional FM patch replacement for a suspended instance.
use super::{Error, Host, Id};
use crate::fm_app;
use rove_audio::fm_instrument::{factory, patch_controls, FmPatch};

impl Host {
    /// Replace all numeric patch fields, retaining gain and instance identity.
    /// No running engine is touched. Resume explicitly after loading.
    pub fn load_fm_patch(&mut self, id: Id, patch: &FmPatch) -> Result<(), Error> {
        let instance = self.instances.get_mut(&id).ok_or(Error::UnknownInstance)?;
        if instance.engine.is_some() || instance.state.descriptor().id != fm_app::ID {
            return Err(Error::InvalidControl);
        }
        let mut candidate = instance.state.clone();
        let controls = candidate.descriptor().controls;
        for (index, control) in controls.iter().skip(2).enumerate() {
            let value = patch_controls::address(index)
                .and_then(|address| address.read(patch))
                .ok_or(Error::InvalidControl)?;
            candidate
                .set(control.parameter.id, f32::from(value))
                .map_err(|_| Error::InvalidControl)?;
        }
        let resolved = fm_app::resolved_patch(&candidate).ok_or(Error::InvalidControl)?;
        if resolved.bytes().get(..145) != patch.bytes().get(..145) {
            return Err(Error::InvalidControl);
        }
        instance.state = candidate;
        Ok(())
    }

    /// Select a clean factory patch, explicitly discarding all old overrides.
    pub fn load_fm_factory(&mut self, id: Id, index: usize) -> Result<(), Error> {
        let patch = factory::patch(index).map_err(|_| Error::InvalidControl)?;
        let instance = self.instances.get_mut(&id).ok_or(Error::UnknownInstance)?;
        if instance.engine.is_some() || instance.state.descriptor().id != fm_app::ID {
            return Err(Error::InvalidControl);
        }
        let mut candidate = instance.state.clone();
        candidate
            .set("factory", index as f32)
            .map_err(|_| Error::InvalidControl)?;
        for control in candidate.descriptor().controls.iter().skip(2) {
            candidate
                .set(control.parameter.id, -1.0)
                .map_err(|_| Error::InvalidControl)?;
        }
        if fm_app::resolved_patch(&candidate) != Some(patch) {
            return Err(Error::InvalidControl);
        }
        instance.state = candidate;
        Ok(())
    }
}
