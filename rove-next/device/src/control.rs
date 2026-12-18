//! What the Settings screen can change on the machine it runs on. The
//! hardware build talks to real audio and MIDI devices (`hardware`); a
//! build or run without them gets `NoDevices`, which says so.

pub trait DeviceControl {
    /// Audio devices that can play, by name.
    fn outputs(&self) -> Vec<String>;
    /// Audio devices that can record, by name.
    fn inputs(&self) -> Vec<String>;
    /// MIDI inputs connected right now.
    fn midi_ports(&self) -> Vec<String>;
    /// Play through `name` ("" = the system default). On success returns
    /// what the status line shows; on failure the old device keeps playing.
    fn set_output(&mut self, name: &str) -> Result<String, String>;
    /// Listen to `name` on `channels` ("off", "1", "1-2", ...).
    fn set_input(&mut self, name: &str, channels: &str) -> Result<String, String>;
}

pub struct NoDevices;

impl DeviceControl for NoDevices {
    fn outputs(&self) -> Vec<String> {
        Vec::new()
    }
    fn inputs(&self) -> Vec<String> {
        Vec::new()
    }
    fn midi_ports(&self) -> Vec<String> {
        Vec::new()
    }
    fn set_output(&mut self, _: &str) -> Result<String, String> {
        Err("running without audio devices (--no-audio)".into())
    }
    fn set_input(&mut self, _: &str, _: &str) -> Result<String, String> {
        Err("running without audio devices (--no-audio)".into())
    }
}
