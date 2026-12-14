//! Trusted preview performance bus. Explicit destinations, independent of focus.
//! Channel 1 (zero-based) is reserved for the bus; the legacy note CLI uses 0.
use super::{Error, Host, Id};
use crate::preview_engine::Engine;
use rove_sdk::midi::NoteEvent;

const CHANNEL: u8 = 1;

fn release(engine: &mut Engine) -> Result<(), Error> {
    engine
        .note(NoteEvent::AllNotesOff { channel: CHANNEL })
        .map_err(Error::Engine)
}

fn apply(engine: &mut Engine, old: &[u8; 128], new: &[u8; 128]) -> Result<(), Error> {
    // Release first so an incoming chord can reuse available voices.
    for (key, (&before, &after)) in old.iter().zip(new).enumerate() {
        if before != 0 && after == 0 {
            engine
                .note(NoteEvent::Off {
                    channel: CHANNEL,
                    key: key as u8,
                })
                .map_err(Error::Engine)?;
        }
    }
    for (key, (&before, &after)) in old.iter().zip(new).enumerate() {
        // A second source owning an already-held pitch must not retrigger it.
        if before == 0 && after != 0 {
            engine
                .note(NoteEvent::On {
                    channel: CHANNEL,
                    key: key as u8,
                    velocity: after,
                })
                .map_err(Error::Engine)?;
        }
    }
    Ok(())
}

impl Host {
    /// Eligible running instruments and their current bus subscriptions.
    pub fn performance_routes(&self) -> impl Iterator<Item = (Id, bool)> + '_ {
        self.instances
            .iter()
            .filter(|(_, i)| i.engine.is_some() && i.state.descriptor().note_input)
            .map(|(&id, i)| (id, i.performance_enabled))
    }

    pub fn performance_target(&mut self, id: Id, enabled: bool) -> Result<(), Error> {
        let i = self.instances.get_mut(&id).ok_or(Error::UnknownInstance)?;
        if !i.state.descriptor().note_input {
            return Err(Error::InvalidPerformance);
        }
        let engine = i.engine.as_mut().ok_or(Error::Suspended)?;
        if i.performance_enabled == enabled {
            return Ok(());
        }
        if enabled {
            if let Err(e) = apply(engine, &[0; 128], &self.performance_notes) {
                let _ = release(engine);
                return Err(e);
            }
        } else {
            release(engine)?;
        }
        i.performance_enabled = enabled;
        Ok(())
    }

    /// Complete merged input snapshot. Validate before mutating any engine.
    /// On processor rejection, release and unsubscribe that destination.
    pub fn performance_notes(&mut self, notes: [u8; 128]) -> Result<(), Error> {
        if notes.iter().any(|&v| v > 127) {
            return Err(Error::InvalidPerformance);
        }
        let mut failure = None;
        for i in self
            .instances
            .values_mut()
            .filter(|i| i.performance_enabled)
        {
            if let Some(engine) = &mut i.engine {
                if let Err(e) = apply(engine, &self.performance_notes, &notes) {
                    let _ = release(engine);
                    i.performance_enabled = false;
                    failure = Some(e);
                }
            }
        }
        self.performance_notes = notes;
        failure.map_or(Ok(()), Err)
    }

    pub fn performance_clear(&mut self) -> Result<(), Error> {
        let mut failure = None;
        for i in self
            .instances
            .values_mut()
            .filter(|i| i.performance_enabled)
        {
            if let Some(engine) = &mut i.engine {
                if let Err(e) = release(engine) {
                    i.performance_enabled = false;
                    failure = Some(e);
                }
            }
        }
        self.performance_notes = [0; 128];
        failure.map_or(Ok(()), Err)
    }
}
