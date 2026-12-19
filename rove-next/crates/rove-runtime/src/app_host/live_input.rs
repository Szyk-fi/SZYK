//! The device's audio input (guitar, mic, line) as a source for apps that
//! take audio: an effect switched to live input hears the input added to
//! whatever its cables bring, so a pedalboard is input -> effect -> effect.
//!
//! Real-time contract: `render_with_input` copies one block into a buffer
//! the host already owns, renders, and clears the frame count. Nothing
//! allocates or locks; a wrong block size is refused before any state moves.
use super::{Error, Host, Id};
use rove_sdk::TARGET;

impl Host {
    /// Feed (or stop feeding) the input to an app. Only apps with an audio
    /// input accept it; signal-port modulators never do.
    pub fn live_input(&mut self, id: Id, on: bool) -> Result<(), Error> {
        let instance = self.instances.get_mut(&id).ok_or(Error::UnknownInstance)?;
        if on
            && (!instance.state.descriptor().audio_input || instance.state.signal_ports().is_some())
        {
            return Err(Error::InvalidPatch);
        }
        instance.live_input = on;
        Ok(())
    }

    /// A pedal's footswitch: bypassed, an app passes its input through as
    /// it came in. Only apps that take audio have something to pass.
    pub fn bypass(&mut self, id: Id, on: bool) -> Result<(), Error> {
        let instance = self.instances.get_mut(&id).ok_or(Error::UnknownInstance)?;
        if on && !instance.state.descriptor().audio_input {
            return Err(Error::InvalidPatch);
        }
        instance.bypass = on;
        Ok(())
    }

    /// A running app's status report (see `Processor::report`). None for a
    /// suspended app, an unknown id, or an id the app does not publish.
    pub fn report(&self, id: Id, report: u32) -> Option<f32> {
        self.instances.get(&id)?.engine.as_ref()?.report(report)
    }

    /// Give an app a track for one of its slots (a DJ deck). The track the
    /// slot held comes back, to be dropped here rather than on audio.
    pub fn load(
        &mut self,
        id: Id,
        slot: u32,
        track: rove_sdk::media::Shared,
    ) -> Result<Option<rove_sdk::media::Shared>, Error> {
        let engine = self
            .instances
            .get_mut(&id)
            .ok_or(Error::UnknownInstance)?
            .engine
            .as_mut()
            .ok_or(Error::UnknownInstance)?;
        engine.load(slot, track).map_err(Error::Engine)
    }

    /// A copy of what one of an app's slots holds (a recorded clip), for
    /// saving with the set.
    pub fn export(&self, id: Id, slot: u32) -> Option<rove_sdk::media::Track> {
        self.instances.get(&id)?.engine.as_ref()?.export(slot)
    }

    /// A momentary command to a processor (a deck's play or cue button):
    /// a parameter id the app does not declare as a saved control, so it
    /// changes what the engine does without touching the saved state.
    /// Declared controls go through `set`, which saves them.
    pub fn command(&mut self, id: Id, local_id: u32, value: f32) -> Result<(), Error> {
        let i = self.instances.get_mut(&id).ok_or(Error::UnknownInstance)?;
        if i.state
            .descriptor()
            .controls
            .iter()
            .any(|c| c.local_id == local_id)
        {
            return Err(Error::InvalidControl);
        }
        i.engine
            .as_mut()
            .ok_or(Error::UnknownInstance)?
            .control(local_id, value)
            .map_err(Error::Engine)
    }

    pub fn bypassed(&self, id: Id) -> bool {
        self.instances.get(&id).is_some_and(|i| i.bypass)
    }

    pub fn live_inputs(&self) -> impl Iterator<Item = Id> + '_ {
        self.instances
            .iter()
            .filter(|(_, i)| i.live_input)
            .map(|(&id, _)| id)
    }

    /// `render` with one block of input; the input slices match the output.
    pub fn render_with_input(
        &mut self,
        left: &mut [f32],
        right: &mut [f32],
        input_left: &[f32],
        input_right: &[f32],
    ) -> Result<(), Error> {
        let n = left.len();
        if right.len() != n
            || input_left.len() != n
            || input_right.len() != n
            || n > TARGET.max_frames
        {
            left.fill(0.0);
            right.fill(0.0);
            return Err(Error::InvalidBlock);
        }
        let [l, r] = &mut *self.input;
        l[..n].copy_from_slice(input_left);
        r[..n].copy_from_slice(input_right);
        // A non-finite sample from a bad driver must not poison every app.
        for x in l[..n].iter_mut().chain(r[..n].iter_mut()) {
            if !x.is_finite() {
                *x = 0.0;
            }
        }
        self.input_frames = n;
        let result = self.render(left, right);
        self.input_frames = 0;
        result
    }
}
